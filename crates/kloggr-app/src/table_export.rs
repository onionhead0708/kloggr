//! Table mode's Export (#53, PR 4): the table as CSV or TSV, to a file or
//! the clipboard, from the status bar's Export result ▾.
//!
//! What is written is what the table shows: its columns in their order,
//! and the rows the search and the filters keep, in the table's order
//! (sorted, newest first or the file's). Each row's stack trace lines go
//! into its last column, folded or not. The writing is
//! `kloggr_core::format::export`'s.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gpui::{App, Context, Window};
use kloggr_core::LogFile;
use kloggr_core::format::Parser;
use kloggr_core::format::delimited::Delimited;
use kloggr_core::format::export::{self, Rows, Table};

use crate::crawler::Crawler;
use crate::preferences::Preferences;
use crate::table::RowOrder;

/// Selections of more view rows than this show no row count in the menu
/// ("1,000+ rows"): counting maps each row to its line on the UI thread.
pub(crate) const COUNTED_ROWS: usize = 1_000;

/// Where an export goes.
#[derive(Clone, Debug)]
pub(crate) enum Target {
    File(PathBuf, Delimited),
    /// TSV, for a spreadsheet's Paste.
    Clipboard,
}

/// One export, ready to run on a worker thread.
#[derive(Clone)]
pub(crate) struct Export {
    pub log: Arc<LogFile>,
    pub parser: Parser,
    pub table: Table,
    pub target: Target,
    pub formula_guard: bool,
}

impl Export {
    /// Writes the export: the clipboard's text, or `None` for a file. A
    /// clipboard text past `max` bytes stops with
    /// [`io::ErrorKind::FileTooLarge`].
    pub fn run(
        &self,
        max: u64,
        cancel: &AtomicBool,
        progress: impl FnMut(u8),
    ) -> io::Result<Option<String>> {
        match &self.target {
            // CSV starts with a byte order mark, or Excel reads it in the
            // system's code page (the owner, 2027-01-02).
            Target::File(path, kind) => export::write_file(
                &self.log,
                &self.parser,
                &self.table,
                path,
                *kind,
                *kind == Delimited::Csv,
                self.formula_guard,
                cancel,
                progress,
            )
            .map(|_| None),
            Target::Clipboard => {
                let mut out = Capped {
                    buf: Vec::new(),
                    max: usize::try_from(max).unwrap_or(usize::MAX),
                };
                export::write(
                    &self.log,
                    &self.parser,
                    &self.table,
                    &mut out,
                    Delimited::Tsv,
                    false,
                    self.formula_guard,
                    cancel,
                    progress,
                )?;
                // The text is UTF-8 already: no second copy (#217 review).
                let text = String::from_utf8(out.buf)
                    .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
                Ok(Some(text))
            }
        }
    }
}

/// A buffer that refuses to grow past `max` bytes.
struct Capped {
    buf: Vec<u8>,
    max: usize,
}

impl Write for Capped {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.buf.len() + data.len() > self.max {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The name offered for an export of `source`: `app-table.csv`, or
/// `app-rows.tsv` for the selected rows.
pub(crate) fn file_name(source: &Path, selected: bool, kind: Delimited) -> String {
    let stem = source
        .file_stem()
        .map_or_else(|| "log".into(), |s| s.to_string_lossy().into_owned());
    let what = if selected { "rows" } else { "table" };
    let ext = match kind {
        Delimited::Csv => "csv",
        Delimited::Tsv => "tsv",
    };
    format!("{stem}-{what}.{ext}")
}

/// The menu's count of selected rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Selected {
    Rows(usize),
    /// More than [`COUNTED_ROWS`] view rows.
    Many,
}

impl Crawler {
    /// Whether the table can be exported: table mode with a format.
    pub(crate) fn table_exportable(&self, cx: &App) -> bool {
        self.log_arc().is_some() && self.main_view().read(cx).table().is_some()
    }

    /// What an export of the table, or of its selected rows, writes, or
    /// `None` outside table mode. Nothing is read here: the rows are
    /// mapped on the export's thread, with the view's order and hidden
    /// lines, shared.
    pub(crate) fn table_export(&self, selected: bool, target: Target, cx: &App) -> Option<Export> {
        let log = self.log_arc()?;
        let main = self.main_view().read(cx);
        let state = main.table()?;
        let parser = state.parser().clone();
        let columns: Vec<usize> = state
            .order()
            .iter()
            .filter(|(_, hidden)| !hidden)
            .map(|&(k, _)| k)
            .collect();
        let rows = if selected {
            let ranges = main.selected_row_ranges()?;
            let map = main.row_map(cx)?;
            Rows::Mapped {
                ranges,
                line_of: Arc::new(move |row| map.line_of(row)),
            }
        } else {
            match main.order() {
                Some(RowOrder::Sorted(sorted)) => Rows::Sorted(sorted.clone()),
                order => Rows::File {
                    hidden: main.hidden_lines(),
                    reversed: matches!(order, Some(RowOrder::Reversed(_))),
                },
            }
        };
        Some(Export {
            log,
            parser,
            table: Table {
                columns,
                rows,
                hidden: self.hide.lines.clone(),
                pass: self.rows.rows.clone(),
            },
            target,
            formula_guard: Preferences::get(cx).view.table_formula_guard,
        })
    }

    /// Export Table as CSV… / TSV…, or Export Selected Rows as CSV… /
    /// TSV…: asks for the file, then writes it on a worker thread.
    pub(crate) fn export_table_file(
        &mut self,
        kind: Delimited,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(log) = self.log_arc().filter(|_| self.table_exportable(cx)) else {
            return;
        };
        let dir = log
            .path()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let name = file_name(log.path(), selected, kind);
        let chosen = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            this.update_in(cx, |c, window, cx| {
                c.export_table_to(Target::File(path, kind), selected, window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Writes the table to `target`: a file, or the clipboard (asking past
    /// the copy limits' question size, refusing past their maximum).
    pub(crate) fn export_table_to(
        &mut self,
        target: Target,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(export) = self.table_export(selected, target, cx) else {
            return;
        };
        self.main
            .update(cx, |v, cx| v.start_table_export(export, window, cx));
    }

    /// The selected table rows, for the menu's "(3 rows)": a row counts
    /// once with its stack trace lines. `None` when nothing is selected;
    /// [`Selected::Many`] past [`COUNTED_ROWS`] view rows, so that the
    /// menu opens at once.
    pub(crate) fn selected_table_rows(&self, cx: &App) -> Option<Selected> {
        let log = self.log_arc()?;
        let main = self.main_view().read(cx);
        let state = main.table()?;
        let ranges = main.selected_row_ranges()?;
        let count: usize = ranges.iter().map(|r| r.end() + 1 - r.start()).sum();
        if count > COUNTED_ROWS {
            return Some(Selected::Many);
        }
        let map = main.row_map(cx)?;
        let known = self.rows.rows.as_ref().map(|r| r.continuations());
        let mut rows = 0;
        let mut last = None;
        for line in ranges.into_iter().flatten().filter_map(|r| map.line_of(r)) {
            let head = match known {
                Some(continuations) => !continuations.contains(line),
                None => state.splits(&log, line),
            };
            // A stack trace line right after its row's line is that row.
            if head || last.is_none_or(|l: usize| l + 1 != line) {
                rows += 1;
            }
            last = Some(line);
        }
        (rows > 0).then_some(Selected::Rows(rows))
    }
}
