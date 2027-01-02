//! Quick find bar (klogg: `QuickFindWidget`, `QuickFindMux`, `QuickFind`).
//!
//! Finds occurrences of a pattern in the view that last had focus, the main
//! or the filtered one, starting from its selection. Typing searches
//! incrementally from where the search started; Enter, `n`, F3 or Ctrl+G go
//! to the next occurrence, with Shift to the previous one. Every occurrence
//! on screen is highlighted in both views. The find itself runs on a thread
//! (see [`kloggr_core::search::find`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Styled, Task, Window,
    actions, div,
};
use gpui_component::ActiveTheme;
use gpui_component::Sizable;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputState};
use kloggr_core::search::find::{self, Counts, Direction, Found, Rows};
use kloggr_core::search::{self, Matcher, Pattern};
use kloggr_core::{Cancelled, Position};

use crate::background;
use crate::crawler::{self, Crawler};
use crate::icons;
use crate::log_view::{self, LogView};
use crate::preferences::Preferences;
use crate::shortcuts::Shortcut;
use crate::{msg, tr};

actions!(
    quick_find,
    [
        Open,
        OpenForward,
        OpenBackward,
        FindNext,
        FindPrevious,
        FindSelectionNext,
        FindSelectionPrevious,
        Close,
    ]
);

/// klogg's defaults (`settings/src/shortcuts.cpp`).
pub fn shortcuts() -> Vec<Shortcut> {
    let view = Some(log_view::CONTEXT);
    let crawler = Some(crawler::CONTEXT);
    vec![
        Shortcut::new(
            "mainwindow.open_qf",
            msg!("Open quick find"),
            crawler,
            &["secondary-f"],
            Open,
        ),
        Shortcut::new(
            "logview.open_qf_forward",
            msg!("Quick find forward"),
            view,
            &["'"],
            OpenForward,
        ),
        Shortcut::new(
            "logview.open_qf_backward",
            msg!("Quick find backward"),
            view,
            &["\""],
            OpenBackward,
        ),
        // klogg: `QKeySequence::FindNext` (F3, Ctrl+G on Linux), and `n` in
        // the log views (`AbstractLogView::keyPressEvent`).
        Shortcut::new(
            "qf.find_next",
            msg!("Find next"),
            crawler,
            &["f3", "secondary-g"],
            FindNext,
        ),
        Shortcut::new(
            "qf.find_prev",
            msg!("Find previous"),
            crawler,
            &["shift-f3", "secondary-shift-g"],
            FindPrevious,
        ),
        Shortcut::new(
            "logview.qf_next",
            msg!("Find next (log view)"),
            view,
            &["n"],
            FindNext,
        ),
        Shortcut::new(
            "logview.qf_prev",
            msg!("Find previous (log view)"),
            view,
            &["shift-n"],
            FindPrevious,
        ),
        Shortcut::new(
            "logview.qf_selected_forward",
            msg!("Find selection forward"),
            view,
            &["*", "."],
            FindSelectionNext,
        ),
        Shortcut::new(
            "logview.qf_selected_backward",
            msg!("Find selection backward"),
            view,
            &["/", ","],
            FindSelectionPrevious,
        ),
    ]
}

#[cfg(test)]
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    crate::shortcuts::default_bindings(shortcuts())
}

/// Which view quick find works on (klogg: `QuickFindMux` selector).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    #[default]
    Main,
    Filtered,
}

/// An incremental search: typing restarts it from `origin`.
#[derive(Debug, Clone, Copy)]
struct Incremental {
    target: Target,
    origin: Position,
}

enum FindEvent {
    Progress(u8),
    Done(Result<Option<Found>, Cancelled>),
}

/// The occurrence count of the pattern in one view (issue #96).
struct Count {
    target: Target,
    /// The matcher counted, to tell a stale count.
    matcher: Arc<Matcher>,
    /// Counting stops at this many (Options > General > Quick find).
    limit: u64,
    /// `None` while counting.
    counts: Option<Arc<Counts>>,
    /// Percentage counted.
    progress: u8,
    cancel: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for Count {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct QuickFind {
    pub open: bool,
    pub input: Entity<InputState>,
    /// klogg's quick find ignores case only on request, and searches plain
    /// text unless configured otherwise.
    pub match_case: bool,
    pub regex: bool,
    pub info: String,
    pub error: bool,
    /// The pattern text the matcher was built from.
    text: String,
    direction: Direction,
    incremental: Option<Incremental>,
    matcher: Option<Arc<Matcher>>,
    /// Next/previous presses made while a find runs: done one after the
    /// other, as klogg waits for the running find.
    queued: Vec<Direction>,
    running: bool,
    cancel: Arc<AtomicBool>,
    task: Option<Task<()>>,
    count: Option<Count>,
    /// The last occurrence shown, and its position among all of them.
    found: Option<(Target, Found)>,
    position: Option<u64>,
    /// The last find reached the end with nothing found, or there's no
    /// occurrence at all: the input is marked.
    pub not_found: bool,
}

impl QuickFind {
    pub fn new(window: &mut Window, cx: &mut Context<Crawler>) -> Self {
        Self {
            open: false,
            input: cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Quick find"))),
            match_case: Preferences::get(cx).search.quickfind_match_case,
            regex: Preferences::get(cx).search.quickfind_regex,
            info: String::new(),
            error: false,
            text: String::new(),
            direction: Direction::Forward,
            incremental: None,
            matcher: None,
            queued: Vec::new(),
            running: false,
            cancel: Arc::default(),
            task: None,
            count: None,
            found: None,
            position: None,
            not_found: false,
        }
    }

    /// "3 of 1016", "3 of 10000+" past the limit, "3 of …" while counting,
    /// or "1016 found" before the first find; empty without a pattern.
    pub fn count_text(&self) -> String {
        let Some(count) = &self.count else {
            return String::new();
        };
        let limit = count.limit;
        match (&count.counts, self.position) {
            (Some(c), _) if c.total() == 0 => tr!("Not found").to_string(),
            (Some(c), Some(p)) if c.capped() && p <= limit => {
                tr!("{n} of {limit}+", n = p, limit = limit).to_string()
            }
            (Some(c), _) if c.capped() => tr!("{limit}+ of {limit}+", limit = limit).to_string(),
            (Some(c), Some(p)) => tr!("{n} of {total}", n = p, total = c.total()).to_string(),
            (Some(c), None) => tr!("{total} found", total = c.total()).to_string(),
            (None, Some(p)) => {
                tr!("{n} of … ({percent} %)", n = p, percent = count.progress).to_string()
            }
            (None, None) => tr!("Counting ({percent} %)", percent = count.progress).to_string(),
        }
    }

    /// Forgets the count and the last occurrence (the pattern changed).
    fn reset_count(&mut self) {
        self.count = None;
        self.found = None;
        self.position = None;
        self.not_found = false;
    }

    pub(crate) fn stop(&mut self) {
        self.queued.clear();
        self.running = false;
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        self.task = None;
    }
}

impl Drop for QuickFind {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// The rows quick find searches, owned for a worker.
enum TargetRows {
    All,
    Lines(search::LineSet),
    /// The main view without its hidden lines (#10).
    Shown(std::sync::Arc<search::HiddenLines>),
}

impl TargetRows {
    fn rows(&self) -> Rows<'_> {
        match self {
            TargetRows::All => Rows::All,
            TargetRows::Lines(set) => Rows::Lines(set),
            TargetRows::Shown(hidden) => Rows::Shown(hidden),
        }
    }
}

impl Crawler {
    pub(crate) fn target_view(&self, target: Target) -> &Entity<LogView> {
        match target {
            Target::Main => &self.main,
            Target::Filtered => &self.filtered,
        }
    }

    /// The position of the selection in the view that has (or last had)
    /// the focus, for the status line.
    pub(crate) fn position_status(&self, cx: &gpui::App) -> Option<String> {
        self.target_view(self.target).read(cx).position_status(cx)
    }

    /// Quick find works on the log view that has (or last had) the focus.
    pub(crate) fn update_target(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.filtered.focus_handle(cx).contains_focused(window, cx) {
            self.target = Target::Filtered;
        } else if self.main.focus_handle(cx).contains_focused(window, cx) {
            self.target = Target::Main;
        }
    }

    /// Shows the bar and focuses it (klogg: `displayQuickFindBar`).
    pub fn open_quick_find(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.update_target(window, cx);
        self.qf.open = true;
        self.qf.direction = direction;
        self.qf.incremental = None;
        let focus = self.qf.input.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Hides the bar and gives the focus back to the view. The pattern stays
    /// highlighted and `n` / `N` keep using it.
    pub fn close_quick_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.qf.open = false;
        self.qf.incremental = None;
        self.qf.stop();
        self.qf.info.clear();
        self.qf.reset_count();
        let focus = self.target_view(self.target).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    fn quick_find_pattern(&self, text: &str) -> Pattern {
        Pattern {
            text: text.to_owned(),
            case_sensitive: self.qf.match_case,
            exclude: false,
            boolean: false,
            plain_text: !self.qf.regex,
            without: String::new(),
        }
    }

    /// Rebuilds the matcher from the bar and highlights it in both views.
    fn update_quick_find_matcher(&mut self, cx: &mut Context<Self>) {
        let text = self.qf.input.read(cx).value().to_string();
        self.qf.text = text.clone();
        self.qf.error = false;
        self.qf.info.clear();
        self.qf.reset_count();
        self.qf.matcher = if text.is_empty() {
            None
        } else {
            match Matcher::new(&self.quick_find_pattern(&text)) {
                Ok(m) => Some(Arc::new(m)),
                Err(e) => {
                    self.qf.error = true;
                    self.qf.info = e.to_string();
                    None
                }
            }
        };
        let matcher = self.qf.matcher.clone();
        for view in [&self.main, &self.filtered] {
            view.update(cx, |v, cx| v.set_quick_find(matcher.clone(), cx));
        }
        if self.qf.open {
            self.ensure_count(self.target, cx);
        }
    }

    /// The rows of `target`, for a worker.
    fn target_rows(&self, target: Target, cx: &gpui::App) -> TargetRows {
        match target {
            // Without its hidden lines (#10).
            Target::Main => match &self.hide.lines {
                Some(hidden) => TargetRows::Shown(hidden.clone()),
                None => TargetRows::All,
            },
            Target::Filtered => TargetRows::Lines(self.filter.read(cx).rows().clone()),
        }
    }

    /// Counts the occurrences in `target` on a worker, unless its count is
    /// current or running (issue #96). Counted again when the view has
    /// other rows (the file grew, or another search).
    fn ensure_count(&mut self, target: Target, cx: &mut Context<Self>) {
        let (Some(log), Some(matcher)) = (self.log.clone(), self.qf.matcher.clone()) else {
            return;
        };
        let rows = self.target_rows(target, cx);
        let row_count = rows.rows().count(&log);
        let limit = Preferences::get(cx).search.quickfind_count_limit;
        if let Some(count) = &self.qf.count
            && count.target == target
            && count.limit == limit
            && Arc::ptr_eq(&count.matcher, &matcher)
            && count
                .counts
                .as_ref()
                .is_none_or(|c| c.capped() || c.rows() == row_count)
        {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = async_channel::unbounded();
        background::spawn_blocking(
            "kloggr-quick-find-count",
            {
                let (matcher, cancel) = (matcher.clone(), cancel.clone());
                move || {
                    let rows = rows.rows();
                    let result = find::count(&log, rows, &matcher, limit, &cancel, |p| {
                        tx.send_blocking(Err(p)).ok();
                    });
                    if let Ok(counts) = result {
                        tx.send_blocking(Ok(counts)).ok();
                    }
                }
            },
            cx,
        );
        let task = cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let alive = this.update(cx, |this, cx| {
                    let Some(count) = &mut this.qf.count else {
                        return;
                    };
                    match event {
                        Err(progress) => count.progress = progress,
                        Ok(counts) => {
                            count.counts = Some(Arc::new(counts));
                            this.update_position(cx);
                        }
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        self.qf.position = None;
        self.qf.count = Some(Count {
            target,
            matcher,
            limit,
            counts: None,
            progress: 0,
            cancel,
            _task: task,
        });
    }

    /// The position of the last occurrence shown, once its view is counted.
    fn update_position(&mut self, cx: &mut Context<Self>) {
        self.qf.position = None;
        let (Some(log), Some(count), Some((target, found))) =
            (self.log.clone(), &self.qf.count, &self.qf.found)
        else {
            return;
        };
        let Some(counts) = count.counts.clone().filter(|_| count.target == *target) else {
            return;
        };
        if counts.total() == 0 {
            self.qf.not_found = true;
        }
        let rows = self.target_rows(*target, cx);
        let rows = rows.rows();
        self.qf.position = counts.position(&log, rows, &count.matcher, found);
    }

    /// The pattern changed: search again from where typing started (klogg:
    /// `incrementallySearchForward`).
    pub(crate) fn quick_find_edited(&mut self, cx: &mut Context<Self>) {
        // The input also reports a change on Enter, with the same text.
        if *self.qf.input.read(cx).value() == *self.qf.text {
            return;
        }
        // klogg: `quickfind.incremental`; otherwise Enter searches.
        if !Preferences::get(cx).search.quickfind_incremental {
            self.update_quick_find_matcher(cx);
            cx.notify();
            return;
        }
        self.quick_find_options_changed(cx);
    }

    /// Rebuilds the pattern and searches again from where typing started.
    pub(crate) fn quick_find_options_changed(&mut self, cx: &mut Context<Self>) {
        self.update_quick_find_matcher(cx);
        if self.qf.matcher.is_none() {
            self.qf.stop();
            cx.notify();
            return;
        }
        let direction = self.qf.direction;
        let incremental = match self.qf.incremental {
            Some(incremental) => incremental,
            None => {
                let incremental = Incremental {
                    target: self.target,
                    origin: self
                        .target_view(self.target)
                        .read(cx)
                        .find_origin(direction),
                };
                self.qf.incremental = Some(incremental);
                incremental
            }
        };
        self.run_find(incremental.target, incremental.origin, direction, false, cx);
    }

    /// Next or previous occurrence from the selection of the active view.
    pub(crate) fn find_next(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.update_target(window, cx);
        if self.qf.matcher.is_none() {
            if !self.qf.open {
                self.open_quick_find(direction, window, cx);
            }
            return;
        }
        if self.qf.running {
            self.qf.queued.push(direction);
            return;
        }
        self.find_from_selection(direction, cx);
    }

    fn find_from_selection(&mut self, direction: Direction, cx: &mut Context<Self>) {
        // Confirming ends the incremental search: typing again starts from
        // the occurrence found now.
        self.qf.incremental = None;
        self.qf.direction = direction;
        let target = self.target;
        let origin = self.target_view(target).read(cx).find_origin(direction);
        self.run_find(target, origin, direction, false, cx);
    }

    /// Uses the selected text as the pattern (klogg: `*`, `.`, `/`, `,`).
    pub(crate) fn find_selection(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.update_target(window, cx);
        let Some(text) = self.target_view(self.target).read(cx).selected_portion(cx) else {
            return;
        };
        let text = if self.qf.regex {
            search::escape(&text)
        } else {
            text
        };
        self.qf
            .input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.update_quick_find_matcher(cx);
        self.find_next(direction, window, cx);
    }

    /// Finds from `origin`. `wrapped`: this is the second pass from the
    /// other end of the file, after the first found nothing (Options >
    /// Search > Wrap around; klogg issue #48, klogg stops at the end).
    fn run_find(
        &mut self,
        target: Target,
        origin: Position,
        direction: Direction,
        wrapped: bool,
        cx: &mut Context<Self>,
    ) {
        self.qf.stop();
        let (Some(log), Some(matcher)) = (self.log.clone(), self.qf.matcher.clone()) else {
            return;
        };
        let rows = self.target_rows(target, cx);
        let (tx, rx) = async_channel::unbounded();
        let cancel = self.qf.cancel.clone();
        self.qf.running = true;
        background::spawn_blocking(
            "kloggr-quick-find",
            move || {
                let rows = rows.rows();
                let result = find::find(&log, rows, &matcher, origin, direction, &cancel, |p| {
                    tx.send_blocking(FindEvent::Progress(p)).ok();
                });
                tx.send_blocking(FindEvent::Done(result)).ok();
            },
            cx,
        );
        self.qf.task = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let alive = this.update(cx, |this, cx| {
                    match event {
                        FindEvent::Progress(p) => {
                            this.qf.info =
                                tr!("Searching (position {percent} %)", percent = p).to_string();
                        }
                        FindEvent::Done(Ok(Some(found))) => {
                            this.qf.running = false;
                            this.qf.not_found = false;
                            this.qf.found = Some((target, found.clone()));
                            this.ensure_count(target, cx);
                            this.update_position(cx);
                            this.qf.info = if !wrapped {
                                String::new()
                            } else if direction == Direction::Forward {
                                tr!("Reached end of file, continued from the beginning.").into()
                            } else {
                                tr!("Reached beginning of file, continued from the end.").into()
                            };
                            this.target_view(target)
                                .clone()
                                .update(cx, |v, cx| v.show_found(&found, cx));
                            if !this.qf.queued.is_empty() {
                                let next = this.qf.queued.remove(0);
                                this.find_from_selection(next, cx);
                            }
                        }
                        FindEvent::Done(Ok(None))
                            if !wrapped && Preferences::get(cx).search.quickfind_wrap =>
                        {
                            // Again from the other end; this replaces (and
                            // ends) the task running this loop.
                            let origin = match direction {
                                Direction::Forward => Position { line: 0, col: 0 },
                                Direction::Backward => Position {
                                    line: usize::MAX,
                                    col: 0,
                                },
                            };
                            this.run_find(target, origin, direction, true, cx);
                        }
                        FindEvent::Done(Ok(None)) => {
                            this.qf.running = false;
                            this.qf.queued.clear();
                            this.qf.not_found = true;
                            this.qf.info = match direction {
                                Direction::Forward => {
                                    tr!("Reached end of file, no occurrence found.")
                                }
                                Direction::Backward => {
                                    tr!("Reached beginning of file, no occurrence found.")
                                }
                            }
                            .into();
                        }
                        FindEvent::Done(Err(Cancelled)) => {}
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    pub(crate) fn render_quick_find(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (danger, muted_fg, border) = (theme.danger, theme.muted_foreground, theme.border);
        let qf = &self.qf;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_1()
            .py_1()
            .border_t_1()
            .border_color(border)
            .child(
                Button::new("qf-close")
                    .label("×")
                    .tooltip(tr!("Close (Esc)"))
                    .small()
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.close_quick_find(window, cx))),
            )
            // Marked when nothing is found (issue #96).
            .child(
                div()
                    .w_80()
                    .rounded_md()
                    .border_1()
                    .border_color(if qf.not_found || qf.error {
                        danger
                    } else {
                        gpui::transparent_black()
                    })
                    .child(Input::new(&qf.input).small()),
            )
            .child(
                icons::option_toggle(
                    "qf-match-case",
                    icons::KloggrIcon::MatchCase,
                    tr!("Match case"),
                    qf.match_case,
                    icons::Pressed::of(cx),
                )
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    this.qf.match_case = *on;
                    this.quick_find_options_changed(cx);
                })),
            )
            .child(
                icons::option_toggle(
                    "qf-regex",
                    icons::KloggrIcon::Regex,
                    tr!("Use regex"),
                    qf.regex,
                    icons::Pressed::of(cx),
                )
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    this.qf.regex = *on;
                    this.quick_find_options_changed(cx);
                })),
            )
            .child(
                Button::new("qf-prev")
                    .label(tr!("Previous"))
                    .tooltip(
                        match crate::shortcuts::keys_text(&["logview.qf_prev", "qf.find_prev"], cx)
                        {
                            Some(keys) => tr!("Shift+Enter, {keys}", keys = keys),
                            None => tr!("Shift+Enter"),
                        },
                    )
                    .small()
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.find_next(Direction::Backward, window, cx)
                    })),
            )
            .child(
                Button::new("qf-next")
                    .label(tr!("Next"))
                    .tooltip(
                        match crate::shortcuts::keys_text(&["logview.qf_next", "qf.find_next"], cx)
                        {
                            Some(keys) => tr!("Enter, {keys}", keys = keys),
                            None => tr!("Enter"),
                        },
                    )
                    .small()
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.find_next(Direction::Forward, window, cx)
                    })),
            )
            .child(
                div()
                    .px_2()
                    .text_sm()
                    .text_color(if qf.not_found { danger } else { muted_fg })
                    .child(qf.count_text()),
            )
            .child(
                div()
                    .px_2()
                    .text_sm()
                    .text_color(if qf.error { danger } else { muted_fg })
                    .child(qf.info.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crawler::SearchOptions;
    use gpui::{TestAppContext, VisualTestContext};
    use kloggr_core::{LogFile, Selection};
    use std::path::PathBuf;

    struct TempLog(PathBuf);

    impl Drop for TempLog {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// "line i" plus " ERROR x" on every 10th line, " error" on line 15.
    fn setup<'a>(
        cx: &'a mut TestAppContext,
        name: &str,
    ) -> (Entity<Crawler>, TempLog, &'a mut VisualTestContext) {
        let path = std::env::temp_dir().join(format!("kloggr-qf-{}-{name}", std::process::id()));
        let text: String = (0..100)
            .map(|i| match i {
                15 => format!("line {i} error\n"),
                i if i % 10 == 0 => format!("line {i} ERROR x\n"),
                _ => format!("line {i}\n"),
            })
            .collect();
        std::fs::write(&path, text).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.bind_keys(log_view::key_bindings());
            cx.bind_keys(crawler::key_bindings());
            cx.bind_keys(key_bindings());
        });
        let file = Arc::new(LogFile::open(&path).unwrap());
        let (crawler, cx) = cx.add_window_view(Crawler::new);
        crawler.update_in(cx, |c, window, cx| {
            c.set_log(Some(file), cx);
            let focus = c.main.focus_handle(cx);
            window.focus(&focus, cx);
        });
        cx.run_until_parked();
        (crawler, TempLog(path), cx)
    }

    fn main_selection(c: &Entity<Crawler>, cx: &mut VisualTestContext) -> Selection {
        c.read_with(cx, |c, cx| c.main.read(cx).selection().clone())
    }

    fn info(c: &Entity<Crawler>, cx: &mut VisualTestContext) -> String {
        c.read_with(cx, |c, _| c.qf.info.clone())
    }

    fn keys(cx: &mut VisualTestContext, keys: &str) {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn incremental_then_next_and_previous(cx: &mut TestAppContext) {
        let (c, _f, cx) = setup(cx, "incremental");
        keys(cx, "secondary-f");
        assert!(c.read_with(cx, |c, _| c.qf.open));
        // "line 0 ERROR x": ERROR at columns 7..12.
        keys(cx, "E R");
        assert_eq!(main_selection(&c, cx), Selection::portion(0, 7, 8));
        keys(cx, "R O R");
        assert_eq!(main_selection(&c, cx), Selection::portion(0, 7, 11));
        // Enter: next occurrence; Shift+Enter: previous.
        keys(cx, "enter");
        assert_eq!(main_selection(&c, cx), Selection::portion(10, 8, 12));
        keys(cx, "enter enter");
        assert_eq!(main_selection(&c, cx), Selection::portion(30, 8, 12));
        keys(cx, "shift-enter");
        assert_eq!(main_selection(&c, cx), Selection::portion(20, 8, 12));

        // Esc closes the bar, back in the view: n / N keep working.
        keys(cx, "escape");
        assert!(!c.read_with(cx, |c, _| c.qf.open));
        let focused = c.update_in(cx, |c, window, cx| {
            c.main.focus_handle(cx).is_focused(window)
        });
        assert!(focused);
        keys(cx, "n");
        assert_eq!(main_selection(&c, cx), Selection::portion(30, 8, 12));
        keys(cx, "shift-n shift-n");
        assert_eq!(main_selection(&c, cx), Selection::portion(10, 8, 12));
        keys(cx, "f3");
        assert_eq!(main_selection(&c, cx), Selection::portion(20, 8, 12));
    }

    /// The bar shows which occurrence is selected and how many there are,
    /// and marks a pattern that isn't found (#96).
    #[gpui::test]
    fn position_and_not_found(cx: &mut TestAppContext) {
        let (c, _f, cx) = setup(cx, "count");
        let count = |c: &Entity<Crawler>, cx: &mut VisualTestContext| {
            cx.run_until_parked();
            c.read_with(cx, |c, _| (c.qf.count_text(), c.qf.not_found))
        };
        // ERROR on lines 0, 10, …, 90.
        keys(cx, "secondary-f E R R O R");
        assert_eq!(count(&c, cx), ("1 of 10".to_owned(), false));
        keys(cx, "enter enter");
        assert_eq!(count(&c, cx), ("3 of 10".to_owned(), false));
        keys(cx, "shift-enter");
        assert_eq!(count(&c, cx), ("2 of 10".to_owned(), false));
        // Another pattern is counted again (forward from the top).
        keys(cx, "escape ctrl-home secondary-f");
        keys(
            cx,
            "backspace backspace backspace backspace backspace l i n e space 1 5",
        );
        assert_eq!(count(&c, cx), ("1 of 1".to_owned(), false));
        // Not there: marked.
        keys(cx, "x y z");
        assert_eq!(count(&c, cx), ("Not found".to_owned(), true));
        keys(cx, "backspace backspace backspace");
        assert_eq!(count(&c, cx), ("1 of 1".to_owned(), false));
        // Capped (Options > General > Quick find): "of 3+".
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.search.quickfind_count_limit = 3;
            Preferences::set(o, None, cx);
        });
        keys(cx, "escape ctrl-home secondary-f");
        keys(
            cx,
            "backspace backspace backspace backspace backspace backspace backspace",
        );
        keys(cx, "l i n e");
        // From the line after the selected first one: the second "line".
        assert_eq!(count(&c, cx), ("2 of 3+".to_owned(), false));
        keys(cx, "enter enter");
        assert_eq!(count(&c, cx), ("3+ of 3+".to_owned(), false));
    }

    #[gpui::test]
    fn end_of_file_and_case(cx: &mut TestAppContext) {
        let (c, _f, cx) = setup(cx, "eof");
        keys(cx, "ctrl-end secondary-f e r r o r");
        // Case-sensitive: "error" only on line 15, before the selection.
        assert_eq!(info(&c, cx), "Reached end of file, no occurrence found.");
        assert_eq!(main_selection(&c, cx), Selection::Line(99));
        keys(cx, "shift-enter");
        assert_eq!(main_selection(&c, cx), Selection::portion(15, 8, 12));
        keys(cx, "shift-enter");
        assert_eq!(
            info(&c, cx),
            "Reached beginning of file, no occurrence found."
        );

        // Ignoring case finds ERROR too.
        c.update(cx, |c, cx| {
            c.qf.match_case = false;
            c.quick_find_options_changed(cx);
        });
        cx.run_until_parked();
        // It runs again, backward as the last find, from line 15.
        assert_eq!(main_selection(&c, cx), Selection::portion(10, 8, 12));
    }

    #[gpui::test]
    fn wrap_around(cx: &mut TestAppContext) {
        let (c, _f, cx) = setup(cx, "wrap");
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.search.quickfind_wrap = true;
            Preferences::set(o, None, cx);
        });
        // Nothing after the last line: on from the first one (klogg #48).
        keys(cx, "ctrl-end secondary-f E R R O R");
        assert_eq!(main_selection(&c, cx), Selection::portion(0, 7, 11));
        assert_eq!(
            info(&c, cx),
            "Reached end of file, continued from the beginning."
        );
        keys(cx, "enter");
        assert_eq!(main_selection(&c, cx), Selection::portion(10, 8, 12));
        assert_eq!(info(&c, cx), "");
        // Backward from the first occurrence: on from the end.
        keys(cx, "shift-enter shift-enter");
        assert_eq!(main_selection(&c, cx), Selection::portion(90, 8, 12));
        assert_eq!(
            info(&c, cx),
            "Reached beginning of file, continued from the end."
        );
        // A pattern found nowhere still says so, after one wrapped pass
        // (typing searches in the last direction, backward here).
        keys(
            cx,
            "backspace backspace backspace backspace backspace Z Z Z",
        );
        assert_eq!(
            info(&c, cx),
            "Reached beginning of file, no occurrence found."
        );
    }

    #[gpui::test]
    fn invalid_regex(cx: &mut TestAppContext) {
        let (c, _f, cx) = setup(cx, "regex");
        c.update(cx, |c, _| c.qf.regex = true);
        keys(cx, "secondary-f ( enter");
        let (error, info) = c.read_with(cx, |c, _| (c.qf.error, c.qf.info.clone()));
        assert!(error && info.contains("unclosed group"), "{info}");
        keys(cx, "backspace l i n e space 1 \\ d");
        assert_eq!(main_selection(&c, cx), Selection::portion(10, 0, 6));
        keys(cx, "enter");
        assert_eq!(main_selection(&c, cx), Selection::portion(11, 0, 6));
    }

    #[gpui::test]
    fn find_selection(cx: &mut TestAppContext) {
        let (c, _f, cx) = setup(cx, "selection");
        // Select "ERROR" on line 20, then * finds the next one.
        c.update(cx, |c, cx| {
            c.main.update(cx, |v, cx| {
                v.show_found(
                    &Found {
                        row: 20,
                        cols: 8..13,
                    },
                    cx,
                )
            })
        });
        keys(cx, "*");
        assert_eq!(main_selection(&c, cx), Selection::portion(30, 8, 12));
        assert_eq!(
            c.read_with(cx, |c, cx| c.qf.input.read(cx).value().to_string()),
            "ERROR"
        );
        keys(cx, "/ /");
        assert_eq!(main_selection(&c, cx), Selection::portion(10, 8, 12));
    }

    #[gpui::test]
    fn finds_in_the_filtered_view(cx: &mut TestAppContext) {
        let (c, _f, cx) = setup(cx, "filtered");
        c.update_in(cx, |c, window, cx| {
            c.set_search_text_for_test("ERROR", window, cx);
            c.start_search(window, cx);
        });
        cx.run_until_parked();
        let filtered_focus = c.read_with(cx, |c, cx| c.filtered.focus_handle(cx));
        cx.update(|window, cx| window.focus(&filtered_focus, cx));
        cx.run_until_parked();

        c.update(cx, |c, _| c.qf.match_case = false);
        keys(cx, "secondary-f x");
        // The search left row 0 selected, so the find starts at row 1
        // (line 10, "x" at column 14); the main view follows.
        let filtered = c.read_with(cx, |c, cx| c.filtered.read(cx).selection().clone());
        assert_eq!(filtered, Selection::portion(1, 14, 14));
        assert_eq!(main_selection(&c, cx), Selection::Line(10));
    }

    #[test]
    fn options_unchanged_by_quick_find() {
        // Quick find has its own options; the search bar's are separate.
        assert!(SearchOptions::default().regex);
    }
}
