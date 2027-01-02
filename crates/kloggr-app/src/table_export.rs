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

/// Selections longer than this many lines give no row count in the menu,
/// and aren't exported: Export Table covers them.
pub(crate) const MAX_SELECTED: usize = 1_000_000;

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
                Ok(Some(String::from_utf8_lossy(&out.buf).into_owned()))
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

impl Crawler {
    /// What an export of the table, or of its selected rows, writes, with
    /// the number of rows (view rows: lines when not folded), or `None`
    /// outside table mode.
    pub(crate) fn table_export(
        &self,
        selected: bool,
        target: Target,
        cx: &App,
    ) -> Option<(Export, usize)> {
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
        let user = self
            .hide
            .lines
            .as_ref()
            .map(|h| Arc::new(h.lines().clone()));
        let (rows, count) = if selected {
            let lines = main.selected_lines_up_to(MAX_SELECTED, cx)?;
            let count = lines.len();
            (Rows::Lines(lines), count)
        } else {
            let count = main.row_count(cx);
            let rows = match self.table_order(cx) {
                Some(RowOrder::Sorted(sorted)) => Rows::Sorted(sorted),
                order => Rows::File {
                    hidden: self.main_hidden(cx).map(|h| Arc::new(h.lines().clone())),
                    reversed: matches!(order, Some(RowOrder::Reversed(_))),
                },
            };
            (rows, count)
        };
        let export = Export {
            log,
            parser,
            table: Table {
                columns,
                rows,
                hidden: user,
            },
            target,
            formula_guard: Preferences::get(cx).view.table_formula_guard,
        };
        Some((export, count))
    }

    /// Export Table as CSV… / TSV…, or Export Selected Rows as CSV…: asks
    /// for the file, then writes it on a worker thread.
    pub(crate) fn export_table_file(
        &mut self,
        kind: Delimited,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(log) = self.log_arc() else {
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

    /// Writes the table to `target` (a file, or the clipboard after the
    /// size checks).
    pub(crate) fn export_table_to(
        &mut self,
        target: Target,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clipboard = matches!(target, Target::Clipboard);
        let Some((export, rows)) = self.table_export(selected, target, cx) else {
            return;
        };
        self.main.update(cx, |v, cx| {
            if clipboard {
                v.copy_table(export, rows, window, cx)
            } else {
                v.start_table_export(export, window, cx)
            }
        });
    }

    /// The selected table rows, for the menu's "(3 rows)": a row counts
    /// once with its stack trace lines. `None` when nothing is selected,
    /// or past [`MAX_SELECTED`] lines.
    pub(crate) fn selected_table_rows(&self, cx: &App) -> Option<usize> {
        let log = self.log_arc()?;
        let main = self.main_view().read(cx);
        let state = main.table()?;
        let lines = main.selected_lines_up_to(MAX_SELECTED, cx)?;
        let known = self.rows.rows.as_ref().map(|r| r.continuations());
        let mut rows = 0;
        let mut last = None;
        for &line in &lines {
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
        (rows > 0).then_some(rows)
    }
}
