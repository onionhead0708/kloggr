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
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::delimited::{Delimited, RowWriter};
use super::rows::SortedRows;
use super::{Fields, Parser, Scratch};
use crate::file::LogFile;
use crate::search::LineSet;

/// The rows to export, in the table's order.
#[derive(Clone, Debug)]
pub enum Rows {
    /// The file's rows, in its order or backwards (newest first), leaving
    /// out those whose first line is in `hidden`.
    File {
        hidden: Option<Arc<LineSet>>,
        reversed: bool,
    },
    /// A sort's rows.
    Sorted(Arc<SortedRows>),
    /// The rows these lines are in, in this order (the selected rows): a
    /// row comes once when several of its lines follow each other.
    Lines(Vec<usize>),
}

/// What to export: the columns and the rows.
#[derive(Clone, Debug)]
pub struct Table {
    /// The parser columns shown, in their order.
    pub columns: Vec<usize>,
    pub rows: Rows,
    /// Lines left out inside the rows written (the user's hidden lines).
    pub hidden: Option<Arc<LineSet>>,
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
        hidden: table.hidden.as_deref(),
        out: RowWriter::new(out, kind, bom, formula_guard)?,
        scratch: parser.scratch(),
        fields: Fields::new(),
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
            let shown = |n: usize| hidden.as_ref().is_none_or(|h| !h.contains(n));
            if *reversed {
                let mut end = count;
                while end > 0 {
                    let r = w.record_of(end - 1);
                    if shown(r.start) {
                        w.write_record(r.clone())?;
                    }
                    tick(count - r.start, count)?;
                    end = r.start;
                }
            } else {
                let mut start = 0;
                while start < count {
                    let r = w.record_of(start);
                    if shown(r.start) {
                        w.write_record(r.clone())?;
                    }
                    tick(r.end, count)?;
                    start = r.end.max(start + 1);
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
            // A row's stack trace lines selected with it, or alone, give
            // the row once.
            let mut last: Option<usize> = None;
            for (i, &line) in lines.iter().enumerate() {
                let r = w.record_of(line);
                if last.replace(r.start) != Some(r.start) {
                    w.write_record(r)?;
                }
                tick(i + 1, lines.len())?;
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

struct Writer<'a, W: Write> {
    log: &'a LogFile,
    parser: &'a Parser,
    columns: &'a [usize],
    hidden: Option<&'a LineSet>,
    out: RowWriter<W>,
    scratch: Scratch,
    fields: Fields,
    rows: usize,
}

impl<W: Write> Writer<'_, W> {
    fn splits(&mut self, n: usize) -> bool {
        let Some(head) = self.log.text_line_head(n, super::table::PARSE_LIMIT) else {
            return true;
        };
        let text = self.log.encoding().decode(&head);
        self.parser
            .fields_with(text.as_bytes(), &mut self.scratch, &mut self.fields)
    }

    /// The lines of the row that line `n` is in.
    fn record_of(&mut self, n: usize) -> Range<usize> {
        let count = self.log.line_count();
        let parser = self.parser;
        parser.record_of(n, count, |k| self.splits(k))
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
        let out: LineSet = [0usize].into_iter().collect();
        let mut table = Table {
            columns: vec![level, column(&p, "message")],
            rows: Rows::File {
                hidden: Some(Arc::new(out)),
                reversed: false,
            },
            hidden: Some(Arc::new([3usize].into_iter().collect())),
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
