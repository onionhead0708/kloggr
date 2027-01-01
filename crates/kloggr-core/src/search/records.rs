//! Whole records (#16): a match shows the whole multi-line record it is in,
//! such as a log line with its stack trace. Not in klogg.
//!
//! A line matching the record start (by default, a line starting with a
//! date) begins a record; the lines after it that don't match belong to it.
//! The search itself still matches one line at a time: records are found
//! afterwards, around each match.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

use regex::Regex;

use super::Cancelled;
use crate::file::LogFile;

/// A line starting with an ISO-style date and time: `2026-12-30 11:02` or
/// `2026-12-30T11:02`.
pub const DEFAULT_RECORD_START: &str = r"^\d{4}-\d\d-\d\d[ T]\d\d:\d\d";

/// The longest record by default, in lines.
pub const DEFAULT_RECORD_LINES: usize = 1000;

/// The longest record an option can set.
pub const RECORD_LINES: std::ops::RangeInclusive<usize> = 2..=100_000;

/// How records are found.
#[derive(Debug, Clone)]
pub struct Records {
    start: Regex,
    max_lines: usize,
}

impl Records {
    /// `start` is the record start pattern; a record is cut after
    /// `max_lines` lines.
    pub fn new(start: &str, max_lines: usize) -> Result<Self, regex::Error> {
        Ok(Self {
            start: Regex::new(start)?,
            max_lines: max_lines.max(1),
        })
    }

    fn is_start(&self, log: &LogFile, line: usize) -> bool {
        log.line_text(line).is_some_and(|t| self.start.is_match(&t))
    }

    /// The lines of the record holding `line`: from its start line until
    /// the next one, at most `max_lines`. A line in no record (no start
    /// within `max_lines` before it, or past the cut) is its own record.
    pub fn record_of(&self, log: &LogFile, line: usize) -> Range<usize> {
        let count = log.line_count();
        if line >= count {
            return line..line + 1;
        }
        let lowest = (line + 1).saturating_sub(self.max_lines);
        let Some(start) = (lowest..=line).rev().find(|&l| self.is_start(log, l)) else {
            return line..line + 1;
        };
        let limit = (start + self.max_lines).min(count);
        let end = (start + 1..limit)
            .find(|&l| self.is_start(log, l))
            .unwrap_or(limit);
        if line < end {
            start..end
        } else {
            line..line + 1
        }
    }

    /// The records of sorted `lines`, sorted and merged where they touch.
    pub fn records_of(
        &self,
        log: &LogFile,
        lines: &[usize],
        cancel: &AtomicBool,
    ) -> Result<Vec<Range<usize>>, Cancelled> {
        let mut out: Vec<Range<usize>> = Vec::new();
        for (k, &line) in lines.iter().enumerate() {
            if k % 256 == 0 && cancel.load(Ordering::Relaxed) {
                return Err(Cancelled);
            }
            if out.last().is_some_and(|r| r.contains(&line)) {
                continue;
            }
            let record = self.record_of(log, line);
            match out.last_mut() {
                Some(last) if record.start <= last.end => last.end = last.end.max(record.end),
                _ => out.push(record),
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, content: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("kloggr-records-{}-{name}", std::process::id()));
            std::fs::File::create(&path)
                .unwrap()
                .write_all(content.as_bytes())
                .unwrap();
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    const TRACE: &str = "\
headline without a date
2026-12-30 11:02:44,120 ERROR Order 4471 failed
java.lang.IllegalStateException: stock is negative
    at Stock.take(Stock.java:52)
Caused by: java.sql.SQLException: deadlock detected
2026-12-30 11:02:44,301 INFO Order 4472 placed
2026-12-30T11:02:45Z WARN slow
  detail
";

    #[test]
    fn record_of_a_line() {
        let f = TempFile::new("trace", TRACE);
        let log = LogFile::open(&f.0).unwrap();
        let r = Records::new(DEFAULT_RECORD_START, DEFAULT_RECORD_LINES).unwrap();
        // The error line, and a line of its trace, both give the record.
        assert_eq!(r.record_of(&log, 1), 1..5);
        assert_eq!(r.record_of(&log, 4), 1..5);
        // A one-line record, and the `T` form with the last line.
        assert_eq!(r.record_of(&log, 5), 5..6);
        assert_eq!(r.record_of(&log, 7), 6..8);
        // Before the first record start: its own record.
        assert_eq!(r.record_of(&log, 0), 0..1);
        // Cut at the longest record: line 4 is past a 3-line cut.
        let short = Records::new(DEFAULT_RECORD_START, 3).unwrap();
        assert_eq!(short.record_of(&log, 2), 1..4);
        assert_eq!(short.record_of(&log, 4), 4..5);
        // No line starts a record: every line is its own.
        let none = Records::new("^NEVER", DEFAULT_RECORD_LINES).unwrap();
        assert_eq!(none.record_of(&log, 3), 3..4);
    }

    #[test]
    fn records_of_lines_are_merged() {
        let f = TempFile::new("merged", TRACE);
        let log = LogFile::open(&f.0).unwrap();
        let r = Records::new(DEFAULT_RECORD_START, DEFAULT_RECORD_LINES).unwrap();
        let cancel = AtomicBool::new(false);
        assert_eq!(
            r.records_of(&log, &[1, 3, 4, 5, 7], &cancel).unwrap(),
            vec![1..8]
        );
        assert_eq!(r.records_of(&log, &[0, 2], &cancel).unwrap(), vec![0..5]);
        cancel.store(true, Ordering::Relaxed);
        assert!(r.records_of(&log, &[1], &cancel).is_err());
    }
}
