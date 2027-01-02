//! Table mode's search, column filters, sort and fold (#53): which rows
//! the table shows, and in what order. klogg has no table mode
//! (klogg#510).
//!
//! The search, the filters and a column sort need a pass over the file
//! (`kloggr_core::format::rows`), run on a worker with progress and Stop.
//! Its result reaches the main view in two ways:
//! - the lines of the rows left out become **hidden lines**, with those of
//!   Hide Matching Lines (#10) and, folded, the stack trace lines;
//! - a sort gives the view its rows in order ([`RowOrder::Sorted`]).
//!
//! Newest first needs no pass ([`RowOrder::Reversed`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::Context;
use kloggr_core::format::filter::{ColumnFilter, FilterError, RowFilter};
use kloggr_core::format::rows::{self, Progress, Query, Sort, SortedRows, TableRows};
use kloggr_core::format::{Kind, Parser};
use kloggr_core::search::{HiddenLines, LineSet};
use kloggr_core::settings::{SavedFilter, SavedSort};

use crate::crawler::{Crawler, CrawlerEvent};
use crate::preferences::Preferences;
use crate::table::RowOrder;
use crate::{background, tr};

/// A tab's table rows.
#[derive(Default)]
pub(crate) struct TableRowsState {
    /// The last pass's rows; `None`: the file's rows, unfiltered.
    pub(crate) rows: Option<Arc<TableRows>>,
    /// With a sort, its rows as the view shows them, built on the pass's
    /// worker with its fold and hidden lines (a change to either runs a
    /// pass): 0.3 s for a million rows, too long for the UI thread.
    pub(crate) sorted: Option<Arc<SortedRows>>,
    /// The pass running, and how far it is.
    pub(crate) busy: Option<Progress>,
    /// The filters that can't be used, by parser column.
    pub(crate) errors: Vec<(usize, String)>,
    /// The query `rows` answer, to read on as the file grows.
    query: Option<(Arc<Parser>, Arc<Query>)>,
    /// What the rows shown answer: restored when a pass is stopped, so
    /// that the filter boxes, the sort and the next growth agree with the
    /// rows (#216 review).
    shown: Option<Shown>,
    /// The file grew during a pass: read on when it ends.
    grew: bool,
    cancel: Arc<AtomicBool>,
    generation: u64,
    /// The line count when no format was found: a growing file is tried
    /// again when it doubled.
    pub(crate) no_format_at: usize,
}

/// The sort, filters, fold and query of the rows shown.
#[derive(Clone)]
struct Shown {
    sort: Option<kloggr_core::settings::SavedSort>,
    filters: Vec<kloggr_core::settings::SavedFilter>,
    fold: bool,
    query: Option<(Arc<Parser>, Arc<Query>)>,
}

impl TableRowsState {
    /// Whether to look for a format again, the file having `lines` lines.
    pub(crate) fn detect_again(&self, lines: usize) -> bool {
        lines > self.no_format_at
            && (lines <= kloggr_core::format::DETECT_LINES || lines >= self.no_format_at * 2)
    }
}

/// The words of a filter error, translated.
pub(crate) fn filter_error(e: &FilterError) -> String {
    match e {
        FilterError::Regex(message) => crate::crawler::error_gist(message),
        FilterError::Number => tr!("Not a number").to_string(),
        FilterError::Time => tr!("Not a time").to_string(),
        FilterError::EmptyRange => tr!("The range ends before it starts").to_string(),
    }
}

/// The sort's limit from Options, within what it accepts.
fn sort_limit(cx: &gpui::App) -> usize {
    let limit = Preferences::get(cx).view.table_sort_limit;
    limit.clamp(*rows::SORT_LIMITS.start(), *rows::SORT_LIMITS.end())
}

/// The first time column: its header toggles newest first.
pub(crate) fn time_column(parser: &Parser) -> Option<usize> {
    parser.columns().iter().position(|c| c.kind == Kind::Time)
}

impl Crawler {
    /// The parser column named `name`.
    fn column_named(&self, name: &str, cx: &gpui::App) -> Option<usize> {
        let main = self.main.read(cx);
        let t = main.table()?;
        t.parser().columns().iter().position(|c| c.name == name)
    }

    /// The sort's column (parser column) and direction; `None` for the
    /// file's order or newest first.
    pub(crate) fn table_sort(&self, cx: &gpui::App) -> Option<(usize, bool)> {
        let sort = self.table.as_ref()?.sort.as_ref()?;
        let column = self.column_named(sort.column.as_deref()?, cx)?;
        Some((column, sort.descending))
    }

    /// Newest first (the time column's header).
    pub(crate) fn table_newest_first(&self) -> bool {
        self.table
            .as_ref()
            .and_then(|t| t.sort.as_ref())
            .is_some_and(|s| s.column.is_none())
    }

    /// A header click on parser column `column`: the time column toggles
    /// newest first; another sorts ascending, descending, then goes back to
    /// the file's order.
    pub(crate) fn table_header_clicked(&mut self, column: usize, cx: &mut Context<Self>) {
        let (name, is_time) = {
            let main = self.main.read(cx);
            let Some(t) = main.table() else { return };
            let Some(c) = t.parser().columns().get(column) else {
                return;
            };
            (c.name.clone(), time_column(t.parser()) == Some(column))
        };
        let current = self.table.as_ref().and_then(|t| t.sort.clone());
        let next = if is_time {
            match current {
                Some(SavedSort { column: None, .. }) => None,
                _ => Some(SavedSort {
                    column: None,
                    descending: true,
                }),
            }
        } else {
            match current {
                Some(SavedSort {
                    column: Some(c),
                    descending: false,
                }) if c == name => Some(SavedSort {
                    column: Some(name),
                    descending: true,
                }),
                Some(SavedSort {
                    column: Some(c),
                    descending: true,
                }) if c == name => None,
                _ => Some(SavedSort {
                    column: Some(name),
                    descending: false,
                }),
            }
        };
        self.set_table_sort(next, cx);
    }

    /// Sorts by a column (`Some` with a name), newest first (`Some` without
    /// one), or the file's order (`None`).
    pub(crate) fn set_table_sort(&mut self, sort: Option<SavedSort>, cx: &mut Context<Self>) {
        let Some(t) = self.table.as_mut() else { return };
        if t.sort == sort {
            return;
        }
        t.sort = sort;
        self.apply_rows(cx);
        cx.emit(CrawlerEvent::SessionChanged);
    }

    /// The filter text of parser column `column`.
    pub(crate) fn table_filter(&self, column: usize, cx: &gpui::App) -> String {
        let main = self.main.read(cx);
        let Some(name) = main
            .table()
            .and_then(|t| t.parser().columns().get(column))
            .map(|c| c.name.as_str())
        else {
            return String::new();
        };
        self.table
            .as_ref()
            .and_then(|t| t.filters.iter().find(|f| f.column == name))
            .map(|f| f.text.clone())
            .unwrap_or_default()
    }

    /// Sets the filter of parser column `column` (empty: none).
    pub(crate) fn set_table_filter(&mut self, column: usize, text: &str, cx: &mut Context<Self>) {
        let Some(name) = self
            .main
            .read(cx)
            .table()
            .and_then(|t| t.parser().columns().get(column))
            .map(|c| c.name.clone())
        else {
            return;
        };
        let Some(t) = self.table.as_mut() else { return };
        let text = text.trim();
        let before = t.filters.clone();
        t.filters.retain(|f| f.column != name);
        if !text.is_empty() {
            t.filters.push(SavedFilter {
                column: name,
                text: text.to_owned(),
            });
        }
        if t.filters != before {
            self.apply_rows(cx);
            cx.emit(CrawlerEvent::SessionChanged);
        }
    }

    /// Clear filters: every column filter goes (the search stays).
    pub(crate) fn clear_table_filters(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.table.as_mut() else { return };
        if t.filters.is_empty() {
            return;
        }
        t.filters.clear();
        self.apply_rows(cx);
        self.push_filter_texts(cx);
        cx.emit(CrawlerEvent::SessionChanged);
    }

    /// The filters that apply, by parser column (those with errors left
    /// out).
    pub(crate) fn table_filter_count(&self, cx: &gpui::App) -> usize {
        let errors = self.rows.errors.len();
        let count = self.table.as_ref().map_or(0, |t| {
            t.filters
                .iter()
                .filter(|f| self.column_named(&f.column, cx).is_some())
                .count()
        });
        count.saturating_sub(errors)
    }

    /// Fold: each row shows its first line only.
    pub(crate) fn set_table_fold(&mut self, fold: bool, cx: &mut Context<Self>) {
        let Some(t) = self.table.as_mut() else { return };
        if t.fold == fold {
            return;
        }
        t.fold = fold;
        self.apply_rows(cx);
        cx.emit(CrawlerEvent::SessionChanged);
    }

    /// Show Filter Row on or off.
    pub(crate) fn toggle_filter_row(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.table.as_mut() else { return };
        t.hide_filter_row = !t.hide_filter_row;
        self.push_marks(cx);
        cx.emit(CrawlerEvent::SessionChanged);
    }

    /// Puts the filters' texts in the view's filter boxes.
    pub(crate) fn push_filter_texts(&mut self, cx: &mut Context<Self>) {
        let texts: Vec<(usize, String)> = self.table.as_ref().map_or(Vec::new(), |t| {
            t.filters
                .iter()
                .filter_map(|f| Some((self.column_named(&f.column, cx)?, f.text.clone())))
                .collect()
        });
        self.main.update(cx, |v, cx| v.set_filter_texts(texts, cx));
    }

    /// What the header shows of the sort, filters and fold.
    pub(crate) fn push_marks(&mut self, cx: &mut Context<Self>) {
        let marks = {
            let main = self.main.read(cx);
            match (main.table(), &self.table) {
                (Some(t), Some(saved)) => crate::log_view::TableMarks {
                    sort: self.table_sort(cx),
                    newest: self.table_newest_first(),
                    time: time_column(t.parser()),
                    filtered: saved
                        .filters
                        .iter()
                        .filter_map(|f| self.column_named(&f.column, cx))
                        .filter(|k| !self.rows.errors.iter().any(|e| e.0 == *k))
                        .collect(),
                    errors: self.rows.errors.clone(),
                    fold: saved.fold,
                    can_fold: t.parser().joins_continuations(),
                    filter_row: !saved.hide_filter_row,
                },
                _ => Default::default(),
            }
        };
        self.main.update(cx, |v, cx| v.set_table_marks(marks, cx));
    }

    pub(crate) fn table_fold(&self) -> bool {
        self.table.as_ref().is_some_and(|t| t.fold)
    }

    /// The query the table asks for now; `None` outside table mode or
    /// without a format.
    fn table_query(&mut self, cx: &mut Context<Self>) -> Option<(Arc<Parser>, Query)> {
        let saved = self.table.clone()?;
        let parser = Arc::new(self.main.read(cx).table()?.parser().clone());
        self.rows.errors.clear();
        let mut filters = Vec::new();
        for f in &saved.filters {
            let Some(column) = parser.columns().iter().position(|c| c.name == f.column) else {
                continue;
            };
            match ColumnFilter::new(&parser, column, &f.text, self.options.match_case) {
                Ok(filter) => filters.push(filter),
                Err(e) => self.rows.errors.push((column, filter_error(&e))),
            }
        }
        let matches = self
            .last_pattern
            .is_some()
            .then(|| Arc::new(self.filter.read(cx).matches().clone()));
        let hidden = self
            .hide
            .lines
            .as_ref()
            .map(|h| Arc::new(h.lines().clone()));
        let sort = saved.sort.as_ref().and_then(|s| {
            let column = parser
                .columns()
                .iter()
                .position(|c| Some(&c.name) == s.column.as_ref())?;
            Some(Sort {
                column,
                descending: s.descending,
                limit: sort_limit(cx),
            })
        });
        Some((
            parser,
            Query {
                filter: RowFilter::new(filters),
                matches,
                hidden,
                sort,
            },
        ))
    }

    /// Options changed: a column sort finds its rows again when its limit
    /// did.
    pub(crate) fn sort_limit_changed(&mut self, cx: &mut Context<Self>) {
        let sorted = self.rows.query.as_ref().and_then(|(_, q)| q.sort);
        if sorted.is_some_and(|s| s.limit != sort_limit(cx)) {
            self.apply_rows(cx);
        }
    }

    /// Finds the table's rows again: the search, a filter, the sort, fold,
    /// the format or the file changed. The table keeps its rows until the
    /// pass ends.
    pub(crate) fn apply_rows(&mut self, cx: &mut Context<Self>) {
        self.rows.cancel.store(true, Ordering::Relaxed);
        self.rows.cancel = Arc::default();
        self.rows.generation += 1;
        self.rows.busy = None;
        self.rows.grew = false;
        // A search still running gives its matches when done.
        let searching = self.searching && !self.updating;
        let query = self.table_query(cx);
        self.push_marks(cx);
        let (Some((parser, query)), Some(log)) = (query, self.log.clone()) else {
            self.rows.rows = None;
            self.rows.sorted = None;
            self.rows.query = None;
            self.rows.shown = self.shown_now();
            self.push_rows(cx);
            return;
        };
        if searching {
            cx.notify();
            return;
        }
        if query.is_plain() && !self.table_fold() {
            self.rows.rows = None;
            self.rows.sorted = None;
            self.rows.query = None;
            self.rows.shown = self.shown_now();
            self.push_rows(cx);
            return;
        }
        let query = Arc::new(query);
        self.rows.query = Some((parser.clone(), query.clone()));
        self.run_rows(log, parser, query, None, cx);
    }

    /// The lines a pass may read (#216 review): the complete lines, the
    /// lines the search covered and those the hide pattern checked. Past
    /// them a row could be counted before its lines are known: a line
    /// still being written, matches or hidden lines not found yet.
    pub(crate) fn rows_cover(&self, log: &kloggr_core::file::LogFile) -> usize {
        let mut n = crate::follow::complete_lines(log);
        if self.last_pattern.is_some() {
            // A stopped search counts as covering what it set out to.
            let searched = self.searched.unwrap_or(self.search_covers).0;
            n = n.min(searched);
        }
        if self.hide.matcher.is_some() && self.hide.lines.is_some() {
            n = n.min(self.hide.applied_to);
        }
        n
    }

    /// Reads the lines added since the last pass (the file grew, or the
    /// search or the hide pattern covers more).
    pub(crate) fn grow_rows(&mut self, cx: &mut Context<Self>) {
        let (Some(rows), Some((parser, _)), Some(log)) = (
            self.rows.rows.clone(),
            self.rows.query.clone(),
            self.log.clone(),
        ) else {
            return;
        };
        if self.rows.busy.is_some() {
            self.rows.grew = true;
            return;
        }
        if self.rows_cover(&log) <= rows.line_count() {
            // The new lines wait, hidden, until the search or the hide
            // pattern covers them.
            if log.line_count() > rows.line_count() {
                self.push_rows(cx);
            }
            return;
        }
        // The search's new matches, the hide pattern's new lines.
        let Some((_, query)) = self.table_query(cx) else {
            return;
        };
        let query = Arc::new(query);
        self.rows.query = Some((parser.clone(), query.clone()));
        self.run_rows(log, parser, query, Some(rows), cx);
    }

    /// The file grew: the rows read on, unless a search reads the new lines
    /// first (it reads them on when it is done).
    pub(crate) fn table_grew(&mut self, cx: &mut Context<Self>) {
        let search_refreshes = self.last_pattern.is_some() && self.options.auto_refresh;
        if self.is_table_mode() && !search_refreshes {
            self.grow_rows(cx);
        }
    }

    /// The search is done: its matches filter the rows.
    pub(crate) fn table_search_done(&mut self, updated: bool, cx: &mut Context<Self>) {
        if !self.is_table_mode() {
            return;
        }
        if updated && self.rows.rows.is_some() {
            self.grow_rows(cx);
        } else {
            self.apply_rows(cx);
        }
    }

    fn run_rows(
        &mut self,
        log: Arc<kloggr_core::file::LogFile>,
        parser: Arc<Parser>,
        query: Arc<Query>,
        from: Option<Arc<TableRows>>,
        cx: &mut Context<Self>,
    ) {
        let cancel = self.rows.cancel.clone();
        let generation = self.rows.generation;
        let upto = self.rows_cover(&log);
        let fold = self.table_fold();
        let mut shown = self.shown_now();
        if let Some(shown) = &mut shown {
            shown.query = Some((parser.clone(), query.clone()));
        }
        self.rows.busy = Some(Progress {
            done: 0,
            total: upto.saturating_sub(from.as_ref().map_or(0, |r| r.line_count())),
        });
        let (tx, rx) = async_channel::unbounded();
        background::spawn_blocking(
            "kloggr-table",
            move || {
                let progress = |p| {
                    tx.send_blocking(Err(p)).ok();
                };
                let result = match from {
                    Some(rows) => {
                        let mut rows = Arc::unwrap_or_clone(rows);
                        rows.extend(&log, &parser, &query, upto, &cancel, progress)
                            .map(|()| rows)
                    }
                    None => TableRows::build(&log, &parser, &query, upto, &cancel, progress),
                };
                if let Ok(rows) = result {
                    let sorted = rows
                        .records()
                        .is_some()
                        .then(|| Arc::new(SortedRows::new(&rows, fold, query.hidden.clone())));
                    tx.send_blocking(Ok((rows, sorted))).ok();
                }
            },
            cx,
        );
        self._rows = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let done = event.is_ok();
                let gone = this
                    .update(cx, |c, cx| {
                        if c.rows.generation != generation {
                            return;
                        }
                        match event {
                            Err(p) => c.rows.busy = Some(p),
                            Ok((rows, sorted)) => {
                                c.rows.busy = None;
                                c.rows.rows = Some(Arc::new(rows));
                                c.rows.sorted = sorted;
                                c.rows.shown = shown.clone();
                                c.push_rows(cx);
                                if std::mem::take(&mut c.rows.grew) {
                                    c.grow_rows(cx);
                                }
                            }
                        }
                        cx.emit(CrawlerEvent::Status);
                        cx.notify();
                    })
                    .is_err();
                if gone || done {
                    break;
                }
            }
        }));
        cx.emit(CrawlerEvent::Status);
        cx.notify();
    }

    /// Stop: the pass ends; the table keeps the rows it had.
    pub(crate) fn stop_rows(&mut self, cx: &mut Context<Self>) -> bool {
        self.rows.cancel.store(true, Ordering::Relaxed);
        // A new flag, or every later pass would start stopped.
        self.rows.cancel = Arc::default();
        self.rows.generation += 1;
        self._rows = None;
        let stopped = self.rows.busy.take().is_some();
        if stopped {
            self.restore_shown(cx);
        }
        stopped
    }

    /// The sort, filters and fold now, for [`Shown`].
    fn shown_now(&self) -> Option<Shown> {
        let t = self.table.as_ref()?;
        Some(Shown {
            sort: t.sort.clone(),
            filters: t.filters.clone(),
            fold: t.fold,
            query: None,
        })
    }

    /// A pass was stopped: the sort, filters and query go back to those of
    /// the rows shown, or the rows go when none were shown.
    fn restore_shown(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.rows.shown.clone() else {
            self.rows.rows = None;
            self.rows.sorted = None;
            self.rows.query = None;
            self.push_rows(cx);
            return;
        };
        if let Some(t) = self.table.as_mut() {
            t.sort = shown.sort;
            t.filters = shown.filters;
            t.fold = shown.fold;
        }
        self.rows.query = shown.query;
        self.push_filter_texts(cx);
        self.push_marks(cx);
        self.push_rows(cx);
        cx.emit(CrawlerEvent::SessionChanged);
    }

    /// The main view's hidden lines: Hide Matching Lines' (#10) and, in
    /// table mode, the rows left out and the folded lines.
    pub(crate) fn main_hidden(&self, cx: &gpui::App) -> Option<Arc<HiddenLines>> {
        let user = self.hide.lines.clone();
        let Some(rows) = self.rows.rows.as_ref().filter(|_| self.is_table_mode()) else {
            return user;
        };
        // A sort gives its own rows.
        if rows.records().is_some() {
            return user;
        }
        let fold = self.table_fold();
        let lines = self.log.as_ref().map_or(0, |l| l.line_count());
        // Lines the pass hasn't read yet (past what the search and the hide
        // pattern cover, or still being written) wait, as rows unknown.
        let unread = rows.line_count() < lines;
        if rows.left_out().is_empty() && !(fold && !rows.continuations().is_empty()) && !unread {
            return user;
        }
        let mut set: LineSet = user.as_ref().map(|h| h.lines().clone()).unwrap_or_default();
        set.union_with(rows.left_out());
        if fold {
            set.union_with(rows.continuations());
        }
        if unread {
            set.insert_range(rows.line_count()..=lines - 1);
        }
        let _ = cx;
        Some(Arc::new(HiddenLines::new(set, lines)))
    }

    /// Gives the main view the table's rows: hidden lines, then the order.
    pub(crate) fn push_rows(&mut self, cx: &mut Context<Self>) {
        let hidden = self.main_hidden(cx);
        self.main.update(cx, |v, cx| v.set_hidden(hidden, cx));
        let order = self.table_order(cx);
        let folded = self
            .rows
            .rows
            .as_ref()
            .filter(|_| self.is_table_mode() && self.table_fold())
            .map(|r| Arc::new(r.continuations().clone()));
        self.main.update(cx, |v, cx| {
            v.set_order(order, cx);
            v.set_folded(folded, cx);
        });
        cx.emit(CrawlerEvent::Status);
        cx.notify();
    }

    pub(crate) fn table_order(&self, _cx: &gpui::App) -> Option<RowOrder> {
        if !self.is_table_mode() {
            return None;
        }
        let rows = self.rows.rows.as_ref();
        if let Some(sorted) = self.rows.sorted.clone().filter(|_| rows.is_some()) {
            return Some(RowOrder::Sorted(sorted));
        }
        self.table_newest_first().then(|| {
            // Folded, the stack trace lines are hidden: each row is a line.
            let known = rows.map(|r| Arc::new(r.continuations().clone()));
            RowOrder::Reversed(known)
        })
    }

    /// The strip's row of notes (#53): the pass's progress; how many rows
    /// are shown and the filters, with Clear Filters; the sort, with File
    /// Order; and the fold toggle.
    pub(crate) fn render_rows_note(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        use gpui::prelude::FluentBuilder as _;
        use gpui::{InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _};
        use gpui_component::button::{Button, ButtonVariants as _};
        use gpui_component::{ActiveTheme as _, Sizable as _};
        if !self.is_table_mode() {
            return None;
        }
        let muted = cx.theme().muted_foreground;
        let mut notes: Vec<gpui::AnyElement> = Vec::new();
        let text = |t: String| {
            gpui::div()
                .text_sm()
                .text_color(muted)
                .child(t)
                .into_any_element()
        };
        let link = |id: &'static str, label: gpui::SharedString| {
            Button::new(id).label(label).xsmall().link()
        };
        if let Some(p) = self.rows.busy {
            let percent = (p.done * 100).checked_div(p.total).unwrap_or(0);
            notes.push(text(
                tr!("Reading the rows… {percent} %", percent = percent).to_string(),
            ));
        }
        let rows = self.rows.rows.as_ref().filter(|_| self.rows.busy.is_none());
        let filters = self.table_filter_count(cx);
        let searched = self.last_pattern.is_some();
        if let Some(r) = rows.filter(|_| filters > 0 || searched) {
            notes.push(text(
                tr!(
                    "{count} of {total} rows",
                    count = group(r.kept()),
                    total = short(r.total())
                )
                .to_string(),
            ));
        }
        if filters > 0 {
            notes.push(text(if filters == 1 {
                tr!("1 filter").to_string()
            } else {
                tr!("{count} filters", count = filters).to_string()
            }));
            notes.push(
                link("table-clear-filters", tr!("Clear Filters"))
                    .on_click(cx.listener(|c, _, _, cx| c.clear_table_filters(cx)))
                    .into_any_element(),
            );
        }
        if let Some((column, descending)) = self.table_sort(cx) {
            let name = self.column_name(column, cx);
            let arrow = if descending { "↓" } else { "↑" };
            let top = rows.filter(|r| r.is_top());
            notes.push(text(match top {
                Some(r) => tr!(
                    "Top {count} of {total} rows by {column} {arrow}",
                    count = group(r.records().map_or(0, <[_]>::len)),
                    total = short(r.kept()),
                    column = name,
                    arrow = arrow
                )
                .to_string(),
                None => tr!("Sorted by {column} {arrow}", column = name, arrow = arrow).to_string(),
            }));
        } else if self.table_newest_first() {
            notes.push(text(tr!("Newest first").to_string()));
        }
        if self.table.as_ref().is_some_and(|t| t.sort.is_some()) {
            notes.push(
                link("table-file-order", tr!("File Order"))
                    .on_click(cx.listener(|c, _, _, cx| c.set_table_sort(None, cx)))
                    .into_any_element(),
            );
        }
        let can_fold = self
            .main
            .read(cx)
            .table()
            .is_some_and(|t| t.parser().joins_continuations());
        if notes.is_empty() && !can_fold {
            return None;
        }
        let fold = self.table_fold();
        // Dots between the notes.
        let mut row: Vec<gpui::AnyElement> = Vec::new();
        for (i, n) in notes.into_iter().enumerate() {
            if i > 0 {
                row.push(text("·".into()));
            }
            row.push(n);
        }
        Some(
            gpui_component::h_flex()
                .id("table-rows-note")
                .debug_selector(|| "table-rows-note".into())
                .gap_1()
                .pl_1()
                .pr_2()
                .pb_0p5()
                .children(row)
                .child(gpui::div().flex_1())
                .when(can_fold, |d| {
                    d.child(
                        gpui_component::checkbox::Checkbox::new("table-fold")
                            .label(tr!("Fold stack traces"))
                            .small()
                            .checked(fold)
                            .on_click(cx.listener(|c, on: &bool, _, cx| c.set_table_fold(*on, cx))),
                    )
                })
                .into_any_element(),
        )
    }

    pub(crate) fn column_name(&self, column: usize, cx: &gpui::App) -> String {
        self.main
            .read(cx)
            .table()
            .and_then(|t| t.parser().columns().get(column))
            .map(|c| c.name.clone())
            .unwrap_or_default()
    }
}

/// A count with thousands separators, as the status bar writes them.
/// `n` for the strip: grouped below a million, else "10.8 M" (#216
/// review), so the notes stay short.
pub(crate) fn short(n: usize) -> String {
    if n < 1_000_000 {
        return group(n);
    }
    // Rounded down, so that 999,999,999 doesn't read as 1000.0 M.
    let tenths = n / 100_000;
    tr!(
        "{millions}.{tenth} M",
        millions = group(tenths / 10),
        tenth = tenths % 10
    )
    .to_string()
}

pub(crate) fn group(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
