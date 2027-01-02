//! Table mode's export as CSV or TSV (#53, PR 4): the rows shown, in the
//! table's order, with the columns shown, in their order.
//!
//! - A header record first, with the columns' names.
//! - Each row is one record. The lines that belong to the row above (a
//!   stack trace) are joined with `\n` into the format's last column (the
//!   message) when it is shown, wherever it was moved, else into the last
//!   column shown; hidden lines among them are left out.
//! - A line that doesn't split, alone in its row, goes whole into that
//!   column too.
//!
//! The quoting, the byte order mark and the formula guard are
//! [`RowWriter`]'s. The rows are read from the file as they are written, so
//! the export streams, whatever the file's size.

use std::io::{self, Write};
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::delimited::{Delimited, RowWriter};
use super::rows::{SortedRows, TableRows};
use super::{Parser, RECORD_LIMIT, Scratch};
use crate::file::LogFile;
use crate::search::{HiddenLines, LineSet};

/// The file line in a view row, for [`Rows::Mapped`].
pub type LineOf = Arc<dyn Fn(usize) -> Option<usize> + Send + Sync>;

/// The rows to export, in the table's order.
#[derive(Clone)]
pub enum Rows {
    /// The file's rows, in its order or backwards (newest first), leaving
    /// out those whose first line is hidden in `hidden` (the view's).
    File {
        hidden: Option<Arc<HiddenLines>>,
        reversed: bool,
    },
    /// A sort's rows.
    Sorted(Arc<SortedRows>),
    /// The rows these lines are in, in this order: a row comes once when
    /// several of its lines follow each other.
    Lines(Vec<usize>),
    /// The selected rows: view rows `ranges` in their order, each mapped
    /// to its line by `line_of` as the export goes (on its thread).
    Mapped {
        ranges: Vec<RangeInclusive<usize>>,
        line_of: LineOf,
    },
}

impl std::fmt::Debug for Rows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Rows::File { reversed, .. } => write!(f, "File {{ reversed: {reversed} }}"),
            Rows::Sorted(s) => write!(f, "Sorted({} records)", s.records().len()),
            Rows::Lines(l) => write!(f, "Lines({l:?})"),
            Rows::Mapped { ranges, .. } => write!(f, "Mapped({ranges:?})"),
        }
    }
}

/// What to export: the columns and the rows.
#[derive(Clone, Debug)]
pub struct Table {
    /// The parser columns shown, in their order.
    pub columns: Vec<usize>,
    pub rows: Rows,
    /// Lines left out inside the rows written (the user's hidden lines).
    pub hidden: Option<Arc<HiddenLines>>,
    /// The table's pass, when there is one: its stack trace lines group
    /// the rows exactly as the table shows them, without reading the file
    /// (the lines past it are read).
    pub pass: Option<Arc<TableRows>>,
}

/// Writes `table` to `out`: CSV with a UTF-8 byte order mark when `bom`,
/// or TSV; the formula guard when `formula_guard`. `progress` gets the
/// percent done; `cancel` stops it with [`io::ErrorKind::Interrupted`].
/// Returns the rows written.
#[allow(clippy::too_many_arguments)]
pub fn write<W: Write>(
    log: &LogFile,
    parser: &Parser,
    table: &Table,
    out: W,
    kind: Delimited,
    bom: bool,
    formula_guard: bool,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u8),
) -> io::Result<usize> {
    let mut w = Writer {
        log,
        parser,
        columns: &table.columns,
        hidden: table.hidden.as_deref().map(HiddenLines::lines),
        pass: table.pass.as_deref(),
        out: RowWriter::new(out, kind, bom, formula_guard)?,
        scratch: parser.scratch(),
        fields: super::Fields::new(),
        rows: 0,
    };
    let names: Vec<&str> = table
        .columns
        .iter()
        .filter_map(|&k| parser.columns().get(k).map(|c| c.name.as_str()))
        .collect();
    w.out.write_row(names)?;
    let mut last = None;
    let mut tick = |done: usize, total: usize| -> io::Result<()> {
        let percent = (done * 100 / total.max(1)).min(100) as u8;
        if last.replace(percent) != Some(percent) {
            if cancel.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            progress(percent);
        }
        Ok(())
    };
    let count = log.line_count();
    match &table.rows {
        Rows::File { hidden, reversed } => {
            let hidden = hidden.as_deref();
            let shown = |n: usize| hidden.is_none_or(|h| !h.is_hidden(n));
            if *reversed {
                // By blocks from the end, each grouped forward from a row
                // boundary: each line is read about once.
                let mut end = count;
                while end > 0 {
                    let from = w.record_of(end.saturating_sub(BLOCK)).start;
                    let records = w.records_in(from, end);
                    for r in records.into_iter().rev() {
                        if shown(r.start) {
                            w.write_record(r)?;
                        }
                    }
                    tick(count - from, count)?;
                    end = from;
                }
            } else {
                let mut start = 0;
                while start < count {
                    let end = (start + BLOCK).min(count);
                    let records = w.records_in(start, end);
                    let next = records.last().map_or(end, |r| r.end.max(start + 1));
                    for r in records {
                        if shown(r.start) {
                            w.write_record(r)?;
                        }
                    }
                    tick(next, count)?;
                    start = next;
                }
            }
        }
        Rows::Sorted(sorted) => {
            let records = sorted.records();
            for (i, r) in records.iter().enumerate() {
                w.write_record(r.head()..r.end())?;
                tick(i + 1, records.len())?;
            }
        }
        Rows::Lines(lines) => {
            let mut last = None;
            for (i, &line) in lines.iter().enumerate() {
                w.write_row_of(line, &mut last)?;
                tick(i + 1, lines.len())?;
            }
        }
        Rows::Mapped { ranges, line_of } => {
            let total: usize = ranges.iter().map(|r| r.end() + 1 - r.start()).sum();
            let mut last = None;
            let mut done = 0;
            for range in ranges {
                for row in range.clone() {
                    if let Some(line) = line_of(row) {
                        w.write_row_of(line, &mut last)?;
                    }
                    done += 1;
                    tick(done, total)?;
                }
            }
        }
    }
    w.out.flush()?;
    Ok(w.rows)
}

/// [`write`] to a file, through a part file renamed when done, as Save to
/// file does: a stopped or failed export leaves the target as it was.
#[allow(clippy::too_many_arguments)]
pub fn write_file(
    log: &LogFile,
    parser: &Parser,
    table: &Table,
    path: &std::path::Path,
    kind: Delimited,
    bom: bool,
    formula_guard: bool,
    cancel: &AtomicBool,
    progress: impl FnMut(u8),
) -> io::Result<usize> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let part = path.with_file_name(format!(".{name}.kloggr-part"));
    let result = (|| {
        let file = std::fs::File::create(&part)?;
        let mut out = io::BufWriter::new(file);
        let rows = write(
            log,
            parser,
            table,
            &mut out,
            kind,
            bom,
            formula_guard,
            cancel,
            progress,
        )?;
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&part, path)?;
        Ok(rows)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// The lines grouped into rows at a time, in the file's order.
const BLOCK: usize = 65_536;

struct Writer<'a, W: Write> {
    log: &'a LogFile,
    parser: &'a Parser,
    columns: &'a [usize],
    hidden: Option<&'a LineSet>,
    pass: Option<&'a TableRows>,
    out: RowWriter<W>,
    scratch: Scratch,
    fields: super::Fields,
    rows: usize,
}

impl<W: Write> Writer<'_, W> {
    /// Whether line `n` starts a row, as the table decides: the pass's
    /// stack trace lines, else the format's split (as
    /// `TableState::splits`).
    fn splits(&self, n: usize) -> bool {
        if let Some(pass) = self.pass.filter(|p| n < p.line_count()) {
            return !pass.continuations().contains(n);
        }
        if !self.parser.joins_continuations() {
            return true;
        }
        self.log
            .text_line_head(n, super::table::PARSE_LIMIT)
            .is_some_and(|l| {
                self.parser
                    .is_match(self.log.encoding().decode(&l).as_bytes())
            })
    }

    /// The lines of the row that line `n` is in.
    fn record_of(&self, n: usize) -> Range<usize> {
        let count = self.log.line_count();
        self.parser.record_of(n, count, |k| self.splits(k))
    }

    /// The rows from `from` (a row's first line) that start before `end`,
    /// the last one whole. With a pass no line is read.
    fn records_in(&self, from: usize, end: usize) -> Vec<Range<usize>> {
        let count = self.log.line_count();
        let joins = self.parser.joins_continuations();
        let mut out = Vec::new();
        let mut n = from;
        while n < end {
            let start = n;
            n += 1;
            // A line that doesn't split is a row alone (before any row, or
            // past a row's RECORD_LIMIT lines), as `Parser::record_of` has it.
            if joins && self.splits(start) {
                while n < count && n - start <= RECORD_LIMIT && !self.splits(n) {
                    n += 1;
                }
            }
            out.push(start..n);
        }
        out
    }

    /// The row line `line` is in, unless it is the row written last: a
    /// row's lines that follow each other give it once.
    fn write_row_of(&mut self, line: usize, last: &mut Option<Range<usize>>) -> io::Result<()> {
        if last.as_ref().is_some_and(|r| r.contains(&line)) {
            return Ok(());
        }
        let r = self.record_of(line);
        *last = Some(r.clone());
        self.write_record(r)
    }

    fn write_record(&mut self, lines: Range<usize>) -> io::Result<()> {
        let Some(text) = self.log.line_text(lines.start) else {
            return Ok(());
        };
        let mut cells: Vec<String> = vec![String::new(); self.columns.len()];
        // The format's last column (the message) when it is shown, moved
        // or not, else the last column shown.
        let message = self.parser.columns().len().checked_sub(1);
        let Some(last) = self
            .columns
            .iter()
            .position(|&k| Some(k) == message)
            .or(cells.len().checked_sub(1))
        else {
            return Ok(());
        };
        if self
            .parser
            .fields_with(text.as_bytes(), &mut self.scratch, &mut self.fields)
        {
            for (cell, &k) in cells.iter_mut().zip(self.columns) {
                if let Some(Some(range)) = self.fields.get(k) {
                    *cell = text[range.clone()].to_owned();
                }
            }
        } else {
            cells[last] = text.into_owned();
        }
        for n in lines.start + 1..lines.end {
            if self.hidden.is_some_and(|h| h.contains(n)) {
                continue;
            }
            if let Some(more) = self.log.line_text(n) {
                cells[last].push('\n');
                cells[last].push_str(&more);
            }
        }
        self.rows += 1;
        self.out.write_row(cells.iter().map(String::as_str))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::rows::{Query, Sort, TableRows};
    use crate::format::{Format, builtin};

    const LOG: &str = "\
2027-01-02 09:58:00.158 [main] INFO  c.e.Api - started
2027-01-02 09:58:00.392 [worker-1] ERROR c.e.Orders - failed, \"badly\"
java.lang.IllegalStateException: boom
\tat c.e.Orders.place(Orders.java:88)
2027-01-02 09:58:01.000 [main] WARN  c.e.Api - =cmd|' /C calc'!A0
";

    fn logback() -> Parser {
        let f: Format = builtin()
            .into_iter()
            .find(|f| f.id == "builtin:logback-log4j")
            .unwrap();
        Parser::new(f).unwrap()
    }

    fn log_of(name: &str, text: &str) -> (std::path::PathBuf, LogFile) {
        let path =
            std::env::temp_dir().join(format!("kloggr-export-{}-{name}.log", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let log = LogFile::open(&path).unwrap();
        (path, log)
    }

    fn column(p: &Parser, name: &str) -> usize {
        p.columns().iter().position(|c| c.name == name).unwrap()
    }

    fn export(log: &LogFile, p: &Parser, table: &Table, kind: Delimited, bom: bool) -> String {
        let mut out = Vec::new();
        write(
            log,
            p,
            table,
            &mut out,
            kind,
            bom,
            true,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn csv_of_the_rows_shown() {
        let (path, log) = log_of("csv", LOG);
        let p = logback();
        let columns = vec![
            column(&p, "level"),
            column(&p, "time"),
            column(&p, "message"),
        ];
        let table = Table {
            columns,
            rows: Rows::File {
                hidden: None,
                reversed: false,
            },
            hidden: None,
            pass: None,
        };
        let csv = export(&log, &p, &table, Delimited::Csv, true);
        assert_eq!(
            csv,
            "\u{feff}level,time,message\r\n\
             INFO,2027-01-02 09:58:00.158,started\r\n\
             ERROR,2027-01-02 09:58:00.392,\"failed, \"\"badly\"\"\n\
             java.lang.IllegalStateException: boom\n\
             \tat c.e.Orders.place(Orders.java:88)\"\r\n\
             WARN,2027-01-02 09:58:01.000,'=cmd|' /C calc'!A0\r\n"
        );
        // TSV: one record a line, no byte order mark.
        let tsv = export(&log, &p, &table, Delimited::Tsv, false);
        assert_eq!(tsv.lines().count(), 4);
        assert!(tsv.contains("boom\\n\\tat c.e.Orders"), "{tsv}");
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn hidden_rows_backwards_sorted_and_selected() {
        let (path, log) = log_of("orders", LOG);
        let p = logback();
        let level = column(&p, "level");
        let levels = |table: &Table| -> Vec<String> {
            export(&log, &p, table, Delimited::Tsv, false)
                .lines()
                .skip(1)
                .map(|l| l.to_owned())
                .collect()
        };
        // The row at line 0 left out; a hidden stack trace line left out
        // of its row.
        let hidden = |lines: &[usize]| {
            let set: LineSet = lines.iter().copied().collect();
            Some(Arc::new(HiddenLines::new(set, log.line_count())))
        };
        let mut table = Table {
            columns: vec![level, column(&p, "message")],
            rows: Rows::File {
                hidden: hidden(&[0]),
                reversed: false,
            },
            hidden: hidden(&[3]),
            pass: None,
        };
        assert_eq!(
            levels(&table),
            [
                "ERROR\tfailed, \"badly\"\\njava.lang.IllegalStateException: boom",
                "WARN\t'=cmd|' /C calc'!A0"
            ]
        );
        table.hidden = None;
        // Newest first: the rows backwards, each with its stack trace.
        table.rows = Rows::File {
            hidden: None,
            reversed: true,
        };
        table.columns = vec![column(&p, "message"), level];
        // Joined into the message, moved first; newest first.
        assert_eq!(
            levels(&table),
            [
                "'=cmd|' /C calc'!A0\tWARN",
                "failed, \"badly\"\\njava.lang.IllegalStateException: boom\\n\\tat c.e.Orders.place(Orders.java:88)\tERROR",
                "started\tINFO"
            ]
        );
        table.columns = vec![level];
        // Sorted by level, descending.
        let rows = TableRows::build(
            &log,
            &p,
            &Query {
                sort: Some(Sort {
                    column: level,
                    descending: true,
                    limit: 100,
                }),
                ..Query::default()
            },
            usize::MAX,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        table.rows = Rows::Sorted(Arc::new(SortedRows::new(&rows, false, None)));
        let heads = |table: &Table| -> Vec<String> {
            levels(table)
                .iter()
                .map(|l| l.split("\\n").next().unwrap().to_owned())
                .collect()
        };
        assert_eq!(heads(&table), ["WARN", "INFO", "ERROR"]);
        // Selected rows, in the table's order.
        table.rows = Rows::Lines(vec![4, 1, 2, 3]);
        assert_eq!(heads(&table), ["WARN", "ERROR"]);
        // Mapped from view rows (a multi-range selection, #52): rows 0 and
        // 2..=4 of a view showing the lines backwards.
        table.rows = Rows::Mapped {
            ranges: vec![0..=0, 2..=4],
            line_of: Arc::new(|row| (row < 5).then(|| 4 - row)),
        };
        assert_eq!(heads(&table), ["WARN", "ERROR", "INFO"]);
        std::fs::remove_file(path).ok();
    }

    /// #217 review: a long run of lines that don't split is read once, in
    /// both orders, and grouped as `Parser::record_of` groups it: a row of
    /// RECORD_LIMIT + 1 lines, then a row a line.
    #[test]
    fn long_runs_are_grouped_once() {
        let mut text = String::from("2027-01-02 09:58:00.158 [main] INFO  c.e.Api - head\n");
        for i in 0..RECORD_LIMIT + 5 {
            text.push_str(&format!("{{\"n\": {i}}}\n"));
        }
        text.push_str("2027-01-02 09:58:01.000 [main] WARN  c.e.Api - last\n");
        let (path, log) = log_of("runs", &text);
        let p = logback();
        let mut table = Table {
            columns: vec![column(&p, "level")],
            rows: Rows::File {
                hidden: None,
                reversed: false,
            },
            hidden: None,
            pass: None,
        };
        let heads = |table: &Table| -> Vec<String> {
            export(&log, &p, table, Delimited::Tsv, false)
                .lines()
                .skip(1)
                .map(|l| l.split("\\n").next().unwrap().to_owned())
                .collect()
        };
        let forward = heads(&table);
        // The head with RECORD_LIMIT lines, 5 lines alone, the last row.
        assert_eq!(forward.len(), 1 + 5 + 1);
        assert_eq!(forward[0], "INFO");
        assert_eq!(forward[1], "{\"n\": 1000}");
        let expected: Vec<Range<usize>> = {
            let count = log.line_count();
            let splits = |k: usize| {
                let l = log.line_text(k).unwrap();
                p.is_match(l.as_bytes())
            };
            let mut out = Vec::new();
            let mut n = 0;
            while n < count {
                let r = p.record_of(n, count, splits);
                n = r.end.max(n + 1);
                out.push(r);
            }
            out
        };
        assert_eq!(expected.len(), forward.len(), "as record_of groups them");
        table.rows = Rows::File {
            hidden: None,
            reversed: true,
        };
        let mut backward = heads(&table);
        backward.reverse();
        assert_eq!(backward, forward);
        std::fs::remove_file(path).ok();
    }

    /// #217 review: a row whose first line is hidden (Hide Matching
    /// Lines) is left out in the file's order and in a sort alike.
    #[test]
    fn a_hidden_first_line_leaves_the_row_out_both_ways() {
        let (path, log) = log_of("hidden-head", LOG);
        let p = logback();
        let level = column(&p, "level");
        let user: LineSet = [1usize].into_iter().collect();
        let hidden = Arc::new(HiddenLines::new(user.clone(), log.line_count()));
        let levels = |table: &Table| -> Vec<String> {
            export(&log, &p, table, Delimited::Tsv, false)
                .lines()
                .skip(1)
                .map(|l| l.to_owned())
                .collect()
        };
        let mut table = Table {
            columns: vec![level],
            rows: Rows::File {
                hidden: Some(hidden.clone()),
                reversed: false,
            },
            hidden: Some(hidden),
            pass: None,
        };
        assert_eq!(levels(&table), ["INFO", "WARN"]);
        let rows = TableRows::build(
            &log,
            &p,
            &Query {
                sort: Some(Sort {
                    column: level,
                    descending: false,
                    limit: 100,
                }),
                hidden: Some(Arc::new(user)),
                ..Query::default()
            },
            usize::MAX,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        table.rows = Rows::Sorted(Arc::new(SortedRows::new(&rows, false, None)));
        assert_eq!(levels(&table), ["INFO", "WARN"]);
        std::fs::remove_file(path).ok();
    }

    /// With the table's pass, its stack trace lines group the rows.
    #[test]
    fn the_pass_groups_the_rows() {
        let (path, log) = log_of("pass", LOG);
        let p = logback();
        let rows = TableRows::build(
            &log,
            &p,
            &Query::default(),
            usize::MAX,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let table = Table {
            columns: vec![column(&p, "level")],
            rows: Rows::File {
                hidden: None,
                reversed: false,
            },
            hidden: None,
            pass: Some(Arc::new(rows)),
        };
        let tsv = export(&log, &p, &table, Delimited::Tsv, false);
        assert_eq!(tsv.lines().count(), 4, "{tsv}");
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn to_a_file_with_progress_and_stop() {
        let text = LOG.repeat(200);
        let (path, log) = log_of("file", &text);
        let p = logback();
        let table = Table {
            columns: vec![column(&p, "level")],
            rows: Rows::File {
                hidden: None,
                reversed: false,
            },
            hidden: None,
            pass: None,
        };
        let target = path.with_extension("csv");
        let mut seen = Vec::new();
        let rows = write_file(
            &log,
            &p,
            &table,
            &target,
            Delimited::Csv,
            true,
            true,
            &AtomicBool::new(false),
            |p| seen.push(p),
        )
        .unwrap();
        assert_eq!(rows, 600);
        assert_eq!(seen.last(), Some(&100));
        assert!(
            std::fs::read(&target)
                .unwrap()
                .starts_with(super::super::delimited::BOM)
        );
        // Stopped: the target stays as it was, and no part file is left.
        std::fs::remove_file(&target).unwrap();
        let e = write_file(
            &log,
            &p,
            &table,
            &target,
            Delimited::Csv,
            true,
            true,
            &AtomicBool::new(true),
            |_| {},
        )
        .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Interrupted);
        assert!(!target.exists());
        let part = target.with_file_name(format!(
            ".{}.kloggr-part",
            target.file_name().unwrap().to_string_lossy()
        ));
        assert!(!part.exists());
        std::fs::remove_file(path).ok();
    }
}
