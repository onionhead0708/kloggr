//! Table mode's rows (#53): a line's fields laid out in columns.
//!
//! A [`TableRow`] maps the line's own display columns (those the log view,
//! the highlighters, the search and the selection use) to the columns of
//! the table. Only drawing and hit testing go through it: selections,
//! notes and matches stay in the line's columns, so copy gives the
//! original text.

use std::ops::Range;

use crate::encoding::Encoding;

use super::{Fields, Parser, Scratch};
use crate::text::{self, DisplayWindow};

/// Columns between two cells: a space, the rule the view draws, a space.
pub const GAP: usize = 3;

/// The widest a column gets from its values; dragging its edge can make
/// it wider.
pub const MAX_AUTO_WIDTH: usize = 40;

/// The narrowest a column can be made.
pub const MIN_WIDTH: usize = 2;

/// Bytes of a line that are split into fields: a field reaching this far
/// goes on to the end of the line. It bounds the cost of a huge line.
pub const PARSE_LIMIT: usize = 64 * 1024;

/// A column shown in the table: the parser's column `field`, `width`
/// display columns wide. The last shown column isn't cut to its width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableColumn {
    pub field: usize,
    pub width: usize,
}

/// Where a shown column starts in the table, for each of `columns`
/// (the last one's start too); and the table column after the last fixed
/// cell (where the last column starts).
pub fn column_starts(columns: &[TableColumn]) -> Vec<usize> {
    let mut at = 0;
    columns
        .iter()
        .map(|c| {
            let start = at;
            at += c.width + GAP;
            start
        })
        .collect()
}

/// Part of a line drawn in the table: line columns `from..to` at table
/// column `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Segment {
    from: usize,
    to: usize,
    at: usize,
}

/// A line as a table row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    /// The cells before the last column, padded to their widths, with
    /// the gaps: exactly `fixed_cols` columns.
    fixed: String,
    fixed_cols: usize,
    /// Cells of `fixed`, in table order.
    segments: Vec<Segment>,
    /// The last column: line columns from `.0`, up to `.1` (`None`: the
    /// line's end), drawn from `fixed_cols`.
    last: Option<(usize, Option<usize>)>,
    /// The line split into fields (else it is shown whole).
    pub split: bool,
}

impl TableRow {
    /// `line` (as shown: decoded, see [`crate::file::LogFile::text_line`])
    /// in `columns`. A line that doesn't split is shown whole from the
    /// first column if `spanning`, else in the last column.
    pub fn new(
        line: &str,
        parser: &Parser,
        scratch: &mut Scratch,
        fields: &mut Fields,
        columns: &[TableColumn],
        spanning: bool,
    ) -> Self {
        Self::of(
            Encoding::UTF_8,
            line.as_bytes(),
            parser,
            scratch,
            fields,
            columns,
            spanning,
        )
    }

    /// [`new`](Self::new) for a line's bytes in `encoding`: only the first
    /// [`PARSE_LIMIT`] bytes are decoded and split.
    pub fn of(
        encoding: Encoding,
        bytes: &[u8],
        parser: &Parser,
        scratch: &mut Scratch,
        fields: &mut Fields,
        columns: &[TableColumn],
        spanning: bool,
    ) -> Self {
        let (head, cut) = decoded_head(encoding, bytes);
        let end = head.len();
        let head = &*head;
        if columns.is_empty() || !parser.fields_with(head.as_bytes(), scratch, fields) {
            return Self::whole(columns, spanning);
        }
        // Each field's line columns.
        let mut bounds: Vec<usize> = fields
            .iter()
            .flatten()
            .flat_map(|r| [r.start, r.end])
            .collect();
        bounds.sort_unstable();
        bounds.dedup();
        let empty: Vec<Range<usize>> = bounds.iter().map(|&b| b..b).collect();
        let cols = text::column_ranges(head, &empty);
        let col_of = |b: usize| cols[bounds.binary_search(&b).unwrap_or(0)].start;
        let field_cols = |f: usize| -> Option<(usize, Option<usize>)> {
            let r = fields.get(f)?.clone()?;
            let to = (!(cut && r.end == end)).then(|| col_of(r.end));
            Some((col_of(r.start), to))
        };
        let starts = column_starts(columns);
        let (fixed_columns, last) = columns.split_at(columns.len() - 1);
        let mut row = Self {
            fixed: String::new(),
            fixed_cols: starts[columns.len() - 1],
            segments: Vec::new(),
            last: field_cols(last[0].field),
            split: true,
        };
        for (c, &at) in fixed_columns.iter().zip(&starts) {
            let mut shown = 0;
            if let Some((from, to)) = field_cols(c.field) {
                let len = to.map_or(c.width, |to| (to - from).min(c.width));
                let mut cell = text::window(Encoding::UTF_8, head.as_bytes(), from, len).text;
                while text::columns(&cell) > len {
                    cell.pop();
                }
                shown = text::columns(&cell);
                row.fixed.push_str(&cell);
                row.segments.push(Segment {
                    from,
                    to: from + shown,
                    at,
                });
            }
            row.fixed
                .extend(std::iter::repeat_n(' ', c.width - shown + GAP));
        }
        row
    }

    /// A line that doesn't split: whole, from the first column if
    /// `spanning`, else in the last one.
    pub fn whole(columns: &[TableColumn], spanning: bool) -> Self {
        let fixed_cols = if spanning || columns.is_empty() {
            0
        } else {
            column_starts(columns)[columns.len() - 1]
        };
        Self {
            fixed: " ".repeat(fixed_cols),
            fixed_cols,
            segments: Vec::new(),
            last: Some((0, None)),
            split: false,
        }
    }

    /// Where the last column starts in the table.
    pub fn fixed_cols(&self) -> usize {
        self.fixed_cols
    }

    /// The row's width in table columns, for a line `line_cols` wide: the
    /// cells before the last, then the last one's part of the line.
    pub fn table_cols(&self, line_cols: usize) -> usize {
        match self.last {
            None => self.fixed_cols,
            Some((from, Some(to))) => self.fixed_cols + to - from,
            Some((from, None)) => self.fixed_cols + line_cols.saturating_sub(from),
        }
    }

    /// The segments, with the last column's (`to` unbounded as
    /// `usize::MAX`).
    fn all_segments(&self) -> impl Iterator<Item = Segment> + '_ {
        self.segments
            .iter()
            .copied()
            .chain(self.last.map(|(from, to)| Segment {
                from,
                to: to.unwrap_or(usize::MAX),
                at: self.fixed_cols,
            }))
    }

    /// Table columns showing line columns `range`, in table order.
    pub fn to_table(&self, range: Range<usize>) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = self
            .all_segments()
            .filter_map(|s| {
                let (from, to) = (range.start.max(s.from), range.end.min(s.to));
                (from < to).then(|| s.at + from - s.from..s.at + to - s.from)
            })
            .collect();
        out.sort_by_key(|r| r.start);
        out
    }

    /// The line column shown at table column `col`; between cells, the
    /// end of the cell before (or the start of the first).
    pub fn to_line(&self, col: usize) -> usize {
        let mut best: Option<(usize, usize)> = None; // (table start, line col)
        for s in self.all_segments() {
            let width = s.to.saturating_sub(s.from);
            if col >= s.at && col - s.at < width {
                return s.from + col - s.at;
            }
            if col >= s.at && best.is_none_or(|(at, _)| s.at >= at) {
                best = Some((s.at, s.from + width.min(col - s.at)));
            }
        }
        best.map_or_else(
            || self.all_segments().map(|s| s.from).min().unwrap_or(0),
            |(_, c)| c,
        )
    }

    /// Table columns `first_col..first_col + max_cols` of the row, as
    /// [`text::window`] gives them for a line. `bytes` is the line as
    /// shown, in `encoding`.
    pub fn window(
        &self,
        encoding: Encoding,
        bytes: &[u8],
        first_col: usize,
        max_cols: usize,
    ) -> DisplayWindow {
        let end_col = first_col.saturating_add(max_cols);
        let mut out = String::new();
        if first_col < self.fixed_cols {
            let upto = end_col.min(self.fixed_cols);
            out = text::window(
                Encoding::UTF_8,
                self.fixed.as_bytes(),
                first_col,
                upto - first_col,
            )
            .text;
            while text::columns(&out) > upto - first_col {
                out.pop();
            }
        }
        let Some((from, to)) = self.last else {
            return DisplayWindow {
                text: out,
                total_cols: Some(self.fixed_cols),
            };
        };
        if end_col <= self.fixed_cols {
            return DisplayWindow {
                text: out,
                total_cols: to.map(|to| self.fixed_cols + to - from),
            };
        }
        let skip = first_col.saturating_sub(self.fixed_cols);
        let mut want = end_col - self.fixed_cols - skip;
        if let Some(to) = to {
            want = want.min((to - from).saturating_sub(skip));
        }
        let w = text::window(encoding, bytes, from + skip, want);
        out.push_str(&w.text);
        let total = match to {
            Some(to) => Some(self.fixed_cols + to - from),
            None => w
                .total_cols
                .map(|t| self.fixed_cols + t.saturating_sub(from)),
        };
        DisplayWindow {
            text: out,
            total_cols: total,
        }
    }
}

/// The first [`PARSE_LIMIT`] bytes of a line, in whole code units of
/// `encoding`: all that splitting a line into columns reads, so a huge line
/// costs no more than that.
pub fn line_head(encoding: Encoding, bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len().min(PARSE_LIMIT);
    let unit = usize::from(encoding.line_feed().width.max(1));
    end -= end % unit;
    &bytes[..end]
}

/// The first [`PARSE_LIMIT`] bytes of a line, decoded, and whether the
/// line is longer.
fn decoded_head(encoding: Encoding, bytes: &[u8]) -> (std::borrow::Cow<'_, str>, bool) {
    let cut = bytes.len() > PARSE_LIMIT;
    (encoding.decode(line_head(encoding, bytes)), cut)
}

/// The header: each column's name cut or padded to its width.
pub fn header_text(names: &[&str], columns: &[TableColumn]) -> String {
    let mut out = String::new();
    for (i, c) in columns.iter().enumerate() {
        let name = names.get(c.field).copied().unwrap_or("");
        if i + 1 == columns.len() {
            out.push_str(name);
            break;
        }
        let mut cell = text::window(Encoding::UTF_8, name.as_bytes(), 0, c.width).text;
        while text::columns(&cell) > c.width {
            cell.pop();
        }
        let shown = text::columns(&cell);
        out.push_str(&cell);
        out.extend(std::iter::repeat_n(' ', c.width - shown + GAP));
    }
    out
}

/// Grows `widths` (one per parser column) to fit `line`'s fields, up to
/// [`MAX_AUTO_WIDTH`]. Returns whether the line split.
pub fn measure(
    encoding: Encoding,
    bytes: &[u8],
    parser: &Parser,
    scratch: &mut Scratch,
    fields: &mut Fields,
    widths: &mut [usize],
) -> bool {
    let (head, _) = decoded_head(encoding, bytes);
    let head = &*head;
    if !parser.fields_with(head.as_bytes(), scratch, fields) {
        return false;
    }
    for (w, f) in widths.iter_mut().zip(fields.iter()) {
        if let Some(r) = f {
            let cols = text::columns_up_to(&head[r.clone()], MAX_AUTO_WIDTH);
            *w = (*w).max(cols.min(MAX_AUTO_WIDTH));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Format;

    fn parser() -> Parser {
        Parser::new(Format {
            name: "t".into(),
            pattern: Some(r"^(?P<time>\S+) (?P<level>\S+) (?P<message>.*)$".into()),
            ..Format::default()
        })
        .unwrap()
    }

    fn row(line: &str, columns: &[TableColumn]) -> TableRow {
        let p = parser();
        TableRow::new(line, &p, &mut p.scratch(), &mut Vec::new(), columns, true)
    }

    fn shown(r: &TableRow, line: &str) -> String {
        r.window(Encoding::UTF_8, line.as_bytes(), 0, 1000).text
    }

    const ALL: [TableColumn; 3] = [
        TableColumn { field: 0, width: 5 },
        TableColumn { field: 1, width: 4 },
        TableColumn {
            field: 2,
            width: 10,
        },
    ];

    fn of(encoding: Encoding, bytes: &[u8], columns: &[TableColumn]) -> TableRow {
        let p = parser();
        TableRow::of(
            encoding,
            bytes,
            &p,
            &mut p.scratch(),
            &mut Vec::new(),
            columns,
            true,
        )
    }

    /// UTF-16 and Latin-1 lines split on their decoded text, and their
    /// cells and columns are those of the same line in UTF-8.
    #[test]
    fn other_encodings() {
        let line = "10:00:01 ÉTAT café crème";
        let utf8 = row(line, &ALL);
        let utf16: Vec<u8> = line.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let latin1: Vec<u8> = line.chars().map(|c| c as u32 as u8).collect();
        for (encoding, bytes) in [
            (Encoding::UTF_16LE, &utf16[..]),
            (Encoding::WINDOWS_1252, &latin1[..]),
        ] {
            let r = of(encoding, bytes, &ALL);
            assert!(r.split, "{encoding}");
            assert_eq!(r.fixed_cols(), utf8.fixed_cols());
            assert_eq!(
                r.window(encoding, bytes, 0, 1000).text,
                shown(&utf8, line),
                "{encoding}"
            );
            // "café" is line columns 14..18 in every encoding.
            assert_eq!(r.to_table(14..18), utf8.to_table(14..18), "{encoding}");
            assert_eq!(r.to_line(9), utf8.to_line(9));
        }
    }

    /// A huge line: only its start is split, and only the window shown is
    /// decoded and shaped.
    #[test]
    fn huge_lines() {
        let mut line = "10:00:01 WARN ".to_owned();
        line.push_str(&"x".repeat(50 * 1024 * 1024));
        let start = std::time::Instant::now();
        let r = of(Encoding::UTF_8, line.as_bytes(), &ALL);
        let w = r.window(Encoding::UTF_8, line.as_bytes(), 1000, 200);
        assert!(start.elapsed() < std::time::Duration::from_millis(500));
        assert!(r.split);
        assert_eq!(r.fixed_cols(), 15);
        assert!(w.text.chars().count() <= 200, "{}", w.text.len());
        assert!(w.text.chars().all(|c| c == 'x'));
    }

    #[test]
    fn cells_are_padded_and_cut() {
        let line = "10:00:01 WARN disk almost full";
        let r = row(line, &ALL);
        assert!(r.split);
        // time cut to 5, level padded to 4, the message whole.
        assert_eq!(shown(&r, line), "10:00   WARN   disk almost full");
        assert_eq!(r.fixed_cols(), 5 + GAP + 4 + GAP);
        let w = r.window(Encoding::UTF_8, line.as_bytes(), 0, 1000);
        assert_eq!(w.total_cols, Some(15 + 16));
        // End scrolls to this width: the padded cells, then the message.
        assert_eq!(r.table_cols(text::columns(line)), w.total_cols.unwrap());
        let whole = row("no fields", &ALL);
        assert_eq!(whole.table_cols(9), 9);
    }

    #[test]
    fn line_columns_map_to_table_columns() {
        let line = "10:00:01 WARN disk almost full";
        let r = row(line, &ALL);
        // "WARN" is line columns 9..13, table 8..12.
        assert_eq!(r.to_table(9..13), vec![8..12]);
        // The cut part of the time isn't shown.
        assert_eq!(r.to_table(0..8), vec![0..5]);
        // A range over time, level and message.
        assert_eq!(r.to_table(3..16), vec![3..5, 8..12, 15..17]);
        // The space between fields is in no cell.
        assert_eq!(r.to_table(8..9), Vec::<Range<usize>>::new());
        assert_eq!(r.to_line(9), 10);
        assert_eq!(r.to_line(17), 16);
        // In a gap: the end of the cell before.
        assert_eq!(r.to_line(6), 5);
        assert_eq!(r.to_line(13), 13);
    }

    #[test]
    fn reordered_and_hidden_columns() {
        let line = "10:00:01 WARN disk almost full";
        let cols = [
            TableColumn { field: 1, width: 5 },
            TableColumn { field: 0, width: 8 },
        ];
        let r = row(line, &cols);
        assert_eq!(shown(&r, line), "WARN    10:00:01");
        // The message is hidden.
        assert_eq!(r.to_table(14..30), Vec::<Range<usize>>::new());
        assert_eq!(r.to_table(0..13), vec![0..4, 8..16]);
    }

    #[test]
    fn lines_that_dont_split() {
        let line = "\tat com.example.Main(Main.java:10)";
        let r = row(line, &ALL);
        assert!(!r.split);
        assert!(shown(&r, line).starts_with("        at com"));
        assert_eq!(r.to_table(8..10), vec![8..10]);
        let p = parser();
        let own = TableRow::new(line, &p, &mut p.scratch(), &mut Vec::new(), &ALL, false);
        assert_eq!(own.to_table(8..10), vec![23..25]);
        assert_eq!(own.to_line(23), 8);
    }

    #[test]
    fn windows_scroll_the_table() {
        let line = "10:00:01 WARN disk almost full";
        let r = row(line, &ALL);
        let w = |from, n| r.window(Encoding::UTF_8, line.as_bytes(), from, n).text;
        assert_eq!(w(8, 4), "WARN");
        assert_eq!(w(14, 6), " disk ");
        assert_eq!(w(20, 100), "almost full");
    }

    #[test]
    fn wide_characters_and_tabs() {
        let line = "10:00 错误级别 message";
        let cols = [
            TableColumn { field: 1, width: 5 },
            TableColumn {
                field: 2,
                width: 10,
            },
        ];
        let r = row(line, &cols);
        // Two wide characters fit in 5 columns, the third is cut.
        assert_eq!(shown(&r, line), "错误    message");
        assert_eq!(r.to_table(6..10), vec![0..4]);
        let header = header_text(&["time", "level", "message"], &cols);
        assert_eq!(header, "level   message");
    }

    #[test]
    fn measure_grows_widths() {
        let p = parser();
        let mut widths = vec![0; 3];
        let (mut s, mut f) = (p.scratch(), Vec::new());
        let measure = |l: &str, p: &Parser, s: &mut Scratch, f: &mut Fields, w: &mut [usize]| {
            measure(Encoding::UTF_8, l.as_bytes(), p, s, f, w)
        };
        assert!(measure("10:00:01 WARN x", &p, &mut s, &mut f, &mut widths));
        assert!(measure("10:00 ERROR y", &p, &mut s, &mut f, &mut widths));
        assert!(!measure("nothing", &p, &mut s, &mut f, &mut widths));
        let long = format!("t l {}", "m".repeat(100));
        assert!(measure(&long, &p, &mut s, &mut f, &mut widths));
        assert_eq!(widths, [8, 5, MAX_AUTO_WIDTH]);
    }
}
