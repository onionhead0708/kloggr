//! Selection in a log view.
//!
//! Port of klogg's `Selection` (`src/ui/src/selection.cpp`, GPLv3) and of the
//! drag rules in `AbstractLogView::mouseMoveEvent`. A selection is one whole
//! line, a range of whole lines, or a portion of a single line. Portion
//! columns are display columns (tabs expanded), as in klogg. Not in klogg:
//! several ranges of whole lines (Ctrl+click, #52) and a block of columns
//! over several lines (#51).

use std::ops::RangeInclusive;

use crate::LogFile;
use crate::text;

/// A line and display column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Position {
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Selection {
    #[default]
    None,
    Line(usize),
    /// Whole lines `start..=end`; `anchor` is where it began (for
    /// shift+click), one of `start` or `end`.
    Range {
        start: usize,
        end: usize,
        anchor: usize,
    },
    /// Display columns `start..=end` of `line` (both included, as in klogg).
    Portion {
        line: usize,
        start: usize,
        end: usize,
    },
    /// Whole lines in several ranges (#52): sorted, apart (never touching),
    /// at least two. `anchor` is the line Ctrl+Shift+click extends from.
    Lines {
        ranges: Vec<(usize, usize)>,
        anchor: usize,
    },
    /// Display columns `left..=right` of lines `top..=bottom` (#51): a
    /// column (block) selection.
    Block {
        top: usize,
        bottom: usize,
        left: usize,
        right: usize,
    },
}

impl Selection {
    pub fn range(anchor: usize, other: usize) -> Self {
        Self::Range {
            start: anchor.min(other),
            end: anchor.max(other),
            anchor,
        }
    }

    pub fn portion(line: usize, a: usize, b: usize) -> Self {
        Self::Portion {
            line,
            start: a.min(b),
            end: a.max(b),
        }
    }

    /// The block between two corners.
    pub fn block(a: Position, b: Position) -> Self {
        Self::Block {
            top: a.line.min(b.line),
            bottom: a.line.max(b.line),
            left: a.col.min(b.col),
            right: a.col.max(b.col),
        }
    }

    /// Whole-line ranges as the simplest selection: nothing, a line, a
    /// range, or [`Lines`](Self::Lines). `ranges` must be sorted and apart.
    fn from_ranges(ranges: Vec<(usize, usize)>, anchor: usize) -> Self {
        match ranges[..] {
            [] => Self::None,
            [(a, b)] if a == b => Self::Line(a),
            [(start, end)] => Self::Range {
                start,
                end,
                anchor: anchor.clamp(start, end),
            },
            _ => Self::Lines { ranges, anchor },
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::None
    }

    /// Shift+click: a range from the current line, or from line 0 (klogg:
    /// `selectRangeFromPrevious`).
    pub fn extended_to(&self, line: usize) -> Self {
        let anchor = match *self {
            Self::None => 0,
            Self::Line(l) | Self::Portion { line: l, .. } => l,
            Self::Range { anchor, .. } | Self::Lines { anchor, .. } => anchor,
            Self::Block { top, .. } => top,
        };
        Self::range(anchor, line)
    }

    /// The whole-line ranges selected, in order: a portion or a block
    /// counts its whole lines (what Mark, Save selected and the other
    /// items act on).
    pub fn ranges(&self) -> Vec<RangeInclusive<usize>> {
        match self {
            Self::Lines { ranges, .. } => ranges.iter().map(|&(a, b)| a..=b).collect(),
            s => s.lines().into_iter().collect(),
        }
    }

    /// How many lines the selection touches.
    pub fn line_count(&self) -> usize {
        self.ranges().iter().map(|r| r.end() - r.start() + 1).sum()
    }

    /// Ctrl+click (Cmd+click on macOS, #52): `line` is taken off the
    /// selection if it is selected as a whole, else added to it. A portion
    /// or a block gives way to the line alone.
    pub fn toggled(&self, line: usize) -> Self {
        let mut ranges: Vec<(usize, usize)> = match self {
            Self::None | Self::Portion { .. } | Self::Block { .. } => Vec::new(),
            s => s
                .ranges()
                .into_iter()
                .map(|r| (*r.start(), *r.end()))
                .collect(),
        };
        if self.is_line_selected(line) {
            let mut out = Vec::with_capacity(ranges.len() + 1);
            for (a, b) in ranges {
                if (a..=b).contains(&line) {
                    if a < line {
                        out.push((a, line - 1));
                    }
                    if line < b {
                        out.push((line + 1, b));
                    }
                } else {
                    out.push((a, b));
                }
            }
            Self::from_ranges(out, line)
        } else {
            ranges.push((line, line));
            Self::from_ranges(merged(ranges), line)
        }
    }

    /// Ctrl+Shift+click (Cmd+Shift+click on macOS): adds the lines from
    /// the anchor to `line`, keeping the other ranges.
    pub fn extended_with(&self, line: usize) -> Self {
        let (mut ranges, anchor) = match self {
            Self::Lines { ranges, anchor } => (ranges.clone(), *anchor),
            Self::None => return Self::range(0, line),
            s => {
                let anchor = match *s {
                    Self::Range { anchor, .. } => anchor,
                    Self::Line(l) | Self::Portion { line: l, .. } => l,
                    Self::Block { top, .. } => top,
                    _ => 0,
                };
                (
                    s.ranges()
                        .into_iter()
                        .map(|r| (*r.start(), *r.end()))
                        .collect(),
                    anchor,
                )
            }
        };
        ranges.push((anchor.min(line), anchor.max(line)));
        Self::from_ranges(merged(ranges), anchor)
    }

    /// Lines touched by the selection, first to last.
    pub fn lines(&self) -> Option<RangeInclusive<usize>> {
        match *self {
            Self::None => None,
            Self::Line(l) | Self::Portion { line: l, .. } => Some(l..=l),
            Self::Range { start, end, .. } => Some(start..=end),
            Self::Lines { ref ranges, .. } => Some(ranges.first()?.0..=ranges.last()?.1),
            Self::Block { top, bottom, .. } => Some(top..=bottom),
        }
    }

    /// Whether `line` is selected as a whole (klogg: `isLineSelected`).
    pub fn is_line_selected(&self, line: usize) -> bool {
        match *self {
            Self::Line(l) => l == line,
            Self::Range { start, end, .. } => (start..=end).contains(&line),
            Self::Lines { ref ranges, .. } => {
                let i = ranges.partition_point(|&(_, b)| b < line);
                ranges.get(i).is_some_and(|&(a, _)| a <= line)
            }
            _ => false,
        }
    }

    /// Selected display columns of `line`, if a portion of it is selected
    /// (a portion, or the line's part of a block).
    pub fn portion_of(&self, line: usize) -> Option<RangeInclusive<usize>> {
        match *self {
            Self::Portion {
                line: l,
                start,
                end,
            } if l == line => Some(start..=end),
            Self::Block {
                top,
                bottom,
                left,
                right,
            } if (top..=bottom).contains(&line) => Some(left..=right),
            _ => None,
        }
    }

    /// Drops the parts beyond `last_line` (klogg: `crop`), e.g. after the
    /// file was truncated.
    pub fn cropped(&self, line_count: usize) -> Self {
        let Some(last) = line_count.checked_sub(1) else {
            return Self::None;
        };
        match *self {
            Self::Line(l) | Self::Portion { line: l, .. } if l > last => Self::None,
            Self::Range { start, .. } | Self::Block { top: start, .. } if start > last => {
                Self::None
            }
            Self::Range { start, end, anchor } => Self::Range {
                start,
                end: end.min(last),
                anchor: anchor.min(last),
            },
            Self::Block {
                top,
                bottom,
                left,
                right,
            } => Self::Block {
                top,
                bottom: bottom.min(last),
                left,
                right,
            },
            Self::Lines { ref ranges, anchor } => {
                let ranges = ranges
                    .iter()
                    .filter(|&&(a, _)| a <= last)
                    .map(|&(a, b)| (a, b.min(last)))
                    .collect();
                Self::from_ranges(ranges, anchor.min(last))
            }
            ref s => s.clone(),
        }
    }

    /// Selected text (klogg: `getSelectedText`). Whole lines are copied raw,
    /// portions from the expanded line. Lines are joined with `\n`; with
    /// `line_numbers`, each is prefixed by its 1-based number.
    pub fn text(&self, log: &LogFile, line_numbers: bool) -> String {
        self.text_mapped(log, line_numbers, Some)
    }

    /// Raw bytes of the selected lines, terminators included: about the
    /// size of [`text`](Self::text), found from the line index without
    /// reading the file. A portion counts its whole line.
    pub fn byte_len(&self, log: &LogFile) -> u64 {
        let index = log.index();
        let last = log.line_count().checked_sub(1);
        self.ranges()
            .into_iter()
            .map(|lines| {
                let start = index.line_span(*lines.start()).map_or(0, |s| s.start);
                let end = index
                    .line_span(*lines.end())
                    .or_else(|| index.line_span(last?))
                    .map_or(start, |s| s.end);
                end.saturating_sub(start) as u64
            })
            .sum()
    }

    /// Like [`byte_len`](Self::byte_len) for a view whose row `r` shows file
    /// line `line_of(r)`. Stops counting once past `cap`: a big filtered
    /// selection doesn't walk every row.
    pub fn byte_len_mapped(
        &self,
        log: &LogFile,
        line_of: impl Fn(usize) -> Option<usize>,
        cap: u64,
    ) -> u64 {
        let index = log.index();
        let mut total = 0;
        for line in self.ranges().into_iter().flatten().filter_map(line_of) {
            total += index.line_span(line).map_or(0, |s| s.len() as u64);
            if total > cap {
                break;
            }
        }
        total
    }

    /// Like [`text`](Self::text), for a view whose row `r` shows file line
    /// `line_of(r)` (the filtered view). Line numbers are the file's.
    pub fn text_mapped(
        &self,
        log: &LogFile,
        line_numbers: bool,
        line_of: impl Fn(usize) -> Option<usize>,
    ) -> String {
        let prefix = |n: usize| {
            if line_numbers {
                format!("{}: ", n + 1)
            } else {
                String::new()
            }
        };
        let columns = |line: usize, cols: std::ops::Range<usize>| {
            let expanded = text::expand(&log.line_text(line).unwrap_or_default());
            prefix(line) + &text::slice_columns(&expanded, cols)
        };
        match *self {
            Self::None => String::new(),
            Self::Portion {
                line: row,
                start,
                end,
            } => line_of(row)
                .map(|line| columns(line, start..end + 1))
                .unwrap_or_default(),
            Self::Block {
                top,
                bottom,
                left,
                right,
            } => {
                let lines: Vec<String> = (top..=bottom)
                    .filter_map(&line_of)
                    .map(|line| columns(line, left..right + 1))
                    .collect();
                lines.join("\n")
            }
            Self::Line(_) | Self::Range { .. } | Self::Lines { .. } => {
                let mut out = String::new();
                let mut first = true;
                for rows in self.ranges() {
                    // Consecutive file lines are read in one block.
                    let lines: Vec<usize> = rows.filter_map(&line_of).collect();
                    let mut i = 0;
                    while i < lines.len() {
                        let mut j = i + 1;
                        while j < lines.len() && lines[j] == lines[j - 1] + 1 {
                            j += 1;
                        }
                        for (k, text) in log.lines_text(lines[i]..lines[j - 1] + 1).enumerate() {
                            if !first {
                                out.push('\n');
                            }
                            first = false;
                            out += &prefix(lines[i] + k);
                            out += &text;
                        }
                        i = j;
                    }
                }
                out
            }
        }
    }
}

/// Sorts `ranges` and joins those that overlap or touch.
fn merged(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    ranges.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (a, b) in ranges {
        match out.last_mut() {
            Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Mouse-drag selection (klogg: `selectionStarted_`, `selectionStartPos_`,
/// `selectionCurrentEndPos_` in `AbstractLogView`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drag {
    start: Position,
    current: Position,
    /// A column (block) selection (#51).
    block: bool,
}

impl Drag {
    /// Mouse press: selects the clicked line and starts a drag.
    pub fn start(at: Position) -> (Self, Selection) {
        (
            Self {
                start: at,
                current: at,
                block: false,
            },
            Selection::Line(at.line),
        )
    }

    /// A block drag (#51) from `at`: selects its column.
    pub fn start_block(at: Position) -> (Self, Selection) {
        (
            Self {
                start: at,
                current: at,
                block: true,
            },
            Selection::block(at, at),
        )
    }

    pub fn is_block(&self) -> bool {
        self.block
    }

    /// Mouse move to `to`. Returns the new selection if it changed:
    /// - on another line than the start: a range of lines;
    /// - on the start line, moving horizontally: a portion;
    /// - back on the start line at the start column: that line.
    ///
    /// A block drag selects the block between the start and `to`.
    pub fn update(&mut self, to: Position) -> Option<Selection> {
        if to == self.current {
            return None;
        }
        if self.block {
            self.current = to;
            return Some(Selection::block(self.start, to));
        }
        let selection = if to.line != self.start.line {
            if to.line == self.current.line {
                // Only the column changed on another line: keep the range.
                self.current = to;
                return None;
            }
            Selection::range(self.start.line, to.line)
        } else if to.col != self.current.col {
            Selection::portion(to.line, self.start.col, to.col)
        } else {
            Selection::Line(to.line)
        };
        self.current = to;
        Some(selection)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(line: usize, col: usize) -> Position {
        Position { line, col }
    }

    #[test]
    fn range_is_sorted_and_keeps_anchor() {
        assert_eq!(
            Selection::range(5, 2),
            Selection::Range {
                start: 2,
                end: 5,
                anchor: 5
            }
        );
        assert_eq!(
            Selection::portion(1, 9, 3),
            Selection::Portion {
                line: 1,
                start: 3,
                end: 9
            }
        );
    }

    #[test]
    fn shift_click_extends_from_previous() {
        assert_eq!(Selection::None.extended_to(4), Selection::range(0, 4));
        assert_eq!(Selection::Line(7).extended_to(4), Selection::range(7, 4));
        assert_eq!(
            Selection::range(7, 9).extended_to(2),
            Selection::range(7, 2)
        );
        assert_eq!(
            Selection::range(9, 7).extended_to(12),
            Selection::range(9, 12)
        );
        assert_eq!(
            Selection::portion(3, 1, 2).extended_to(1),
            Selection::range(3, 1)
        );
    }

    #[test]
    fn queries() {
        let r = Selection::range(2, 4);
        assert!(r.is_line_selected(3) && !r.is_line_selected(5));
        assert_eq!(r.lines(), Some(2..=4));
        let p = Selection::portion(3, 4, 2);
        assert!(!p.is_line_selected(3));
        assert_eq!(p.portion_of(3), Some(2..=4));
        assert_eq!(p.portion_of(2), None);
        assert_eq!(Selection::None.lines(), None);
    }

    #[test]
    fn crop() {
        assert_eq!(Selection::Line(5).cropped(5), Selection::None);
        assert_eq!(Selection::Line(4).cropped(5), Selection::Line(4));
        assert_eq!(
            Selection::range(8, 2).cropped(5),
            Selection::Range {
                start: 2,
                end: 4,
                anchor: 4
            }
        );
        assert_eq!(Selection::range(7, 6).cropped(5), Selection::None);
        assert_eq!(Selection::Line(0).cropped(0), Selection::None);
    }

    #[test]
    fn drag_rules() {
        let (mut d, s) = Drag::start(pos(3, 5));
        assert_eq!(s, Selection::Line(3));
        assert_eq!(d.update(pos(3, 5)), None);
        assert_eq!(d.update(pos(3, 9)), Some(Selection::portion(3, 5, 9)));
        assert_eq!(d.update(pos(3, 1)), Some(Selection::portion(3, 1, 5)));
        assert_eq!(d.update(pos(6, 1)), Some(Selection::range(3, 6)));
        assert_eq!(d.update(pos(6, 8)), None);
        assert_eq!(d.update(pos(1, 8)), Some(Selection::range(3, 1)));
        // Back on the start line: a portion again.
        assert_eq!(d.update(pos(3, 2)), Some(Selection::portion(3, 5, 2)));
    }

    #[test]
    fn ctrl_click_toggles_lines() {
        // Added to a range, apart: two ranges.
        let s = Selection::range(2, 4).toggled(8);
        assert_eq!(
            s,
            Selection::Lines {
                ranges: vec![(2, 4), (8, 8)],
                anchor: 8
            }
        );
        assert!(s.is_line_selected(3) && s.is_line_selected(8) && !s.is_line_selected(6));
        assert_eq!(s.lines(), Some(2..=8));
        assert_eq!(s.ranges(), vec![2..=4, 8..=8]);
        assert_eq!(s.line_count(), 4);
        // Touching: joined into one range again.
        assert_eq!(
            s.toggled(5).toggled(6).toggled(7),
            Selection::Range {
                start: 2,
                end: 8,
                anchor: 7
            }
        );
        // Taken off: from the middle of a range, then the rest.
        let all = Selection::range(0, 99);
        let s = all.toggled(50);
        assert_eq!(s.ranges(), vec![0..=49, 51..=99]);
        assert_eq!(
            s.toggled(50),
            Selection::Range {
                start: 0,
                end: 99,
                anchor: 50
            }
        );
        assert_eq!(Selection::Line(3).toggled(3), Selection::None);
        assert_eq!(Selection::range(3, 4).toggled(3), Selection::Line(4));
        // Nothing selected, a portion or a block: the line alone.
        assert_eq!(Selection::None.toggled(5), Selection::Line(5));
        assert_eq!(Selection::portion(5, 1, 3).toggled(5), Selection::Line(5));
        // Ctrl+Shift+click: from the anchor, keeping the rest.
        let s = Selection::range(0, 1).toggled(10).extended_with(12);
        assert_eq!(s.ranges(), vec![0..=1, 10..=12]);
        // From the anchor (10) back to 2: joins everything.
        assert_eq!(
            s.extended_with(2),
            Selection::Range {
                start: 0,
                end: 12,
                anchor: 10
            }
        );
        // Shift+click still makes one range from the anchor.
        assert_eq!(s.extended_to(14), Selection::range(10, 14));
    }

    #[test]
    fn blocks() {
        let b = Selection::block(pos(6, 9), pos(3, 4));
        assert_eq!(
            b,
            Selection::Block {
                top: 3,
                bottom: 6,
                left: 4,
                right: 9
            }
        );
        assert_eq!(b.portion_of(5), Some(4..=9));
        assert_eq!(b.portion_of(7), None);
        assert!(!b.is_line_selected(5));
        assert_eq!(b.lines(), Some(3..=6));
        assert_eq!(b.ranges(), vec![3..=6]);
        assert_eq!(
            b.cropped(5),
            Selection::Block {
                top: 3,
                bottom: 4,
                left: 4,
                right: 9
            }
        );
        assert_eq!(b.cropped(3), Selection::None);
        let (mut d, s) = Drag::start_block(pos(3, 5));
        assert!(d.is_block());
        assert_eq!(s, Selection::block(pos(3, 5), pos(3, 5)));
        assert_eq!(d.update(pos(3, 5)), None);
        assert_eq!(
            d.update(pos(6, 2)),
            Some(Selection::block(pos(3, 2), pos(6, 5)))
        );
        // Back on the start line: still a block.
        assert_eq!(
            d.update(pos(3, 8)),
            Some(Selection::block(pos(3, 5), pos(3, 8)))
        );
    }

    #[test]
    fn crop_lines() {
        let s = Selection::range(0, 9).toggled(5);
        assert_eq!(
            s.cropped(5),
            Selection::Range {
                start: 0,
                end: 4,
                anchor: 4
            }
        );
        assert_eq!(s.cropped(8).ranges(), vec![0..=4, 6..=7]);
    }

    mod text {
        use super::*;
        use std::io::Write;

        fn log(content: &str) -> (LogFile, std::path::PathBuf) {
            let path = std::env::temp_dir().join(format!(
                "kloggr-sel-{}-{}.log",
                std::process::id(),
                content.len()
            ));
            std::fs::File::create(&path)
                .unwrap()
                .write_all(content.as_bytes())
                .unwrap();
            (LogFile::open(&path).unwrap(), path)
        }

        #[test]
        fn selected_text() {
            let (log, path) = log("one\ta\ntwo\r\nthree\n");
            assert_eq!(Selection::None.text(&log, false), "");
            assert_eq!(Selection::Line(1).text(&log, false), "two");
            assert_eq!(
                Selection::range(2, 0).text(&log, false),
                "one\ta\ntwo\nthree"
            );
            assert_eq!(Selection::range(0, 1).text(&log, true), "1: one\ta\n2: two");
            // Portions use display columns: the tab expands to col 3..8.
            assert_eq!(Selection::portion(0, 2, 8).text(&log, false), "e     a");
            assert_eq!(Selection::portion(2, 1, 99).text(&log, true), "3: hree");
            std::fs::remove_file(path).unwrap();
        }

        #[test]
        fn selected_text_of_filtered_rows() {
            let (log, path) = log("a\nb\nc\nd\ne\n");
            // Rows show lines 1, 3, 4.
            let rows = [1, 3, 4];
            let line_of = |r: usize| rows.get(r).copied();
            let text = |s: Selection, n| s.text_mapped(&log, n, line_of);
            assert_eq!(text(Selection::Line(1), false), "d");
            assert_eq!(text(Selection::range(0, 2), true), "2: b\n4: d\n5: e");
            assert_eq!(text(Selection::portion(2, 0, 0), true), "5: e");
            assert_eq!(text(Selection::Line(7), false), "");
            std::fs::remove_file(path).unwrap();
        }

        #[test]
        fn text_of_lines_and_blocks() {
            let (log, path) = log("ab\tcd\nefghij\nk\nlmnopq\n");
            let lines = Selection::range(0, 3).toggled(1);
            assert_eq!(lines.text(&log, false), "ab\tcd\nk\nlmnopq");
            assert_eq!(lines.text(&log, true), "1: ab\tcd\n3: k\n4: lmnopq");
            assert_eq!(lines.byte_len(&log), 6 + 2 + 7);
            // Columns 1..=3 of each line (the tab expands to columns 2..8);
            // a short line gives what it has.
            let block = Selection::block(pos(0, 1), pos(3, 3));
            assert_eq!(block.text(&log, false), "b  \nfgh\n\nmno");
            assert_eq!(block.text(&log, true), "1: b  \n2: fgh\n3: \n4: mno");
            // In a filtered view, rows 0..=1 show lines 1 and 3.
            let rows = [1, 3];
            let line_of = |r: usize| rows.get(r).copied();
            assert_eq!(
                Selection::block(pos(0, 0), pos(1, 1)).text_mapped(&log, false, line_of),
                "ef\nlm"
            );
            let toggled = Selection::Line(0).toggled(1);
            assert_eq!(
                toggled.text_mapped(&log, true, line_of),
                "2: efghij\n4: lmnopq"
            );
            assert_eq!(toggled.byte_len_mapped(&log, line_of, 100), 14);
            std::fs::remove_file(path).unwrap();
        }

        #[test]
        fn byte_len() {
            let (log, path) = log("one\ntwo\r\nthree\nlast");
            assert_eq!(Selection::None.byte_len(&log), 0);
            assert_eq!(Selection::Line(1).byte_len(&log), 5);
            assert_eq!(Selection::range(0, 3).byte_len(&log), 19);
            assert_eq!(Selection::portion(2, 1, 2).byte_len(&log), 6);
            // Past the end (the file shrank): up to the last line.
            assert_eq!(Selection::range(2, 9).byte_len(&log), 10);
            let rows = [0, 2, 3];
            let line_of = |r: usize| rows.get(r).copied();
            let mapped = |s: Selection, cap| s.byte_len_mapped(&log, line_of, cap);
            assert_eq!(mapped(Selection::range(0, 2), 100), 14);
            assert_eq!(mapped(Selection::Line(1), 100), 6);
            // Stops once past the cap.
            assert_eq!(mapped(Selection::range(0, 2), 5), 10);
            std::fs::remove_file(path).unwrap();
        }
    }
}
