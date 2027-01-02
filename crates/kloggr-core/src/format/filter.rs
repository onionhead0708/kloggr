//! Column filters of table mode (#53): one filter box per column, all
//! combined with AND. klogg has no table mode (klogg#510).
//!
//! The syntax depends on the column's [`Kind`]:
//! - **Text**: `order` contains, `=ERROR` equals, `!health` doesn't
//!   contain, `ERROR|WARN` any of (each may be `=…`), `/re/` a regular
//!   expression. Case follows the search bar's Aa option.
//! - **Number**: `>500`, `<=10`, `500..2000`, `=200` or `200`.
//! - **Time**: `>=10:05`, `10:05..10:10`, `2027-01-02 10:05`, or a date.
//!   A value covers its precision: `10:05` is the whole minute, so
//!   `<=10:05` keeps 10:05:59. A time without a date applies to every day.
//!
//! A number or time filter that isn't one of those forms is a text filter
//! on the cell (`404` in a number column is "equals 404", `abc` contains).

use std::ops::Range;

use regex::bytes::{Regex, RegexBuilder};

use super::time::{self, TimeKey};
use super::{Fields, Kind, Parser};

/// Microseconds in a day.
const DAY: i64 = 86_400 * 1_000_000;

/// Why a filter can't be used.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum FilterError {
    /// A `/re/` filter that doesn't compile: the regex crate's message.
    #[error("{0}")]
    Regex(String),
    /// `>`, `<` or `..` with something that isn't a number.
    #[error("not a number")]
    Number,
    /// `>`, `<` or `..` with something that isn't a time.
    #[error("not a time")]
    Time,
    /// A range whose end comes before its start.
    #[error("the range ends before it starts")]
    EmptyRange,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmp {
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug)]
enum Test {
    /// Matches the cell. `prefilter`, when given, must match the whole line
    /// for the cell to match: it saves splitting lines that can't pass.
    Text {
        re: Regex,
        negate: bool,
        prefilter: Option<Regex>,
    },
    /// The cell's leading number is in the half-open range.
    Number {
        lo: f64,
        lo_in: bool,
        hi: f64,
        hi_in: bool,
    },
    /// The cell's time is in `lo..hi`; `of_day` compares the time of day.
    Time {
        lo: TimeKey,
        hi: TimeKey,
        of_day: bool,
    },
}

/// One column's filter.
#[derive(Clone, Debug)]
pub struct ColumnFilter {
    column: usize,
    test: Test,
}

impl ColumnFilter {
    /// Parses `text` (not empty) for `column` of `parser`.
    /// `case_sensitive` applies to text tests.
    pub fn new(
        parser: &Parser,
        column: usize,
        text: &str,
        case_sensitive: bool,
    ) -> Result<Self, FilterError> {
        let kind = parser.columns().get(column).map_or(Kind::Text, |c| c.kind);
        let t = text.trim();
        let test = match kind {
            Kind::Number => match number_test(t)? {
                Some(test) => test,
                None => text_test(t, case_sensitive)?,
            },
            Kind::Time => match time_test(t)? {
                Some(test) => test,
                None => text_test(t, case_sensitive)?,
            },
            Kind::Text => text_test(t, case_sensitive)?,
        };
        Ok(Self { column, test })
    }

    pub fn column(&self) -> usize {
        self.column
    }

    /// Whether `cell` (`None`: the column is empty in this row) passes.
    pub fn accepts(&self, parser: &Parser, cell: Option<&[u8]>) -> bool {
        match &self.test {
            Test::Text { re, negate, .. } => re.is_match(cell.unwrap_or_default()) != *negate,
            Test::Number {
                lo,
                lo_in,
                hi,
                hi_in,
            } => cell.and_then(time::parse_number).is_some_and(|v| {
                (v > *lo || (*lo_in && v == *lo)) && (v < *hi || (*hi_in && v == *hi))
            }),
            Test::Time { lo, hi, of_day } => cell
                .and_then(|c| parser.columns().get(self.column)?.time_key(c))
                .is_some_and(|k| {
                    let k = if *of_day { k.rem_euclid(DAY) } else { k };
                    *lo <= k && k < *hi
                }),
        }
    }

    /// Whether a line that doesn't pass `prefilter` can be skipped
    /// without splitting it.
    fn line_may_pass(&self, line: &[u8]) -> bool {
        match &self.test {
            Test::Text {
                prefilter: Some(p), ..
            } => p.is_match(line),
            _ => true,
        }
    }
}

fn text_test(t: &str, case_sensitive: bool) -> Result<Test, FilterError> {
    let build = |pattern: &str| {
        RegexBuilder::new(pattern)
            .case_insensitive(!case_sensitive)
            .build()
            .map_err(|e| FilterError::Regex(e.to_string()))
    };
    if t.len() >= 2 && t.starts_with('/') && t.ends_with('/') {
        return Ok(Test::Text {
            re: build(&t[1..t.len() - 1])?,
            negate: false,
            prefilter: None,
        });
    }
    let (negate, rest) = match t.strip_prefix('!') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let alternatives: Vec<&str> = rest.split('|').collect();
    let cell: Vec<String> = alternatives
        .iter()
        .map(|a| match a.strip_prefix('=') {
            // Spaces around the cell aside, as Values… lists them.
            Some(v) => format!(r"^\s*{}\s*$", regex::escape(v.trim())),
            None => regex::escape(a),
        })
        .collect();
    // A line without any of the values can't have them in a cell.
    let prefilter = (!negate
        && alternatives
            .iter()
            .all(|a| !a.trim_start_matches('=').is_empty()))
    .then(|| {
        let any: Vec<String> = alternatives
            .iter()
            .map(|a| regex::escape(a.trim_start_matches('=')))
            .collect();
        build(&any.join("|"))
    })
    .transpose()?;
    Ok(Test::Text {
        re: build(&cell.join("|"))?,
        negate,
        prefilter,
    })
}

/// `>v`, `>=v`, `<v`, `<=v`, `=v` or `a..b` split; `None` for anything
/// else. A bare value gives `Eq`.
fn comparison(t: &str) -> (Option<Cmp>, &str, Option<&str>) {
    for (op, cmp) in [
        (">=", Cmp::Ge),
        ("<=", Cmp::Le),
        (">", Cmp::Gt),
        ("<", Cmp::Lt),
        ("=", Cmp::Eq),
    ] {
        if let Some(v) = t.strip_prefix(op) {
            return (Some(cmp), v.trim(), None);
        }
    }
    match t.split_once("..") {
        Some((a, b)) => (None, a.trim(), Some(b.trim())),
        None => (Some(Cmp::Eq), t, None),
    }
}

fn number_test(t: &str) -> Result<Option<Test>, FilterError> {
    // `=v` that isn't a number or time matches text (`=ERROR` in any
    // column); `>v`, `<v` and ranges must be one.
    let explicit = t.starts_with(['>', '<']) || t.contains("..");
    let num = |v: &str| -> Option<f64> {
        let n = time::parse_number(v.as_bytes())?;
        time::is_number(v).then_some(n)
    };
    let test = match comparison(t) {
        (Some(cmp), v, None) => {
            let Some(n) = num(v) else {
                return if explicit {
                    Err(FilterError::Number)
                } else {
                    Ok(None)
                };
            };
            let inf = f64::INFINITY;
            match cmp {
                Cmp::Eq => (n, true, n, true),
                Cmp::Lt => (-inf, false, n, false),
                Cmp::Le => (-inf, false, n, true),
                Cmp::Gt => (n, false, inf, false),
                Cmp::Ge => (n, true, inf, false),
            }
        }
        (_, a, Some(b)) => {
            let (Some(a), Some(b)) = (num(a), num(b)) else {
                return Err(FilterError::Number);
            };
            if b < a {
                return Err(FilterError::EmptyRange);
            }
            (a, true, b, true)
        }
        _ => return Ok(None),
    };
    Ok(Some(Test::Number {
        lo: test.0,
        lo_in: test.1,
        hi: test.2,
        hi_in: test.3,
    }))
}

/// A time as typed, as the range of keys it covers at its precision, and
/// whether it has no date.
fn time_value(v: &str) -> Option<(Range<TimeKey>, bool)> {
    let v = v.trim();
    if v.is_empty() || !v.as_bytes()[0].is_ascii_digit() {
        return None;
    }
    let (date, clock) = match v.split_once([' ', 'T']) {
        Some((d, c)) => (Some(d), Some(c)),
        None if v.contains(':') => (None, Some(v)),
        None => (Some(v), None),
    };
    // Precision from the clock: hours and minutes, seconds, or a fraction.
    let (text, span) = match clock {
        None => (v.to_owned(), DAY),
        Some(c) => {
            let parts = c.split(':').count();
            match parts {
                2 => (format!("{v}:00"), 60 * 1_000_000),
                3 if c.contains(['.', ',']) => (v.to_owned(), 1),
                3 => (v.to_owned(), 1_000_000),
                _ => return None,
            }
        }
    };
    let text = match (date, clock) {
        // A date alone reads as its midnight.
        (Some(_), None) => format!("{text} 00:00:00"),
        _ => text,
    };
    let key = time::parse_auto(text.as_bytes())?;
    let of_day = date.is_none();
    Some((key..key + span, of_day))
}

fn time_test(t: &str) -> Result<Option<Test>, FilterError> {
    // `=v` that isn't a number or time matches text (`=ERROR` in any
    // column); `>v`, `<v` and ranges must be one.
    let explicit = t.starts_with(['>', '<']) || t.contains("..");
    let (lo, hi, of_day) = match comparison(t) {
        (Some(cmp), v, None) => {
            let Some((r, of_day)) = time_value(v) else {
                return if explicit {
                    Err(FilterError::Time)
                } else {
                    Ok(None)
                };
            };
            let (min, max) = if of_day {
                (0, DAY)
            } else {
                (TimeKey::MIN, TimeKey::MAX)
            };
            let (lo, hi) = match cmp {
                Cmp::Eq => (r.start, r.end),
                Cmp::Lt => (min, r.start),
                Cmp::Le => (min, r.end),
                Cmp::Gt => (r.end, max),
                Cmp::Ge => (r.start, max),
            };
            (lo, hi, of_day)
        }
        (_, a, Some(b)) => {
            let (Some((a, da)), Some((b, db))) = (time_value(a), time_value(b)) else {
                return Err(FilterError::Time);
            };
            if da != db {
                return Err(FilterError::Time);
            }
            if b.end <= a.start {
                return Err(FilterError::EmptyRange);
            }
            (a.start, b.end, da)
        }
        _ => return Ok(None),
    };
    Ok(Some(Test::Time { lo, hi, of_day }))
}

/// The filters of a table, all combined with AND.
#[derive(Clone, Debug, Default)]
pub struct RowFilter {
    filters: Vec<ColumnFilter>,
}

impl RowFilter {
    pub fn new(filters: Vec<ColumnFilter>) -> Self {
        Self { filters }
    }

    pub fn is_empty(&self) -> bool {
        self.filters.is_empty()
    }

    pub fn len(&self) -> usize {
        self.filters.len()
    }

    /// Whether `line` may pass, before it is split: a line without a text
    /// filter's value can't.
    pub fn line_may_pass(&self, line: &[u8]) -> bool {
        self.filters.iter().all(|f| f.line_may_pass(line))
    }

    /// Whether a row whose first line is `line`, split into `fields`
    /// (`None`: it didn't split), passes every filter.
    pub fn accepts(&self, parser: &Parser, line: &[u8], fields: Option<&Fields>) -> bool {
        self.filters.iter().all(|f| {
            let cell = fields
                .and_then(|fs| fs.get(f.column).cloned().flatten())
                .map(|r| &line[r]);
            f.accepts(parser, cell)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{ColumnSpec, Format};

    fn parser() -> Parser {
        Parser::new(Format {
            name: "t".into(),
            pattern: Some(r"^(?P<time>\S+ \S+) (?P<level>\S+) (?P<ms>\S+) (?P<message>.*)$".into()),
            columns: vec![
                ColumnSpec {
                    name: "time".into(),
                    kind: Kind::Time,
                    ..ColumnSpec::default()
                },
                ColumnSpec {
                    name: "ms".into(),
                    kind: Kind::Number,
                    ..ColumnSpec::default()
                },
            ],
            ..Format::default()
        })
        .unwrap()
    }

    const LINES: [&str; 4] = [
        "2027-01-02 10:04:59.500 INFO 12ms GET /orders 200",
        "2027-01-02 10:05:30.000 ERROR 30000ms Order 91 failed",
        "2027-01-03 10:07:00.000 WARN 500ms health check slow",
        "2027-01-03 11:00:00.000 info - no timing",
    ];

    /// The lines (indices) that pass `filter` on `column`.
    fn passing(column: usize, filter: &str, case: bool) -> Vec<usize> {
        let p = parser();
        let f = RowFilter::new(vec![ColumnFilter::new(&p, column, filter, case).unwrap()]);
        LINES
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                let fields = p.fields(l.as_bytes());
                f.line_may_pass(l.as_bytes()) && f.accepts(&p, l.as_bytes(), fields.as_ref())
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn error(column: usize, filter: &str) -> FilterError {
        ColumnFilter::new(&parser(), column, filter, true).unwrap_err()
    }

    #[test]
    fn text_filters() {
        assert_eq!(passing(1, "ERROR", true), vec![1]);
        assert_eq!(passing(1, "info", true), vec![3]);
        assert_eq!(passing(1, "info", false), vec![0, 3]);
        assert_eq!(passing(1, "=INF", true), Vec::<usize>::new());
        assert_eq!(passing(1, "=INFO", true), vec![0]);
        assert_eq!(passing(1, "ERROR|WARN", true), vec![1, 2]);
        assert_eq!(passing(1, "=ERROR|=WARN", true), vec![1, 2]);
        assert_eq!(passing(3, "!health", true), vec![0, 1, 3]);
        assert_eq!(passing(3, "/^Order \\d+/", true), vec![1]);
        // Only /…/ is a regex: one slash is literal.
        assert_eq!(passing(3, "/orders 200", true), vec![0]);
        assert_eq!(passing(3, "Order 9.", true), Vec::<usize>::new());
        assert_eq!(passing(3, "GET /orders", true), vec![0]);
        assert!(matches!(error(3, "/(/"), FilterError::Regex(_)));
        // #216 review: `=v` leaves out the spaces around a cell, as
        // Values… does (`a| INFO |x`).
        let p = parser();
        let f = ColumnFilter::new(&p, 1, "=INFO", true).unwrap();
        assert!(f.accepts(&p, Some(b" INFO ")));
        assert!(!f.accepts(&p, Some(b" INFO x")));
    }

    #[test]
    fn number_filters() {
        assert_eq!(passing(2, ">500", true), vec![1]);
        assert_eq!(passing(2, ">=500", true), vec![1, 2]);
        assert_eq!(passing(2, "<=500", true), vec![0, 2]);
        assert_eq!(passing(2, "<500", true), vec![0]);
        assert_eq!(passing(2, "12..500", true), vec![0, 2]);
        assert_eq!(passing(2, "=12", true), vec![0]);
        assert_eq!(passing(2, "12", true), vec![0]);
        // Not a number: a text filter on the cell.
        assert_eq!(passing(2, "ms", true), vec![0, 1, 2]);
        assert_eq!(error(2, ">abc"), FilterError::Number);
        // `=` with text: the cell's text (#216 review).
        assert_eq!(passing(2, "=30000ms", true), vec![1]);
        assert_eq!(passing(0, "=x", true), Vec::<usize>::new());
        assert_eq!(error(2, "500..12"), FilterError::EmptyRange);
        assert_eq!(error(2, "1..x"), FilterError::Number);
    }

    #[test]
    fn time_filters() {
        // A time of day, on every day; a minute covers all its seconds.
        assert_eq!(passing(0, ">=10:05", true), vec![1, 2, 3]);
        assert_eq!(passing(0, "<=10:05", true), vec![0, 1]);
        assert_eq!(passing(0, "<10:05", true), vec![0]);
        assert_eq!(passing(0, ">10:05", true), vec![2, 3]);
        assert_eq!(passing(0, "10:05", true), vec![1]);
        assert_eq!(passing(0, "10:05..10:07", true), vec![1, 2]);
        assert_eq!(passing(0, "10:04:59..10:05:00", true), vec![0]);
        // With a date, or a date alone.
        assert_eq!(passing(0, ">=2027-01-02 10:05", true), vec![1, 2, 3]);
        assert_eq!(passing(0, "2027-01-03", true), vec![2, 3]);
        assert_eq!(passing(0, "<2027-01-03", true), vec![0, 1]);
        assert_eq!(passing(0, "2027-01-02..2027-01-03", true), vec![0, 1, 2, 3]);
        // Not a time: text.
        assert_eq!(passing(0, "10:0", true), vec![0, 1, 2]);
        assert_eq!(error(0, ">x"), FilterError::Time);
        assert_eq!(error(0, "10:07..10:05"), FilterError::EmptyRange);
        assert_eq!(error(0, "10:05..2027-01-03"), FilterError::Time);
    }

    #[test]
    fn filters_combine_and_skip_lines() {
        let p = parser();
        let f = RowFilter::new(vec![
            ColumnFilter::new(&p, 1, "ERROR|WARN", true).unwrap(),
            ColumnFilter::new(&p, 2, ">1000", true).unwrap(),
        ]);
        let ok: Vec<bool> = LINES
            .iter()
            .map(|l| f.accepts(&p, l.as_bytes(), p.fields(l.as_bytes()).as_ref()))
            .collect();
        assert_eq!(ok, [false, true, false, false]);
        // Lines without ERROR or WARN are skipped before splitting.
        assert!(!f.line_may_pass(LINES[0].as_bytes()));
        assert!(f.line_may_pass(LINES[2].as_bytes()));
        // A row that doesn't split has empty cells: only "doesn't contain"
        // passes.
        let not = RowFilter::new(vec![ColumnFilter::new(&p, 3, "!x", true).unwrap()]);
        assert!(not.accepts(&p, b"\tat Foo", None));
        assert!(!f.accepts(&p, b"\tat ERROR", None));
    }
}
