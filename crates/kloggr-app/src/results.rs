//! Kept search results: tabs of the bottom pane (klogg: "Keep Results",
//! `tabbedFilteredView_`).
//!
//! With Keep Results checked, the next search opens a new tab with its own
//! matches, and the earlier results stay in theirs. The marks are the
//! file's: every tab shows the same ones (klogg keeps them per tab). The main view
//! shows the bullets of the current tab. Switching tabs stops the running
//! search (klogg: `changeFilteredView`). The tab bar is hidden while there is
//! one tab (klogg: `setTabBarAutoHide`).

use std::sync::Arc;

use gpui::{AppContext, Context, Entity, Focusable, Subscription, Window};
use kloggr_core::search::{FilteredLines, Matcher, Pattern};

use kloggr_core::settings::SavedSearch;

use crate::crawler::{Crawler, CrawlerEvent, SearchInfo, SearchOptions, results_title};

/// A results tab's pattern, as the session keeps it.
fn saved_search(p: &Pattern) -> SavedSearch {
    SavedSearch {
        text: p.text.clone(),
        without: p.without.clone(),
        match_case: p.case_sensitive,
        regex: !p.plain_text,
        inverse: p.exclude,
        boolean: p.boolean,
        within: Vec::new(),
    }
}

/// The pattern of a search kept in the session (without its `within`).
fn saved_pattern(search: &SavedSearch) -> Pattern {
    SearchOptions {
        match_case: search.match_case,
        regex: search.regex,
        inverse: search.inverse,
        boolean: search.boolean,
        auto_refresh: false,
    }
    .pattern(&search.text)
    .without(search.without.clone())
}
use crate::log_view::{LogView, LogViewEvent};
use crate::preferences::Preferences;
use crate::quick_find::Target;

/// One tab of search results.
pub(crate) struct Results {
    pub(crate) filter: Entity<FilteredLines>,
    pub(crate) view: Entity<LogView>,
    /// `Find "pattern"` once searched (klogg's tab text).
    pub(crate) title: String,
    /// The search state of the tab while another one is current.
    pattern: Option<Pattern>,
    /// What the tab searches within (`Crawler::within`), while another one
    /// is current.
    within: Vec<Pattern>,
    searched: Option<(usize, usize)>,
    info: SearchInfo,
    /// Restored from the session and not searched yet: its search runs when
    /// the tab is first shown (issue #63).
    unrun: bool,
    _subscriptions: Vec<Subscription>,
}

impl Results {
    pub(crate) fn new(
        filter: Entity<FilteredLines>,
        view: Entity<LogView>,
        window: &mut Window,
        cx: &mut Context<Crawler>,
    ) -> Self {
        let focus = view.focus_handle(cx);
        let subscriptions = vec![
            cx.subscribe_in(
                &view,
                window,
                |this, _, event: &LogViewEvent, window, cx| match event {
                    &LogViewEvent::LineSelected(line) => {
                        // klogg: `jumpToMatchingLine`, which also stops
                        // following; here only the main view stops
                        // tailing, and the file is still followed (#49).
                        this.current_line = line;
                        // A match on a hidden line shows it (#10).
                        this.unhide_line(line, cx);
                        this.main.update(cx, |v, cx| v.show_line_match(line, cx));
                    }
                    &LogViewEvent::FollowChanged(on) => this.view_follow_changed(on, cx),
                    LogViewEvent::ColorLabel(op, text) => this.color_label(*op, text, cx),
                    LogViewEvent::ColorLines(op, lines) => this.color_lines_op(*op, lines, cx),
                    LogViewEvent::FreezeChanged(_) => cx.emit(CrawlerEvent::FrozenChanged),
                    LogViewEvent::Search(op, text) => this.search_from_view(*op, text, window, cx),
                    &LogViewEvent::SearchLimit(op) => this.change_search_limits(op, cx),
                    LogViewEvent::SaveSplitterPosition => this.save_split(cx),
                    LogViewEvent::ExitView => this.exit_view(window, cx),
                    &LogViewEvent::HoverLine(line) => {
                        this.main.update(cx, |v, cx| v.flash_overview(line, cx))
                    }
                    // Only table mode copies a table.
                    LogViewEvent::Copying(_) => {}
                    &LogViewEvent::Saving(p) => {
                        this.saving = p;
                        cx.emit(CrawlerEvent::Status);
                    }
                    LogViewEvent::OpenFile(path) => cx.emit(CrawlerEvent::OpenFile(path.clone())),
                    &LogViewEvent::ClearBefore(line) => this.clear_before(line, cx),
                    LogViewEvent::ShowWholeFile => this.show_whole_file(cx),
                    LogViewEvent::AddNote { first, count, cols } => {
                        this.add_note(*first, *count, cols.clone(), window, cx)
                    }
                    LogViewEvent::NoteClicked(id) => this.select_note(id, cx),
                    LogViewEvent::EditNote(id) => this.edit_note(id, window, cx),
                    // The results views are never tables (#53).
                    LogViewEvent::TableChanged | LogViewEvent::Table(_) => {}
                },
            ),
            cx.observe(&filter, |_, _, cx| cx.notify()),
            cx.on_focus_in(&focus, window, |this, _, _| this.target = Target::Filtered),
        ];
        Self {
            filter,
            view,
            title: String::new(),
            pattern: None,
            within: Vec::new(),
            searched: None,
            info: SearchInfo::default(),
            unrun: false,
            _subscriptions: subscriptions,
        }
    }
}

impl Crawler {
    /// Opens a tab for the next search's results, with the current tab's
    /// visibility and frozen columns (klogg: `startNewSearch` with Keep
    /// Results checked).
    pub(crate) fn new_results(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let results = self.make_results(window, cx);
        self.results.push(results);
        self.show_results(self.results.len() - 1, window, cx);
    }

    /// A new results tab, not shown yet.
    fn make_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Results {
        let (visibility, marks) = {
            let f = self.filter.read(cx);
            (f.visibility(), f.marks().clone())
        };
        // Marks belong to the file, so every tab shows the same ones.
        let filter = cx.new(|_| {
            let mut f = FilteredLines::new();
            f.set_visibility(visibility);
            f.set_marks(&marks);
            f
        });
        let freeze = self.filtered.read(cx).freeze();
        let log = self.log.clone();
        let chosen: Option<Arc<[String]>> = self.highlighter_sets().map(Arc::from);
        let lines = Arc::new(self.color_lines.clone());
        let separators = self.separators.clone();
        let header = self.part_header().map(Into::into);
        let (notes, mode) = (self.notes.read(cx).spans(), crate::notes::mode(cx));
        let view = cx.new(|cx| {
            let mut v = LogView::filtered(cx);
            v.set_filter(filter.clone(), cx);
            v.set_log(log, cx);
            v.set_freeze(freeze, cx);
            v.set_highlighter_sets(chosen, cx);
            v.set_color_lines(lines, cx);
            v.set_separators(separators, cx);
            v.set_part_header(header, cx);
            v.set_notes(notes, mode, cx);
            v
        });
        Results::new(filter, view, window, cx)
    }

    /// The searches of the results tabs, for the session (issue #63): the
    /// tabs that have a pattern, and where the current tab is among them.
    pub(crate) fn saved_searches(&self) -> (Vec<SavedSearch>, usize) {
        let mut searches = Vec::new();
        let mut current = 0;
        for (i, r) in self.results.iter().enumerate() {
            let (pattern, within) = if i == self.current_results {
                current = searches.len();
                (self.last_pattern.as_ref(), &self.within)
            } else {
                (r.pattern.as_ref(), &r.within)
            };
            if let Some(p) = pattern {
                let mut search = saved_search(p);
                search.within = within.iter().map(saved_search).collect();
                searches.push(search);
            }
        }
        let current = current.min(searches.len().saturating_sub(1));
        (searches, current)
    }

    /// Once the file of a restored session is indexed: its search limits,
    /// and its results tabs with their patterns (issue #63). The current
    /// tab's search runs now and the others' when first shown, unless
    /// Options > General > Run the restored searches is off.
    pub(crate) fn restore_searches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.log.is_none() {
            return;
        }
        if let Some(limits) = self.pending_limits.take() {
            self.set_search_limits(limits, cx);
        }
        let Some((searches, current)) = self.pending_searches.take() else {
            return;
        };
        if searches.is_empty() {
            return;
        }
        for _ in 1..searches.len() {
            let results = self.make_results(window, cx);
            self.results.push(results);
        }
        for (i, search) in searches.into_iter().enumerate() {
            let pattern = saved_pattern(&search);
            let within: Vec<Pattern> = search.within.iter().map(saved_pattern).collect();
            let tab = &mut self.results[i];
            tab.title = results_title(
                &search.text,
                &search.without,
                within.last().map(|p| p.text.as_str()),
            );
            tab.unrun = true;
            if i == self.current_results {
                self.last_pattern = Some(pattern);
                self.within = within;
            } else {
                tab.pattern = Some(pattern);
                tab.within = within;
            }
        }
        // Puts the tab's pattern in the search bar, and runs it.
        self.show_results(current, window, cx);
    }

    /// Makes tab `index` current (klogg: `changeFilteredView`). Unlike klogg,
    /// the search bar gets the tab's pattern and options back (klogg issues
    /// #746, #781); a tab that hasn't searched yet leaves the bar alone.
    pub(crate) fn show_results(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.results.len() {
            return;
        }
        self.stop_search();
        // Only the current tab's marks can change (it is the one shown):
        // the next tab gets them.
        let marks = self.filter.read(cx).marks().clone();
        self.results[index].filter.update(cx, |f, cx| {
            f.set_marks(&marks);
            cx.notify();
        });
        let current = &mut self.results[self.current_results];
        // Only the tab shown has the hidden lines (#196).
        current.filter.update(cx, |f, _| f.set_hidden(None));
        let current = &mut self.results[self.current_results];
        current.pattern = self.last_pattern.take();
        current.within = std::mem::take(&mut self.within);
        current.searched = self.searched.take();
        current.info = std::mem::take(&mut self.info);

        self.current_results = index;
        let next = &mut self.results[index];
        self.last_pattern = next.pattern.take();
        self.within = std::mem::take(&mut next.within);
        self.within_lines = None;
        self.searched = next.searched.take();
        self.info = std::mem::take(&mut next.info);
        self.filter = next.filter.clone();
        self.filtered = next.view.clone();
        self.push_hidden_to_results(cx);
        if let Some(p) = &self.last_pattern {
            self.options.match_case = p.case_sensitive;
            self.options.regex = !p.plain_text;
            self.options.inverse = p.exclude;
            self.options.boolean = p.boolean;
            let text = p.text.clone();
            let without = p.without.clone();
            self.close_suggestions(cx);
            self.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
            // The tab's exclusion, shown if it had one.
            self.show_exclude |= !without.is_empty();
            if self.show_exclude {
                self.exclude_input
                    .update(cx, |input, cx| input.set_value(without, window, cx));
            }
        }

        let unrun = std::mem::take(&mut self.results[index].unrun);

        let filter = self.filter.clone();
        self.main.update(cx, |v, cx| v.set_filter(filter, cx));
        // The context lines are the search bar's, whichever tab is shown.
        self.apply_context(cx);
        // The tab may have missed appended data and option changes.
        if let Some(log) = self.log.clone() {
            self.filtered.update(cx, |v, cx| v.update_log(log, cx));
        }
        let limits = self.search_limits.clone();
        self.filtered
            .update(cx, |v, cx| v.set_search_limits(limits, cx));
        self.show_color_labels(cx);
        let highlight = self
            .last_pattern
            .as_ref()
            .filter(|p| !p.exclude)
            .and_then(|p| Matcher::new(p).ok())
            .map(Arc::new);
        self.set_search_highlight(highlight, cx);
        if unrun
            && Preferences::get(cx).general.run_restored_searches
            && let Some(pattern) = self.last_pattern.clone()
        {
            self.run(pattern, cx);
        }
        cx.notify();
    }

    /// Closes tab `index`; the last tab stays.
    pub(crate) fn close_results(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.results.len() < 2 || index >= self.results.len() {
            return;
        }
        if index == self.current_results {
            let next = if index + 1 < self.results.len() {
                index + 1
            } else {
                index - 1
            };
            self.show_results(next, window, cx);
        }
        self.results.remove(index);
        if self.current_results > index {
            self.current_results -= 1;
        }
        cx.notify();
    }

    /// Whether Search within results can run: the current tab has finished
    /// a search with matches (#20).
    pub(crate) fn can_search_within(&self, cx: &gpui::App) -> bool {
        self.log.is_some()
            && !self.is_searching()
            && self.last_pattern.is_some()
            && !self.filter.read(cx).matches().is_empty()
    }

    /// Search within results (#20, klogg issues #409, #574, #780): searches
    /// the current tab's matches for the text in the search box, in a new
    /// tab. Like `grep a | grep b`; the line numbers stay the file's. The new
    /// tab is a snapshot: it doesn't follow its parent or auto-refresh, and
    /// the session keeps the searches it amounts to, not a link to its parent.
    pub(crate) fn search_within_results(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        // No results in table mode (#53).
        if text.is_empty() || !self.can_search_within(cx) || self.is_table_mode() {
            return;
        }
        let Some(parent) = self.last_pattern.clone() else {
            return;
        };
        let mut within = self.within.clone();
        within.push(parent);
        let lines = self.filter.read(cx).matches().clone();
        self.keep_results = false;
        self.new_results(window, cx);
        self.within = within;
        self.within_lines = Some(lines);
        self.start_search(window, cx);
    }

    /// Drops the other tabs: their line numbers are wrong once the file is
    /// replaced, reloaded or another file is shown.
    pub(crate) fn drop_kept_results(&mut self) {
        let current = self.current_results;
        let mut i = 0;
        self.results.retain(|_| {
            i += 1;
            i - 1 == current
        });
        self.current_results = 0;
    }
}
