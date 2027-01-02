//! Table mode (#53): the main view drawn as a table, its lines split into
//! columns by a format (`kloggr-core::format`).
//!
//! The formats and their column layouts are global and saved in
//! `formats.toml`; which format a file uses (or Auto) is kept per file in
//! the session. The view keeps a [`TableState`]: the format and the shown
//! columns with their widths.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, Global, actions};
use kloggr_core::file::LogFile;
use kloggr_core::format::table::{self, MAX_AUTO_WIDTH, MIN_WIDTH, TableColumn, TableRow};
use kloggr_core::format::{
    self, Continuation, Fields, Format, Formats, Layout, LayoutColumn, Parser, Scratch,
};

actions!(
    table,
    [
        /// View > Table Mode.
        ToggleTableMode,
        /// Tools > Table Columns….
        TableColumns,
        /// Tools > Table Formats….
        EditTableFormats
    ]
);

/// Ctrl+Shift+T for Table Mode (owner, 2027-01-02); klogg has none.
pub fn shortcuts() -> Vec<crate::shortcuts::Shortcut> {
    use crate::msg;
    use crate::shortcuts::Shortcut;
    vec![
        Shortcut::new(
            "mainwindow.table_mode",
            msg!("Toggle table mode"),
            None,
            &["secondary-shift-t"],
            ToggleTableMode,
        ),
        Shortcut::new(
            "mainwindow.table_columns",
            msg!("Table columns"),
            None,
            &[],
            TableColumns,
        ),
        Shortcut::new(
            "mainwindow.table_formats",
            msg!("Table formats"),
            None,
            &[],
            EditTableFormats,
        ),
    ]
}

/// The formats: the user's, the built-in ones, and the layouts of both.
pub struct TableFormats {
    formats: Formats,
    /// [`Formats::parsers`]: the user's usable formats, then the built-in.
    parsers: Arc<[Parser]>,
    config_dir: Option<PathBuf>,
}

impl Global for TableFormats {}

impl TableFormats {
    pub fn init(config_dir: Option<PathBuf>, cx: &mut App) {
        let formats = config_dir.as_deref().map(Formats::load).unwrap_or_default();
        cx.set_global(Self::with(formats, config_dir));
    }

    fn with(formats: Formats, config_dir: Option<PathBuf>) -> Self {
        let (parsers, errors) = formats.parsers();
        for e in errors {
            tracing::warn!("table format: {e}");
        }
        Self {
            formats,
            parsers: parsers.into(),
            config_dir,
        }
    }

    fn ensure(cx: &mut App) {
        if !cx.has_global::<Self>() {
            Self::init(None, cx);
        }
    }

    /// The saved formats and layouts.
    pub fn formats(cx: &mut App) -> Formats {
        Self::ensure(cx);
        cx.global::<Self>().formats.clone()
    }

    /// The usable formats, the user's first.
    pub fn parsers(cx: &mut App) -> Arc<[Parser]> {
        Self::ensure(cx);
        cx.global::<Self>().parsers.clone()
    }

    /// Changes the formats or layouts, saves them and redraws. Only a real
    /// change notifies the tabs: each rebuilds its table then.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut Formats)) {
        Self::ensure(cx);
        let mut formats = cx.global::<Self>().formats.clone();
        f(&mut formats);
        if formats == cx.global::<Self>().formats {
            return;
        }
        let this = cx.global_mut::<Self>();
        let dir = this.config_dir.take();
        *this = Self::with(formats, dir);
        if let Some(dir) = &this.config_dir
            && let Err(e) = this.formats.save(dir)
        {
            tracing::warn!("cannot save table formats: {e}");
        }
        cx.refresh_windows();
    }

    /// The layout kept for format `id`.
    pub fn layout(cx: &mut App, id: &str) -> Option<Layout> {
        Self::ensure(cx);
        cx.global::<Self>().formats.layout(id).cloned()
    }
}

/// The lines used to pick a format and to fit the columns: the file's
/// first lines and some from its middle, as shown.
/// Each line's start only, read as such ([`LogFile::text_line_head`]): a
/// file of 10 MB lines costs 400 × 64 KiB at most, ANSI sequences
/// included.
pub fn sample(log: &LogFile) -> Vec<Vec<u8>> {
    format::detect_sample(log.line_count())
        .filter_map(|n| {
            log.text_line_head(n, table::PARSE_LIMIT)
                .map(|l| table::line_head(log.encoding(), &l).to_vec())
        })
        .collect()
}

/// The lines the Table Formats dialog previews (#53): the file's first
/// lines, decoded, each its start only as in [`sample`].
pub fn preview_lines(log: &LogFile) -> Vec<String> {
    (0..log.line_count().min(format::DETECT_LINES))
        .filter_map(|n| {
            log.text_line_head(n, table::PARSE_LIMIT).map(|l| {
                log.encoding()
                    .decode(table::line_head(log.encoding(), &l))
                    .into_owned()
            })
        })
        .collect()
}

/// The format for `log`: the one with id `id`, else (Auto, or a format
/// that is gone) the one matching its name, else the detected one.
/// `lines` is the file's [`sample`].
pub fn choose(
    parsers: &[Parser],
    log: &LogFile,
    id: Option<&str>,
    lines: &[Vec<u8>],
) -> Option<usize> {
    if let Some(i) = id.and_then(|id| parsers.iter().position(|p| p.format().id == id)) {
        return Some(i);
    }
    let decoded: Vec<String> = lines
        .iter()
        .map(|l| log.encoding().decode(l).into_owned())
        .collect();
    let found = format::for_file(parsers, log.path(), decoded.iter().map(|l| l.as_bytes()))?;
    parsers.iter().position(|p| std::ptr::eq(p, found))
}

/// Table mode's rows in another order than the file's (#53).
#[derive(Clone, Debug)]
pub enum RowOrder {
    /// Sorted by a column: the rows kept, in order.
    Sorted(Arc<kloggr_core::format::rows::SortedRows>),
    /// Newest first: the file's rows backwards. The continuation lines,
    /// when a pass found them, else each line is split to know.
    Reversed(Option<Arc<kloggr_core::search::LineSet>>),
}

/// The format and columns of a view in table mode.
pub struct TableState {
    parsers: Arc<[Parser]>,
    index: usize,
    /// Each parser column: (column, hidden), in the order shown.
    order: Vec<(usize, bool)>,
    /// Each parser column's width, and whether it was set by hand (kept in
    /// the layout) rather than fitted to the values.
    widths: Vec<(usize, bool)>,
    scratch: Scratch,
    fields: Fields,
    /// Whether the id of the format was chosen (not Auto).
    pub chosen: bool,
}

impl TableState {
    /// Table mode with `parsers[index]` on `log`, in `layout` (or the
    /// format's own), fitting the columns to `lines`, the file's
    /// [`sample`].
    pub fn new(
        parsers: Arc<[Parser]>,
        index: usize,
        layout: Option<&Layout>,
        log: &LogFile,
        lines: &[Vec<u8>],
    ) -> Self {
        let parser = &parsers[index];
        let applied = Layout::apply(layout, parser);
        let mut widths: Vec<(usize, bool)> = parser
            .columns()
            .iter()
            .map(|c| {
                (
                    // Room for the sort and filter marks after the name.
                    (text_columns(&c.name) + 3).clamp(MIN_WIDTH, MAX_AUTO_WIDTH),
                    false,
                )
            })
            .collect();
        let mut fitted: Vec<usize> = widths.iter().map(|w| w.0).collect();
        let (mut scratch, mut fields) = (parser.scratch(), Vec::new());
        for line in lines {
            table::measure(
                log.encoding(),
                line,
                parser,
                &mut scratch,
                &mut fields,
                &mut fitted,
            );
        }
        for (k, w) in widths.iter_mut().enumerate() {
            w.0 = fitted[k];
        }
        for &(k, _, width) in &applied {
            if let Some(w) = width {
                widths[k] = (usize::from(w).max(MIN_WIDTH), true);
            }
        }
        Self {
            order: applied.iter().map(|&(k, hidden, _)| (k, hidden)).collect(),
            widths,
            scratch,
            fields,
            parsers,
            index,
            chosen: false,
        }
    }

    pub fn parser(&self) -> &Parser {
        &self.parsers[self.index]
    }

    pub fn format(&self) -> &Format {
        self.parser().format()
    }

    /// The column names, by parser column.
    pub fn names(&self) -> Vec<&str> {
        self.parser()
            .columns()
            .iter()
            .map(|c| c.name.as_str())
            .collect()
    }

    /// Each parser column, in order, with whether it is hidden.
    pub fn order(&self) -> &[(usize, bool)] {
        &self.order
    }

    /// The columns shown, in order.
    pub fn columns(&self) -> Vec<TableColumn> {
        self.order
            .iter()
            .filter(|(_, hidden)| !hidden)
            .map(|&(field, _)| TableColumn {
                field,
                width: self.widths[field].0,
            })
            .collect()
    }

    /// Lines that don't split are drawn from the first column (they
    /// belong to the row above), else in the last one.
    pub fn spanning(&self) -> bool {
        self.format().continuation == Continuation::RowAbove
    }

    /// Whether line `line` splits: it starts a row, unless its format
    /// gives lines that don't split rows of their own.
    pub fn splits(&self, log: &LogFile, line: usize) -> bool {
        if !self.parser().joins_continuations() {
            return true;
        }
        log.text_line_head(line, table::PARSE_LIMIT)
            .is_some_and(|l| self.parser().is_match(log.encoding().decode(&l).as_bytes()))
    }

    /// Line `bytes` (as shown) as a row.
    pub fn row(&mut self, log: &LogFile, bytes: &[u8], columns: &[TableColumn]) -> TableRow {
        let spanning = self.spanning();
        let parser = &self.parsers[self.index];
        TableRow::of(
            log.encoding(),
            bytes,
            parser,
            &mut self.scratch,
            &mut self.fields,
            columns,
            spanning,
        )
    }

    /// [`row`](Self::row) without the kept scratch space (for a click).
    pub fn row_once(&self, log: &LogFile, bytes: &[u8]) -> TableRow {
        let parser = self.parser();
        TableRow::of(
            log.encoding(),
            bytes,
            parser,
            &mut parser.scratch(),
            &mut Vec::new(),
            &self.columns(),
            self.spanning(),
        )
    }

    /// Widens fitted columns to a drawn line's values (up to
    /// [`MAX_AUTO_WIDTH`]). Returns whether a width changed.
    pub fn grow(&mut self, log: &LogFile, bytes: &[u8]) -> bool {
        let parser = &self.parsers[self.index];
        let mut fitted: Vec<usize> = self.widths.iter().map(|w| w.0).collect();
        if !table::measure(
            log.encoding(),
            bytes,
            parser,
            &mut self.scratch,
            &mut self.fields,
            &mut fitted,
        ) {
            return false;
        }
        let mut changed = false;
        for (w, f) in self.widths.iter_mut().zip(fitted) {
            if !w.1 && f > w.0 {
                w.0 = f;
                changed = true;
            }
        }
        changed
    }

    /// The same format built again (its layout or the formats changed):
    /// fitted columns keep the widths they grew to in `old`.
    pub fn keep_grown(&mut self, old: &TableState) {
        if self.format().id != old.format().id {
            return;
        }
        let names = |t: &TableState| -> Vec<String> {
            t.parser()
                .columns()
                .iter()
                .map(|c| c.name.clone())
                .collect()
        };
        let (new_names, old_names) = (names(self), names(old));
        for (k, w) in self.widths.iter_mut().enumerate() {
            if w.1 {
                continue;
            }
            if let Some(j) = old_names.iter().position(|n| *n == new_names[k])
                && let Some(&(was, false)) = old.widths.get(j)
            {
                w.0 = w.0.max(was);
            }
        }
    }

    /// Sets column `field`'s width by hand.
    pub fn set_width(&mut self, field: usize, width: usize) {
        if let Some(w) = self.widths.get_mut(field) {
            *w = (width.max(MIN_WIDTH), true);
        }
    }

    /// Fits column `field` to its values again (Fit Width): its width
    /// isn't kept in the layout any more.
    pub fn fit(&mut self, field: usize, log: &LogFile) {
        let parser = &self.parsers[self.index];
        let Some(name) = parser.columns().get(field).map(|c| c.name.clone()) else {
            return;
        };
        let mut fitted = vec![0; parser.columns().len()];
        fitted[field] = (text_columns(&name) + 3).clamp(MIN_WIDTH, MAX_AUTO_WIDTH);
        for line in sample(log) {
            table::measure(
                log.encoding(),
                &line,
                parser,
                &mut self.scratch,
                &mut self.fields,
                &mut fitted,
            );
        }
        self.widths[field] = (fitted[field].max(MIN_WIDTH), false);
    }

    /// Column `field`'s width if set by hand.
    pub fn manual_width(&self, field: usize) -> Option<usize> {
        self.widths.get(field).filter(|w| w.1).map(|w| w.0)
    }

    pub fn width(&self, field: usize) -> usize {
        self.widths.get(field).map_or(0, |w| w.0)
    }

    /// Shows or hides column `field`; the last shown column stays.
    pub fn set_hidden(&mut self, field: usize, hidden: bool) -> bool {
        let shown = self.order.iter().filter(|o| !o.1).count();
        if hidden && shown <= 1 {
            return false;
        }
        match self.order.iter_mut().find(|o| o.0 == field) {
            Some(o) if o.1 != hidden => {
                o.1 = hidden;
                true
            }
            _ => false,
        }
    }

    /// Moves shown column `field` to before shown column `before` (the end
    /// with `None`).
    pub fn move_column(&mut self, field: usize, before: Option<usize>) -> bool {
        if Some(field) == before {
            return false;
        }
        let Some(from) = self.order.iter().position(|o| o.0 == field) else {
            return false;
        };
        let item = self.order.remove(from);
        let to = before
            .and_then(|b| self.order.iter().position(|o| o.0 == b))
            .unwrap_or(self.order.len());
        self.order.insert(to, item);
        true
    }

    /// Sets the whole order (the Table Columns dialog).
    pub fn set_order(&mut self, order: Vec<(usize, bool)>) {
        if order.iter().any(|o| !o.1) {
            self.order = order;
        }
    }

    /// The layout to keep for the format.
    pub fn layout(&self) -> Layout {
        let names = self.names();
        Layout {
            format: self.format().id.clone(),
            columns: self
                .order
                .iter()
                .map(|&(k, hidden)| LayoutColumn {
                    name: names[k].to_owned(),
                    hidden,
                    width: self.widths[k]
                        .1
                        .then(|| u16::try_from(self.widths[k].0).unwrap_or(u16::MAX)),
                })
                .collect(),
        }
    }

    /// Whether the layout is the format's own (Reset has nothing to do).
    pub fn is_default_layout(&self) -> bool {
        let own = Layout::apply(None, self.parser());
        self.widths.iter().all(|w| !w.1)
            && own
                .iter()
                .map(|&(k, h, _)| (k, h))
                .eq(self.order.iter().copied())
    }

    /// The header text with the sort's ↑ or ↓ and a filter's ⏷ after the
    /// names, the names cut so that the marks show (#53).
    pub fn header_marked(
        &self,
        columns: &[TableColumn],
        marks: &crate::log_view::TableMarks,
    ) -> String {
        let names = self.names();
        let marked: Vec<String> = names
            .iter()
            .enumerate()
            .map(|(k, name)| {
                let mut mark = String::new();
                match marks.sort {
                    Some((c, false)) if c == k => mark.push('↑'),
                    Some((c, true)) if c == k => mark.push('↓'),
                    _ => {}
                }
                if marks.newest && marks.time == Some(k) {
                    mark.push('↓');
                }
                if marks.filtered.contains(&k) {
                    mark.push('⏷');
                }
                if mark.is_empty() {
                    return (*name).to_owned();
                }
                let width = columns
                    .iter()
                    .find(|c| c.field == k)
                    .map_or(usize::MAX, |c| c.width);
                let room = width.saturating_sub(text_columns(&mark) + 1);
                let mut cut: String = (*name).to_owned();
                while text_columns(&cut) > room && cut.pop().is_some() {}
                format!("{cut} {mark}")
            })
            .collect();
        let refs: Vec<&str> = marked.iter().map(String::as_str).collect();
        table::header_text(&refs, columns)
    }
}

fn text_columns(s: &str) -> usize {
    kloggr_core::text::columns(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(name: &str) -> (TableState, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!("kloggr-table-{}-{name}", std::process::id()));
        std::fs::write(
            &path,
            "2027-01-02 09:58:00.158 [main] INFO  c.e.Api - started\n\
             2027-01-02 09:58:00.392 [worker-1] ERROR c.e.Orders - failed\n",
        )
        .unwrap();
        let log = LogFile::open(&path).unwrap();
        let (parsers, _) = Formats::default().parsers();
        let parsers: Arc<[Parser]> = parsers.into();
        let i = choose(&parsers, &log, None, &sample(&log)).unwrap();
        (TableState::new(parsers, i, None, &log, &sample(&log)), path)
    }

    fn shown(t: &TableState) -> Vec<&str> {
        t.columns().iter().map(|c| t.names()[c.field]).collect()
    }

    /// A file of huge lines: picking the format, building the table and the
    /// preview read each line's start only, fast.
    #[test]
    fn huge_lines() {
        let path = std::env::temp_dir().join(format!("kloggr-table-{}-huge", std::process::id()));
        let mut text = String::new();
        for i in 0..3 {
            text.push_str(&format!(
                "2027-01-02 09:58:0{i}.158 [main] INFO  c.e.Api - "
            ));
            text.push_str(&"x".repeat(10 * 1024 * 1024));
            text.push('\n');
        }
        std::fs::write(&path, text).unwrap();
        let log = LogFile::open(&path).unwrap();
        let (parsers, _) = Formats::default().parsers();
        let parsers: Arc<[Parser]> = parsers.into();
        let start = std::time::Instant::now();
        let i = choose(&parsers, &log, None, &sample(&log)).unwrap();
        let t = TableState::new(parsers, i, None, &log, &sample(&log));
        let lines = preview_lines(&log);
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
        assert_eq!(t.format().id, "builtin:logback-log4j");
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| l.len() == table::PARSE_LIMIT), "cut");
        let _ = std::fs::remove_file(path);
    }

    /// Hiding, moving and widening columns make a layout that a new
    /// table reads back; the last shown column can't be hidden.
    #[test]
    fn columns_and_layout() {
        let (mut t, path) = state("columns");
        assert_eq!(t.format().id, "builtin:logback-log4j");
        assert!(t.is_default_layout());
        assert_eq!(shown(&t), ["time", "level", "logger", "message"]);
        // Widths fit the values: the time is 23 characters.
        assert_eq!(t.width(0), 23);
        assert!(t.set_hidden(1, false));
        assert!(t.move_column(4, Some(0)));
        t.set_width(2, 9);
        assert_eq!(shown(&t), ["message", "time", "thread", "level", "logger"]);
        assert!(!t.is_default_layout());
        let layout = t.layout();
        assert_eq!(layout.columns[3].width, Some(9));

        let log = LogFile::open(&path).unwrap();
        let again = TableState::new(
            t.parsers.clone(),
            t.index,
            Some(&layout),
            &log,
            &sample(&log),
        );
        assert_eq!(shown(&again), shown(&t));
        assert_eq!(again.manual_width(2), Some(9));

        for k in [0, 1, 2, 3] {
            assert!(t.set_hidden(k, true));
        }
        assert!(!t.set_hidden(4, true), "the last shown column stays");
        assert_eq!(shown(&t), ["message"]);
        std::fs::remove_file(&path).ok();
    }
}
