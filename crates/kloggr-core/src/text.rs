//! Display text for the log view: tab expansion, control characters and
//! horizontal windowing of long lines.
//!
//! Ports klogg's `untabify` (`src/logdata/include/linetypes.h`, GPLv3): tabs
//! expand to the next multiple of [`TAB_STOP`] columns and NUL shows as a
//! space. Other C0 control characters (e.g. the ESC of ANSI color codes) are
//! shown as Unicode control pictures (`␛`) so they never reach the shaper,
//! or as `^[` or `|` ([`ControlChars`], #45; klogg draws nothing).
//!
//! Text is laid out on a grid of fixed-width columns. Unlike klogg, which
//! gives every UTF-16 code unit one column, a character takes its display
//! width ([`width`]): two columns for CJK and most emoji, none for combining
//! marks (see `docs/decisions.md`). [`window`] decodes a line incrementally
//! and stops after the visible columns, so the cost of drawing a line
//! depends on how far it is scrolled, not on its length.

use std::ops::Range;

use crate::encoding::Encoding;
use crate::options::ControlChars;

/// Columns per tab stop (klogg: `TabStop`).
pub const TAB_STOP: usize = 8;

/// How control characters are drawn in this process (#45): the app sets it
/// from its options. A thread can override it (tests).
static CONTROL_CHARS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

thread_local! {
    static CONTROL_CHARS_HERE: std::cell::Cell<Option<ControlChars>> =
        const { std::cell::Cell::new(None) };
}

/// Draws control characters as `mode` from now on.
pub fn set_control_chars(mode: ControlChars) {
    CONTROL_CHARS.store(mode as u8, std::sync::atomic::Ordering::Relaxed);
}

/// Runs `f` with control characters drawn as `mode` on this thread only.
pub fn with_control_chars<T>(mode: ControlChars, f: impl FnOnce() -> T) -> T {
    let before = CONTROL_CHARS_HERE.replace(Some(mode));
    let out = f();
    CONTROL_CHARS_HERE.set(before);
    out
}

pub fn control_chars() -> ControlChars {
    CONTROL_CHARS_HERE.get().unwrap_or_else(|| {
        match CONTROL_CHARS.load(std::sync::atomic::Ordering::Relaxed) {
            1 => ControlChars::Caret,
            2 => ControlChars::Bar,
            _ => ControlChars::Pictures,
        }
    })
}

/// The characters drawn for `c` (tabs are handled by the caller): one, or
/// two for a control character in caret notation (`^A`), each its own
/// column.
pub fn display(c: char) -> (char, Option<char>) {
    match c {
        '\0' => (' ', None),
        '\u{1}'..='\u{1f}' | '\u{7f}' => match control_chars() {
            ControlChars::Pictures if c == '\u{7f}' => ('\u{2421}', None),
            ControlChars::Pictures => (char::from_u32(0x2400 + c as u32).unwrap_or(c), None),
            // ^A for SOH, ^[ for ESC, ^? for DEL.
            ControlChars::Caret => ('^', Some(char::from(c as u8 ^ 0x40))),
            ControlChars::Bar if c == '\u{7f}' => ('\u{2421}', None),
            ControlChars::Bar => ('|', None),
        },
        c => (c, None),
    }
}

/// Columns taken by `c` as drawn (not a tab).
fn display_width(c: char) -> usize {
    match display(c) {
        (_, Some(_)) => 2,
        (shown, None) => width(shown),
    }
}

/// Columns taken by a displayed character (not a tab): 2 for East Asian
/// wide and emoji, 0 for combining marks and other zero-width characters,
/// otherwise 1.
pub fn width(c: char) -> usize {
    unicode_width::UnicodeWidthChar::width(c).unwrap_or(1)
}

/// Calls `emit` with each displayed character of `chars` and its width,
/// expanding tabs to spaces.
fn for_each_char(chars: impl Iterator<Item = char>, mut emit: impl FnMut(char, usize) -> bool) {
    let mut col = 0usize;
    for c in chars {
        if c == '\t' {
            let spaces = TAB_STOP - col % TAB_STOP;
            for _ in 0..spaces {
                if !emit(' ', 1) {
                    return;
                }
            }
            col += spaces;
        } else {
            let (shown, second) = display(c);
            let w = width(shown);
            if !emit(shown, w) {
                return;
            }
            col += w;
            if let Some(second) = second {
                if !emit(second, 1) {
                    return;
                }
                col += 1;
            }
        }
    }
}

/// The start column of each character of a displayed (expanded) text, and
/// its width.
pub fn cells(display: &str) -> impl Iterator<Item = (usize, usize, char)> + '_ {
    let mut col = 0;
    display.char_indices().map(move |(i, c)| {
        let w = width(c);
        let start = col;
        col += w;
        (start, i, c)
    })
}

/// Byte offset in a displayed text of the first character starting at or
/// after column `col` (the text's length if none).
pub fn byte_at_column(display: &str, col: usize) -> usize {
    cells(display)
        .find(|&(start, _, c)| start >= col && width(c) > 0)
        .map_or(display.len(), |(_, i, _)| i)
}

/// Splits a displayed text into pieces to draw at their grid column, as
/// (column, byte range): runs of single-width characters, and each wide
/// character alone (with the zero-width characters that follow), so that a
/// glyph wider or narrower than its columns can't shift the rest.
pub fn grid_segments(display: &str) -> Vec<(usize, Range<usize>)> {
    segments(display, |c| width(c) > 1)
}

/// [`grid_segments`], with each character for which `alone` is true in a
/// piece of its own.
fn segments(display: &str, alone: impl Fn(char) -> bool) -> Vec<(usize, Range<usize>)> {
    let mut out: Vec<(usize, Range<usize>)> = Vec::new();
    let mut closed = false;
    for (col, i, c) in cells(display) {
        let end = i + c.len_utf8();
        let single = alone(c);
        match (width(c), out.last_mut()) {
            (0, Some(last)) => last.1.end = end,
            (1, Some(last)) if !closed && !single => last.1.end = end,
            _ => {
                out.push((col, i..end));
                closed = single;
            }
        }
    }
    out
}

/// A piece of a [`VisualLine`] to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// The visual column where it starts.
    pub col: usize,
    /// Its bytes in the displayed text.
    pub bytes: Range<usize>,
    /// A character drawn instead of the piece's first one: the mirror image
    /// of a bracket in right-to-left text, `(` for `)` (of the same length
    /// in UTF-8).
    pub mirror: Option<char>,
}

/// The mirror image of `c` in right-to-left text, if any and of the same
/// length in UTF-8 (so that colour runs still line up).
fn mirror(c: char) -> Option<char> {
    unicode_bidi_mirroring::get_mirrored(c).filter(|m| m.len_utf8() == c.len_utf8())
}

/// A displayed text in visual order (variar/klogg#839): right-to-left
/// scripts (Hebrew, Arabic) reordered by the Unicode bidirectional
/// algorithm, with a left-to-right paragraph direction, as a log reads.
///
/// Columns stay logical everywhere else (selection, matches, highlighters);
/// this maps them to the visual columns where they are drawn, and back for
/// the mouse. Text without right-to-left characters is left as it is, at
/// no cost but a scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualLine {
    /// Pieces to draw, like [`grid_segments`]. Each piece is all
    /// left-to-right or all right-to-left: the text shaper draws a
    /// right-to-left piece right to left (and joins Arabic letters), so it
    /// is given in logical order. Brackets in right-to-left text are pieces
    /// of their own, mirrored here: shapers don't all mirror them.
    pub pieces: Vec<Piece>,
    /// Visual column of each logical column; `None` when they are the same.
    to_visual: Option<Vec<usize>>,
    /// The inverse of `to_visual`.
    to_logical: Vec<usize>,
}

impl VisualLine {
    /// Lays out `display` (as from [`window`]). Nothing moves across the
    /// columns in `breaks` (the frozen columns' separator).
    pub fn new(display: &str, breaks: &[usize]) -> Self {
        use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

        if !needs_bidi(display) {
            return Self {
                pieces: grid_segments(display)
                    .into_iter()
                    .map(|(col, bytes)| Piece {
                        col,
                        bytes,
                        mirror: None,
                    })
                    .collect(),
                to_visual: None,
                to_logical: Vec::new(),
            };
        }
        let cells: Vec<(usize, usize, char)> = cells(display).collect();
        let total = cells.last().map_or(0, |&(col, _, c)| col + width(c));
        // The logical column where the char at `byte` starts.
        let col_at = |byte: usize| match cells.binary_search_by_key(&byte, |&(_, i, _)| i) {
            Ok(k) => cells[k].0,
            Err(k) => cells.get(k).map_or(total, |c| c.0),
        };
        let mut bounds: Vec<usize> = breaks
            .iter()
            .map(|&col| byte_at_column(display, col))
            .collect();
        bounds.push(display.len());
        bounds.sort_unstable();

        let mut pieces = Vec::new();
        let mut to_visual: Vec<usize> = (0..total).collect();
        let mut start = 0;
        for end in bounds {
            if end <= start {
                continue;
            }
            let chunk = &display[start..end];
            let info = BidiInfo::new(chunk, Some(Level::ltr()));
            for para in &info.paragraphs {
                let (levels, runs) = info.visual_runs(para, para.range.clone());
                let mut v = col_at(start + para.range.start);
                for run in runs {
                    let (bs, be) = (start + run.start, start + run.end);
                    let (a, e) = (col_at(bs), col_at(be));
                    let rtl = levels[run.start].is_rtl();
                    let text = &display[bs..be];
                    // A character against the run's direction (under an
                    // override) stands alone, or the shaper would reorder it
                    // again.
                    let pieces_of = if rtl {
                        segments(text, |c| {
                            width(c) > 1 || mirror(c).is_some() || bidi_class(c) == BidiClass::L
                        })
                    } else {
                        segments(text, |c| {
                            width(c) > 1 || matches!(bidi_class(c), BidiClass::R | BidiClass::AL)
                        })
                    };
                    for (c, bytes) in pieces_of {
                        let from = a + c;
                        let to = from
                            + display[bs..be][bytes.clone()]
                                .chars()
                                .map(width)
                                .sum::<usize>();
                        let at = if rtl { v + (e - to) } else { v + (from - a) };
                        let first = text[bytes.clone()].chars().next();
                        pieces.push(Piece {
                            col: at,
                            mirror: first.filter(|_| rtl).and_then(mirror),
                            bytes: bs + bytes.start..bs + bytes.end,
                        });
                        for (visual, col) in to_visual[from..to].iter_mut().zip(from..) {
                            *visual = if rtl {
                                v + (e - 1 - col)
                            } else {
                                v + (col - a)
                            };
                        }
                    }
                    v += e - a;
                }
            }
            start = end;
        }
        pieces.sort_by_key(|p| p.col);
        let mut to_logical = vec![0; total];
        for (logical, &visual) in to_visual.iter().enumerate() {
            to_logical[visual] = logical;
        }
        Self {
            pieces,
            to_visual: Some(to_visual),
            to_logical,
        }
    }

    /// Whether anything was reordered.
    pub fn is_reordered(&self) -> bool {
        self.to_visual.is_some()
    }

    /// The visual column ranges `(from, to)` where logical columns
    /// `from..to` are drawn: one range, or several where the text was
    /// reordered. Columns past the text stay where they are.
    pub fn visual_ranges(&self, from: usize, to: usize) -> Vec<(usize, usize)> {
        let Some(map) = &self.to_visual else {
            return vec![(from, to)];
        };
        let n = map.len();
        let mut cols: Vec<usize> = (from.min(n)..to.min(n)).map(|c| map[c]).collect();
        cols.sort_unstable();
        let mut out: Vec<(usize, usize)> = Vec::new();
        let mut push = |a: usize, b: usize| match out.last_mut() {
            Some(last) if last.1 == a => last.1 = b,
            _ => out.push((a, b)),
        };
        for c in cols {
            push(c, c + 1);
        }
        if to > n {
            push(from.max(n), to);
        }
        out
    }

    /// The logical column drawn at visual column `visual`.
    pub fn logical_column(&self, visual: usize) -> usize {
        self.to_logical.get(visual).copied().unwrap_or(visual)
    }
}

/// Whether `display` holds characters that the bidirectional algorithm
/// can move: right-to-left letters, Arabic digits or right-to-left
/// embeddings.
fn needs_bidi(display: &str) -> bool {
    use unicode_bidi::BidiClass::{AL, AN, R, RLE, RLI, RLO};
    display.chars().any(|c| {
        c >= '\u{590}' && matches!(unicode_bidi::bidi_class(c), R | AL | AN | RLE | RLI | RLO)
    })
}

/// The whole line as displayed (klogg: `getExpandedLineString`).
pub fn expand(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for_each_char(line.chars(), |c, _| {
        out.push(c);
        true
    });
    out
}

/// Number of display columns of `line`.
pub fn columns(line: &str) -> usize {
    let mut n = 0;
    for_each_char(line.chars(), |_, w| {
        n += w;
        true
    });
    n
}

/// The columns of `line`, counting no further than `limit`: the result is
/// `columns(line).min(limit)` at most a character wider, without measuring
/// the rest of a long line.
pub fn columns_up_to(line: &str, limit: usize) -> usize {
    let mut n = 0;
    for_each_char(line.chars(), |_, w| {
        n += w;
        n < limit
    });
    n
}

/// Maps sorted, non-overlapping byte ranges of `line` (e.g. regex matches)
/// to display column ranges, in one pass. Range ends must be char
/// boundaries.
pub fn column_ranges(line: &str, bytes: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut wanted = bytes.iter().peekable();
    let mut start_col = None;
    let mut col = 0usize;
    let mut chars = line.char_indices();
    loop {
        let (at, c) = chars
            .next()
            .map_or((line.len(), None), |(i, c)| (i, Some(c)));
        // Resolve every boundary at this byte (an empty range has two).
        while let Some(r) = wanted.peek() {
            match start_col {
                None if r.start <= at => start_col = Some(col),
                Some(start) if r.end <= at => {
                    out.push(start..col);
                    start_col = None;
                    wanted.next();
                }
                _ => break,
            }
        }
        let Some(c) = c else { break };
        col += if c == '\t' {
            TAB_STOP - col % TAB_STOP
        } else {
            display_width(c)
        };
    }
    out
}

/// A horizontal slice of a line, ready to shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayWindow {
    /// Display text starting at column `first_col`. A wide character cut by
    /// the window's start shows as spaces; one cut by its end is included.
    pub text: String,
    /// Total columns of the line, if the whole line was decoded (it was
    /// shorter than the window end).
    pub total_cols: Option<usize>,
}

/// Bytes decoded per step by [`window`].
const DECODE_STEP: usize = 4096;

/// Decodes `bytes` (one line, no terminator) and returns display columns
/// `first_col..first_col + max_cols`.
pub fn window(
    encoding: Encoding,
    bytes: &[u8],
    first_col: usize,
    max_cols: usize,
) -> DisplayWindow {
    let end_col = first_col.saturating_add(max_cols);
    let mut decoder = encoding.new_decoder();
    let mut text = String::new();
    let mut col = 0usize;
    // Whether the last character with a width went into `text`.
    let mut shown_last = false;
    let mut buf = String::new();
    let mut chunks = bytes.chunks(DECODE_STEP).peekable();
    'decode: while let Some(chunk) = chunks.next() {
        let last = chunks.peek().is_none();
        buf.clear();
        buf.reserve(
            decoder
                .max_utf8_buffer_length(chunk.len())
                .unwrap_or(chunk.len() * 3),
        );
        // Capacity is reserved, so the whole chunk is always consumed.
        let _ = decoder.decode_to_string(chunk, &mut buf, last);
        for c in buf.chars() {
            let (shown, second, w, cells) = match c {
                // A tab is that many single-width spaces.
                '\t' => (' ', None, 1, TAB_STOP - col % TAB_STOP),
                c => match display(c) {
                    // Caret notation: two single-width characters.
                    (shown, Some(second)) => (shown, Some(second), 1, 2),
                    (shown, None) => (shown, None, width(shown), 1),
                },
            };
            if w == 0 {
                // Attached to the character before, if it is shown.
                if shown_last {
                    text.push(shown);
                }
                continue;
            }
            for cell in 0..cells {
                let shown = match second {
                    Some(second) if cell == 1 => second,
                    _ => shown,
                };
                if col >= end_col {
                    return DisplayWindow {
                        text,
                        total_cols: None,
                    };
                }
                if col >= first_col {
                    text.push(shown);
                    shown_last = true;
                } else {
                    // The part of a wide character inside the window.
                    let inside = (col + w).saturating_sub(first_col);
                    text.extend(std::iter::repeat_n(' ', inside));
                    shown_last = false;
                }
                col += w;
            }
        }
        if col >= end_col && chunks.peek().is_some() {
            break 'decode;
        }
    }
    let total_cols = (col < end_col || chunks.peek().is_none()).then_some(col);
    DisplayWindow { text, total_cols }
}

/// Word under display column `col` of an expanded line, as a column range
/// (klogg: `selectWordAtPosition`): letters, digits and `_`, with the
/// zero-width characters (e.g. combining accents) that follow them.
pub fn word_at(expanded: &str, col: usize) -> Option<Range<usize>> {
    // (start, end, is part of a word) of each character with a width.
    let mut cells: Vec<(usize, usize, bool)> = Vec::new();
    for (start, _, c) in self::cells(expanded) {
        let w = width(c);
        if w == 0 {
            continue;
        }
        cells.push((start, start + w, c.is_alphanumeric() || c == '_'));
    }
    let at = cells.iter().position(|&(s, e, _)| s <= col && col < e)?;
    if !cells[at].2 {
        return None;
    }
    let first = cells[..at].iter().rposition(|c| !c.2).map_or(0, |i| i + 1);
    let last = cells[at..]
        .iter()
        .position(|c| !c.2)
        .map_or(cells.len(), |i| at + i)
        - 1;
    Some(cells[first].0..cells[last].1)
}

/// Columns `range` of an expanded line, as text: the characters starting
/// in it, with the zero-width characters attached to them.
pub fn slice_columns(expanded: &str, range: Range<usize>) -> String {
    let mut out = String::new();
    let mut taken = false;
    for (start, _, c) in cells(expanded) {
        if width(c) > 0 {
            taken = range.contains(&start);
        }
        if taken {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn column_ranges_expand_tabs() {
        // "a\tbc": a=0, tab=1..8, b=8, c=9.
        assert_eq!(column_ranges("a\tbc", &[0..1, 2..4]), [0..1, 8..10]);
        assert_eq!(column_ranges("a\tbc", &[1..2]), [1..8]);
        assert_eq!(column_ranges("été x", &[2..5, 6..7]), [1..3, 4..5]);
        assert_eq!(column_ranges("abc", &[1..1, 3..3]), [1..1, 3..3]);
        assert_eq!(column_ranges("", &[0..0]), [0..0]);
        assert!(column_ranges("abc", &[]).is_empty());
    }

    fn win(s: &str, first: usize, n: usize) -> DisplayWindow {
        window(Encoding::UTF_8, s.as_bytes(), first, n)
    }

    #[test]
    fn expands_tabs_to_tab_stops() {
        assert_eq!(expand("a\tb"), "a       b");
        assert_eq!(expand("12345678\tx"), format!("12345678{}x", " ".repeat(8)));
        assert_eq!(expand("\t"), " ".repeat(8));
        assert_eq!(columns("ab\tc"), 9);
    }

    #[test]
    fn control_characters_are_visible() {
        assert_eq!(expand("a\0b"), "a b");
        assert_eq!(expand("\u{1b}[31mred"), "\u{241b}[31mred");
        assert_eq!(expand("\u{7f}"), "\u{2421}");
        assert_eq!(expand("\r"), "\u{240d}");
    }

    #[test]
    fn window_slices_expanded_columns() {
        let w = win("abcdef", 2, 3);
        assert_eq!(w.text, "cde");
        assert_eq!(w.total_cols, None);
        let w = win("abcdef", 2, 10);
        assert_eq!(w.text, "cdef");
        assert_eq!(w.total_cols, Some(6));
        // Starting inside a tab's expansion.
        assert_eq!(win("a\tb", 3, 10).text, "     b");
        assert_eq!(
            win("", 0, 10),
            DisplayWindow {
                text: String::new(),
                total_cols: Some(0)
            }
        );
        assert_eq!(win("abc", 10, 5).text, "");
    }

    #[test]
    fn window_matches_expand_on_long_lines() {
        let line: String = (0..20_000)
            .map(|i| match i % 13 {
                0 => '\t',
                5 => '\u{65e5}',
                _ => char::from(b'a' + (i % 26) as u8),
            })
            .collect();
        // One entry per column: a character, or `None` for the second
        // column of a wide one.
        let grid: Vec<Option<char>> = expand(&line)
            .chars()
            .flat_map(|c| {
                std::iter::once(Some(c))
                    .chain(std::iter::repeat_n(None, width(c).saturating_sub(1)))
            })
            .collect();
        for (first, n) in [(0, 100), (4090, 20), (12_345, 500), (grid.len() - 3, 10)] {
            let w = win(&line, first, n);
            let expected: String = grid
                .iter()
                .enumerate()
                .skip(first)
                .take(n)
                .filter_map(|(i, c)| match c {
                    Some(c) => Some(*c),
                    // A wide character cut by the window's start.
                    None if i == first => Some(' '),
                    None => None,
                })
                .collect();
            assert_eq!(w.text, expected, "first={first}");
        }
        assert_eq!(win(&line, 0, usize::MAX).total_cols, Some(grid.len()));
    }

    #[test]
    fn window_decodes_utf16_across_steps() {
        let text = "\u{65e5}\u{672c}".repeat(3000);
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        // Two columns per character: column 4094 starts character 2047.
        let w = window(Encoding::UTF_16LE, &bytes, 4094, 8);
        assert_eq!(w.text, "\u{672c}\u{65e5}\u{672c}\u{65e5}");
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn wide_and_zero_width_characters() {
        // 日 and 本 take two columns, the combining accent none.
        assert_eq!(width('日'), 2);
        assert_eq!(width('\u{301}'), 0);
        assert_eq!(width('a'), 1);
        assert_eq!(columns("a日本b"), 6);
        assert_eq!(columns("e\u{301}x"), 2);
        // Tabs stop at multiples of 8 display columns.
        assert_eq!(expand("日\tx"), format!("日{}x", " ".repeat(6)));
        assert_eq!(column_ranges("a日本b", &[1..4, 7..8]), [1..3, 5..6]);
        assert_eq!(column_ranges("e\u{301}x", &[3..4]), [1..2]);

        // A wide character cut by the window's start shows as a space.
        assert_eq!(win("a日本b", 1, 10).text, "日本b");
        assert_eq!(win("a日本b", 2, 10).text, " 本b");
        assert_eq!(win("a日本b", 3, 2).text, "本");
        assert_eq!(win("a日本b", 3, 1).text, "本", "overflows the end");
        assert_eq!(win("a日本b", 0, 10).total_cols, Some(6));
        // Zero-width characters stay with their base.
        assert_eq!(win("e\u{301}x", 0, 1).text, "e\u{301}");
        assert_eq!(win("e\u{301}x", 1, 5).text, "x");

        assert_eq!(byte_at_column("a日本b", 1), 1);
        assert_eq!(byte_at_column("a日本b", 2), 4, "inside 日: the next char");
        assert_eq!(byte_at_column("a日本b", 6), 8);
        assert_eq!(
            grid_segments("ab日c\u{301}d本"),
            [(0, 0..2), (2, 2..5), (4, 5..9), (6, 9..12)]
        );
        assert_eq!(grid_segments("x\u{301}"), [(0, 0..3)]);
        assert!(grid_segments("").is_empty());

        assert_eq!(word_at("ab 日本語 c", 5), Some(3..9));
        assert_eq!(word_at("ab 日本語 c", 4), Some(3..9));
        assert_eq!(word_at("ab 日本語 c", 9), None);
        assert_eq!(word_at("cafe\u{301} x", 2), Some(0..4));
        assert_eq!(slice_columns("a日本b", 1..5), "日本");
        assert_eq!(slice_columns("a日本b", 2..6), "本b", "starts inside 日");
        assert_eq!(slice_columns("cafe\u{301} x", 0..4), "cafe\u{301}");
    }

    #[test]
    fn right_to_left_text_is_reordered() {
        // No right-to-left text: as before.
        let plain = VisualLine::new("ab 日本", &[]);
        assert!(!plain.is_reordered());
        let tuples = |v: &VisualLine| -> Vec<(usize, Range<usize>)> {
            v.pieces.iter().map(|p| (p.col, p.bytes.clone())).collect()
        };
        assert_eq!(tuples(&plain), grid_segments("ab 日本"));
        assert_eq!(plain.visual_ranges(1, 3), [(1, 3)]);
        assert_eq!(plain.logical_column(4), 4);

        // Hebrew between Latin words: the Hebrew word reads right to left.
        let s = "ab אבג cd";
        let v = VisualLine::new(s, &[]);
        assert!(v.is_reordered());
        let heb = 3..9; // the bytes of אבג
        assert_eq!(tuples(&v), [(0, 0..3), (3, heb), (6, 9..12)]);
        assert_eq!(v.visual_ranges(3, 4), [(5, 6)], "א is drawn rightmost");
        assert_eq!(v.visual_ranges(3, 5), [(4, 6)]);
        assert_eq!(v.visual_ranges(0, 9), [(0, 9)]);
        assert_eq!(v.visual_ranges(7, 20), [(7, 20)], "past the text");
        assert_eq!(v.logical_column(5), 3);
        assert_eq!(v.logical_column(3), 5);
        assert_eq!(v.logical_column(30), 30);

        // Numbers in right-to-left text keep their order: "א 12 ב" is
        // drawn "ב 12 א".
        let v = VisualLine::new("א 12 ב", &[]);
        let drawn: Vec<usize> = (0..6).map(|c| v.logical_column(c)).collect();
        assert_eq!(drawn, [5, 4, 2, 3, 1, 0]);
        assert_eq!(v.visual_ranges(2, 4), [(2, 4)]);

        // Frozen columns: each side is reordered on its own.
        let v = VisualLine::new("אבגד", &[2]);
        let drawn: Vec<usize> = (0..4).map(|c| v.logical_column(c)).collect();
        assert_eq!(drawn, [1, 0, 3, 2]);

        // Combining marks stay with their letter; Arabic is one piece for
        // the shaper to join.
        let v = VisualLine::new("x سلام", &[]);
        assert_eq!(tuples(&v), [(0, 0..2), (2, 2..10)]);
        let v = VisualLine::new("שָׁ ל", &[]);
        let drawn: Vec<usize> = (0..3).map(|c| v.logical_column(c)).collect();
        assert_eq!(drawn, [2, 1, 0]);

        // Brackets in right-to-left text are mirrored: "(123)" still reads
        // "(123)" (the Arabic letters are listed one per column here; the
        // shaper draws each word right to left).
        let s = "WARN مرحبا (123) done";
        let v = VisualLine::new(s, &[]);
        let chars: Vec<char> = s.chars().collect();
        let mut drawn: Vec<char> = (0..chars.len())
            .map(|c| chars[v.logical_column(c)])
            .collect();
        for p in &v.pieces {
            if let Some(m) = p.mirror {
                drawn[p.col] = m;
            }
        }
        let drawn: String = drawn.into_iter().collect();
        assert_eq!(drawn, "WARN (123) ابحرم done");
        assert!(v.pieces.iter().filter(|p| p.mirror.is_some()).count() == 2);

        // Overrides: letters against the forced direction are drawn one by
        // one, in the forced order.
        // (The controls themselves are zero-width pieces.)
        let v = VisualLine::new("\u{202d}אב\u{202c}", &[]);
        assert_eq!(tuples(&v), [(0, 0..3), (0, 3..5), (1, 5..7), (2, 7..10)]);
        assert_eq!(v.logical_column(0), 0);
        let v = VisualLine::new("\u{202e}ab\u{202c}", &[]);
        let letters: Vec<(usize, Range<usize>)> = tuples(&v)
            .into_iter()
            .filter(|(_, b)| b.len() == 1)
            .collect();
        assert_eq!(letters, [(0, 4..5), (1, 3..4)], "b, then a");
        assert_eq!(v.logical_column(0), 1);
    }

    #[test]
    fn words() {
        let s = "foo bar_baz,42 x";
        assert_eq!(word_at(s, 0), Some(0..3));
        assert_eq!(word_at(s, 6), Some(4..11));
        assert_eq!(word_at(s, 3), None);
        assert_eq!(word_at(s, 13), Some(12..14));
        assert_eq!(word_at(s, 15), Some(15..16));
        assert_eq!(word_at(s, 99), None);
        assert_eq!(slice_columns(s, 4..11), "bar_baz");
    }

    /// Control characters as pictures, in caret notation (two columns) or
    /// as a bar (#45).
    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn control_character_display() {
        let shown = |mode, s: &str, first| {
            with_control_chars(mode, || {
                window(Encoding::UTF_8, s.as_bytes(), first, 20).text
            })
        };
        let line = "8=FIX\u{1}35=D\u{1b}[0m\0x\u{7f}";
        assert_eq!(shown(ControlChars::Pictures, line, 0), "8=FIX␁35=D␛[0m x␡");
        assert_eq!(shown(ControlChars::Caret, line, 0), "8=FIX^A35=D^[[0m x^?");
        assert_eq!(shown(ControlChars::Bar, line, 0), "8=FIX|35=D|[0m x␡");
        // Scrolled into the middle of a caret pair.
        assert_eq!(shown(ControlChars::Caret, "a\u{1}b", 2), "Ab");
        with_control_chars(ControlChars::Caret, || {
            // "35" starts at byte 6 and column 7, after the two of ^A.
            assert_eq!(column_ranges(line, &[6..8]), vec![7..9]);
            assert_eq!(columns("a\u{1}b"), 4);
        });
        with_control_chars(ControlChars::Pictures, || {
            assert_eq!(column_ranges(line, &[6..8]), vec![6..8]);
        });
    }
}
