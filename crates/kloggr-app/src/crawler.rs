//! One open file: main view, search bar and filtered view (klogg:
//! `CrawlerWidget`).
//!
//! The search runs on its own thread (the matching itself on rayon) and
//! streams matching lines into a shared [`FilteredLines`], which both views
//! observe: the filtered view shows its rows, the main view its bullets.
//! Selecting a line in the filtered view shows it in the main view.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Action, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement,
    Pixels, Render, StatefulInteractiveElement, Styled, Subscription, Task, Window, actions, div,
    px,
};
use gpui_component::button::{Button, ButtonVariants, DropdownButton};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu, PopupMenu};
use gpui_component::resizable::{ResizableState, h_resizable, resizable_panel, v_resizable};
use gpui_component::tab::{Tab, TabBar};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Disableable, Icon, IconName, Sizable};
use kloggr_core::search::{
    self, FilteredLines, LineSet, Matcher, Pattern, SearchProgress, Visibility,
};
use kloggr_core::settings::{ColoredLine, FileContext, FrozenView, SavedSearch, SearchLimits};
use kloggr_core::{Cancelled, Encoding, LogFile};

use crate::background;
use crate::follow::{self, Watch};
use crate::go_to_line::{self, GoToLine};
use crate::highlighters::Highlighters;
use crate::icons::{self, KloggrIcon, Lucide};
use crate::log_view::{
    self, LabelOp, LimitOp, LineOp, LogView, LogViewEvent, SearchOp, TableRequest,
};
use crate::preferences::Preferences;
use crate::quick_find::{self, QuickFind, Target};
use crate::results::Results;
use crate::saved_searches::{self, SavedSearches};
use crate::shortcuts::Shortcut;
use crate::{msg, tr};
use kloggr_core::highlight::{ColorLabels, ColorLines};
use kloggr_core::search::find::Direction;
use kloggr_core::searches::{self as compose, Mode, PredefinedFilter};

actions!(
    crawler,
    [
        FocusSearch,
        VisibilityForward,
        VisibilityBackward,
        ShowMarksAndMatches,
        ShowMarks,
        ShowMatches,
        ToggleMatchCase,
        ToggleRegex,
        ToggleInverse,
        ToggleBoolean,
        ToggleAutoRefresh,
        ToggleKeepResults,
        IncreaseTopView,
        DecreaseTopView,
        ToggleFreezeMain,
        ToggleFreezeFiltered,
        ClearSearchHistory,
        EditSearchHistory,
        SaveSearchAsFilter,
        SearchWithinResults,
        SearchAllFiles,
        EditPredefinedFilters,
    ]
);

/// Runs a search from the history (the search box's dropdown).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = crawler, no_json)]
pub struct UseSearch {
    pub text: String,
}

/// Checks or unchecks a predefined filter: the search becomes the checked
/// filters combined (klogg: `PredefinedFiltersComboBox::filterChanged`).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = crawler, no_json)]
pub struct TogglePredefinedFilter {
    pub index: usize,
}

/// The "All of" item of a group of predefined filters (#22): checks all its
/// filters, or unchecks them when they are all checked.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = crawler, no_json)]
pub struct TogglePredefinedFilterGroup {
    pub group: String,
}

pub(crate) const CONTEXT: &str = "Crawler";

/// Matches found in appended lines since the user last looked (#30).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NewMatches {
    /// The file line of the first one.
    pub first: usize,
    pub count: usize,
}

/// The names of [`Visibility`]'s entries, for the translation template.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const VISIBILITY_LABELS: [&str; 3] =
    [msg!("Marks and matches"), msg!("Marks"), msg!("Matches")];

/// klogg's defaults (`settings/src/shortcuts.cpp`). klogg's bare `1`–`7`
/// are Alt+1…Alt+7 here, so that digits in a view always type a line
/// number (`docs/decisions.md`).
pub fn shortcuts() -> Vec<Shortcut> {
    let view = Some(log_view::CONTEXT);
    let crawler = Some(CONTEXT);
    vec![
        Shortcut::new(
            "qf.focus_search",
            msg!("Set focus to search input"),
            crawler,
            &["secondary-s", "secondary-shift-f"],
            FocusSearch,
        ),
        Shortcut::new(
            "crawler.change_visibility_type",
            msg!("Next filtered view visibility"),
            view,
            &["v"],
            VisibilityForward,
        ),
        Shortcut::new(
            "crawler.change_visibility_type_backward",
            msg!("Previous filtered view visibility"),
            view,
            &["shift-v"],
            VisibilityBackward,
        ),
        Shortcut::new(
            "crawler.change_visibility_to_marks_and_matches",
            msg!("Show marks and matches"),
            view,
            &["alt-1"],
            ShowMarksAndMatches,
        ),
        Shortcut::new(
            "crawler.change_visibility_to_marks",
            msg!("Show marks"),
            view,
            &["alt-2"],
            ShowMarks,
        ),
        Shortcut::new(
            "crawler.change_visibility_to_matches",
            msg!("Show matches"),
            view,
            &["alt-3"],
            ShowMatches,
        ),
        Shortcut::new(
            "crawler.enable_case_matching",
            msg!("Toggle case matching"),
            view,
            &["alt-4"],
            ToggleMatchCase,
        ),
        Shortcut::new(
            "crawler.enable_regex",
            msg!("Toggle regular expressions"),
            view,
            &["alt-5"],
            ToggleRegex,
        ),
        Shortcut::new(
            "crawler.enable_inverse_matching",
            msg!("Toggle inverse matching"),
            view,
            &["alt-6"],
            ToggleInverse,
        ),
        Shortcut::new(
            "crawler.enable_regex_combining",
            msg!("Toggle boolean combining"),
            view,
            &["alt-7"],
            ToggleBoolean,
        ),
        // klogg's bare 8 and 9, as Alt+8 and Alt+9 like 1–7.
        Shortcut::new(
            "crawler.enable_auto_refresh",
            msg!("Toggle auto-refresh"),
            view,
            &["alt-8"],
            ToggleAutoRefresh,
        ),
        Shortcut::new(
            "crawler.enable_keep_results",
            msg!("Toggle keep search results"),
            view,
            &["alt-9"],
            ToggleKeepResults,
        ),
        Shortcut::new(
            "crawler.increase_top_view_size",
            msg!("Increase main view"),
            view,
            &["+", "shift-="],
            IncreaseTopView,
        ),
        Shortcut::new(
            "crawler.decrease_top_view_size",
            msg!("Decrease main view"),
            view,
            &["-"],
            DecreaseTopView,
        ),
        Shortcut::new(
            "crawler.search_within_results",
            msg!("Search within results"),
            crawler,
            &[],
            SearchWithinResults,
        ),
        // #10: Ctrl+H on macOS too, where Cmd+H hides the application.
        Shortcut::new(
            "crawler.toggle_hidden_lines",
            msg!("Toggle hidden lines"),
            crawler,
            &["ctrl-h"],
            crate::hide::ToggleHiddenLines,
        ),
        Shortcut::new(
            "crawler.hide_matching_lines",
            msg!("Hide matching lines"),
            crawler,
            &[],
            crate::hide::HideMatchingLines,
        ),
        Shortcut::new(
            "mainwindow.freeze_main",
            msg!("Freeze columns in main view"),
            crawler,
            &[],
            ToggleFreezeMain,
        ),
        Shortcut::new(
            "mainwindow.freeze_filtered",
            msg!("Freeze columns in filtered view"),
            crawler,
            &[],
            ToggleFreezeFiltered,
        ),
    ]
}

#[cfg(test)]
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    crate::shortcuts::default_bindings(shortcuts())
}

/// Search bar toggles; defaults as in klogg's configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchOptions {
    pub match_case: bool,
    pub regex: bool,
    pub inverse: bool,
    pub boolean: bool,
    /// Search the lines appended to the file (klogg: "Auto-refresh", off by
    /// default).
    pub auto_refresh: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            match_case: true,
            regex: true,
            inverse: false,
            boolean: false,
            auto_refresh: false,
        }
    }
}

impl SearchOptions {
    pub(crate) fn pattern(&self, text: &str) -> Pattern {
        Pattern {
            text: text.to_owned(),
            case_sensitive: self.match_case,
            exclude: self.inverse,
            boolean: self.boolean,
            plain_text: !self.regex,
            without: String::new(),
        }
    }
}

/// The search's state, in the status bar (klogg: `searchInfoLine_`, under
/// the search bar).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchInfo {
    /// One line.
    pub text: String,
    pub error: bool,
    /// The whole error message, for the tooltip: the regex crate's spans
    /// several lines, with a caret under the place (#147).
    pub detail: Option<String>,
}

/// The lines a search within results scans (#20): `known` if given, else
/// the lines in `range` that every search of `chain` matches, the first
/// over the file and each next one within the lines before it.
fn within_lines(
    log: &LogFile,
    known: Option<LineSet>,
    chain: &[Matcher],
    range: std::ops::Range<usize>,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<LineSet, Cancelled> {
    if let Some(lines) = known {
        return Ok(lines);
    }
    let Some((first, rest)) = chain.split_first() else {
        return Ok(LineSet::new());
    };
    let mut lines = search::search_all(log, first, range, cancel)?;
    for matcher in rest {
        let mut next = LineSet::new();
        search::search_lines(log, matcher, &lines, cancel, |_, found| {
            next.append_sorted(found)
        })?;
        lines = next;
    }
    Ok(lines)
}

/// The gist of an error message, on one line: the regex crate's last line
/// ("error: unclosed group").
pub(crate) fn error_gist(message: &str) -> String {
    let last = message
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or_default();
    last.strip_prefix("error: ").unwrap_or(last).to_owned()
}

enum SearchEvent {
    Batch(SearchProgress, Vec<usize>),
    /// The records of the matches of the last batch (#16).
    Records(Vec<std::ops::Range<usize>>),
    /// Matches left out on hidden lines (#10).
    Hidden(usize),
    Done(Result<(), Cancelled>),
}

/// Emitted for the workspace (klogg: `dataStatusChanged`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrawlerEvent {
    /// The file changed on disk and was reloaded: its tab shows it.
    NewData,
    /// An auto-refreshed search found matches in appended lines (#30;
    /// klogg: `newFilteredData`, the tab's red icon).
    NewMatches,
    /// The frozen columns of a view changed: remember them for the file.
    FrozenChanged,
    /// Indexing progress or follow mode changed: update the status line and
    /// the menus.
    Status,
    /// Open this file in a new tab: the selection written by Open
    /// selection in new tab (issue #69).
    OpenFile(std::path::PathBuf),
    /// Search in all open files (#11): run this tab's search in the others.
    SearchAllFiles(AllFilesSearch),
    /// A watch of the watch list with Notify matched new lines (#30).
    WatchNotify(WatchNotice),
    /// Something kept in the session changed (the hide pattern, #10).
    SessionChanged,
}

/// A desktop notification asked by the watch list (#30).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchNotice {
    /// The watch's index in the list.
    pub(crate) watch: usize,
    /// The last matching line, and its text.
    pub(crate) line: usize,
    pub(crate) text: String,
    /// Lines matched.
    pub(crate) count: usize,
}

/// The search that Search in all open files runs in each tab (#11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllFilesSearch {
    pub(crate) text: String,
    pub(crate) without: String,
    pub(crate) options: SearchOptions,
}

impl gpui::EventEmitter<CrawlerEvent> for Crawler {}

pub struct Crawler {
    /// The search box's width at the last paint: the recent searches
    /// menu is as wide (#199).
    search_box_width: Rc<Cell<Pixels>>,
    pub(crate) log: Option<Arc<LogFile>>,
    pub(crate) filter: Entity<FilteredLines>,
    pub(crate) main: Entity<LogView>,
    pub(crate) filtered: Entity<LogView>,
    pub(crate) qf: QuickFind,
    /// The view that last had focus: quick find works on it.
    pub(crate) target: Target,
    pub(crate) input: Entity<InputState>,
    /// The Exclude field: lines matching it are left out of the search
    /// (not in klogg; issue #18). Used only while shown.
    pub(crate) exclude_input: Entity<InputState>,
    pub(crate) show_exclude: bool,
    /// Lines shown before and after each match (like `grep -B`, `-A`; not
    /// in klogg, issue #14): start from the Options, changed here for the
    /// current search, not saved.
    pub(crate) context_before: Entity<InputState>,
    pub(crate) context_after: Entity<InputState>,
    pub(crate) context: (usize, usize),
    /// Whole records (#16): each match shows its whole record. The search
    /// bar's box, like the context fields (not per file).
    pub(crate) whole_records: bool,
    /// The record start and longest record shown last in this tab (#16).
    pub(crate) record_values: Option<crate::records_toggle::Chosen>,
    /// Where a press closed the records popup, and whether the toggle's
    /// click only closes it (#16).
    pub(crate) records_closed_at: Option<gpui::Point<gpui::Pixels>>,
    pub(crate) records_press_closes: bool,
    pub(crate) records_popup: Option<crate::records_toggle::RecordsPopup>,
    /// Hide matching lines (#10).
    pub(crate) hide: crate::hide::Hide,
    /// Table mode (#53): on, with the format chosen (`None`: off).
    pub(crate) table: Option<kloggr_core::settings::SavedTable>,
    pub(crate) _hide_subscription: Option<Subscription>,
    /// What the last search left out: the hide pattern, unless it searched
    /// hidden lines too.
    pub(crate) searched_skipping: Option<Arc<Matcher>>,
    /// Matches the last search left out on hidden lines.
    pub(crate) hidden_matches: usize,
    /// Earlier searches starting with what is typed, under the search box
    /// (klogg: the search box's `QCompleter`), and the one chosen with the
    /// arrow keys.
    pub(crate) suggestions: Vec<String>,
    suggested: Option<usize>,
    pub(crate) options: SearchOptions,
    pub(crate) info: SearchInfo,
    /// The pattern of the last search started, re-run when a file is opened.
    pub(crate) last_pattern: Option<Pattern>,
    /// Search within results (#20): the current tab searches only the
    /// lines all of these match, outermost first; empty for the whole file.
    /// A snapshot: auto-refresh doesn't add to it.
    pub(crate) within: Vec<Pattern>,
    /// The lines `within` amounts to, when already known: the parent tab's
    /// matches, for the first search of a new tab.
    pub(crate) within_lines: Option<LineSet>,
    /// Other files are open in the window: Search in all open files can
    /// run (#11; set by the workspace).
    pub(crate) other_files: bool,
    /// The watch list (#30 part 2): lines before this one have been
    /// checked, or were there when the file was opened.
    pub(crate) watched_to: usize,
    /// The file was replaced on disk (rotated): once indexed again, it is
    /// checked from its start.
    pub(crate) watch_rotated: bool,
    /// The tab's "Watch this file", saved in the session.
    pub(crate) watch_this_file: bool,
    /// Lines the watch list marked in this file, at most
    /// `watch_list::MAX_MARKS`.
    pub(crate) watch_marks: usize,
    /// The last match of the watch list, in the status bar until clicked.
    pub(crate) watch_message: Option<(String, usize)>,
    pub(crate) searching: bool,
    /// When the running search started, for the log.
    search_started: std::time::Instant,
    /// Line last selected in either view (klogg: `currentLineNumber_`), to
    /// keep the filtered view near it after a search or visibility change.
    pub(crate) current_line: usize,
    pub(crate) go_to: GoToLine,
    /// The file is followed (klogg: "Follow File"); each view tails while
    /// at the bottom (#49).
    pub(crate) following: bool,
    /// Separators under these file lines, sorted (#48); not saved.
    pub(crate) separators: Arc<[usize]>,
    pub(crate) watch: Watch,
    /// The file is being indexed again (View > Reload, or it was replaced).
    pub(crate) reindex: Option<follow::Reindex>,
    /// File lines searched (klogg: `searchStartLine_`, `searchEndLine_`);
    /// `usize::MAX`: to the end of the file, however long it grows.
    pub(crate) search_limits: std::ops::Range<usize>,
    /// Encoding chosen in the Encoding menu; `None`: the detected one.
    pub(crate) encoding: Option<Encoding>,
    /// Tabs of search results; `filter` and `filtered` are the current
    /// one's (klogg: Keep Results).
    pub(crate) results: Vec<Results>,
    pub(crate) current_results: usize,
    /// The next search opens a new results tab (klogg: Keep Results).
    pub(crate) keep_results: bool,
    /// Progress of a Save to file from either view.
    pub(crate) saving: Option<u8>,
    /// Copy Table's progress (#53), for the status line.
    pub(crate) copying: Option<u8>,
    /// Sizes of the main and filtered views.
    split: Entity<ResizableState>,
    /// Height of the filtered view until the split is first laid out.
    filtered_height: f32,
    /// Lines and bytes covered by the last finished search (`None`: none
    /// finished); with auto-refresh, what comes after is searched when the
    /// file grows.
    pub(crate) searched: Option<(usize, usize)>,
    /// Lines and bytes of the file snapshot the running search covers.
    pub(crate) search_covers: (usize, usize),
    /// The running search only adds the lines appended to the file.
    pub(crate) updating: bool,
    /// Matches an auto-refresh found since the user last looked (#30): the
    /// status bar's "● N new matches".
    pub(crate) new_matches: Option<NewMatches>,
    /// Marks from the session, set once the file is loaded (klogg:
    /// `savedMarkedLines_`).
    pending_marks: Vec<u64>,
    /// The session's results tabs and the current one, restored once the
    /// file is indexed (issue #63; `restore_searches`).
    pub(crate) pending_searches: Option<(Vec<SavedSearch>, usize)>,
    /// The session's search limits, set with the searches.
    pub(crate) pending_limits: Option<std::ops::Range<usize>>,
    /// Strings marked with a color label in this tab (klogg:
    /// `colorLabelsManager_`).
    pub(crate) color_labels: ColorLabels,
    /// Lines given a line colour (Color Lines, #42); saved in the session.
    pub(crate) color_lines: ColorLines,
    /// The highlighter sets chosen for this file in the Highlighters menus
    /// (#39); `None`: the default. Saved in the session.
    highlighter_sets: Option<Vec<String>>,
    /// The part of the file shown (#57, #61).
    pub(crate) part: crate::part::PartState,
    /// The file's notes and the notes panel (#56).
    pub(crate) notes: Entity<crate::notes::Notes>,
    notes_split: Entity<ResizableState>,
    cancel: Arc<AtomicBool>,
    _search: Option<Task<()>>,
    /// Table mode (#53): the rows the search, the filters and the sort
    /// give, and the pass finding them.
    pub(crate) rows: crate::table_rows::TableRowsState,
    pub(crate) _rows: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

/// A context lines box: its arrow and two digits.
const CONTEXT_BOX_WIDTH: f32 = 52.;
/// The recent searches menu's width before the search box is painted.
const HISTORY_MENU_WIDTH: f32 = 480.;
/// The narrowest the recent searches menu gets, however narrow the box.
const HISTORY_MENU_MIN_WIDTH: f32 = 240.;

impl Crawler {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|_| FilteredLines::new());
        let notes = cx.new(crate::notes::Notes::new);
        let main = cx.new(|cx| {
            let mut v = LogView::new(cx);
            v.set_filter(filter.clone(), cx);
            v
        });
        let filtered = cx.new(|cx| {
            let mut v = LogView::filtered(cx);
            v.set_filter(filter.clone(), cx);
            v
        });
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Search")));
        let exclude_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr!("Leave out the lines matching this"))
        });
        let defaults = {
            let search = &Preferences::get(cx).search;
            (search.context_before, search.context_after)
        };
        let mut context_input = |n: usize, hint: gpui::SharedString, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder(hint);
                if n > 0 {
                    s.set_value(n.to_string(), window, cx);
                }
                s
            })
        };
        // The arrows say which is which; "0" is what empty means.
        let context_before = context_input(defaults.0, "0".into(), cx);
        let context_after = context_input(defaults.1, "0".into(), cx);
        let qf = QuickFind::new(window, cx);
        let go_to = GoToLine::new(window, cx);
        let main_focus = main.focus_handle(cx);
        let results = Results::new(filter.clone(), filtered.clone(), window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                match event {
                    InputEvent::PressEnter { .. } => this.start_search(window, cx),
                    // Typed (the code's own changes send no event).
                    InputEvent::Change => this.update_suggestions(cx),
                    _ => {}
                }
            }),
            cx.on_blur(&input.focus_handle(cx), window, |this, _, cx| {
                this.close_suggestions(cx)
            }),
            cx.subscribe_in(
                &exclude_input,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.start_search(window, cx)
                    }
                },
            ),
            cx.subscribe_in(
                &context_before,
                window,
                |this, _, event: &InputEvent, window, cx| this.context_event(event, window, cx),
            ),
            cx.subscribe_in(
                &context_after,
                window,
                |this, _, event: &InputEvent, window, cx| this.context_event(event, window, cx),
            ),
            cx.subscribe_in(
                &main,
                window,
                |this, _, event: &LogViewEvent, window, cx| match event {
                    &LogViewEvent::LineSelected(line) => this.current_line = line,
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
                    &LogViewEvent::Saving(p) => {
                        this.saving = p;
                        cx.emit(CrawlerEvent::Status);
                    }
                    &LogViewEvent::Copying(p) => {
                        this.copying = p;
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
                    LogViewEvent::TableChanged => this.save_table_layout(cx),
                    &LogViewEvent::Table(request) => this.table_request(request, window, cx),
                },
            ),
            // Formats edited in Tools > Table Formats (#53), or a layout
            // changed in another tab.
            cx.observe_global::<crate::table::TableFormats>(|this, cx| this.apply_table(cx)),
            cx.subscribe(&notes, |this, _, event, cx| match event {
                crate::notes::NotesEvent::Changed => this.show_notes(cx),
                &crate::notes::NotesEvent::Reveal(line) => {
                    this.main.update(cx, |v, cx| v.show_line_match(line, cx))
                }
            }),
            // Color label styles may change in the highlighters dialog.
            cx.observe_global::<Highlighters>(|this, cx| this.show_color_labels(cx)),
            cx.observe_global::<Preferences>(|this, cx| {
                // View > Notes.
                this.show_notes(cx);
                let hide = Preferences::get(cx).view.ansi.strips();
                this.set_hide_ansi(hide, cx);
                // Options > File > File change monitoring.
                if this.log.is_some() && follow::watch_settings(cx) != this.watch.settings {
                    this.start_watching(cx);
                }
                // Options > View > Sort up to (#53).
                this.sort_limit_changed(cx);
            }),
            cx.on_focus_in(&main_focus, window, |this, _, _| this.target = Target::Main),
            cx.subscribe_in(
                &go_to.input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit_go_to_line(window, cx),
                    InputEvent::Change => this.go_to_line_edited(cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &qf.input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => this.quick_find_edited(cx),
                    InputEvent::PressEnter { shift, .. } => {
                        let direction = if *shift {
                            Direction::Backward
                        } else {
                            Direction::Forward
                        };
                        this.find_next(direction, window, cx);
                    }
                    _ => {}
                },
            ),
        ];
        Self {
            search_box_width: Rc::new(Cell::new(px(HISTORY_MENU_WIDTH))),
            log: None,
            filter,
            main,
            filtered,
            qf,
            target: Target::Main,
            input,
            exclude_input,
            show_exclude: false,
            context_before,
            context_after,
            context: defaults,
            whole_records: Preferences::get(cx).search.whole_records,
            record_values: None,
            records_closed_at: None,
            records_press_closes: false,
            records_popup: None,
            hide: Default::default(),
            table: None,
            _hide_subscription: None,
            searched_skipping: None,
            hidden_matches: 0,
            suggestions: Vec::new(),
            suggested: None,
            options: SearchOptions::default(),
            info: SearchInfo::default(),
            last_pattern: None,
            within: Vec::new(),
            within_lines: None,
            other_files: false,
            watched_to: 0,
            watch_rotated: false,
            watch_this_file: true,
            watch_marks: 0,
            watch_message: None,
            searching: false,
            search_started: std::time::Instant::now(),
            current_line: 0,
            go_to,
            following: false,
            separators: Arc::default(),
            watch: Watch::default(),
            reindex: None,
            encoding: None,
            results: vec![results],
            current_results: 0,
            keep_results: false,
            saving: None,
            copying: None,
            split: cx.new(|_| ResizableState::default()),
            notes,
            notes_split: cx.new(|_| ResizableState::default()),
            filtered_height: Preferences::get(cx).view.filtered_height,
            search_limits: 0..usize::MAX,
            searched: None,
            search_covers: (0, 0),
            updating: false,
            new_matches: None,
            pending_marks: Vec::new(),
            pending_searches: None,
            pending_limits: None,
            part: Default::default(),
            color_labels: ColorLabels::new(),
            color_lines: ColorLines::new(),
            highlighter_sets: None,
            cancel: Arc::default(),
            _search: None,
            rows: Default::default(),
            _rows: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows `log`, dropping the previous file's matches and marks. If a
    /// search was run before, it runs again on the new file.
    pub fn set_log(&mut self, log: Option<Arc<LogFile>>, cx: &mut Context<Self>) {
        self.stop_search();
        self.reindex = None;
        self.drop_kept_results();
        self.set_search_limits(0..usize::MAX, cx);
        self.filter.update(cx, |f, cx| {
            *f = FilteredLines::new();
            cx.notify();
        });
        self.log = log.clone();
        if let Some(log) = &self.log {
            // A part kept in the session that no longer matches: the marks
            // and colours were on its lines, and are dropped.
            let fits = self.part.pending.is_none_or(|p| {
                p.offset == log.index().origin() && log.start() != kloggr_core::Start::Whole
            });
            if !fits {
                self.pending_marks.clear();
                self.color_lines.clear();
            }
            self.part.first_snapshot(log);
        } else {
            self.part = Default::default();
        }
        self.apply_context(cx);
        self.current_line = 0;
        self.main.update(cx, |v, cx| v.set_log(log.clone(), cx));
        self.filtered.update(cx, |v, cx| v.set_log(log, cx));
        self.apply_hide(cx);
        self.set_separators(Arc::default(), cx);
        self.info = SearchInfo::default();
        self.searched = None;
        if let Some(log) = &self.log
            && !self.pending_marks.is_empty()
        {
            let marks = std::mem::take(&mut self.pending_marks);
            let count = log.line_count();
            self.filter.update(cx, |f, cx| {
                f.toggle_marks(marks.into_iter().map(|m| m as usize), count);
                cx.notify();
            });
        }
        // Colours restored from the session stay on the lines the file has.
        // The chosen highlighter sets stay too: a tab shows one file.
        if let Some(log) = &self.log
            && !self.color_lines.is_empty()
        {
            self.color_lines.truncate(log.line_count());
            self.show_color_lines(cx);
        }
        if let (Some(pattern), Some(_)) = (self.last_pattern.clone(), &self.log) {
            self.run(pattern, cx);
        }
        // The watch list only checks the lines added from now on.
        self.watched_to = self.log.as_deref().map_or(0, crate::follow::complete_lines);
        self.show_part_header(cx);
        self.update_notes(cx);
        self.start_watching(cx);
        // The encoding was chosen while the file was first indexed.
        if let Some(log) = &self.log
            && log.options().encoding != self.encoding
        {
            self.set_encoding(self.encoding, cx);
        }
        self.apply_table(cx);
        cx.notify();
    }

    /// Table mode is on (#53).
    pub(crate) fn is_table_mode(&self) -> bool {
        self.table.is_some()
    }

    /// View > Table Mode (#53).
    pub(crate) fn set_table_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.table.is_some() {
            return;
        }
        self.table = on.then(Default::default);
        self.apply_table(cx);
        // The search stays: in table mode it filters the rows (#53, the
        // owner's choice A), and the results view has it again after.
        cx.emit(CrawlerEvent::SessionChanged);
        cx.emit(CrawlerEvent::Status);
    }

    /// Format ▾: the format with this id, or Auto (`None`).
    pub(crate) fn set_table_format(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let Some(t) = self.table.as_mut() else { return };
        if t.format == id {
            return;
        }
        t.format = id;
        self.apply_table(cx);
        cx.emit(CrawlerEvent::SessionChanged);
    }

    /// The table's format, columns and widths, from the file and the saved
    /// formats (#53).
    pub(crate) fn apply_table(&mut self, cx: &mut Context<Self>) {
        // A format chosen in the session that is gone (deleted, or broken):
        // Auto, and the Format menu says so.
        if let Some(t) = self.table.as_mut()
            && let Some(id) = &t.format
        {
            let parsers = crate::table::TableFormats::parsers(cx);
            if !parsers.iter().any(|p| p.format().id == *id) {
                t.format = None;
            }
        }
        let state = match (&self.table, &self.log) {
            (Some(t), Some(log)) => {
                let parsers = crate::table::TableFormats::parsers(cx);
                // Sampled once, to choose the format and fit its columns.
                let lines = crate::table::sample(log);
                crate::table::choose(&parsers, log, t.format.as_deref(), &lines).map(|i| {
                    let id = parsers[i].format().id.clone();
                    let layout = crate::table::TableFormats::layout(cx, &id);
                    let mut state = crate::table::TableState::new(
                        parsers.clone(),
                        i,
                        layout.as_ref(),
                        log,
                        &lines,
                    );
                    state.chosen = t.format.as_deref() == Some(id.as_str());
                    state
                })
            }
            _ => None,
        };
        let found = state.is_some();
        self.main.update(cx, |v, cx| v.set_table(state, cx));
        self.rows.no_format_at = match (&self.table, &self.log) {
            (Some(_), Some(log)) if !found => log.line_count(),
            _ => 0,
        };
        // The rows for the format (the filters and sort name its columns).
        self.push_filter_texts(cx);
        self.apply_rows(cx);
        cx.notify();
    }

    /// Keeps the table's column layout for its format (#53).
    pub(crate) fn save_table_layout(&mut self, cx: &mut Context<Self>) {
        if let Some(layout) = self.main.read(cx).table_layout() {
            crate::table::TableFormats::update(cx, |f| f.set_layout(layout));
        }
    }

    /// Reset: the format's own columns (#53).
    pub(crate) fn reset_table_layout(&mut self, cx: &mut Context<Self>) {
        let id = self.main.read(cx).table().map(|t| t.format().id.clone());
        if let Some(id) = id {
            crate::table::TableFormats::update(cx, |f| f.reset_layout(&id));
        }
    }

    fn table_request(
        &mut self,
        request: TableRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The dialogs read this crawler: open them once this update ends.
        let this = cx.entity();
        match request {
            TableRequest::Columns => window.defer(cx, move |window, cx| {
                crate::table_dialogs::open_columns(this, window, cx)
            }),
            TableRequest::EditFormat => {
                let id = self.main.read(cx).table().map(|t| t.format().id.clone());
                window.defer(cx, move |window, cx| {
                    crate::table_dialogs::open_formats(id, Some(this), window, cx)
                })
            }
            TableRequest::ResetColumns => self.reset_table_layout(cx),
            TableRequest::Sort(column) => self.table_header_clicked(column, cx),
            TableRequest::SortBy(column, descending) => {
                let name = self.column_name(column, cx);
                self.set_table_sort(
                    Some(kloggr_core::settings::SavedSort {
                        column: Some(name),
                        descending,
                    }),
                    cx,
                );
            }
            TableRequest::FileOrder => self.set_table_sort(None, cx),
            TableRequest::NewestFirst => self.set_table_sort(
                Some(kloggr_core::settings::SavedSort {
                    column: None,
                    descending: true,
                }),
                cx,
            ),
            TableRequest::Values(column) => window.defer(cx, move |window, cx| {
                crate::table_dialogs::open_values(this, column, window, cx)
            }),
            TableRequest::Fold => {
                let fold = !self.table_fold();
                self.set_table_fold(fold, cx);
            }
            TableRequest::FilterRow => self.toggle_filter_row(cx),
            TableRequest::Filter(column) => {
                let text = self.main.read(cx).filter_text(column, cx);
                self.set_table_filter(column, &text, cx);
            }
            TableRequest::ClearFilters => self.clear_table_filters(cx),
        }
    }

    /// Set search start / end, Clear search limits (klogg:
    /// `setSearchLimits`). The next search covers only these lines. A start
    /// after the end (or an end before the start) drops the other limit.
    pub(crate) fn change_search_limits(&mut self, op: LimitOp, cx: &mut Context<Self>) {
        let mut limits = self.search_limits.clone();
        match op {
            LimitOp::Start(line) => {
                limits.start = line.unwrap_or(0);
                if limits.start >= limits.end {
                    limits.end = usize::MAX;
                }
            }
            LimitOp::End(line) => {
                limits.end = line.map_or(usize::MAX, |l| l + 1);
                if limits.start >= limits.end {
                    limits.start = 0;
                }
            }
            LimitOp::Clear => limits = 0..usize::MAX,
        }
        self.set_search_limits(limits, cx);
    }

    pub(crate) fn set_search_limits(
        &mut self,
        limits: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) {
        self.search_limits = limits;
        for view in [&self.main, &self.filtered] {
            let limits = self.search_limits.clone();
            view.update(cx, |v, cx| v.set_search_limits(limits, cx));
        }
        cx.notify();
    }

    /// Options > Hide ANSI colour sequences (klogg: `setPrefilter`): the
    /// lines are shown and searched without them; the search runs again.
    pub(crate) fn set_hide_ansi(&mut self, hide: bool, cx: &mut Context<Self>) {
        let Some(log) = self.log.clone() else { return };
        if log.options().hide_ansi == hide {
            return;
        }
        let log = Arc::new(log.with_hide_ansi(hide));
        self.log = Some(log.clone());
        for view in [&self.main, &self.filtered] {
            let log = log.clone();
            view.update(cx, |v, cx| v.update_log(log, cx));
        }
        if let Some(pattern) = self.last_pattern.clone() {
            self.run(pattern, cx);
        }
        cx.notify();
    }

    /// Height of the filtered view, in pixels.
    pub(crate) fn filtered_height(&self, cx: &gpui::App) -> f32 {
        self.split
            .read(cx)
            .sizes()
            .get(1)
            .map_or(self.filtered_height, |h| f32::from(*h))
    }

    /// `+` and `-` (klogg: `changeTopViewSize`): the main view grows or
    /// shrinks by 10 pixels per step.
    fn change_top_view_size(&mut self, steps: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&top) = self.split.read(cx).sizes().first() else {
            return;
        };
        self.split.update(cx, |s, cx| {
            s.resize_panel(0, top + px(10. * steps), window, cx)
        });
    }

    /// Space in a view (klogg: `exitView`): the other view gets the focus.
    pub(crate) fn exit_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Table mode has no other view (#53).
        if self.is_table_mode() {
            return;
        }
        let other = if self.filtered.focus_handle(cx).contains_focused(window, cx) {
            self.main.focus_handle(cx)
        } else {
            self.filtered.focus_handle(cx)
        };
        window.focus(&other, cx);
    }

    /// Save splitter position (klogg: `saveSplitterSizes`): new tabs get
    /// this filtered view height.
    pub(crate) fn save_split(&mut self, cx: &mut Context<Self>) {
        let mut options = Preferences::get(cx).clone();
        options.view.filtered_height = self.filtered_height(cx);
        Preferences::set(options, None, cx);
    }

    /// Encoding > … (klogg: `CrawlerWidget::setEncoding`). The file is
    /// decoded again; indexed again only if its lines are laid out
    /// differently (UTF-16), which drops the marks. The search runs again.
    pub(crate) fn set_encoding(&mut self, encoding: Option<Encoding>, cx: &mut Context<Self>) {
        self.encoding = encoding;
        cx.notify();
        let Some(log) = self.log.clone() else {
            // Applied once the file is indexed (`set_log`).
            cx.emit(CrawlerEvent::Status);
            return;
        };
        if self.reindex.is_some() {
            self.reindex(cx);
            return;
        }
        let Some(log) = log.with_encoding(encoding) else {
            self.reindex(cx);
            return;
        };
        let log = Arc::new(log);
        self.log = Some(log.clone());
        for view in [&self.main, &self.filtered] {
            let log = log.clone();
            view.update(cx, |v, cx| v.update_log(log, cx));
        }
        if let Some(pattern) = self.last_pattern.clone() {
            self.run(pattern, cx);
        }
        // The columns are measured on the text as decoded.
        self.apply_table(cx);
        cx.emit(CrawlerEvent::Status);
    }

    /// The per-file state saved in the session (klogg: `doGetViewContext`).
    pub fn context(&self, cx: &gpui::App) -> FileContext {
        let o = self.options;
        // Until the file is indexed, the session's state is still pending:
        // keep it, or saving the session then would lose it.
        let (searches, current_search) = match &self.pending_searches {
            Some(pending) => pending.clone(),
            None => self.saved_searches(),
        };
        let search_limits = self
            .pending_limits
            .clone()
            .unwrap_or(self.search_limits.clone());
        FileContext {
            match_case: o.match_case,
            regex: o.regex,
            inverse: o.inverse,
            boolean: o.boolean,
            auto_refresh: o.auto_refresh,
            follow: self.following,
            encoding: self.encoding.map(|e| e.name().to_owned()),
            filtered_height: Some(self.filtered_height(cx) as u32),
            searches,
            current_search,
            search_limits: (search_limits != (0..usize::MAX)).then(|| SearchLimits {
                start: search_limits.start as u64,
                end: (search_limits.end != usize::MAX).then_some(search_limits.end as u64),
            }),
            marks: if self.log.is_none() && !self.pending_marks.is_empty() {
                self.pending_marks.clone()
            } else {
                self.filter
                    .read(cx)
                    .marks()
                    .iter()
                    .map(|m| m as u64)
                    .collect()
            },
            highlighter_sets: self.highlighter_sets.clone(),
            color_lines: self
                .color_lines
                .to_pairs()
                .into_iter()
                .map(|(line, color)| ColoredLine { line, color })
                .collect(),
            part: self.saved_part(),
            watch_paused: !self.watch_this_file,
            hide: self.saved_hide(),
            table: self.table.clone(),
        }
    }

    /// Adds marks on file lines `marks` (a tab moved here on the same file,
    /// #66); lines already marked stay marked.
    pub(crate) fn add_marks(&mut self, marks: Vec<u64>, cx: &mut Context<Self>) {
        let Some(log) = self.log.clone() else {
            self.pending_marks.extend(marks);
            return;
        };
        let count = log.line_count();
        self.filter.update(cx, |f, cx| {
            let new: Vec<usize> = marks
                .into_iter()
                .map(|m| m as usize)
                .filter(|&m| !f.marks().contains(m))
                .collect();
            f.toggle_marks(new, count);
            cx.notify();
        });
    }

    /// Restores the per-file state of a session, before the file is loaded
    /// (klogg: `doSetViewContext`).
    pub fn set_context(&mut self, context: FileContext, cx: &mut Context<Self>) {
        self.options = SearchOptions {
            match_case: context.match_case,
            regex: context.regex,
            inverse: context.inverse,
            boolean: context.boolean,
            auto_refresh: context.auto_refresh,
        };
        self.pending_marks = context.marks;
        self.pending_searches = Some((context.searches, context.current_search));
        self.pending_limits = context
            .search_limits
            .map(|l| l.start as usize..l.end.map_or(usize::MAX, |e| e as usize));
        self.part.pending = context.part;
        self.encoding = context.encoding.as_deref().and_then(Encoding::for_label);
        if let Some(height) = context.filtered_height {
            self.filtered_height = height as f32;
        }
        self.set_follow(context.follow, cx);
        self.watch_this_file = !context.watch_paused;
        self.set_saved_hide(context.hide, cx);
        self.table = context.table;
        self.apply_table(cx);
        self.set_highlighter_sets(context.highlighter_sets, cx);
        self.color_lines =
            ColorLines::from_pairs(context.color_lines.iter().map(|c| (c.line, c.color)));
        self.show_color_lines(cx);
    }

    #[cfg(test)]
    pub fn log(&self) -> Option<&LogFile> {
        self.log.as_deref()
    }

    /// The file, to read on a worker.
    pub(crate) fn log_arc(&self) -> Option<Arc<LogFile>> {
        self.log.clone()
    }

    pub fn main_view(&self) -> &Entity<LogView> {
        &self.main
    }

    #[cfg(test)]
    pub fn filtered_view(&self) -> &Entity<LogView> {
        &self.filtered
    }

    #[cfg(test)]
    pub fn filter(&self) -> &Entity<FilteredLines> {
        &self.filter
    }

    /// The search's state, "259 matches found": shown in the status bar
    /// (#147).
    pub fn info(&self) -> &SearchInfo {
        &self.info
    }

    #[cfg(test)]
    pub fn options(&self) -> SearchOptions {
        self.options
    }

    pub fn is_searching(&self) -> bool {
        self.searching
    }

    /// Progress of a running reindex (View > Reload, or a replaced file).
    pub fn reindex_percent(&self) -> Option<u8> {
        self.reindex.as_ref().map(|r| r.percent)
    }

    pub fn is_following(&self) -> bool {
        self.following
    }

    #[cfg(test)]
    pub(crate) fn set_search_text_for_test(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input
            .update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
    }

    /// The search box and the quick find box.
    #[cfg(test)]
    pub(crate) fn inputs_for_test(&self) -> [Entity<InputState>; 2] {
        [self.input.clone(), self.qf.input.clone()]
    }

    #[cfg(test)]
    pub fn toggle_marks_for_test(&mut self, line: usize, cx: &mut Context<Self>) {
        self.filter
            .update(cx, |f, _| f.toggle_marks([line], usize::MAX));
    }

    pub fn set_search_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
    }

    /// Searches for the text in the search box (klogg: `startNewSearch`,
    /// `replaceCurrentSearch`).
    pub fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_suggestions(cx);
        let text = self.input.read(cx).value().to_string();
        if text.is_empty() {
            self.clear_search(cx);
            return;
        }
        // Table mode (#53): no results tabs.
        if std::mem::take(&mut self.keep_results) && self.log.is_some() && !self.is_table_mode() {
            self.new_results(window, cx);
        }
        let without = self.exclusion(cx);
        let parent = self.within.last().map(|p| p.text.clone());
        self.results[self.current_results].title =
            results_title(&text, &without, parent.as_deref());
        // klogg: `savedSearches_->addRecent`.
        SavedSearches::update(cx, |s| s.add_recent(&text));
        self.run(self.options.pattern(&text).without(without), cx);
        // Options > Search: the arrow keys then go through the results
        // (klogg issue #171; klogg keeps the focus in the search box).
        if Preferences::get(cx).search.focus_results && !self.is_table_mode() {
            let focus = self.filtered.focus_handle(cx);
            window.focus(&focus, cx);
        }
    }

    /// Search in all open files (#11, klogg issue #41): searches here as
    /// Search does, and asks the workspace to run the same search in the
    /// other tabs.
    pub(crate) fn search_all_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.search_text(cx);
        if text.is_empty() || !self.other_files || self.is_table_mode() {
            return;
        }
        let search = AllFilesSearch {
            text,
            without: self.exclusion(cx),
            options: self.options,
        };
        self.start_search(window, cx);
        cx.emit(CrawlerEvent::SearchAllFiles(search));
    }

    /// Runs the search of another tab's Search in all open files (#11): in
    /// a new results tab, or replacing this tab's search (and what it
    /// searched within, #20). A tab that hasn't searched yet uses its tab.
    pub(crate) fn run_all_files_search(
        &mut self,
        search: &AllFilesSearch,
        new_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A tab in table mode has no results to add to (#53).
        if self.is_table_mode() {
            return;
        }
        self.options = search.options;
        self.set_search_text(&search.text, window, cx);
        self.show_exclude = !search.without.is_empty();
        if self.show_exclude {
            let without = search.without.clone();
            self.exclude_input
                .update(cx, |input, cx| input.set_value(without, window, cx));
        }
        let searched = self.last_pattern.is_some() || !self.within.is_empty();
        if new_tab && searched {
            self.keep_results = true;
        } else {
            self.within.clear();
            self.within_lines = None;
        }
        self.start_search(window, cx);
    }

    fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.stop_search();
        self.last_pattern = None;
        self.filter.update(cx, |f, cx| {
            f.clear_matches();
            cx.notify();
        });
        self.filtered.update(cx, |v, cx| v.reset(cx));
        self.set_search_highlight(None, cx);
        self.info = SearchInfo::default();
        // Table mode (#53): the rows the search left out come back.
        if self.is_table_mode() {
            self.apply_rows(cx);
        }
        cx.notify();
    }

    /// Highlights the search pattern's matches in both views (klogg:
    /// `setSearchPattern`). Excluding patterns highlight nothing, as in
    /// klogg; boolean patterns highlight the sub-patterns that aren't under
    /// `not` (klogg highlights nothing for them).
    /// Frozen columns of the main and filtered views (klogg:
    /// `FrozenColumns::FileState`).
    pub fn frozen_columns(&self, cx: &gpui::App) -> (FrozenView, FrozenView) {
        (self.main.read(cx).freeze(), self.filtered.read(cx).freeze())
    }

    pub fn set_frozen_columns(
        &mut self,
        main: FrozenView,
        filtered: FrozenView,
        cx: &mut Context<Self>,
    ) {
        self.main.update(cx, |v, cx| v.set_freeze(main, cx));
        self.filtered.update(cx, |v, cx| v.set_freeze(filtered, cx));
    }

    /// View > Freeze columns in main / filtered view (klogg:
    /// `setMainFrozenColumns`, `setFilteredFrozenColumns`).
    fn toggle_freeze(&mut self, filtered: bool, cx: &mut Context<Self>) {
        let view = if filtered { &self.filtered } else { &self.main };
        view.update(cx, |v, cx| {
            let freeze = v.freeze();
            v.set_freeze(
                FrozenView {
                    enabled: !freeze.enabled,
                    ..freeze
                },
                cx,
            )
        });
        cx.emit(CrawlerEvent::FrozenChanged);
    }

    /// Applies a color label change from either view (klogg:
    /// `addColorLabelToSelection`, `clearColorLabels`), then shows the
    /// labels in both views (klogg: `updateColorLabels`).
    pub(crate) fn color_label(&mut self, op: LabelOp, text: &str, cx: &mut Context<Self>) {
        let labels = &mut self.color_labels;
        match op {
            LabelOp::Set(label) => labels.set(label, text),
            LabelOp::Remove => labels.remove(text),
            LabelOp::Next => {
                let cycle: Vec<bool> = Highlighters::color_label_styles(cx)
                    .iter()
                    .map(|s| s.cycle)
                    .collect();
                labels.set_next(text, &cycle)
            }
            LabelOp::ClearAll => labels.clear(),
        }
        self.show_color_labels(cx);
    }

    /// The main view and every results tab's view.
    fn all_views(&self) -> Vec<Entity<LogView>> {
        std::iter::once(self.main.clone())
            .chain(self.results.iter().map(|r| r.view.clone()))
            .collect()
    }

    /// The path of the file, once loaded.
    pub(crate) fn path(&self) -> Option<&std::path::Path> {
        self.log.as_deref().map(LogFile::path)
    }

    /// The sets chosen for this file in the Highlighters menus (#39).
    pub(crate) fn highlighter_sets(&self) -> Option<&[String]> {
        self.highlighter_sets.as_deref()
    }

    /// Chooses the file's sets; `None`: back to the default.
    pub(crate) fn set_highlighter_sets(
        &mut self,
        chosen: Option<Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        self.highlighter_sets = chosen;
        let shared: Option<Arc<[String]>> = self.highlighter_sets.as_deref().map(Arc::from);
        for view in self.all_views() {
            let shared = shared.clone();
            view.update(cx, |v, cx| v.set_highlighter_sets(shared, cx));
        }
        cx.emit(CrawlerEvent::Status);
        cx.notify();
    }

    /// Turns a set on or off for this file (the Highlighters menus).
    pub(crate) fn toggle_highlighter_set(&mut self, id: &str, cx: &mut Context<Self>) {
        let chosen = cx.try_global::<Highlighters>().map(|h| {
            h.sets
                .toggled_for_file(self.path(), self.highlighter_sets.as_deref(), id)
        });
        if let Some(chosen) = chosen {
            self.set_highlighter_sets(Some(chosen), cx);
        }
    }

    /// A Color Lines change for the selected `lines` (#42).
    pub(crate) fn color_lines_op(&mut self, op: LineOp, lines: &[usize], cx: &mut Context<Self>) {
        let c = &mut self.color_lines;
        match op {
            LineOp::Set(color) => c.set(lines.iter().copied(), color),
            LineOp::Next => {
                let cycle: Vec<bool> = Highlighters::color_line_styles(cx)
                    .iter()
                    .map(|s| s.cycle)
                    .collect();
                c.set_next(lines.iter().copied(), &cycle)
            }
            LineOp::Clear => c.clear_lines(lines.iter().copied()),
            LineOp::ClearAll => c.clear(),
        }
        self.show_color_lines(cx);
    }

    pub(crate) fn show_color_lines(&mut self, cx: &mut Context<Self>) {
        let lines = Arc::new(self.color_lines.clone());
        for view in self.all_views() {
            let lines = lines.clone();
            view.update(cx, |v, cx| v.set_color_lines(lines, cx));
        }
    }

    pub(crate) fn show_color_labels(&mut self, cx: &mut Context<Self>) {
        let styles = Highlighters::color_label_styles(cx);
        let compiled = Arc::new(self.color_labels.compile(&styles));
        for view in [&self.main, &self.filtered] {
            let (labels, compiled) = (self.color_labels.clone(), compiled.clone());
            view.update(cx, |v, cx| v.set_color_labels(labels, compiled, cx));
        }
    }

    pub(crate) fn set_search_highlight(
        &mut self,
        matcher: Option<Arc<Matcher>>,
        cx: &mut Context<Self>,
    ) {
        for view in [&self.main, &self.filtered] {
            let matcher = matcher.clone();
            view.update(cx, |v, cx| v.set_search_highlight(matcher, cx));
        }
    }

    pub(crate) fn run(&mut self, pattern: Pattern, cx: &mut Context<Self>) {
        self.run_from(pattern, None, cx);
    }

    /// A new search that replaces the matches, or with `update`, a search of
    /// lines `update..` that adds to them: the lines appended to the file
    /// (klogg: `updateSearch`).
    pub(crate) fn run_from(
        &mut self,
        pattern: Pattern,
        update: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.stop_search();
        self.updating = update.is_some();
        let from = update.unwrap_or(0);
        if !self.updating {
            self.new_matches = None;
            self.searched = None;
            self.hidden_matches = 0;
            self.filter.update(cx, |f, cx| {
                f.clear_matches();
                cx.notify();
            });
            self.filtered.update(cx, |v, cx| v.reset(cx));
        }
        let matcher = match Matcher::new(&pattern) {
            Ok(m) => m,
            Err(e) => {
                self.last_pattern = None;
                self.set_search_highlight(None, cx);
                let message = e.to_string();
                self.info = SearchInfo {
                    text: tr!("Error in expression: {error}", error = error_gist(&message))
                        .to_string(),
                    error: true,
                    detail: message
                        .contains('\n')
                        .then(|| tr!("Error in expression: {error}", error = message).to_string()),
                };
                cx.notify();
                return;
            }
        };
        let matcher = Arc::new(matcher);
        let highlight = (!pattern.exclude).then(|| matcher.clone());
        self.set_search_highlight(highlight, cx);
        self.last_pattern = Some(pattern);
        let Some(log) = self.log.clone() else {
            return;
        };
        self.search_covers = (log.line_count(), log.byte_len());
        self.searching = true;
        self.search_started = std::time::Instant::now();
        self.info = SearchInfo {
            text: tr!("Search in progress…").to_string(),
            ..SearchInfo::default()
        };

        let (tx, rx) = async_channel::unbounded();
        let cancel = self.cancel.clone();
        let range = from.max(self.search_limits.start)..self.search_limits.end;
        // Whole records (#16); an update first finds the last match's
        // record again, which new lines can make longer.
        let records = self.record_finder(cx);
        // Hidden lines (#10): matches on them are left out and counted.
        let skipped = self.hide.skipped();
        self.searched_skipping = skipped.clone();
        let last_match = if self.updating {
            self.filter.read(cx).matches().max()
        } else {
            None
        };
        // Search within results (#20): the lines of the parent searches.
        let within = (!self.within.is_empty()).then(|| {
            let known = self.within_lines.take();
            let chain: Vec<Matcher> = if known.is_some() {
                Vec::new()
            } else {
                self.within
                    .iter()
                    .filter_map(|p| Matcher::new(p).ok())
                    .collect()
            };
            (known, chain)
        });
        background::spawn_blocking(
            "kloggr-search",
            move || {
                let find_records = |found: &[usize]| {
                    if let Some(records) = &records
                        && !found.is_empty()
                        && let Ok(found) = records.records_of(&log, found, &cancel)
                    {
                        let found = without_hidden(&log, skipped.as_deref(), found);
                        tx.send_blocking(SearchEvent::Records(found)).ok();
                    }
                };
                if let Some(last) = last_match {
                    find_records(&[last]);
                }
                let send = |p, found: &[usize]| {
                    let found: Vec<usize> = match &skipped {
                        Some(hide) => {
                            let kept: Vec<usize> = found
                                .iter()
                                .copied()
                                .filter(|&l| !search::line_matches(&log, hide, l))
                                .collect();
                            let left_out = found.len() - kept.len();
                            if left_out > 0 {
                                tx.send_blocking(SearchEvent::Hidden(left_out)).ok();
                            }
                            kept
                        }
                        None => found.to_vec(),
                    };
                    find_records(&found);
                    tx.send_blocking(SearchEvent::Batch(p, found)).ok();
                };
                let result = match within {
                    None => search::search(&log, &matcher, range, &cancel, send),
                    Some((known, chain)) => within_lines(&log, known, &chain, range, &cancel)
                        .and_then(|lines| {
                            search::search_lines(&log, &matcher, &lines, &cancel, send)
                        }),
                };
                tx.send_blocking(SearchEvent::Done(result)).ok();
            },
            cx,
        );
        self._search = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if this
                    .update(cx, |this, cx| this.on_search_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn on_search_event(&mut self, event: SearchEvent, cx: &mut Context<Self>) {
        match event {
            SearchEvent::Batch(progress, mut found) => {
                // An update re-checks the last line, which may have grown.
                if let Some(last) = self.filter.read(cx).matches().max() {
                    found.retain(|&l| l > last);
                }
                if self.updating && !found.is_empty() {
                    let new = self.new_matches.get_or_insert(NewMatches {
                        first: found[0],
                        count: 0,
                    });
                    new.count += found.len();
                    cx.emit(CrawlerEvent::NewMatches);
                }
                if !found.is_empty() {
                    let count = self.log.as_ref().map_or(0, |l| l.line_count());
                    self.filter.update(cx, |f, cx| {
                        f.set_line_count(count);
                        f.add_matches(&found);
                        cx.notify();
                    });
                }
                self.info.text = tr!(
                    "Search in progress ({percent} %)… {matches} found so far.",
                    percent = progress.percent(),
                    matches = matches_text(progress.matches),
                )
                .to_string();
            }
            SearchEvent::Hidden(n) => self.hidden_matches += n,
            SearchEvent::Records(records) => {
                self.filter.update(cx, |f, cx| {
                    f.add_records(&records);
                    cx.notify();
                });
            }
            SearchEvent::Done(Ok(())) => {
                self.searching = false;
                self.searched = Some(self.search_covers);
                self.info.text = self.count_text(cx);
                let count = self.filter.read(cx).matches().len();
                tracing::info!(
                    matches = count,
                    elapsed = ?self.search_started.elapsed(),
                    "searched {:?}",
                    self.last_pattern.as_ref().map(|p| p.text.as_str()).unwrap_or_default()
                );
                if !self.updating {
                    // klogg: restore the filtered selection near the current
                    // line.
                    let line = self.current_line;
                    self.filtered.update(cx, |v, cx| v.show_line(line, cx));
                }
                // Table mode (#53): the matches filter the rows.
                let updated = self.updating;
                self.table_search_done(updated, cx);
                // The file may have grown during the search.
                self.refresh_search(cx);
            }
            SearchEvent::Done(Err(Cancelled)) => self.searching = false,
        }
        cx.notify();
    }

    /// Shows the first of the new matches in both views, and forgets them
    /// (#30): the status bar badge's click.
    pub(crate) fn show_new_matches(&mut self, cx: &mut Context<Self>) {
        let Some(new) = self.new_matches.take() else {
            return;
        };
        self.current_line = new.first;
        self.filtered
            .update(cx, |v, cx| v.show_line_match(new.first, cx));
        self.main
            .update(cx, |v, cx| v.show_line_match(new.first, cx));
        cx.notify();
    }

    /// Stops the running search, keeping the matches found so far.
    pub fn stop_search(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        self._search = None;
        if self.searching {
            self.searching = false;
            self.info.text = tr!("Search stopped").to_string();
        }
    }

    fn set_visibility(&mut self, visibility: Visibility, cx: &mut Context<Self>) {
        self.filter.update(cx, |f, cx| {
            f.set_visibility(visibility);
            cx.notify();
        });
        // klogg: `changeFilteredViewVisibility`.
        let line = self.current_line;
        self.filtered.update(cx, |v, cx| v.show_line(line, cx));
    }

    fn visibility(&self, cx: &Context<Self>) -> Visibility {
        self.filter.read(cx).visibility()
    }

    fn search_mode(&self) -> Mode {
        Mode {
            regex: self.options.regex,
            boolean: self.options.boolean,
        }
    }

    fn search_text(&self, cx: &gpui::App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Suggestions shown at most (klogg's completer shows 7 rows).
    const SUGGESTIONS: usize = 8;

    fn update_suggestions(&mut self, cx: &mut Context<Self>) {
        let typed = self.input.read(cx).value().to_string();
        self.suggestions =
            SavedSearches::get(cx).completions(&typed, self.options.match_case, Self::SUGGESTIONS);
        self.suggested = None;
        cx.notify();
    }

    pub(crate) fn close_suggestions(&mut self, cx: &mut Context<Self>) {
        if !self.suggestions.is_empty() {
            self.suggestions.clear();
            self.suggested = None;
            cx.notify();
        }
    }

    /// Puts suggestion `index` in the search box and searches.
    fn accept_suggestion(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.suggestions.get(index).cloned() else {
            return;
        };
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.start_search(window, cx);
    }

    /// Up, Down, Enter and Esc while suggestions are shown.
    fn suggestion_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = self.suggestions.len();
        if count == 0 {
            return;
        }
        match event.keystroke.key.as_str() {
            "down" => self.suggested = Some(self.suggested.map_or(0, |i| (i + 1).min(count - 1))),
            "up" => self.suggested = self.suggested.and_then(|i| i.checked_sub(1)),
            "enter" => match self.suggested {
                Some(i) => self.accept_suggestion(i, window, cx),
                None => return,
            },
            "escape" => self.close_suggestions(cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn render_suggestions(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.suggestions.is_empty() {
            return None;
        }
        let theme = cx.theme();
        let (bg, border, active) = (theme.popover, theme.border, theme.list_active);
        let items = self.suggestions.iter().enumerate().map(|(i, text)| {
            div()
                .id(("suggestion", i))
                .px_2()
                .py_0p5()
                .text_sm()
                .when(self.suggested == Some(i), |d| d.bg(active))
                .hover(|d| d.bg(active))
                .child(text.clone())
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.accept_suggestion(i, window, cx)
                    }),
                )
        });
        Some(
            gpui::deferred(
                div()
                    .absolute()
                    .top_full()
                    .left_0()
                    .w_full()
                    .mt_0p5()
                    .py_1()
                    .bg(bg)
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .shadow_md()
                    .children(items),
            )
            .with_priority(1),
        )
    }

    /// Puts `text` in the search box and focuses it, ready for Enter
    /// (klogg: `setSearchPattern`; searching at once is an option there,
    /// off by default).
    fn set_search_pattern(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// klogg: `addToSearch`, `excludeFromSearch`, `replaceSearch`.
    pub(crate) fn search_from_view(
        &mut self,
        op: SearchOp,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mode = self.search_mode();
        let current = self.search_text(cx);
        let search = match op {
            SearchOp::Add => compose::combine(&current, &compose::escape(text, false, mode), mode),
            SearchOp::Replace => compose::escape(text, false, mode),
            SearchOp::Exclude => {
                let (search, mode) = compose::exclude(&current, text, mode);
                self.options.boolean = mode.boolean;
                search
            }
        };
        self.set_search_pattern(search, window, cx);
    }

    fn toggle_filter(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.change_filters(
            |checked, _| match checked.get_mut(index) {
                Some(on) => {
                    *on = !*on;
                    true
                }
                None => false,
            },
            window,
            cx,
        );
    }

    /// Checks or unchecks all the filters of `group` (#22).
    fn toggle_filter_group(&mut self, group: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.change_filters(
            |checked, filters| {
                let (_, groups) = compose::filter_groups(filters);
                match groups.iter().find(|(g, _)| g == group) {
                    Some((_, members)) => {
                        compose::toggle_group(checked, members);
                        true
                    }
                    None => false,
                }
            },
            window,
            cx,
        );
    }

    /// Sets the search to the predefined filters checked after `change`,
    /// which is given those checked now; nothing if it returns false.
    fn change_filters(
        &mut self,
        change: impl FnOnce(&mut Vec<bool>, &[PredefinedFilter]) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filters = SavedSearches::get(cx).filters;
        let mode = self.search_mode();
        let mut checked = compose::checked_filters(&self.search_text(cx), &filters, mode);
        if !change(&mut checked, &filters) {
            return;
        }
        let search = compose::from_filters(
            filters
                .iter()
                .zip(&checked)
                .filter(|(_, on)| **on)
                .map(|(f, _)| f),
            mode,
        );
        self.set_search_pattern(search, window, cx);
    }

    /// The text of the Exclude field, if it is shown.
    pub(crate) fn exclusion(&self, cx: &gpui::App) -> String {
        if self.show_exclude {
            self.exclude_input.read(cx).value().trim().to_owned()
        } else {
            String::new()
        }
    }

    /// Shows or hides the Exclude field. Hidden, it excludes nothing; its
    /// text stays for when it is shown again.
    pub(crate) fn set_show_exclude(
        &mut self,
        on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_exclude = on;
        if on {
            let focus = self.exclude_input.focus_handle(cx);
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn toggle(&mut self, f: impl FnOnce(&mut SearchOptions), cx: &mut Context<Self>) {
        f(&mut self.options);
        cx.notify();
    }

    /// The search history (klogg: the search combo box's list), with
    /// The recent searches drop-down, with klogg's "Clear search history"
    /// and "Edit search history": a ▾ joined to the search box's right end,
    /// after its ×, with the borders as thin dividers, like the split
    /// Search button; its menu hangs from the ▾'s right edge and is as wide
    /// as the whole control, like a combo box's list
    /// (#195, #199).
    fn history_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let width = self.search_box_width.clone();
        let border = if self.info.error {
            cx.theme().danger
        } else {
            cx.theme().input
        };
        let button = Button::new("history")
            .icon(IconName::ChevronDown)
            .tooltip(tr!("Recent searches"))
            .small()
            .outline()
            .rounded_l_none()
            .border_l_0()
            .border_color(border)
            .dropdown_menu_with_anchor(gpui::Anchor::TopRight, move |menu, _, cx| {
                // Less the menu's own border; readable when a narrow window
                // squeezes the box (it grows to the left, from the ▾).
                let width = (width.get() - px(2.)).max(px(HISTORY_MENU_MIN_WIDTH));
                let history = SavedSearches::get(cx).history;
                let mut menu = menu.max_h(px(420.));
                if history.is_empty() {
                    menu = menu.label(tr!("No recent searches"));
                }
                // At most the menu's width: a long search ends with "…",
                // and its tooltip has all of it (#199).
                menu = menu.min_w(width).max_w(width);
                for (i, text) in history.into_iter().enumerate() {
                    let label: gpui::SharedString =
                        text.chars().take(1000).collect::<String>().into();
                    // Cut (or nearly): the tooltip has it all.
                    let long = px(7.) * label.chars().count() as f32 > width - px(48.);
                    menu = menu.menu_element(Box::new(UseSearch { text }), move |_, _| {
                        let full = label.clone();
                        div()
                            .id(("history-entry", i))
                            // The menu's rows don't shrink to its width:
                            // cap the entry itself (less the menu's and the
                            // row's padding), or `truncate` does nothing.
                            .max_w(width - px(24.))
                            .truncate()
                            .child(label.clone())
                            .when(long, |d| {
                                d.tooltip(move |window, cx| {
                                    Tooltip::new(full.clone()).build(window, cx)
                                })
                            })
                    });
                }
                menu.separator()
                    .menu(tr!("Clear Search History"), Box::new(ClearSearchHistory))
                    .menu(tr!("Edit Search History…"), Box::new(EditSearchHistory))
            });
        div()
            .debug_selector(|| "history-button".into())
            .flex_none()
            .child(button)
    }

    /// klogg's predefined filters drop-down: check filters to search for
    /// them combined.
    fn filters_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        Button::new("predefined-filters")
            .label(tr!("Filters"))
            .tooltip(tr!("Predefined filters"))
            .small()
            .outline()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, window, cx| {
                let filters = SavedSearches::get(cx).filters;
                let checked = this
                    .upgrade()
                    .map(|c| {
                        let c = c.read(cx);
                        compose::checked_filters(&c.search_text(cx), &filters, c.search_mode())
                    })
                    .unwrap_or_default();
                let mut menu = menu.max_h(px(420.));
                if filters.is_empty() {
                    menu = menu.label(tr!("No predefined filters"));
                }
                let is_on = |index: usize| checked.get(index).copied().unwrap_or(false);
                // Filters without a group, then a submenu per group (#22).
                let (single, groups) = compose::filter_groups(&filters);
                for &index in &single {
                    menu = menu.menu_with_check(
                        filters[index].name.clone(),
                        is_on(index),
                        Box::new(TogglePredefinedFilter { index }),
                    );
                }
                if !single.is_empty() && !groups.is_empty() {
                    menu = menu.separator();
                }
                for (group, members) in groups {
                    let items: Vec<(usize, String, bool)> = members
                        .iter()
                        .map(|&i| (i, filters[i].name.clone(), is_on(i)))
                        .collect();
                    let on = items.iter().filter(|(_, _, on)| *on).count();
                    let all = on == items.len();
                    // How many of its filters are checked, when some are.
                    let label = if on == 0 {
                        group.clone()
                    } else {
                        format!("{group} ({on}/{})", items.len())
                    };
                    menu = menu.submenu(label, window, cx, move |mut sub, _, _| {
                        sub = sub
                            .menu_with_check(
                                tr!("All of \"{group}\"", group = group),
                                all,
                                Box::new(TogglePredefinedFilterGroup {
                                    group: group.clone(),
                                }),
                            )
                            .separator();
                        for (index, name, on) in &items {
                            sub = sub.menu_with_check(
                                name.clone(),
                                *on,
                                Box::new(TogglePredefinedFilter { index: *index }),
                            );
                        }
                        sub
                    });
                }
                menu.separator()
                    .menu(tr!("Save Search as Filter…"), Box::new(SaveSearchAsFilter))
                    .menu(
                        tr!("Edit Predefined Filters…"),
                        Box::new(EditPredefinedFilters),
                    )
            })
    }

    /// The width of the visibility drop-down: its longest label in the
    /// current language, plus the padding, caret and border of a small
    /// button.
    fn visibility_width(window: &mut Window) -> Pixels {
        let style = window.text_style();
        let size = window.rem_size() * 0.875;
        let widest = [
            Visibility::MarksAndMatches,
            Visibility::Marks,
            Visibility::Matches,
        ]
        .into_iter()
        .map(|v| {
            let text = crate::i18n::tr(v.label());
            let run = style.to_run(text.len());
            window
                .text_system()
                .shape_line(text, size, &[run], None)
                .width
        })
        .fold(px(0.), Pixels::max);
        (widest + px(42.)).ceil()
    }

    /// Enter in a context field searches; a change shows the new context
    /// at once.
    fn context_event(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::PressEnter { .. } => self.start_search(window, cx),
            InputEvent::Change => {
                self.context_edited(cx);
                // A bad value changes nothing but its border.
                cx.notify();
            }
            _ => {}
        }
    }

    /// Reads the context fields; one that isn't a number keeps its last
    /// value.
    fn context_edited(&mut self, cx: &mut Context<Self>) {
        let read = |input: &Entity<InputState>, old: usize| {
            kloggr_core::options::parse_context_lines(&input.read(cx).value()).unwrap_or(old)
        };
        let context = (
            read(&self.context_before, self.context.0),
            read(&self.context_after, self.context.1),
        );
        if context != self.context {
            self.context = context;
            self.apply_context(cx);
        }
    }

    /// Shows the current context lines and whole records in the current
    /// results.
    pub(crate) fn apply_context(&mut self, cx: &mut Context<Self>) {
        let (before, after) = self.context;
        let count = self.log.as_ref().map_or(0, |l| l.line_count());
        let whole = self.whole_records;
        let mut fill = false;
        self.filter.update(cx, |f, cx| {
            f.set_context(before, after, count);
            fill = whole && !f.whole_records() && !f.matches().is_empty();
            f.set_whole_records(whole);
            cx.notify();
        });
        if fill {
            self.fill_records(cx);
        }
    }

    /// What the tab shows that isn't saved with the file: whole records and
    /// the context lines, kept when the tab moves to another window (#185).
    pub(crate) fn view_state(&self, cx: &gpui::App) -> ViewState {
        ViewState {
            whole_records: self.whole_records,
            record_values: self.record_values.clone(),
            context: self.context,
            keep_results: self.keep_results,
            show_exclude: self.show_exclude,
            main: self.main.read(cx).position(cx),
            filtered: self.filtered.read(cx).position(cx),
        }
    }

    /// Shows `state`, from [`view_state`](Self::view_state) of the tab this
    /// one replaces.
    pub(crate) fn restore_view_state(
        &mut self,
        state: ViewState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = |n: usize| if n > 0 { n.to_string() } else { String::new() };
        let (before, after) = state.context;
        self.context_before
            .update(cx, |i, cx| i.set_value(text(before), window, cx));
        self.context_after
            .update(cx, |i, cx| i.set_value(text(after), window, cx));
        self.context = state.context;
        self.record_values = state.record_values;
        self.whole_records = state.whole_records;
        self.keep_results = state.keep_results;
        if state.show_exclude != self.show_exclude {
            self.set_show_exclude(state.show_exclude, window, cx);
        }
        self.apply_context(cx);
        self.main.update(cx, |v, cx| v.set_position(state.main, cx));
        self.filtered
            .update(cx, |v, cx| v.set_position(state.filtered, cx));
        cx.notify();
    }

    /// The search bar's Whole records box (#16).
    pub(crate) fn set_whole_records(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.whole_records {
            return;
        }
        self.whole_records = on;
        self.apply_context(cx);
        if !self.searching && self.last_pattern.is_some() {
            self.info.text = self.count_text(cx);
        }
        cx.notify();
    }

    /// Finds the records of the matches already found, on a worker: Whole
    /// records was turned on after the search.
    fn fill_records(&mut self, cx: &mut Context<Self>) {
        let (Some(log), Some(records)) = (self.log.clone(), self.record_finder(cx)) else {
            return;
        };
        let lines: Vec<usize> = self.filter.read(cx).matches().iter().collect();
        let skipped = self.searched_skipping.clone();
        // A new search sets it, and its matches replace these.
        let cancel = self.cancel.clone();
        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let flag = cancel.clone();
            let found = background::run_blocking("kloggr-records", &executor, move || {
                records
                    .records_of(&log, &lines, &flag)
                    .map(|found| without_hidden(&log, skipped.as_deref(), found))
            })
            .await;
            if let Some(Ok(found)) = found
                && !cancel.load(Ordering::Relaxed)
            {
                this.update(cx, |c, cx| {
                    c.filter.update(cx, |f, cx| {
                        f.add_records(&found);
                        cx.notify();
                    });
                    if !c.searching {
                        c.info.text = c.count_text(cx);
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// "N matches found", with whole records the lines they show, and the
    /// matches left out on hidden lines (#10).
    pub(crate) fn count_text(&self, cx: &gpui::App) -> String {
        let filter = self.filter.read(cx);
        let matches = matches_text(filter.matches().len());
        let text = if self.whole_records {
            tr!(
                "{matches} found ({lines} lines)",
                matches = matches,
                lines = filter.shown_with_matches(),
            )
            .to_string()
        } else {
            tr!("{matches} found", matches = matches).to_string()
        };
        if self.hidden_matches > 0 {
            let hidden = tr!(
                "({count} in hidden lines)",
                count = crate::part::grouped(self.hidden_matches)
            );
            format!("{text} {hidden}")
        } else {
            text
        }
    }

    /// The context fields, after the visibility drop-down: lines before and
    /// after each match. Each is a narrow box with its arrow inside, and
    /// the tooltip on both (#195); a value that isn't a line count gets a
    /// red border (the last good one stays in use).
    fn context_fields(&self, cx: &gpui::App) -> impl IntoElement {
        let (muted, danger) = (cx.theme().muted_foreground, cx.theme().danger);
        let field = |id: &'static str,
                     arrow: &'static str,
                     input: &Entity<InputState>,
                     tip: gpui::SharedString| {
            let bad = kloggr_core::options::parse_context_lines(&input.read(cx).value()).is_none();
            div()
                .id(id)
                // The arrow and two digits (0 to 99), snugly (#195).
                .w(px(CONTEXT_BOX_WIDTH))
                .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                .when(bad, |d| d.debug_selector(move || format!("{id}-error")))
                .child(
                    Input::new(input)
                        .small()
                        // Half the usual side padding, for the two digits.
                        .px(px(4.))
                        .prefix(div().text_sm().text_color(muted).child(arrow))
                        .when(bad, |i| i.border_color(danger).focus_bordered(false)),
                )
        };
        div()
            .flex()
            .flex_row()
            .gap_1()
            .child(field(
                "context-before",
                "↑",
                &self.context_before,
                tr!("Lines shown before each match (like grep -B)"),
            ))
            .child(field(
                "context-after",
                "↓",
                &self.context_after,
                tr!("Lines shown after each match (like grep -A)"),
            ))
    }

    /// The Clear button: empties the search box and focuses it (klogg's
    /// clear button); the results stay.
    fn clear_search_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.close_suggestions(cx);
        // Table mode (#53): clearing the box shows every row again.
        if self.is_table_mode() && self.last_pattern.is_some() {
            self.clear_search(cx);
        }
        let focus = self.input.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    fn render_search_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let o = self.options;
        let table_mode = self.is_table_mode();
        let visibility = self.visibility(cx);
        let filtered_focus = self.filtered.focus_handle(cx);
        let pressed = icons::Pressed::of(cx);
        let visibility_width = Self::visibility_width(window);
        let option = move |id: &'static str, icon: Icon, tip: gpui::SharedString, on: bool| {
            icons::option_toggle(id, icon, tip, on, pressed)
        };
        let action_button = if self.searching {
            Button::new("stop")
                .icon(Lucide::SquareStop)
                .tooltip(tr!("Stop the search"))
                .small()
                .danger()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stop_search();
                    cx.notify();
                }))
        } else {
            Button::new("search")
                .icon(KloggrIcon::Search)
                .map(|b| {
                    // Table mode (#53): the search keeps the rows with a
                    // match.
                    if table_mode {
                        b.tooltip(tr!("Show the rows with a match (Enter)"))
                    } else {
                        b.tooltip(tr!("Search (Enter)"))
                    }
                })
                .small()
                .primary()
                .on_click(cx.listener(|this, _, window, cx| this.start_search(window, cx)))
        };
        // The split Search button (#20, #11): its drop-down has the other
        // ways to search, joined to it with a thin line between the halves.
        // Table mode: no other ways to search, which make results (#53).
        let action_button: gpui::AnyElement = if self.searching || table_mode {
            action_button.into_any_element()
        } else {
            let no_text = self.search_text(cx).is_empty();
            let within_off = !self.can_search_within(cx) || no_text;
            let all_off = !self.other_files || no_text;
            let focus = self.input.focus_handle(cx);
            DropdownButton::new("search-split")
                .button(action_button)
                .primary()
                .small()
                // Its right edge at the ▾'s, the split button's right half.
                .dropdown_menu_with_anchor(gpui::Anchor::TopRight, move |menu, _, _| {
                    menu.action_context(focus.clone())
                        .menu_with_disabled(
                            tr!("Search in All Open Files"),
                            Box::new(SearchAllFiles),
                            all_off,
                        )
                        .menu_with_disabled(
                            tr!("Search Within Results"),
                            Box::new(SearchWithinResults),
                            within_off,
                        )
                })
                .into_any_element()
        };
        let divider = cx.theme().primary_foreground.opacity(0.3);
        let action_button = div()
            .relative()
            .flex_none()
            .debug_selector(|| "search-split".into())
            .child(action_button)
            .when(!self.searching && !table_mode, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(4.))
                        .bottom(px(4.))
                        .left(px(24.))
                        .w(px(1.))
                        .bg(divider),
                )
            });
        let empty = self.search_text(cx).is_empty();
        // Joined to the box, before its ▾ (#199); disabled, not hidden,
        // when the box is empty, so the control keeps its width.
        let joined_border = if self.info.error {
            cx.theme().danger
        } else {
            cx.theme().input
        };
        let clear = Button::new("clear-search")
            .icon(Lucide::X)
            .tooltip(tr!("Clear the search text"))
            .small()
            .outline()
            .rounded_none()
            .border_l_0()
            .border_color(joined_border)
            .disabled(empty)
            .on_click(cx.listener(|this, _, window, cx| this.clear_search_text(window, cx)));
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .pl_1()
            // Room after Follow, off the window's edge.
            .pr_2()
            .py_1()
            // klogg's order: what is shown, the options, the filters, the
            // pattern, clear, search and keep results; then kloggr's Exclude
            // and Follow (in klogg's toolbar).
            .when(!table_mode, |bar| {
                bar.child(
                    div().debug_selector(|| "search-bar-lines".into()).child(
                        Button::new("visibility")
                            .label(crate::i18n::tr(visibility.label()))
                            .tooltip(tr!("Lines shown below (v / shift-v)"))
                            .small()
                            .outline()
                            // As wide as the longest label, so the buttons after it
                            // don't move when it changes (klogg's combo box).
                            .w(visibility_width)
                            .dropdown_caret(true)
                            .dropdown_menu(move |menu, _, _| {
                                // Actions go to the filtered view, the pane they change;
                                // the menu shows their 1/2/3 shortcuts.
                                let item =
                                    |menu: PopupMenu, v: Visibility, action: Box<dyn Action>| {
                                        menu.menu_with_check(
                                            crate::i18n::tr(v.label()),
                                            v == visibility,
                                            action,
                                        )
                                    };
                                let menu = menu.action_context(filtered_focus.clone());
                                let menu = item(
                                    menu,
                                    Visibility::MarksAndMatches,
                                    Box::new(ShowMarksAndMatches),
                                );
                                let menu = item(menu, Visibility::Marks, Box::new(ShowMarks));
                                item(menu, Visibility::Matches, Box::new(ShowMatches))
                            }),
                    ),
                )
            })
            // Table mode (#53): no results view, so none of its choices.
            .when(!table_mode, |bar| {
                bar.child(self.context_fields(cx))
                    .child(self.records_toggle(pressed, cx))
            })
            .child(
                option(
                    "match-case",
                    KloggrIcon::MatchCase.into(),
                    crate::shortcuts::with_keys(
                        tr!("Match case"),
                        "crawler.enable_case_matching",
                        cx,
                    ),
                    o.match_case,
                )
                .on_click(
                    cx.listener(|this, on: &bool, _, cx| this.toggle(|o| o.match_case = *on, cx)),
                ),
            )
            .child(
                option(
                    "regex",
                    KloggrIcon::Regex.into(),
                    crate::shortcuts::with_keys(tr!("Use regex"), "crawler.enable_regex", cx),
                    o.regex,
                )
                .on_click(cx.listener(|this, on: &bool, _, cx| this.toggle(|o| o.regex = *on, cx))),
            )
            .child(
                option(
                    "inverse",
                    KloggrIcon::Inverse.into(),
                    crate::shortcuts::with_keys(
                        tr!("Inverse match"),
                        "crawler.enable_inverse_matching",
                        cx,
                    ),
                    o.inverse,
                )
                .on_click(
                    cx.listener(|this, on: &bool, _, cx| this.toggle(|o| o.inverse = *on, cx)),
                ),
            )
            .child(
                option(
                    "boolean",
                    Lucide::Ampersands.into(),
                    crate::shortcuts::with_keys(
                        tr!("Combine patterns with and, or, not"),
                        "crawler.enable_regex_combining",
                        cx,
                    ),
                    o.boolean,
                )
                .on_click(
                    cx.listener(|this, on: &bool, _, cx| this.toggle(|o| o.boolean = *on, cx)),
                ),
            )
            .child(
                option(
                    "auto-refresh",
                    KloggrIcon::AutoRefresh.into(),
                    crate::shortcuts::with_keys(
                        tr!("Auto-refresh: search new lines"),
                        "crawler.enable_auto_refresh",
                        cx,
                    ),
                    o.auto_refresh,
                )
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    this.toggle(|o| o.auto_refresh = *on, cx);
                    this.refresh_search(cx);
                })),
            )
            .child(self.filters_button(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .capture_key_down(
                        cx.listener(|this, event, window, cx| {
                            this.suggestion_key(event, window, cx)
                        }),
                    )
                    // A pattern that doesn't parse: red, the message is in
                    // the status bar (#147).
                    .flex()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.input)
                                .small()
                                .rounded_r_none()
                                .when(self.info.error, |input| {
                                    input.border_color(cx.theme().danger).focus_bordered(false)
                                }),
                        ),
                    )
                    .child(div().debug_selector(|| "clear-search".into()).child(clear))
                    .child(self.history_button(cx))
                    .debug_selector(|| "search-box".into())
                    .child({
                        let width = self.search_box_width.clone();
                        gpui::canvas(
                            move |bounds, _, _| width.set(bounds.size.width),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full()
                    })
                    .children(self.render_suggestions(cx)),
            )
            .child(action_button)
            .when(!table_mode, |bar| {
                bar.child(
                    div().debug_selector(|| "search-bar-results".into()).child(
                        option(
                            "keep-results",
                            Lucide::Pin.into(),
                            crate::shortcuts::with_keys(
                                tr!("Keep these results and show the next search in a new tab"),
                                "crawler.enable_keep_results",
                                cx,
                            ),
                            self.keep_results,
                        )
                        .on_click(cx.listener(|this, on: &bool, _, cx| {
                            this.keep_results = *on;
                            cx.notify();
                        })),
                    ),
                )
            })
            .child(
                option(
                    "show-exclude",
                    Lucide::FunnelX.into(),
                    tr!("Exclude: leave out the lines matching a second pattern"),
                    self.show_exclude,
                )
                .on_click(
                    cx.listener(|this, on: &bool, window, cx| {
                        this.set_show_exclude(*on, window, cx)
                    }),
                ),
            )
            .child(
                icons::option_toggle(
                    "follow",
                    KloggrIcon::Follow,
                    crate::shortcuts::with_keys(
                        tr!("Follow the end of the file"),
                        "mainwindow.follow_file",
                        cx,
                    ),
                    self.following,
                    pressed,
                )
                .on_click(cx.listener(|this, on: &bool, _, cx| this.set_follow(*on, cx))),
            )
            // kloggr: separators (#48), not in table mode (#53).
            .when(!table_mode, |bar| {
                bar.child(
                    Button::new("insert-separator")
                        .icon(Lucide::BetweenHorizontalEnd)
                        .tooltip(crate::shortcuts::with_keys(
                            tr!("Add a separator under the last line"),
                            "crawler.insert_separator",
                            cx,
                        ))
                        .small()
                        .ghost()
                        .disabled(self.log.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.insert_separator(cx))),
                )
                .child(
                    Button::new("previous-separator")
                        .icon(KloggrIcon::SeparatorPrevious)
                        .tooltip(crate::shortcuts::with_keys(
                            tr!("Previous separator"),
                            "logview.prev_separator",
                            cx,
                        ))
                        .small()
                        .ghost()
                        .disabled(self.separators.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.main.update(cx, |v, cx| v.jump_to_separator(false, cx))
                        })),
                )
                .child(
                    Button::new("next-separator")
                        .icon(KloggrIcon::SeparatorNext)
                        .tooltip(crate::shortcuts::with_keys(
                            tr!("Next separator"),
                            "logview.next_separator",
                            cx,
                        ))
                        .small()
                        .ghost()
                        .disabled(self.separators.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.main.update(cx, |v, cx| v.jump_to_separator(true, cx))
                        })),
                )
            })
    }
}

impl Crawler {
    /// Table mode's strip above the table (#53): the format, the columns,
    /// and Reset.
    fn render_table_strip(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_component::menu::PopupMenuItem;
        let this = cx.entity().downgrade();
        let formats = crate::table::TableFormats::parsers(cx);
        let state = self.main.read(cx).table();
        let chosen = self.table.as_ref().and_then(|t| t.format.clone());
        let current = state.map(|t| t.format().name.clone());
        let label: gpui::SharedString = match (&current, &chosen) {
            (Some(name), None) => tr!("Auto: {name}", name = name.clone()),
            (Some(name), Some(_)) => name.clone().into(),
            (None, _) => tr!("No format"),
        };
        let items: Vec<(String, String, bool)> = formats
            .iter()
            .map(|p| {
                let f = p.format();
                (f.id.clone(), f.name.clone(), f.is_builtin())
            })
            .collect();
        let set = {
            let this = this.clone();
            move |id: Option<String>| {
                let this = this.clone();
                move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                    if let Some(c) = this.upgrade() {
                        c.update(cx, |c, cx| c.set_table_format(id.clone(), cx));
                    }
                }
            }
        };
        let format_button = Button::new("table-format")
            .label(label)
            .tooltip(tr!("The format that splits the lines into columns"))
            .small()
            .outline()
            .dropdown_caret(true)
            .dropdown_menu({
                let this = this.clone();
                move |menu, _, _| {
                    let mut menu = menu.max_h(px(480.)).item(
                        PopupMenuItem::new(tr!("Auto"))
                            .checked(chosen.is_none())
                            .on_click(set(None)),
                    );
                    // Yours, then the built-in ones.
                    let mut builtin_seen = false;
                    let mut first = true;
                    for (id, name, builtin) in &items {
                        if first || (*builtin && !builtin_seen) {
                            menu = menu.separator();
                        }
                        first = false;
                        builtin_seen |= *builtin;
                        menu = menu.item(
                            PopupMenuItem::new(name.clone())
                                .checked(chosen.as_deref() == Some(id.as_str()))
                                .on_click(set(Some(id.clone()))),
                        );
                    }
                    let this = this.clone();
                    menu.separator()
                        .item(PopupMenuItem::new(tr!("Manage Formats…")).on_click(
                            move |_, window, cx| {
                                if let Some(c) = this.upgrade() {
                                    let id = c
                                        .read(cx)
                                        .main
                                        .read(cx)
                                        .table()
                                        .map(|t| t.format().id.clone());
                                    crate::table_dialogs::open_formats(id, Some(c), window, cx);
                                }
                            },
                        ))
                }
            });
        let columns: Vec<(usize, String, bool)> = state
            .map(|t| {
                let names = t.names();
                t.order()
                    .iter()
                    .map(|&(k, hidden)| (k, names[k].to_owned(), hidden))
                    .collect()
            })
            .unwrap_or_default();
        let shown = columns.iter().filter(|c| !c.2).count();
        let columns_button = Button::new("table-columns")
            .label(tr!("Columns"))
            .tooltip(tr!("Show, hide and order the columns"))
            .small()
            .outline()
            .dropdown_caret(true)
            .disabled(state.is_none())
            .dropdown_menu({
                let this = this.clone();
                move |menu, _, _| {
                    let mut menu = menu.max_h(px(480.));
                    for (k, name, hidden) in &columns {
                        let (k, hidden, this) = (*k, *hidden, this.clone());
                        menu = menu.item(
                            PopupMenuItem::new(name.clone())
                                .checked(!hidden)
                                // The last shown column stays.
                                .disabled(!hidden && shown <= 1)
                                .on_click(move |_, _, cx| {
                                    if let Some(c) = this.upgrade() {
                                        c.update(cx, |c, cx| c.set_column_hidden(k, !hidden, cx));
                                    }
                                }),
                        );
                    }
                    let this = this.clone();
                    menu.separator()
                        .item(PopupMenuItem::new(tr!("Table Columns…")).on_click(
                            move |_, window, cx| {
                                if let Some(c) = this.upgrade() {
                                    crate::table_dialogs::open_columns(c, window, cx);
                                }
                            },
                        ))
                }
            });
        let reset = Button::new("table-reset")
            .label(tr!("Reset"))
            .tooltip(tr!("The format's own columns, order and widths"))
            .small()
            .ghost()
            .disabled(state.is_none_or(|t| t.is_default_layout()))
            .on_click(cx.listener(|this, _, _, cx| this.reset_table_layout(cx)));
        let note = state.is_none().then(|| {
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(if self.log.is_some() {
                    tr!("No format matches this file: choose one in the Format menu.")
                } else {
                    tr!("Loading…")
                })
        });
        // The search bar in the strip, the table below (#53, the owner).
        let search = div()
            .flex_1()
            .min_w_0()
            .child(self.render_search_bar(window, cx));
        gpui_component::v_flex()
            .id("table-strip")
            .debug_selector(|| "table-strip".into())
            .flex_none()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                gpui_component::h_flex()
                    .gap_1()
                    .pl_1()
                    .child(div().text_sm().child(tr!("Format:")))
                    .child(format_button)
                    .child(columns_button)
                    .child(reset)
                    .children(note)
                    .child(search),
            )
            .children(self.render_exclude_row(cx))
            .children(self.render_rows_note(cx))
    }

    /// Columns ▾: shows or hides column `field` (#53).
    pub(crate) fn set_column_hidden(&mut self, field: usize, hidden: bool, cx: &mut Context<Self>) {
        let mut changed = false;
        self.main.update(cx, |v, cx| {
            v.update_table(|t| changed = t.set_hidden(field, hidden), cx)
        });
        if changed {
            self.save_table_layout(cx);
        }
    }

    /// The Exclude field under the search box, while it is shown.
    fn render_exclude_row(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        self.show_exclude.then(|| {
            div()
                .id("exclude-row")
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .pl_1()
                .pr_2()
                .pb_1()
                .debug_selector(|| "exclude-row".into())
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr!("Exclude")),
                )
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&self.exclude_input).small()),
                )
        })
    }

    /// The tabs of kept results; hidden while there is one (klogg:
    /// `setTabBarAutoHide`).
    fn render_results_tabs(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.results.len() < 2 {
            return None;
        }
        let tabs = self.results.iter().enumerate().map(|(index, r)| {
            Tab::new()
                .label(r.title.clone())
                .suffix(
                    Button::new(("results-close", index))
                        .label("×")
                        .xsmall()
                        .ghost()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_results(index, window, cx)
                        })),
                )
                .on_mouse_down(
                    gpui::MouseButton::Middle,
                    cx.listener(move |this, _, window, cx| this.close_results(index, window, cx)),
                )
        });
        Some(
            TabBar::new("results")
                .small()
                .selected_index(self.current_results)
                .children(tabs)
                .on_click(cx.listener(|this, index: &usize, window, cx| {
                    this.show_results(*index, window, cx)
                })),
        )
    }
}

impl Drop for Crawler {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// A results tab's text: `Find "pattern"` (klogg's), with the Exclude
/// field's text when there is one.
/// A results tab's title: `Find "text"`, with its exclusion and, for a
/// search within results (#20), the search it ran within.
pub(crate) fn results_title(text: &str, without: &str, within: Option<&str>) -> String {
    let title = if without.is_empty() {
        tr!("Find \"{text}\"", text = text).to_string()
    } else {
        tr!(
            "Find \"{text}\" without \"{without}\"",
            text = text,
            without = without
        )
        .to_string()
    };
    match within {
        Some(parent) => {
            tr!("{search} in \"{parent}\"", search = title, parent = parent).to_string()
        }
        None => title,
    }
}

/// `records` without the lines that `hidden` hides (#10), so that a record
/// shows and counts only the lines the main view shows (#189).
fn without_hidden(
    log: &LogFile,
    hidden: Option<&Matcher>,
    records: Vec<std::ops::Range<usize>>,
) -> Vec<std::ops::Range<usize>> {
    let Some(hidden) = hidden else {
        return records;
    };
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut start = None;
        for line in record.clone() {
            if search::line_matches(log, hidden, line) {
                if let Some(s) = start.take() {
                    out.push(s..line);
                }
            } else if start.is_none() {
                start = Some(line);
            }
        }
        if let Some(s) = start {
            out.push(s..record.end);
        }
    }
    out
}

/// See [`Crawler::view_state`].
pub(crate) struct ViewState {
    whole_records: bool,
    record_values: Option<crate::records_toggle::Chosen>,
    context: (usize, usize),
    keep_results: bool,
    show_exclude: bool,
    main: crate::log_view::ViewPosition,
    filtered: crate::log_view::ViewPosition,
}

fn matches_text(n: usize) -> String {
    if n == 1 {
        tr!("1 match").to_string()
    } else {
        tr!("{count} matches", count = n).to_string()
    }
}

impl Render for Crawler {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hide_bar = self.render_hide_bar(window, cx);
        let theme = cx.theme();
        let border = theme.border;
        let bottom = (!self.is_table_mode()).then(|| {
            div()
                .debug_selector(|| "results-panel".into())
                .size_full()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(border)
                .child(self.render_search_bar(window, cx))
                .children(self.render_exclude_row(cx))
                .children(self.render_results_tabs(cx))
                .child(div().flex_1().min_h_0().child(self.filtered.clone()))
        });
        div()
            .id("crawler")
            .key_context(CONTEXT)
            .size_full()
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                let focus = this.input.focus_handle(cx);
                window.focus(&focus, cx);
            }))
            // Edit > Copy and Select All while an input has focus: the view
            // that last had it (klogg: `MainWindow::copy`, `selectAll`).
            .on_action(cx.listener(|this, _: &log_view::Copy, window, cx| {
                let view = this.target_view(this.target).clone();
                view.update(cx, |v, cx| v.copy_selection(false, window, cx));
            }))
            .on_action(cx.listener(|this, _: &log_view::SelectAll, _, cx| {
                let view = this.target_view(this.target).clone();
                view.update(cx, |v, cx| v.select_all(cx));
            }))
            .on_action(cx.listener(|this, _: &VisibilityForward, _, cx| {
                let v = this.visibility(cx).next();
                this.set_visibility(v, cx)
            }))
            .on_action(cx.listener(|this, _: &VisibilityBackward, _, cx| {
                let v = this.visibility(cx).prev();
                this.set_visibility(v, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowMarksAndMatches, _, cx| {
                this.set_visibility(Visibility::MarksAndMatches, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ShowMarks, _, cx| {
                    this.set_visibility(Visibility::Marks, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ShowMatches, _, cx| {
                this.set_visibility(Visibility::Matches, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleMatchCase, _, cx| {
                this.toggle(|o| o.match_case = !o.match_case, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ToggleRegex, _, cx| this.toggle(|o| o.regex = !o.regex, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleInverse, _, cx| {
                this.toggle(|o| o.inverse = !o.inverse, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleBoolean, _, cx| {
                this.toggle(|o| o.boolean = !o.boolean, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleAutoRefresh, _, cx| {
                this.toggle(|o| o.auto_refresh = !o.auto_refresh, cx);
                this.refresh_search(cx);
            }))
            .on_action(cx.listener(|this, _: &IncreaseTopView, window, cx| {
                this.change_top_view_size(1., window, cx)
            }))
            .on_action(cx.listener(|this, _: &DecreaseTopView, window, cx| {
                this.change_top_view_size(-1., window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleKeepResults, _, cx| {
                // No results in table mode (#53).
                if this.is_table_mode() {
                    return;
                }
                this.keep_results = !this.keep_results;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &quick_find::Open, window, cx| {
                this.open_quick_find(Direction::Forward, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &quick_find::OpenForward, window, cx| {
                    this.open_quick_find(Direction::Forward, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &quick_find::OpenBackward, window, cx| {
                    this.open_quick_find(Direction::Backward, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &quick_find::FindNext, window, cx| {
                this.find_next(Direction::Forward, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &quick_find::FindPrevious, window, cx| {
                    this.find_next(Direction::Backward, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &quick_find::FindSelectionNext, window, cx| {
                    this.find_selection(Direction::Forward, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &quick_find::FindSelectionPrevious, window, cx| {
                    this.find_selection(Direction::Backward, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &quick_find::Close, window, cx| {
                this.close_quick_find(window, cx)
            }))
            .on_action(cx.listener(|this, _: &follow::ToggleFollow, _, cx| {
                this.set_follow(!this.following, cx)
            }))
            .on_action(
                cx.listener(|this, _: &follow::InsertSeparator, _, cx| this.insert_separator(cx)),
            )
            .on_action(cx.listener(|this, _: &follow::ClearSeparators, _, cx| {
                this.set_separators(Arc::default(), cx)
            }))
            .on_action(cx.listener(|this, _: &follow::NextSeparator, window, cx| {
                this.jump_to_separator(true, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &follow::PreviousSeparator, window, cx| {
                    this.jump_to_separator(false, window, cx)
                }),
            )
            .on_action(cx.listener(|this, a: &UseSearch, window, cx| {
                this.set_search_pattern(a.text.clone(), window, cx);
                this.start_search(window, cx);
            }))
            .on_action(cx.listener(|this, a: &TogglePredefinedFilter, window, cx| {
                this.toggle_filter(a.index, window, cx)
            }))
            .on_action(
                cx.listener(|this, a: &TogglePredefinedFilterGroup, window, cx| {
                    this.toggle_filter_group(&a.group, window, cx)
                }),
            )
            .on_action(cx.listener(|_, _: &ClearSearchHistory, _, cx| {
                SavedSearches::update(cx, |s| s.history.clear())
            }))
            .on_action(cx.listener(|_, _: &EditSearchHistory, window, cx| {
                saved_searches::edit_history(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &SearchAllFiles, window, cx| {
                    this.search_all_files(window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::hide::HideMatchingLines, window, cx| {
                    this.show_hide_bar(window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::hide::ToggleHiddenLines, window, cx| {
                    this.toggle_hidden_lines(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &SearchWithinResults, window, cx| {
                this.search_within_results(window, cx)
            }))
            .on_action(cx.listener(|this, _: &SaveSearchAsFilter, window, cx| {
                let text = this.search_text(cx);
                if !text.is_empty() {
                    saved_searches::save_as_filter(text, this.options.regex, window, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &EditPredefinedFilters, window, cx| {
                saved_searches::edit_filters(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ToggleFreezeMain, _, cx| this.toggle_freeze(false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleFreezeFiltered, _, cx| this.toggle_freeze(true, cx)),
            )
            .on_action(cx.listener(|this, _: &go_to_line::Open, window, cx| {
                this.open_go_to_line(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &crate::table::ToggleTableMode, window, cx| {
                    let on = !this.is_table_mode();
                    this.set_table_mode(on, cx);
                    // The results view it hides can't keep the focus.
                    if on && this.filtered.focus_handle(cx).contains_focused(window, cx) {
                        let focus = this.main.focus_handle(cx);
                        window.focus(&focus, cx);
                    }
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::table::TableColumns, window, cx| {
                    this.table_request(TableRequest::Columns, window, cx)
                }),
            )
            .flex()
            .flex_col()
            .child({
                let table_mode = self.is_table_mode();
                // Table mode (#53): only the table, the search bar below.
                let views = if table_mode {
                    gpui_component::v_flex()
                        .size_full()
                        .child(self.render_table_strip(window, cx))
                        .children(hide_bar)
                        .child(div().flex_1().min_h_0().child(self.main.clone()))
                        .into_any_element()
                } else {
                    v_resizable("crawler-split")
                        .with_state(&self.split)
                        .child(
                            resizable_panel().child(
                                gpui_component::v_flex()
                                    .size_full()
                                    .children(hide_bar)
                                    .child(div().flex_1().min_h_0().child(self.main.clone())),
                            ),
                        )
                        .child(
                            resizable_panel()
                                .size(px(self.filtered_height))
                                .children(bottom),
                        )
                        .into_any_element()
                };
                // View > Notes: the notes panel on the right (#56).
                let content = if crate::notes::mode(cx) {
                    h_resizable("notes-split")
                        .with_state(&self.notes_split)
                        .child(resizable_panel().child(views))
                        .child(
                            resizable_panel()
                                .size(px(320.))
                                .size_range(px(200.)..px(900.))
                                .child(self.notes.clone()),
                        )
                        .into_any_element()
                } else {
                    views.into_any_element()
                };
                div().flex_1().min_h_0().child(content)
            })
            .children(self.qf.open.then(|| {
                div()
                    .id("quick-find")
                    // Esc in the bar's input closes the bar (klogg: Cancel).
                    .capture_action(cx.listener(
                        |this, _: &gpui_component::input::Escape, window, cx| {
                            this.close_quick_find(window, cx);
                            cx.stop_propagation();
                        },
                    ))
                    .child(self.render_quick_find(cx))
            }))
            .children(self.go_to.open.then(|| {
                div()
                    .id("go-to-line")
                    .capture_action(cx.listener(
                        |this, _: &gpui_component::input::Escape, window, cx| {
                            this.close_go_to_line(window, cx);
                            cx.stop_propagation();
                        },
                    ))
                    .child(self.render_go_to_line(cx))
            }))
    }
}

impl Focusable for Crawler {
    fn focus_handle(&self, cx: &gpui::App) -> gpui::FocusHandle {
        self.main.focus_handle(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use kloggr_core::Selection;
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    struct TempLog(PathBuf);

    impl TempLog {
        /// Line `i` is "line i", with " ERROR" when `i % 3 == 0` and
        /// " error" when `i % 3 == 1`.
        fn new(name: &str, lines: usize) -> Self {
            let path =
                std::env::temp_dir().join(format!("kloggr-crawler-{}-{name}", std::process::id()));
            let text: String = (0..lines)
                .map(|i| match i % 3 {
                    0 => format!("line {i} ERROR\n"),
                    1 => format!("line {i} error\n"),
                    _ => format!("line {i} a.b\n"),
                })
                .collect();
            std::fs::write(&path, text).unwrap();
            Self(path)
        }
    }

    impl TempLog {
        fn with_text(name: &str, text: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("kloggr-crawler-{}-{name}", std::process::id()));
            std::fs::write(&path, text).unwrap();
            Self(path)
        }
    }

    impl Drop for TempLog {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn crawler<'a>(
        cx: &'a mut TestAppContext,
        log: &TempLog,
    ) -> (Entity<Crawler>, &'a mut VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.bind_keys(log_view::key_bindings());
            cx.bind_keys(key_bindings());
            cx.bind_keys(go_to_line::key_bindings());
            cx.bind_keys(follow::key_bindings());
        });
        let file = Arc::new(LogFile::open(&log.0).unwrap());
        let (crawler, cx) = cx.add_window_view(Crawler::new);
        crawler.update_in(cx, |c, window, cx| {
            c.set_log(Some(file), cx);
            let focus = c.main.focus_handle(cx);
            window.focus(&focus, cx);
        });
        cx.run_until_parked();
        (crawler, cx)
    }

    fn search(
        crawler: &Entity<Crawler>,
        cx: &mut VisualTestContext,
        text: &str,
        options: SearchOptions,
    ) -> Vec<usize> {
        crawler.update_in(cx, |c, window, cx| {
            c.options = options;
            c.set_search_text(text, window, cx);
            c.start_search(window, cx);
        });
        cx.run_until_parked();
        matches(crawler, cx)
    }

    fn matches(crawler: &Entity<Crawler>, cx: &mut VisualTestContext) -> Vec<usize> {
        crawler.read_with(cx, |c, cx| c.filter().read(cx).matches().iter().collect())
    }

    fn info(crawler: &Entity<Crawler>, cx: &mut VisualTestContext) -> SearchInfo {
        crawler.read_with(cx, |c, _| c.info().clone())
    }

    fn selection(view: &Entity<LogView>, cx: &mut VisualTestContext) -> Selection {
        view.read_with(cx, |v, _| v.selection().clone())
    }

    #[gpui::test]
    fn search_fills_filtered_view(cx: &mut TestAppContext) {
        let log = TempLog::new("fill", 30);
        let (crawler, cx) = crawler(cx, &log);
        let found = search(&crawler, cx, "ERROR", SearchOptions::default());
        assert_eq!(found, (0..30).step_by(3).collect::<Vec<_>>());
        assert_eq!(
            info(&crawler, cx),
            SearchInfo {
                text: "10 matches found".into(),
                ..SearchInfo::default()
            }
        );
        assert!(!crawler.read_with(cx, |c, _| c.is_searching()));
        let rows = crawler.read_with(cx, |c, cx| c.filter().read(cx).row_count());
        assert_eq!(rows, 10);
    }

    #[gpui::test]
    fn search_options(cx: &mut TestAppContext) {
        let log = TempLog::new("options", 9);
        let (crawler, cx) = crawler(cx, &log);
        let o = SearchOptions::default();
        let ignore_case = SearchOptions {
            match_case: false,
            ..o
        };
        assert_eq!(
            search(&crawler, cx, "error", ignore_case),
            [0, 1, 3, 4, 6, 7]
        );
        // Regex: `.` matches any character; plain text: only a dot.
        assert_eq!(search(&crawler, cx, "4.e", o), [4]);
        let plain = SearchOptions { regex: false, ..o };
        assert_eq!(search(&crawler, cx, "4.e", plain), Vec::<usize>::new());
        assert_eq!(search(&crawler, cx, "a.b", plain), [2, 5, 8]);
        let inverse = SearchOptions { inverse: true, ..o };
        assert_eq!(search(&crawler, cx, "error|ERROR", inverse), [2, 5, 8]);
        let boolean = SearchOptions {
            boolean: true,
            match_case: false,
            ..o
        };
        assert_eq!(
            search(&crawler, cx, r#""error" and not("line [0-3] ")"#, boolean),
            [4, 6, 7]
        );
        assert_eq!(info(&crawler, cx).text, "3 matches found");
        assert_eq!(search(&crawler, cx, "a.b", plain).len(), 3);
        assert_eq!(search(&crawler, cx, "line 8 ", o), [8]);
        assert_eq!(info(&crawler, cx).text, "1 match found");
    }

    #[gpui::test]
    fn invalid_pattern_and_empty_search(cx: &mut TestAppContext) {
        let log = TempLog::new("invalid", 9);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        assert!(search(&crawler, cx, "a(b", SearchOptions::default()).is_empty());
        let info = info(&crawler, cx);
        assert!(info.error, "{info:?}");
        assert!(info.text.starts_with("Error in expression: "), "{info:?}");
        // One line in the status bar; the whole message in the tooltip.
        assert_eq!(info.text, "Error in expression: unclosed group");
        assert!(info.detail.unwrap().contains("a(b"));

        search(&crawler, cx, "ERROR", SearchOptions::default());
        assert!(search(&crawler, cx, "", SearchOptions::default()).is_empty());
        assert_eq!(super::tests::info(&crawler, cx), SearchInfo::default());
    }

    /// Open selection in new tab from the filtered view (issue #69): the
    /// selected matches, written to a temporary file the crawler asks to open.
    #[gpui::test]
    fn open_filtered_selection_in_tab(cx: &mut TestAppContext) {
        let log = TempLog::new("open-selection", 9);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        let filtered = crawler.read_with(cx, |c, _| c.filtered_view().clone());
        cx.update(|window, cx| {
            let focus = filtered.focus_handle(cx);
            window.focus(&focus, cx);
        });
        let opened = Rc::new(RefCell::new(None));
        let _events = cx.update(|_, cx| {
            let opened = opened.clone();
            cx.subscribe(&crawler, move |_, event: &CrawlerEvent, _| {
                if let CrawlerEvent::OpenFile(path) = event {
                    *opened.borrow_mut() = Some(path.clone());
                }
            })
        });
        // Matches on lines 4 and 7 (rows 1 and 2).
        cx.simulate_keystrokes("down shift-down");
        cx.dispatch_action(crate::log_view::OpenSelectionInTab);
        for _ in 0..500 {
            cx.run_until_parked();
            if opened.borrow().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let path = opened
            .borrow()
            .clone()
            .expect("asked to open the selection");
        let name = log.0.file_stem().unwrap().to_string_lossy().into_owned();
        assert_eq!(
            path.file_name().unwrap().to_string_lossy(),
            format!("{name} 2 filtered lines")
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "line 3 ERROR\nline 6 ERROR\n"
        );
        std::fs::remove_file(path).unwrap();
    }

    #[gpui::test]
    fn filtered_selection_shows_line_in_main_view(cx: &mut TestAppContext) {
        let log = TempLog::new("sync", 300);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        let (main, filtered) = crawler.read_with(cx, |c, _| {
            (c.main_view().clone(), c.filtered_view().clone())
        });
        cx.update(|window, cx| {
            let focus = filtered.focus_handle(cx);
            window.focus(&focus, cx);
        });
        // After the search, the row of the current line (0) is selected.
        assert_eq!(selection(&filtered, cx), Selection::Line(0));
        cx.simulate_keystrokes("down down down");
        assert_eq!(selection(&filtered, cx), Selection::Line(3));
        assert_eq!(selection(&main, cx), Selection::Line(9));
        cx.simulate_keystrokes("ctrl-end");
        assert_eq!(selection(&main, cx), Selection::Line(297));
        let vp = main.read_with(cx, |v, _| v.viewport());
        assert!(vp.visible_lines().contains(&297), "{vp:?}");

        // Copy from the filtered view copies the file's lines.
        cx.simulate_keystrokes("shift-up secondary-shift-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("295: line 294 ERROR\n298: line 297 ERROR")
        );

        // A new search keeps the filtered view near the line last selected.
        search(&crawler, cx, "line \\d+ [eE]", SearchOptions::default());
        let row = filtered.read_with(cx, |v, _| v.selection().clone());
        let line = crawler.read_with(cx, |c, cx| {
            c.filter()
                .read(cx)
                .line_at(row.lines().map_or(0, |r| *r.start()))
        });
        assert_eq!(line, Some(294));
    }

    #[gpui::test]
    fn focus_results_after_a_search(cx: &mut TestAppContext) {
        let log = TempLog::new("focus-results", 30);
        let (crawler, cx) = crawler(cx, &log);
        let filtered_focused = |cx: &mut VisualTestContext| {
            crawler.update_in(cx, |c, window, cx| {
                c.filtered_view().focus_handle(cx).is_focused(window)
            })
        };
        search(&crawler, cx, "ERROR", SearchOptions::default());
        assert!(!filtered_focused(cx));
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.search.focus_results = true;
            Preferences::set(o, None, cx);
        });
        search(&crawler, cx, "ERROR", SearchOptions::default());
        assert!(filtered_focused(cx));
        // The arrows go through the results, and the main view follows.
        cx.simulate_keystrokes("down down");
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        assert_eq!(selection(&main, cx), Selection::Line(6));
    }

    #[gpui::test]
    fn selecting_a_result_scrolls_the_main_view_to_the_match(cx: &mut TestAppContext) {
        // klogg issue #767: the match is far to the right on odd lines.
        let log = TempLog::new("match-column", 0);
        let pad = "x".repeat(2000);
        let text: String = (0..20)
            .map(|i| match i % 2 {
                0 => format!("line {i} NEEDLE {pad}\n"),
                _ => format!("line {i} {pad} NEEDLE\n"),
            })
            .collect();
        std::fs::write(&log.0, text).unwrap();
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "NEEDLE", SearchOptions::default());
        let (main, filtered) = crawler.read_with(cx, |c, _| {
            (c.main_view().clone(), c.filtered_view().clone())
        });
        cx.update(|window, cx| {
            let focus = filtered.focus_handle(cx);
            window.focus(&focus, cx);
        });
        let left = |cx: &mut VisualTestContext| main.read_with(cx, |v, _| v.viewport().left());
        cx.simulate_keystrokes("down");
        assert_eq!(selection(&main, cx), Selection::Line(1));
        let start = "line 1 ".len() + 2000 + 1;
        let vp = main.read_with(cx, |v, _| v.viewport());
        assert!(
            vp.left() <= start && start + "NEEDLE".len() <= vp.left() + vp.cols(),
            "{vp:?}"
        );
        // Back to a match near the start of its line: scrolled just enough
        // to show it, as quick find does.
        cx.simulate_keystrokes("down");
        assert_eq!(selection(&main, cx), Selection::Line(2));
        assert_eq!(left(cx), "line 2 ".len());
    }

    #[gpui::test]
    fn marks(cx: &mut TestAppContext) {
        let log = TempLog::new("marks", 30);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        let marks = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).marks().iter().collect())
        };
        let rows = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).rows().iter().collect())
        };

        // Select lines 1..=2 in the main view and mark them.
        cx.simulate_keystrokes("down down shift-down m");
        assert_eq!(marks(cx), [1, 2]);
        assert_eq!(rows(cx)[..4], [0, 1, 2, 3]);
        cx.simulate_keystrokes("ctrl-end m");
        assert_eq!(marks(cx), [1, 2, 29]);

        // Visibility: Alt+2 = marks, Alt+3 = matches, Alt+1 = both; v cycles.
        cx.simulate_keystrokes("alt-2");
        assert_eq!(rows(cx), [1, 2, 29]);
        cx.simulate_keystrokes("alt-3");
        assert_eq!(rows(cx).len(), 10);
        cx.simulate_keystrokes("v");
        assert_eq!(rows(cx).len(), 13);
        cx.simulate_keystrokes("shift-v");
        assert_eq!(rows(cx).len(), 10);

        // [ and ] jump between marks.
        cx.simulate_keystrokes("[");
        assert_eq!(selection(&main, cx), Selection::Line(2));
        cx.simulate_keystrokes("[ [");
        assert_eq!(selection(&main, cx), Selection::Line(1));
        cx.simulate_keystrokes("]");
        assert_eq!(selection(&main, cx), Selection::Line(2));

        // m on marked lines unmarks them; a new search keeps marks.
        cx.simulate_keystrokes("m");
        assert_eq!(marks(cx), [1, 29]);
        search(&crawler, cx, "a.b", SearchOptions::default());
        assert_eq!(marks(cx), [1, 29]);
    }

    #[gpui::test]
    fn option_keys_and_focus_search(cx: &mut TestAppContext) {
        let log = TempLog::new("keys", 3);
        let (crawler, cx) = crawler(cx, &log);
        cx.simulate_keystrokes("alt-4 alt-5 alt-6 alt-7");
        assert_eq!(
            crawler.read_with(cx, |c, _| c.options()),
            SearchOptions {
                match_case: false,
                regex: false,
                inverse: true,
                boolean: true,
                auto_refresh: false
            }
        );
        cx.simulate_keystrokes("secondary-s");
        let focused = crawler.update_in(cx, |c, window, cx| {
            c.input.focus_handle(cx).is_focused(window)
        });
        assert!(focused);
        // Keys typed in the search box are text, not shortcuts; enter searches.
        cx.simulate_keystrokes("4 5 6 7 1 enter");
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.input.read(cx).value().to_string()),
            "45671"
        );
        cx.simulate_keystrokes("backspace backspace backspace backspace backspace l i n e enter");
        cx.run_until_parked();
        // Boolean mode is on (Alt+7): a word needs no quotes (#19).
        let info = info(&crawler, cx);
        assert!(!info.error, "{info:?}");
        assert!(crawler.read_with(cx, |c, _| c.options().boolean));
    }

    #[gpui::test]
    fn reopening_reruns_the_search(cx: &mut TestAppContext) {
        let log = TempLog::new("rerun", 9);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        crawler.update(cx, |c, cx| c.toggle_marks_for_test(4, cx));
        let other = TempLog::new("rerun2", 6);
        let file = Arc::new(LogFile::open(&other.0).unwrap());
        crawler.update(cx, |c, cx| c.set_log(Some(file), cx));
        cx.run_until_parked();
        assert_eq!(matches(&crawler, cx), [0, 3]);
        let marks = crawler.read_with(cx, |c, cx| c.filter().read(cx).marks().len());
        assert_eq!(marks, 0);
    }

    #[gpui::test]
    fn digits_then_g_jump_to_a_line(cx: &mut TestAppContext) {
        let log = TempLog::new("digits", 300);
        let (crawler, cx) = crawler(cx, &log);
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        // Digits are a line number, not the visibility shortcuts.
        cx.simulate_keystrokes("1 2 3 g");
        assert_eq!(selection(&main, cx), Selection::Line(122));
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.filter().read(cx).visibility()),
            Visibility::MarksAndMatches
        );
        // A count before j / k.
        cx.simulate_keystrokes("1 0 j");
        assert_eq!(selection(&main, cx), Selection::Line(132));
        cx.simulate_keystrokes("3 k");
        assert_eq!(selection(&main, cx), Selection::Line(129));
        cx.simulate_keystrokes("j");
        assert_eq!(selection(&main, cx), Selection::Line(130));
        // g alone: the first line; past the end: the last.
        cx.simulate_keystrokes("g");
        assert_eq!(selection(&main, cx), Selection::Line(0));
        cx.simulate_keystrokes("9 9 9 9 g");
        assert_eq!(selection(&main, cx), Selection::Line(299));
    }

    #[gpui::test]
    fn digits_in_the_filtered_view_are_file_lines(cx: &mut TestAppContext) {
        let log = TempLog::new("digits-filtered", 30);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        let (main, filtered) = crawler.read_with(cx, |c, _| {
            (c.main_view().clone(), c.filtered_view().clone())
        });
        crawler.update_in(cx, |c, window, cx| {
            let focus = c.filtered.focus_handle(cx);
            window.focus(&focus, cx);
        });
        // Matches are lines 0, 3, 6, ...; line 8 (8g) is not one, so the
        // row of line 6 (row 2) is selected, and the main view follows.
        cx.simulate_keystrokes("8 g");
        assert_eq!(selection(&filtered, cx), Selection::Line(2));
        assert_eq!(selection(&main, cx), Selection::Line(6));
    }

    #[gpui::test]
    fn ctrl_l_jumps_in_both_views(cx: &mut TestAppContext) {
        let log = TempLog::new("ctrl-l", 30);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        let (main, filtered) = crawler.read_with(cx, |c, _| {
            (c.main_view().clone(), c.filtered_view().clone())
        });
        cx.simulate_keystrokes("secondary-l");
        assert!(crawler.read_with(cx, |c, _| c.go_to.open));
        // Not a number: an error, the box stays open.
        cx.simulate_keystrokes("x enter");
        assert!(crawler.read_with(cx, |c, _| c.go_to.open && c.go_to.error.is_some()));
        cx.simulate_keystrokes("backspace 1 3 enter");
        assert!(crawler.read_with(cx, |c, _| !c.go_to.open));
        assert_eq!(selection(&main, cx), Selection::Line(12));
        assert_eq!(selection(&filtered, cx), Selection::Line(4));
        // The focus is back in the view: keys are view commands again.
        cx.simulate_keystrokes("j");
        assert_eq!(selection(&main, cx), Selection::Line(13));
        // Esc closes without jumping.
        cx.simulate_keystrokes("secondary-l 5 escape");
        assert!(crawler.read_with(cx, |c, _| !c.go_to.open));
        assert_eq!(selection(&main, cx), Selection::Line(13));
    }

    #[gpui::test]
    fn search_matches_are_highlighted(cx: &mut TestAppContext) {
        let log = TempLog::new("highlight", 9);
        let (crawler, cx) = crawler(cx, &log);
        let highlighted = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| {
                (
                    c.main_view().read(cx).has_search_highlight(),
                    c.filtered_view().read(cx).has_search_highlight(),
                )
            })
        };
        assert_eq!(highlighted(cx), (false, false));
        search(&crawler, cx, "ERROR", SearchOptions::default());
        assert_eq!(highlighted(cx), (true, true));
        // As in klogg: no highlight for excluding patterns.
        let inverse = SearchOptions {
            inverse: true,
            ..SearchOptions::default()
        };
        search(&crawler, cx, "ERROR", inverse);
        assert_eq!(highlighted(cx), (false, false));
        let boolean = SearchOptions {
            boolean: true,
            ..SearchOptions::default()
        };
        // Unlike klogg, boolean patterns highlight their sub-patterns
        // (`docs/decisions.md`).
        search(&crawler, cx, "\"ERROR\" or \"a\"", boolean);
        assert_eq!(highlighted(cx), (true, true));
        // An invalid pattern or an empty search clears it.
        search(&crawler, cx, "ERROR", SearchOptions::default());
        search(&crawler, cx, "(", SearchOptions::default());
        assert_eq!(highlighted(cx), (false, false));
        search(&crawler, cx, "ERROR", SearchOptions::default());
        search(&crawler, cx, "", SearchOptions::default());
        assert_eq!(highlighted(cx), (false, false));
    }

    fn append(log: &TempLog, text: &str) {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&log.0)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    /// What the watcher does when the file changes.
    fn file_changed(crawler: &Entity<Crawler>, cx: &mut VisualTestContext) {
        let tx = crawler.read_with(cx, |c, _| c.watch.changed.clone().unwrap());
        tx.try_send(()).unwrap();
        cx.run_until_parked();
    }

    fn line_count(crawler: &Entity<Crawler>, cx: &mut VisualTestContext) -> usize {
        crawler.read_with(cx, |c, _| c.log().unwrap().line_count())
    }

    #[gpui::test]
    fn polling_picks_up_changes(cx: &mut TestAppContext) {
        let log = TempLog::new("poll", 3);
        let (crawler, cx) = crawler(cx, &log);
        let set = |cx: &mut VisualTestContext, poll: bool, ms: u32| {
            cx.update(|_, cx| {
                let mut o = Preferences::get(cx).clone();
                o.file.poll = poll;
                o.file.poll_interval_ms = ms;
                Preferences::set(o, None, cx);
            });
            cx.run_until_parked();
        };
        set(cx, false, 2000);
        append(&log, "more\n");
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(10));
        cx.run_until_parked();
        assert_eq!(
            line_count(&crawler, cx),
            3,
            "nothing checks without polling"
        );

        // Turning polling on restarts the watch; each interval checks.
        set(cx, true, 500);
        assert!(crawler.read_with(cx, |c, _| c.watch.settings.1));
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(600));
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 4);
        append(&log, "again\n");
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(600));
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 5);
    }

    #[gpui::test]
    fn growth_keeps_the_view_and_follow_sticks_to_the_bottom(cx: &mut TestAppContext) {
        let log = TempLog::new("grow", 200);
        let (crawler, cx) = crawler(cx, &log);
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        cx.simulate_keystrokes("down down down");
        let top = main.read_with(cx, |v, _| v.viewport().top());
        append(&log, "new 200\nnew 201\n");
        file_changed(&crawler, cx);
        assert_eq!(line_count(&crawler, cx), 202);
        assert_eq!(selection(&main, cx), Selection::Line(2));
        assert_eq!(main.read_with(cx, |v, _| v.viewport().top()), top);

        // f: follow; the view goes to the bottom and stays there.
        cx.simulate_keystrokes("f");
        assert!(crawler.read_with(cx, |c, _| c.following));
        let at_bottom = |cx: &mut VisualTestContext| {
            main.read_with(cx, |v, _| {
                let vp = v.viewport();
                vp.top() >= vp.max_top() - 1e-6 && vp.max_top() > 0.
            })
        };
        append(&log, &"more\n".repeat(100));
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 302);
        assert!(at_bottom(cx));
        // Scrolling up stops the view tailing, not following the file
        // (#49): new lines don't move it.
        cx.simulate_keystrokes("pageup");
        assert!(crawler.read_with(cx, |c, _| c.following));
        assert!(!main.read_with(cx, |v, _| v.is_following()));
        let top = main.read_with(cx, |v, _| v.viewport().top());
        append(&log, &"later\n".repeat(50));
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(main.read_with(cx, |v, _| v.viewport().top()), top);
        // Shift+G: tailing again at once.
        cx.simulate_keystrokes("shift-g");
        assert!(main.read_with(cx, |v, _| v.is_following()));
        // Ctrl+L jumps elsewhere: the view stops tailing; the file is still
        // followed.
        crawler.update(cx, |c, cx| c.go_to_line(5, cx));
        assert!(crawler.read_with(cx, |c, _| c.following));
        assert!(!main.read_with(cx, |v, _| v.is_following()));
        // Back at the bottom by scrolling: tailing again.
        cx.simulate_keystrokes("ctrl-end");
        assert!(main.read_with(cx, |v, _| v.is_following()));
        // f: the file isn't followed any more.
        cx.simulate_keystrokes("f");
        assert!(!crawler.read_with(cx, |c, _| c.following));
        assert!(!main.read_with(cx, |v, _| v.is_following()));
        // Not following: Shift+G twice, to the bottom, then following
        // (klogg).
        cx.simulate_keystrokes("pageup shift-g");
        assert!(!crawler.read_with(cx, |c, _| c.following));
        cx.simulate_keystrokes("shift-g");
        assert!(crawler.read_with(cx, |c, _| c.following));
        assert!(main.read_with(cx, |v, _| v.is_following()));
    }

    /// #49: while the file is followed, the filtered view goes on tailing
    /// new matches when the main view is scrolled up, or moved by a click
    /// on a match.
    #[gpui::test]
    fn each_view_tails_on_its_own(cx: &mut TestAppContext) {
        let log = TempLog::new("tail-each", 300);
        let (crawler, cx) = crawler(cx, &log);
        let (main, filtered) = crawler.read_with(cx, |c, _| {
            (c.main_view().clone(), c.filtered_view().clone())
        });
        let on = SearchOptions {
            auto_refresh: true,
            ..SearchOptions::default()
        };
        search(&crawler, cx, "ERROR", on);
        crawler.update(cx, |c, cx| c.set_follow(true, cx));
        cx.run_until_parked();
        main.update(cx, |v, cx| v.scroll_for_test(-50., cx));
        assert!(crawler.read_with(cx, |c, _| c.following));
        assert!(!main.read_with(cx, |v, _| v.is_following()));
        assert!(filtered.read_with(cx, |v, _| v.is_following()));
        let top = main.read_with(cx, |v, _| v.viewport().top());
        append(&log, &"x ERROR new\n".repeat(80));
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(main.read_with(cx, |v, _| v.viewport().top()), top);
        let at_bottom = |v: &LogView| {
            let vp = v.viewport();
            vp.max_top() > 0. && vp.top() >= vp.max_top() - 1e-6
        };
        assert!(filtered.read_with(cx, |v, _| at_bottom(v)));
        assert!(filtered.read_with(cx, |v, _| v.is_following()));
    }

    /// #48: separators under the last line, kept as the file grows, jumped
    /// to with `{` `}`, gone when the file is replaced.
    #[gpui::test]
    fn separators(cx: &mut TestAppContext) {
        let log = TempLog::new("separators", 10);
        let (crawler, cx) = crawler(cx, &log);
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        cx.dispatch_action(follow::InsertSeparator);
        append(&log, "a\nb\nc\n");
        file_changed(&crawler, cx);
        cx.dispatch_action(follow::InsertSeparator);
        // Twice at the same place: once.
        cx.dispatch_action(follow::InsertSeparator);
        assert_eq!(
            &*crawler.read_with(cx, |c, _| c.separators.clone()),
            [9, 12]
        );
        assert_eq!(&*main.read_with(cx, |v, _| v.separators()), [9, 12]);
        // `}` from the top: the line after the first separator; `{` back.
        cx.simulate_keystrokes("ctrl-home }");
        assert_eq!(selection(&main, cx), Selection::Line(10));
        cx.simulate_keystrokes("}");
        assert_eq!(selection(&main, cx), Selection::Line(12));
        cx.simulate_keystrokes("{");
        assert_eq!(selection(&main, cx), Selection::Line(10));
        cx.dispatch_action(follow::ClearSeparators);
        assert!(main.read_with(cx, |v, _| v.separators().is_empty()));
        cx.dispatch_action(follow::InsertSeparator);
        crawler.update(cx, |c, cx| c.reload_file(cx));
        cx.run_until_parked();
        assert!(crawler.read_with(cx, |c, _| c.separators.is_empty()));
    }

    #[gpui::test]
    fn auto_refresh_searches_new_lines(cx: &mut TestAppContext) {
        let log = TempLog::new("refresh", 6);
        let (crawler, cx) = crawler(cx, &log);
        assert_eq!(
            search(&crawler, cx, "ERROR", SearchOptions::default()),
            [0, 3]
        );
        // Off (klogg's default): new lines are not searched.
        append(&log, "x ERROR\n");
        file_changed(&crawler, cx);
        assert_eq!(matches(&crawler, cx), [0, 3]);
        // On: the lines added since the last search are.
        let on = SearchOptions {
            auto_refresh: true,
            ..SearchOptions::default()
        };
        assert_eq!(search(&crawler, cx, "ERROR", on), [0, 3, 6]);
        append(&log, "y\nz ERR");
        file_changed(&crawler, cx);
        assert_eq!(matches(&crawler, cx), [0, 3, 6]);
        // The incomplete last line is searched again once it grows.
        append(&log, "OR\n");
        file_changed(&crawler, cx);
        assert_eq!(matches(&crawler, cx), [0, 3, 6, 8]);
        assert_eq!(info(&crawler, cx).text, "4 matches found");
    }

    #[gpui::test]
    fn search_limits(cx: &mut TestAppContext) {
        let log = TempLog::new("limits", 12);
        let (crawler, cx) = crawler(cx, &log);
        // From the selected line 4 to line 7 (1-based), both included.
        cx.simulate_keystrokes("4 g");
        cx.dispatch_action(log_view::SetSearchStart);
        cx.simulate_keystrokes("7 g");
        cx.dispatch_action(log_view::SetSearchEnd);
        assert_eq!(crawler.read_with(cx, |c, _| c.search_limits.clone()), 3..7);
        assert_eq!(
            search(&crawler, cx, "ERROR", SearchOptions::default()),
            [3, 6]
        );

        // A start after the end drops the end.
        cx.simulate_keystrokes("1 0 g");
        cx.dispatch_action(log_view::SetSearchStart);
        assert_eq!(search(&crawler, cx, "ERROR", SearchOptions::default()), [9]);

        cx.dispatch_action(log_view::ClearSearchLimits);
        assert_eq!(
            search(&crawler, cx, "ERROR", SearchOptions::default()),
            [0, 3, 6, 9]
        );
    }

    #[gpui::test]
    fn exclude_field(cx: &mut TestAppContext) {
        let log = TempLog::new("exclude", 9);
        let (crawler, cx) = crawler(cx, &log);
        let set_exclude = |cx: &mut VisualTestContext, text: &str| {
            crawler.update_in(cx, |c, window, cx| {
                c.exclude_input
                    .update(cx, |i, cx| i.set_value(text.to_owned(), window, cx))
            });
        };
        set_exclude(cx, "line [36]");
        // Hidden, the field excludes nothing.
        assert_eq!(
            search(&crawler, cx, "ERROR", SearchOptions::default()),
            [0, 3, 6]
        );
        assert!(cx.debug_bounds("exclude-row").is_none());
        crawler.update_in(cx, |c, window, cx| c.set_show_exclude(true, window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("exclude-row").is_some());
        assert_eq!(search(&crawler, cx, "ERROR", SearchOptions::default()), [0]);
        let title = crawler.read_with(cx, |c, _| c.results[0].title.clone());
        assert_eq!(title, "Find \"ERROR\" without \"line [36]\"");
        // With the boolean option and bare words (#19).
        set_exclude(cx, "line 8");
        let boolean = SearchOptions {
            boolean: true,
            ..SearchOptions::default()
        };
        assert_eq!(
            search(&crawler, cx, "line and not ERROR", boolean),
            [1, 2, 4, 5, 7]
        );
        // A bad exclusion shows as an error.
        set_exclude(cx, "(");
        assert!(search(&crawler, cx, "ERROR", SearchOptions::default()).is_empty());
        assert!(info(&crawler, cx).error);
    }

    /// The search box, its × and its ▾ are one control, as high as the
    /// box, the ▾ at its end (#199).
    #[gpui::test]
    fn history_button_ends_the_box(cx: &mut TestAppContext) {
        let log = TempLog::new("history-button", 5);
        let (_crawler, cx) = crawler(cx, &log);
        let bx = cx.debug_bounds("search-box").expect("drawn");
        let button = cx.debug_bounds("history-button").expect("drawn");
        assert_eq!(button.right(), bx.right(), "{bx:?} {button:?}");
        assert_eq!(button.top(), bx.top(), "{bx:?} {button:?}");
        assert_eq!(button.bottom(), bx.bottom(), "{bx:?} {button:?}");
        let clear = cx.debug_bounds("clear-search").expect("drawn");
        assert_eq!(clear.right(), button.left(), "{clear:?} {button:?}");
        assert_eq!(clear.size.height, bx.size.height, "{clear:?} {bx:?}");
    }

    /// Lines before and after each match from the search bar (#14): shown
    /// at once, also in the next results tab; the count stays the matches'.
    #[gpui::test]
    fn context_lines(cx: &mut TestAppContext) {
        let log = TempLog::new("context", 20);
        let (crawler, cx) = crawler(cx, &log);
        let rows = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).rows().iter().collect())
        };
        let set = |cx: &mut VisualTestContext, before: &str, after: &str| {
            crawler.update_in(cx, |c, window, cx| {
                c.context_before
                    .update(cx, |i, cx| i.set_value(before.to_owned(), window, cx));
                c.context_after
                    .update(cx, |i, cx| i.set_value(after.to_owned(), window, cx));
                c.context_edited(cx);
            });
        };
        assert_eq!(
            search(&crawler, cx, "^line (5|12) ", SearchOptions::default()),
            [5, 12]
        );
        assert_eq!(rows(cx), [5, 12]);
        set(cx, "1", "2");
        assert_eq!(rows(cx), [4, 5, 6, 7, 11, 12, 13, 14]);
        assert_eq!(info(&crawler, cx).text, "2 matches found");
        crawler.read_with(cx, |c, cx| {
            let f = c.filter().read(cx);
            assert!(f.kind(4).context && !f.kind(5).context);
        });
        // Not a number: that field keeps its last value; empty is 0.
        set(cx, "x", "");
        assert_eq!(rows(cx), [4, 5, 11, 12]);
        // It shows with a red border (#195).
        let errors = |cx: &mut VisualTestContext| {
            crawler.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            (
                cx.debug_bounds("context-before-error").is_some(),
                cx.debug_bounds("context-after-error").is_some(),
            )
        };
        assert_eq!(errors(cx), (true, false));
        set(cx, "99", "100");
        assert_eq!(errors(cx), (false, true));
        set(cx, "x", "");
        set(cx, "1", "");
        assert_eq!(errors(cx), (false, false));
        // A new search, and the next results tab, keep them.
        assert_eq!(
            search(&crawler, cx, "^line 9 ", SearchOptions::default()),
            [9]
        );
        assert_eq!(rows(cx), [8, 9]);
        crawler.update_in(cx, |c, window, cx| {
            c.keep_results = true;
            c.new_results(window, cx);
        });
        assert_eq!(
            search(&crawler, cx, "^line 3 ", SearchOptions::default()),
            [3]
        );
        assert_eq!(rows(cx), [2, 3]);
    }

    /// The Clear button empties the search box and keeps the results (#122).
    #[gpui::test]
    fn clear_button_empties_the_search_box(cx: &mut TestAppContext) {
        let log = TempLog::new("clear", 9);
        let (crawler, cx) = crawler(cx, &log);
        assert_eq!(
            search(&crawler, cx, "ERROR", SearchOptions::default()),
            [0, 3, 6]
        );
        let shown = info(&crawler, cx).text;
        crawler.update_in(cx, |c, window, cx| c.clear_search_text(window, cx));
        cx.run_until_parked();
        crawler.update_in(cx, |c, window, cx| {
            assert_eq!(c.search_text(cx), "");
            assert_eq!(c.results.len(), 1);
            assert!(c.input.focus_handle(cx).is_focused(window));
        });
        assert_eq!(info(&crawler, cx).text, shown);
    }

    /// #189: with whole records, a record leaves out its hidden lines, in
    /// the results and in the count.
    #[gpui::test]
    fn records_leave_out_hidden_lines(cx: &mut TestAppContext) {
        let log = TempLog::new("records-hidden", 1);
        std::fs::write(
            &log.0,
            "== 1 start\nERROR one\n  at x\n  detail\n== 2 next\nINFO two\n",
        )
        .unwrap();
        let (crawler, cx) = crawler(cx, &log);
        let rows = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).rows().iter().collect())
        };
        crawler.update_in(cx, |c, window, cx| {
            c.show_hide_bar(window, cx);
            c.hide.saved.text = "  at ".into();
            c.hide.saved.regex = false;
            c.set_hide_on(true, cx);
        });
        cx.run_until_parked();
        // Turned on after the search, then searched again.
        assert_eq!(search(&crawler, cx, "ERROR", SearchOptions::default()), [1]);
        crawler.update_in(cx, |c, window, cx| {
            c.click_records_toggle(window, cx);
            c.fill_records_popup("^==", "10", false, window, cx);
            c.show_records(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(rows(cx), [0, 1, 3]);
        assert_eq!(search(&crawler, cx, "ERROR", SearchOptions::default()), [1]);
        assert_eq!(rows(cx), [0, 1, 3]);
        assert_eq!(info(&crawler, cx).text, "1 match found (3 lines)");
        // Search hidden lines: the whole record.
        crawler.update(cx, |c, cx| c.change_hide(|s| s.search_hidden = true, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), [0, 1, 2, 3]);
    }

    /// #194: context lines are the lines shown in the main view.
    #[gpui::test]
    fn context_leaves_out_hidden_lines(cx: &mut TestAppContext) {
        let log = TempLog::new("context-hidden", 1);
        std::fs::write(&log.0, "a\nDEBUG x\nb\nERROR\nDEBUG y\nc\nd\ne\n").unwrap();
        let (crawler, cx) = crawler(cx, &log);
        let rows = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).rows().iter().collect())
        };
        crawler.update(cx, |c, cx| {
            c.context = (2, 2);
            c.apply_context(cx);
        });
        assert_eq!(search(&crawler, cx, "ERROR", SearchOptions::default()), [3]);
        assert_eq!(rows(cx), [1, 2, 3, 4, 5]);
        crawler.update_in(cx, |c, window, cx| {
            c.show_hide_bar(window, cx);
            c.hide.saved.text = "DEBUG".into();
            c.hide.saved.regex = false;
            c.set_hide_on(true, cx);
        });
        cx.run_until_parked();
        // Two shown lines on each side.
        assert_eq!(rows(cx), [0, 2, 3, 5, 6]);
        // Search hidden lines: every line counts.
        crawler.update(cx, |c, cx| c.change_hide(|s| s.search_hidden = true, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), [1, 2, 3, 4, 5]);
        // Shown again: every line counts too.
        crawler.update(cx, |c, cx| c.change_hide(|s| s.search_hidden = false, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), [0, 2, 3, 5, 6]);
        cx.dispatch_action(crate::hide::ToggleHiddenLines);
        cx.run_until_parked();
        assert_eq!(rows(cx), [1, 2, 3, 4, 5]);
    }

    /// Every results tab leaves the hidden lines out of its context, and a
    /// followed file's new lines count once they are checked (#196).
    #[gpui::test]
    fn hidden_context_in_other_tabs_and_while_following(cx: &mut TestAppContext) {
        let log = TempLog::new("context-hidden-tabs", 1);
        std::fs::write(&log.0, "a\nDEBUG x\nb\nERROR\nDEBUG y\nc\nd\ne\n").unwrap();
        let (crawler, cx) = crawler(cx, &log);
        let rows = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).rows().iter().collect())
        };
        crawler.update(cx, |c, cx| {
            c.context = (2, 2);
            c.apply_context(cx);
        });
        crawler.update_in(cx, |c, window, cx| {
            c.show_hide_bar(window, cx);
            c.hide.saved.text = "DEBUG".into();
            c.hide.saved.regex = false;
            c.set_hide_on(true, cx);
        });
        cx.run_until_parked();
        assert_eq!(search(&crawler, cx, "ERROR", SearchOptions::default()), [3]);
        assert_eq!(rows(cx), [0, 2, 3, 5, 6]);
        // Keep results: the new tab leaves them out too.
        crawler.update(cx, |c, _| c.keep_results = true);
        assert_eq!(search(&crawler, cx, "d", SearchOptions::default()), [6]);
        assert_eq!(crawler.read_with(cx, |c, _| c.current_results), 1);
        assert_eq!(rows(cx), [3, 5, 6, 7]);
        // Switching tabs keeps it, both ways.
        crawler.update_in(cx, |c, window, cx| c.show_results(0, window, cx));
        assert_eq!(rows(cx), [0, 2, 3, 5, 6]);
        crawler.update_in(cx, |c, window, cx| c.show_results(1, window, cx));
        assert_eq!(rows(cx), [3, 5, 6, 7]);
        // Following: the context after `d` reaches the new lines, without
        // the new DEBUG line (shown until it is checked).
        crawler.update(cx, |c, cx| c.set_follow(true, cx));
        append(&log, "DEBUG z\nf\n");
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(rows(cx), [3, 5, 6, 7, 9]);
    }

    /// Hide matching lines (#10): the main view leaves them out, the
    /// search skips them unless Search hidden lines, Ctrl+H shows them
    /// all, new lines are checked, and the session keeps the pattern.
    #[gpui::test]
    fn hide_matching_lines(cx: &mut TestAppContext) {
        let log = TempLog::new("hide", 12);
        let (crawler, cx) = crawler(cx, &log);
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        let shown = |cx: &mut VisualTestContext| main.read_with(cx, |v, cx| v.shown_lines(cx));
        let every: Vec<usize> = (0..12).collect();
        let kept: Vec<usize> = (0..12).filter(|i| i % 3 != 2).collect();
        // Lines "line 2 a.b", "line 5 a.b", ... are hidden.
        crawler.update_in(cx, |c, window, cx| {
            c.show_hide_bar(window, cx);
            c.hide.saved.text = "a.b".into();
            c.hide.saved.regex = false;
            c.set_hide_on(true, cx);
        });
        cx.run_until_parked();
        assert_eq!(shown(cx), kept);
        let text = crawler.read_with(cx, |c, cx| c.hidden_text(cx));
        assert_eq!(text, "4 lines hidden");
        // Selecting a hidden line selects the next shown one; copy maps
        // rows to lines.
        main.update(cx, |v, cx| v.show_line(5, cx));
        let copied = main.read_with(cx, |v, cx| v.selected_text_for_test(cx));
        assert_eq!(copied.as_deref(), Some("line 6 ERROR"));
        // The search skips them and says how many it left out.
        let all_lines = SearchOptions::default();
        assert_eq!(search(&crawler, cx, "line", all_lines), kept);
        assert_eq!(
            info(&crawler, cx).text,
            "8 matches found (4 in hidden lines)"
        );
        // Search hidden lines: everything; opening one shows its line.
        crawler.update(cx, |c, cx| c.change_hide(|s| s.search_hidden = true, cx));
        cx.run_until_parked();
        assert_eq!(matches(&crawler, cx), every);
        crawler.update(cx, |c, cx| c.unhide_line(2, cx));
        assert!(shown(cx).contains(&2));
        crawler.update(cx, |c, cx| c.change_hide(|s| s.search_hidden = false, cx));
        cx.run_until_parked();
        // Ctrl+H shows every line, and the search runs again; again hides.
        cx.dispatch_action(crate::hide::ToggleHiddenLines);
        cx.run_until_parked();
        assert_eq!(shown(cx), every);
        assert_eq!(matches(&crawler, cx), every);
        // The bar names the key, and follows a change of it (#186).
        let text = crawler.read_with(cx, |c, cx| c.hidden_text(cx));
        let key = crate::shortcuts::display("ctrl-h");
        assert_eq!(text, format!("every line shown ({key} hides them)"));
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.shortcuts
                .insert("crawler.toggle_hidden_lines".into(), vec!["alt-h".into()]);
            Preferences::set(o, None, cx);
        });
        let text = crawler.read_with(cx, |c, cx| c.hidden_text(cx));
        let key = crate::shortcuts::display("alt-h");
        assert_eq!(text, format!("every line shown ({key} hides them)"));
        cx.dispatch_action(crate::hide::ToggleHiddenLines);
        cx.run_until_parked();
        assert_eq!(shown(cx), kept);
        cx.dispatch_action(crate::hide::ToggleHiddenLines);
        cx.run_until_parked();
        assert_eq!(shown(cx), every);
        cx.dispatch_action(crate::hide::ToggleHiddenLines);
        cx.run_until_parked();
        assert_eq!(shown(cx), kept);
        assert_eq!(matches(&crawler, cx), kept);
        // New lines are checked as the file grows.
        crawler.update(cx, |c, cx| c.set_follow(true, cx));
        append(&log, "line 12 a.b\nline 13 ERROR\n");
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert!(!shown(cx).contains(&12) && shown(cx).contains(&13));
        // The session keeps the pattern; a bad one is an error.
        let saved = crawler.read_with(cx, |c, cx| c.context(cx).hide).unwrap();
        assert_eq!(
            (saved.text.as_str(), saved.on, saved.regex),
            ("a.b", true, false)
        );
        crawler.update(cx, |c, cx| {
            c.hide.saved.regex = true;
            c.hide.saved.text = "(".into();
            c.apply_hide(cx);
        });
        cx.run_until_parked();
        assert_eq!(shown(cx).len(), 14);
        assert!(
            crawler
                .read_with(cx, |c, cx| c.hidden_text(cx))
                .starts_with("Error")
        );
        // ✕: every line, the bar closed.
        crawler.update(cx, |c, cx| c.close_hide_bar(cx));
        assert!(crawler.read_with(cx, |c, _| !c.hide.bar && !c.hide.saved.on));
    }

    /// Whole records (#16): each match shows its record, dimmed like
    /// context lines; on after a search, the records are found then; a
    /// followed file's last record grows with its new lines.
    #[gpui::test]
    fn whole_records(cx: &mut TestAppContext) {
        let log = TempLog::new("records", 0);
        std::fs::write(
            &log.0,
            "2026-12-30 11:02:44 INFO start\n\
             2026-12-30 11:02:45 ERROR Order 4471 failed\n\
             java.lang.IllegalStateException: stock\n\
             \tat Stock.take(Stock.java:52)\n\
             Caused by: deadlock detected\n\
             2026-12-30 11:02:46 INFO Order 4472 placed\n",
        )
        .unwrap();
        let (crawler, cx) = crawler(cx, &log);
        let rows = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).rows().iter().collect())
        };
        let on = SearchOptions {
            auto_refresh: true,
            ..SearchOptions::default()
        };
        assert_eq!(search(&crawler, cx, "ERROR", on), [1]);
        assert_eq!(rows(cx), [1]);
        // Turned on after the search.
        crawler.update(cx, |c, cx| c.set_whole_records(true, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), [1, 2, 3, 4]);
        assert_eq!(info(&crawler, cx).text, "1 match found (4 lines)");
        crawler.read_with(cx, |c, cx| {
            let f = c.filter().read(cx);
            assert!(f.kind(3).context && !f.kind(1).context);
        });
        // A line of the trace gives the whole record too.
        assert_eq!(search(&crawler, cx, "deadlock", on), [4]);
        assert_eq!(rows(cx), [1, 2, 3, 4]);
        // New lines that continue the last record are added to it.
        crawler.update(cx, |c, cx| c.set_follow(true, cx));
        append(
            &log,
            "\tat Thread.run\n2026-12-30 11:02:47 deadlock again\n",
        );
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(rows(cx), [1, 2, 3, 4, 7]);
        assert_eq!(matches(&crawler, cx), [4, 7]);
        // Off: the matches alone.
        crawler.update(cx, |c, cx| c.set_whole_records(false, cx));
        assert_eq!(rows(cx), [4, 7]);
        assert_eq!(info(&crawler, cx).text, "2 matches found");
    }

    /// The Whole records toggle (#16, 2027-01-01): a click while off opens
    /// the popup, prefilled from the options, then from the values last
    /// shown; a bad pattern or count can't be shown; Show records turns it
    /// on with those values and searches again; a click while on turns it
    /// off at once; Cancel changes nothing; Use as default writes Options.
    #[gpui::test]
    fn records_toggle_and_popup(cx: &mut TestAppContext) {
        use crate::records_toggle::PopupError;
        let log = TempLog::new("records-toggle", 0);
        std::fs::write(
            &log.0,
            "== 1 start\nERROR one\n  detail\n== 2 next\nINFO two\n",
        )
        .unwrap();
        let (crawler, cx) = crawler(cx, &log);
        let rows = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).rows().iter().collect())
        };
        let default = cx.read(|cx| crate::preferences::Preferences::get(cx).search.clone());
        assert_eq!(search(&crawler, cx, "ERROR", SearchOptions::default()), [1]);
        // Off: the popup opens with the defaults; nothing is on yet.
        crawler.update_in(cx, |c, window, cx| c.click_records_toggle(window, cx));
        cx.run_until_parked();
        // As high as its contents: it ends under its buttons (#187).
        let popup = cx.debug_bounds("records-popup").expect("drawn");
        let buttons = cx.debug_bounds("records-buttons").expect("drawn");
        assert!(
            popup.bottom() - buttons.bottom() < px(20.),
            "{popup:?} {buttons:?}"
        );
        crawler.read_with(cx, |c, cx| {
            assert!(!c.whole_records && c.records_popup.is_some());
            assert_eq!(
                c.popup_values(cx),
                Ok((default.record_start.clone(), default.record_lines))
            );
        });
        // A bad pattern, then a bad count.
        crawler.update_in(cx, |c, window, cx| {
            c.fill_records_popup("(", "10", false, window, cx)
        });
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.popup_values(cx)),
            Err(PopupError::Start)
        );
        crawler.update_in(cx, |c, window, cx| {
            c.fill_records_popup("^==", "1", false, window, cx);
            c.show_records(window, cx);
        });
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.popup_values(cx)),
            Err(PopupError::Lines)
        );
        assert!(crawler.read_with(cx, |c, _| !c.whole_records));
        // Cancel: nothing changes.
        crawler.update(cx, |c, cx| c.close_records_popup(cx));
        assert!(crawler.read_with(cx, |c, _| c.records_popup.is_none() && !c.whole_records));
        // Show records: on, with this tab's values.
        crawler.update_in(cx, |c, window, cx| {
            c.click_records_toggle(window, cx);
            c.fill_records_popup("^==", "10", false, window, cx);
            c.show_records(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(rows(cx), [0, 1, 2]);
        crawler.read_with(cx, |c, cx| {
            assert!(c.whole_records && c.records_popup.is_none());
            assert_eq!(c.record_values(cx), ("^==".to_owned(), 10));
        });
        // The options are unchanged without Use as default.
        assert_eq!(
            cx.read(|cx| crate::preferences::Preferences::get(cx)
                .search
                .record_start
                .clone()),
            default.record_start
        );
        // A click while on turns it off, with no popup.
        crawler.update_in(cx, |c, window, cx| c.click_records_toggle(window, cx));
        assert!(crawler.read_with(cx, |c, _| !c.whole_records && c.records_popup.is_none()));
        assert_eq!(rows(cx), [1]);
        // Opened again: the values last shown; Use as default saves them.
        crawler.update_in(cx, |c, window, cx| c.open_records_popup(window, cx));
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.popup_values(cx)),
            Ok(("^==".to_owned(), 10))
        );
        crawler.update_in(cx, |c, window, cx| {
            c.fill_records_popup("^== ", "20", true, window, cx);
            c.show_records(window, cx);
        });
        cx.run_until_parked();
        let saved = cx.read(|cx| crate::preferences::Preferences::get(cx).search.clone());
        assert_eq!(
            (saved.record_start.as_str(), saved.record_lines),
            ("^==", 20)
        );
        assert_eq!(rows(cx), [0, 1, 2]);
        // A press on the toggle while the popup is open only closes it.
        crawler.update_in(cx, |c, window, cx| {
            c.open_records_popup(window, cx);
            c.press_records_toggle(gpui::point(px(1.), px(1.)));
            c.click_records_toggle(window, cx);
        });
        assert!(crawler.read_with(cx, |c, _| c.records_popup.is_none() && c.whole_records));
        // Chosen without Use as default, then the defaults change in
        // Options: the new defaults win, in this tab and in the popup.
        crawler.update_in(cx, |c, window, cx| {
            c.open_records_popup(window, cx);
            c.fill_records_popup("^INFO", "5", false, window, cx);
            c.show_records(window, cx);
        });
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.record_values(cx)),
            ("^INFO".to_owned(), 5)
        );
        cx.update(|_, cx| {
            let mut options = crate::preferences::Preferences::get(cx).clone();
            options.search.record_start = "^ERROR".into();
            options.search.record_lines = 30;
            crate::preferences::Preferences::set(options, None, cx);
        });
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.record_values(cx)),
            ("^ERROR".to_owned(), 30)
        );
        crawler.update_in(cx, |c, window, cx| c.open_records_popup(window, cx));
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.popup_values(cx)),
            Ok(("^ERROR".to_owned(), 30))
        );
    }

    /// Search within results (#20): each search scans the matches of the
    /// tab it was started from, in a new tab with the file's line numbers.
    #[gpui::test]
    fn search_within_results(cx: &mut TestAppContext) {
        let log = TempLog::new("within", 30);
        let (crawler, cx) = crawler(cx, &log);
        let ignore_case = SearchOptions {
            match_case: false,
            ..SearchOptions::default()
        };
        let errors: Vec<usize> = (0..30).filter(|i| i % 3 != 2).collect();
        assert_eq!(search(&crawler, cx, "error", ignore_case), errors);
        let within = |text: &str, cx: &mut VisualTestContext| {
            crawler.update_in(cx, |c, window, cx| {
                assert!(c.can_search_within(cx));
                c.set_search_text(text, window, cx);
                c.search_within_results(window, cx);
            });
            cx.run_until_parked();
            matches(&crawler, cx)
        };
        // "1" alone would also find "line 2 a.b"-style lines with a 1.
        let ones: Vec<usize> = errors
            .iter()
            .copied()
            .filter(|i| i.to_string().contains('1'))
            .collect();
        assert_eq!(within("line .*1", cx), ones);
        crawler.update(cx, |c, _| c.options.match_case = true);
        let upper: Vec<usize> = ones.iter().copied().filter(|i| i % 3 == 0).collect();
        assert_eq!(within("ERROR", cx), upper);
        let titles = |cx: &mut VisualTestContext| -> Vec<String> {
            crawler.read_with(cx, |c, _| {
                c.results.iter().map(|r| r.title.clone()).collect()
            })
        };
        assert_eq!(
            titles(cx),
            [
                "Find \"error\"",
                "Find \"line .*1\" in \"error\"",
                "Find \"ERROR\" in \"line .*1\""
            ]
        );
        // The session keeps the searches each tab ran within.
        let (saved, current) = crawler.read_with(cx, |c, _| c.saved_searches());
        assert_eq!(current, 2);
        let chain: Vec<&str> = saved[2].within.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(chain, ["error", "line .*1"]);
        assert!(!saved[2].within[0].match_case);
        assert!(saved[0].within.is_empty());
        // Back to the first tab and again to the last: a new search there
        // replaces the tab's own ("ERROR") and still searches within the
        // searches above it, from the file (their lines aren't kept).
        crawler.update_in(cx, |c, window, cx| c.show_results(0, window, cx));
        crawler.update_in(cx, |c, window, cx| {
            assert!(c.within.is_empty());
            c.show_results(2, window, cx);
        });
        assert_eq!(
            search(&crawler, cx, "line 1", SearchOptions::default()),
            [1, 10, 12, 13, 15, 16, 18, 19]
        );
        assert_eq!(titles(cx)[2], "Find \"line 1\" in \"line .*1\"");
        // Nothing to search within: an empty tab, or while searching.
        crawler.update_in(cx, |c, window, cx| {
            c.set_search_text("nothing here", window, cx);
            c.start_search(window, cx);
        });
        cx.run_until_parked();
        crawler.read_with(cx, |c, cx| assert!(!c.can_search_within(cx)));
    }

    #[gpui::test]
    fn keep_results_opens_a_tab_per_search(cx: &mut TestAppContext) {
        let log = TempLog::new("keep", 9);
        let (crawler, cx) = crawler(cx, &log);
        let tabs = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, _| {
                let titles: Vec<String> = c.results.iter().map(|r| r.title.clone()).collect();
                (titles, c.current_results)
            })
        };
        assert_eq!(
            search(&crawler, cx, "ERROR", SearchOptions::default()),
            [0, 3, 6]
        );
        crawler.update(cx, |c, cx| c.toggle_marks_for_test(1, cx));

        // Alt+9, then a search: a new tab with its own matches, and the
        // same marks (they are the file's, unlike klogg's).
        cx.simulate_keystrokes("alt-9");
        assert!(crawler.read_with(cx, |c, _| c.keep_results));
        assert_eq!(
            search(&crawler, cx, "a.b", SearchOptions::default()),
            [2, 5, 8]
        );
        assert_eq!(
            tabs(cx),
            (vec!["Find \"ERROR\"".into(), "Find \"a.b\"".into()], 1)
        );
        let marks = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).marks().iter().collect())
        };
        assert_eq!(marks(cx), [1]);
        // A mark set in the second tab shows in the first one too.
        crawler.update(cx, |c, cx| c.toggle_marks_for_test(4, cx));
        // Keep Results applies to one search.
        assert!(crawler.read_with(cx, |c, _| !c.keep_results));
        let ignore_case = SearchOptions {
            match_case: false,
            ..SearchOptions::default()
        };
        assert_eq!(search(&crawler, cx, "line 1", ignore_case), [1]);
        assert_eq!(tabs(cx).0.len(), 2);

        // Back to the first tab: its results, marks and pattern, also in
        // the search bar (klogg issues #746, #781).
        let bar = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| (c.search_text(cx), c.options.match_case))
        };
        crawler.update_in(cx, |c, window, cx| c.show_results(0, window, cx));
        assert_eq!(bar(cx), ("ERROR".into(), true));
        assert_eq!(matches(&crawler, cx), [0, 3, 6]);
        let pattern = crawler.read_with(cx, |c, _| c.last_pattern.as_ref().map(|p| p.text.clone()));
        assert_eq!((marks(cx), pattern.as_deref()), (vec![1, 4], Some("ERROR")));
        // Unmarking in the first tab unmarks in the second.
        crawler.update(cx, |c, cx| c.toggle_marks_for_test(1, cx));
        crawler.update_in(cx, |c, window, cx| c.show_results(1, window, cx));
        assert_eq!(marks(cx), [4]);
        assert_eq!(bar(cx), ("line 1".into(), false));
        crawler.update_in(cx, |c, window, cx| c.show_results(0, window, cx));

        // Closing the current tab shows the next one; the last one stays.
        crawler.update_in(cx, |c, window, cx| c.close_results(0, window, cx));
        assert_eq!(tabs(cx), (vec!["Find \"line 1\"".into()], 0));
        assert_eq!(matches(&crawler, cx), [1]);
        crawler.update_in(cx, |c, window, cx| c.close_results(0, window, cx));
        assert_eq!(tabs(cx).0.len(), 1);

        // Alt+8 toggles auto-refresh.
        cx.simulate_keystrokes("alt-8");
        assert!(crawler.read_with(cx, |c, _| c.options().auto_refresh));
    }

    #[gpui::test]
    fn split_between_the_views(cx: &mut TestAppContext) {
        let log = TempLog::new("split", 9);
        let (crawler, cx) = crawler(cx, &log);
        let sizes = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| {
                c.split
                    .read(cx)
                    .sizes()
                    .iter()
                    .map(|s| f32::from(*s))
                    .collect::<Vec<_>>()
            })
        };
        let before = sizes(cx);
        assert_eq!(before.len(), 2);
        cx.simulate_keystrokes("- - +");
        cx.run_until_parked();
        let after = sizes(cx);
        assert!(
            (after[0] - (before[0] - 10.)).abs() < 0.5,
            "{before:?} {after:?}"
        );

        // Save splitter position: the default for new tabs.
        cx.dispatch_action(log_view::SaveSplitterPosition);
        let saved = cx.update(|_, cx| Preferences::get(cx).view.filtered_height);
        assert!((saved - after[1]).abs() < 0.5);
        // Remembered per file in the session.
        let height = crawler.read_with(cx, |c, cx| c.context(cx).filtered_height);
        assert_eq!(height, Some(after[1] as u32));
    }

    #[gpui::test]
    fn selection_start_end_and_exit_view(cx: &mut TestAppContext) {
        let log = TempLog::new("selstart", 9);
        let (crawler, cx) = crawler(cx, &log);
        let main = crawler.read_with(cx, |c, _| c.main.clone());
        // Set selection start on line 2, Set selection end on line 6.
        cx.simulate_keystrokes("2 g");
        cx.dispatch_action(log_view::SetSelectionStart);
        cx.simulate_keystrokes("6 g");
        cx.dispatch_action(log_view::SetSelectionEnd);
        assert_eq!(
            selection(&main, cx),
            Selection::Range {
                start: 1,
                end: 5,
                anchor: 1
            }
        );

        // Space moves the focus to the other view and back.
        let filtered_focused = |cx: &mut VisualTestContext| {
            let view = crawler.read_with(cx, |c, _| c.filtered.clone());
            cx.update(|window, cx| view.focus_handle(cx).is_focused(window))
        };
        cx.simulate_keystrokes("space");
        assert!(filtered_focused(cx));
        cx.simulate_keystrokes("space");
        assert!(!filtered_focused(cx));
    }

    #[gpui::test]
    fn hovering_a_result_flashes_the_overview(cx: &mut TestAppContext) {
        let log = TempLog::new("hover", 9);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        let (main, filtered) = crawler.read_with(cx, |c, _| (c.main.clone(), c.filtered.clone()));
        let flashed = |cx: &mut VisualTestContext| main.read_with(cx, |v, _| v.overview_flash());
        // The second result row is line 3.
        let (margin, text) = filtered.read_with(cx, |v, _| v.margin_and_text_points(1.));
        cx.simulate_mouse_move(margin, None, Modifiers::none());
        assert_eq!(flashed(cx), Some(3));
        cx.simulate_mouse_move(text, None, Modifiers::none());
        assert_eq!(flashed(cx), None);
        // Below the last result.
        let (below, _) = filtered.read_with(cx, |v, _| v.margin_and_text_points(5.));
        cx.simulate_mouse_move(below, None, Modifiers::none());
        assert_eq!(flashed(cx), None);
    }

    #[gpui::test]
    fn hiding_ansi_sequences(cx: &mut TestAppContext) {
        let log = TempLog::new("ansi", 1);
        std::fs::write(&log.0, "\x1b[31mERROR\x1b[0m: a\nERROR: b\n").unwrap();
        let (crawler, cx) = crawler(cx, &log);
        let regex = SearchOptions::default();
        assert_eq!(search(&crawler, cx, "^ERROR:", regex), [1]);
        // Options > Hide ANSI colour sequences: shown and searched without.
        cx.update(|window, cx| {
            let mut options = Preferences::get(cx).clone();
            options.view.ansi = kloggr_core::options::AnsiMode::Hide;
            Preferences::set(options, Some(window), cx);
        });
        cx.run_until_parked();
        assert_eq!(matches(&crawler, cx), [0, 1]);
        let text = crawler.read_with(cx, |c, _| {
            c.log().unwrap().line_text(0).unwrap().into_owned()
        });
        assert_eq!(text, "ERROR: a");
        // Show colours (#44) searches the text without the codes too.
        cx.update(|window, cx| {
            let mut options = Preferences::get(cx).clone();
            options.view.ansi = kloggr_core::options::AnsiMode::Colors;
            Preferences::set(options, Some(window), cx);
        });
        cx.run_until_parked();
        assert_eq!(search(&crawler, cx, "^ERROR:", regex), [0, 1]);
        assert!(
            search(
                &crawler,
                cx,
                "[31m",
                SearchOptions {
                    regex: false,
                    ..regex
                }
            )
            .is_empty()
        );
        // As text, the codes are searched.
        cx.update(|window, cx| {
            let mut options = Preferences::get(cx).clone();
            options.view.ansi = kloggr_core::options::AnsiMode::Text;
            Preferences::set(options, Some(window), cx);
        });
        cx.run_until_parked();
        assert_eq!(
            search(
                &crawler,
                cx,
                "[31m",
                SearchOptions {
                    regex: false,
                    ..regex
                }
            ),
            [0]
        );
    }

    #[cfg_attr(
        windows,
        ignore = "Windows refuses to truncate a mapped file (docs/decisions.md)"
    )]
    #[gpui::test]
    fn truncation_drops_marks_and_results(cx: &mut TestAppContext) {
        let log = TempLog::new("truncate", 9);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        crawler.update(cx, |c, cx| c.toggle_marks_for_test(4, cx));
        std::fs::write(&log.0, "a ERROR\nb\n").unwrap();
        file_changed(&crawler, cx);
        assert_eq!(line_count(&crawler, cx), 2);
        let (marks, rows) = crawler.read_with(cx, |c, cx| {
            let f = c.filter().read(cx);
            (f.marks().len(), f.row_count())
        });
        assert_eq!((marks, rows), (0, 0));
        assert!(crawler.read_with(cx, |c, _| c.last_pattern.is_none()));

        // With auto-refresh, the search runs again on the new content.
        let on = SearchOptions {
            auto_refresh: true,
            ..SearchOptions::default()
        };
        search(&crawler, cx, "ERROR", on);
        std::fs::write(&log.0, "ERROR\nERROR\nx\n").unwrap();
        file_changed(&crawler, cx);
        assert_eq!(matches(&crawler, cx), [0, 1]);
    }

    /// Clear Before and Show Whole File (#61): marks, colours, limits,
    /// separators and matches move with their lines and come back.
    #[gpui::test]
    fn clear_before_and_show_whole_file(cx: &mut TestAppContext) {
        let log = TempLog::new("clear-before", 12);
        let (crawler, cx) = crawler(cx, &log);
        search(&crawler, cx, "ERROR", SearchOptions::default());
        crawler.update(cx, |c, cx| {
            c.toggle_marks_for_test(1, cx);
            c.toggle_marks_for_test(7, cx);
            c.color_lines_op(LineOp::Set(2), &[8], cx);
            c.set_separators(Arc::from([2, 9]), cx);
            c.set_search_limits(4..11, cx);
        });
        let state = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| {
                let marks: Vec<usize> = c.filter().read(cx).marks().iter().collect();
                let colors: Vec<_> = c.color_lines.iter().collect();
                (
                    marks,
                    colors,
                    c.separators.to_vec(),
                    c.search_limits.clone(),
                )
            })
        };

        // From line 7 (1-based) on.
        cx.simulate_keystrokes("7 g");
        cx.dispatch_action(log_view::ClearBefore);
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 6);
        let first = crawler.read_with(cx, |c, _| {
            c.log().unwrap().line_text(0).unwrap().into_owned()
        });
        assert_eq!(first, "line 6 ERROR");
        assert_eq!(state(cx), (vec![1], vec![(2, 2)], vec![3], 0..5));
        assert_eq!(matches(&crawler, cx), [0, 3]);
        let labels = crawler.read_with(cx, |c, _| (c.part_label(), c.part_header(), c.is_part()));
        assert_eq!(
            labels,
            (
                Some("from line 7".into()),
                Some("6 earlier lines not shown".into()),
                true
            )
        );
        // Drawn above the lines of both views.
        cx.run_until_parked();
        assert!(cx.debug_bounds("part-header").is_some());
        let saved = crawler.read_with(cx, |c, cx| c.context(cx).part).unwrap();
        assert_eq!((saved.last_bytes, saved.hidden_lines), (None, Some(6)));

        // Again, from the part's line 3: the hidden lines add up.
        cx.simulate_keystrokes("3 g");
        cx.dispatch_action(log_view::ClearBefore);
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 4);
        assert_eq!(state(cx), (vec![], vec![(0, 2)], vec![1], 0..3));
        assert_eq!(
            crawler.read_with(cx, |c, _| c.part_label()),
            Some("from line 9".into())
        );

        // Show Whole File puts every mark and colour back on its line.
        crawler.update(cx, |c, cx| c.show_whole_file(cx));
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 12);
        let (marks, colors, ..) = state(cx);
        assert_eq!((marks, colors), (vec![1, 7], vec![(8, 2)]));
        assert!(!crawler.read_with(cx, |c, _| c.is_part()));
        assert!(crawler.read_with(cx, |c, cx| c.context(cx).part.is_none()));

        // Clear All Lines So Far: only what comes next shows.
        crawler.update(cx, |c, cx| c.clear_all_lines(cx));
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 0);
        assert_eq!(
            crawler.read_with(cx, |c, _| c.part_header()),
            Some("12 earlier lines not shown".into())
        );
        use std::io::Write as _;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&log.0)
            .unwrap()
            .write_all(b"new ERROR\n")
            .unwrap();
        file_changed(&crawler, cx);
        assert_eq!(line_count(&crawler, cx), 1);

        // A rewritten file: the cut no longer fits, the file shows whole.
        std::fs::write(&log.0, "x\ny\n").unwrap();
        file_changed(&crawler, cx);
        assert_eq!(line_count(&crawler, cx), 2);
        assert!(!crawler.read_with(cx, |c, _| c.is_part()));
    }

    /// #167: outside notes mode, a double-click on noted text opens notes
    /// mode and focuses that note (with several, the one that starts
    /// first); on other text it still selects a word.
    #[gpui::test]
    fn double_click_on_noted_text_edits_its_note(cx: &mut TestAppContext) {
        let log = TempLog::new("notes-double", 12);
        let (crawler, cx) = crawler(cx, &log);
        let (main, notes) = crawler.read_with(cx, |c, _| (c.main.clone(), c.notes.clone()));
        let make = |first: usize, count: usize, text: &str, cx: &mut VisualTestContext| {
            crawler.update_in(cx, |c, window, cx| {
                c.add_note(first, count, None, window, cx)
            });
            let id = notes.read_with(cx, |n, _| n.ids().last().cloned().unwrap());
            notes.update(cx, |n, cx| n.edited(&id, text.into(), cx));
            id
        };
        let outer = make(2, 4, "outer", cx);
        let inner = make(4, 1, "inner", cx);
        assert_ne!(outer, inner);
        crawler.update_in(cx, |_, window, cx| {
            crate::notes::set_mode(false, window, cx)
        });
        cx.run_until_parked();
        assert!(!cx.update(|_, cx| crate::notes::mode(cx)));

        let double = |row: f32, cx: &mut VisualTestContext| {
            let at = main.read_with(cx, |v, _| v.point_of(row, 1.)).unwrap();
            cx.simulate_click(at, Modifiers::none());
            cx.simulate_event(gpui::MouseDownEvent {
                button: gpui::MouseButton::Left,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 2,
                first_mouse: false,
            });
            cx.simulate_event(gpui::MouseUpEvent {
                button: gpui::MouseButton::Left,
                position: at,
                modifiers: Modifiers::none(),
                click_count: 2,
            });
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        };
        // Line 5 (row 4) has both notes: the outer one starts first.
        double(4., cx);
        assert!(cx.update(|_, cx| crate::notes::mode(cx)), "notes mode on");
        let (selected, focused) = cx.update(|window, cx| {
            let n = notes.read(cx);
            (n.selected_id(), n.is_editing(&outer, window, cx))
        });
        assert_eq!(selected.as_deref(), Some(outer.as_str()));
        assert!(focused, "its editor has the focus");

        // Text without a note: a word is selected, as before.
        crawler.update_in(cx, |_, window, cx| {
            crate::notes::set_mode(false, window, cx)
        });
        double(9., cx);
        assert!(!cx.update(|_, cx| crate::notes::mode(cx)));
        assert!(matches!(
            main.read_with(cx, |v, _| v.selection().clone()),
            Selection::Portion { line: 9, .. }
        ));
    }

    /// Notes (#56) stay on their lines through Clear Before and Show Whole
    /// File; empty ones are dropped; the export gives line and offset.
    #[gpui::test]
    fn notes_follow_their_lines(cx: &mut TestAppContext) {
        let log = TempLog::new("notes", 12);
        let (crawler, cx) = crawler(cx, &log);
        let (main, notes) = crawler.read_with(cx, |c, _| (c.main.clone(), c.notes.clone()));
        let spans = |cx: &mut VisualTestContext| {
            main.read_with(cx, |v, _| {
                v.notes()
                    .iter()
                    .map(|n| (n.lines.clone(), n.text.to_string()))
                    .collect::<Vec<_>>()
            })
        };
        crawler.update_in(cx, |c, window, cx| c.add_note(3, 2, None, window, cx));
        let id = notes.read_with(cx, |n, _| n.ids()[0].clone());
        notes.update(cx, |n, cx| n.edited(&id, "why?".into(), cx));
        assert_eq!(spans(cx), [(3..5, "why?".into())]);
        // An empty note is dropped when the next one is made.
        crawler.update_in(cx, |c, window, cx| c.add_note(8, 1, Some(2..4), window, cx));
        crawler.update_in(cx, |c, window, cx| c.add_note(9, 1, None, window, cx));
        assert_eq!(notes.read_with(cx, |n, _| n.ids().len()), 2);

        // Clear Before line 3 (1-based): the note moves to lines 1–2; past
        // it, the note is hidden; Show Whole File brings it back.
        crawler.update(cx, |c, cx| c.clear_before(2, cx));
        cx.run_until_parked();
        assert_eq!(spans(cx)[0], (1..3, "why?".into()));
        crawler.update(cx, |c, cx| c.clear_before(4, cx));
        cx.run_until_parked();
        assert!(
            spans(cx).iter().all(|(_, t)| t.is_empty()),
            "{:?}",
            spans(cx)
        );
        crawler.update(cx, |c, cx| c.show_whole_file(cx));
        cx.run_until_parked();
        assert_eq!(spans(cx)[0], (3..5, "why?".into()));

        let out = std::env::temp_dir().join(format!("kloggr-notes-export-{}", std::process::id()));
        notes.update(cx, |n, cx| n.export_to(&out, cx));
        let json = std::fs::read_to_string(&out).unwrap();
        std::fs::remove_file(&out).unwrap();
        // "line 0 ERROR\nline 1 error\nline 2 a.b\n" is 37 bytes.
        for part in [
            r#""line": 4,"#,
            r#""lines": 2,"#,
            r#""offset": 37,"#,
            r#""text": "line 3 ERROR\nline 4 error","#,
            r#""note": "why?""#,
        ] {
            assert!(json.contains(part), "{part} in {json}");
        }
    }

    /// A file extracted from an archive keeps its notes under the
    /// archive's path and the member's (#136), not the temporary copy's.
    #[gpui::test]
    fn notes_of_archive_members(cx: &mut TestAppContext) {
        let log = TempLog::new("member", 3);
        let dir = log.0.parent().unwrap().to_path_buf();
        let archive = PathBuf::from("/x/logs.zip");
        cx.update(|cx| {
            crate::archives::ArchiveMembers::record(
                &archive,
                &dir,
                std::slice::from_ref(&log.0),
                cx,
            )
        });
        let (crawler, cx) = crawler(cx, &log);
        let name = log.0.file_name().unwrap().to_string_lossy().into_owned();
        let saved_as =
            crawler.read_with(cx, |c, cx| c.notes.read(cx).saved_as().map(PathBuf::from));
        assert_eq!(
            saved_as,
            Some(PathBuf::from(format!("/x/logs.zip!/{name}")))
        );
    }

    /// Open Last (#57) on an open file, and a session part that no longer
    /// matches.
    #[gpui::test]
    fn open_last_and_saved_parts(cx: &mut TestAppContext) {
        let log = TempLog::new("open-last", 12);
        let (crawler, cx) = crawler(cx, &log);
        // "line 9 ERROR\nline 10 error\nline 11 a.b\n" is 39 bytes.
        crawler.update(cx, |c, cx| {
            c.open_part(kloggr_core::Start::LastBytes(40), cx)
        });
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 3);
        let labels = crawler.read_with(cx, |c, _| (c.part_label(), c.part_header()));
        assert_eq!(labels.0, Some("last 0.0 MB".into()));
        assert!(labels.1.unwrap().ends_with("skipped"));
        let saved = crawler.read_with(cx, |c, cx| c.context(cx).part).unwrap();
        assert_eq!(saved.last_bytes, Some(40));

        // A Clear Before part from the session that no longer matches: the
        // whole file, without the part's marks, and the status says so.
        let mut context = crawler.read_with(cx, |c, cx| c.context(cx));
        context.part = Some(kloggr_core::settings::SavedPart {
            offset: 5,
            check: 1,
            ..Default::default()
        });
        context.marks = vec![0];
        crawler.update(cx, |c, cx| {
            c.set_context(context, cx);
            c.set_log(Some(Arc::new(LogFile::open(&log.0).unwrap())), cx);
        });
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 12);
        let (marks, status) = crawler.read_with(cx, |c, cx| {
            (c.filter().read(cx).marks().len(), c.part_status())
        });
        assert_eq!(marks, 0);
        assert!(status.unwrap().contains("no longer matches"));
    }

    #[gpui::test]
    fn color_labels(cx: &mut TestAppContext) {
        use kloggr_core::search::find::Found;
        let log = TempLog::new("labels", 9);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| cx.bind_keys(crate::highlighters::key_bindings()));
        let (main, filtered) = crawler.read_with(cx, |c, _| (c.main.clone(), c.filtered.clone()));
        let select = |cx: &mut VisualTestContext, row: usize, cols: std::ops::Range<usize>| {
            main.update(cx, |v, cx| v.show_found(&Found { row, cols }, cx));
        };
        let label = |cx: &mut VisualTestContext, view: &Entity<LogView>, text: &str| {
            view.read_with(cx, |v, _| v.color_labels().label_of(text))
        };

        // "ERROR" in "line 0 ERROR": Ctrl+Shift+2 gives it label 2, in both
        // views; the same key again removes it.
        select(cx, 0, 7..12);
        cx.simulate_keystrokes("ctrl-shift-2");
        assert_eq!(label(cx, &main, "ERROR"), Some(1));
        assert_eq!(label(cx, &filtered, "ERROR"), Some(1));
        cx.simulate_keystrokes("ctrl-shift-5");
        assert_eq!(label(cx, &main, "ERROR"), Some(4));
        cx.simulate_keystrokes("ctrl-shift-5");
        assert_eq!(label(cx, &main, "ERROR"), None);

        // Ctrl+D: the next label of the cycle.
        cx.simulate_keystrokes("ctrl-d");
        assert_eq!(label(cx, &main, "ERROR"), Some(0));
        select(cx, 0, 0..4);
        cx.simulate_keystrokes("ctrl-d");
        assert_eq!(label(cx, &main, "line"), Some(1));

        // A single selected line labels the whole line; several lines don't.
        cx.simulate_keystrokes("down ctrl-shift-3");
        assert_eq!(label(cx, &main, "line 1 error"), Some(2));
        cx.simulate_keystrokes("shift-down ctrl-shift-4");
        assert!(crawler.read_with(cx, |c, _| c.color_labels.words()[3].is_empty()));

        // What X11 and Wayland send for Ctrl+Shift+1 and Ctrl+Shift+0 on a
        // US layout, and macOS too (the aliases are bound on both).
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            select(cx, 0, 0..4);
            cx.simulate_keystrokes("ctrl-!");
            assert_eq!(label(cx, &main, "line"), Some(0));
            cx.simulate_keystrokes("ctrl-)");
            assert!(crawler.read_with(cx, |c, _| c.color_labels.is_empty()));
        }

        // Ctrl+Shift+0 clears every label.
        select(cx, 0, 0..4);
        cx.simulate_keystrokes("ctrl-shift-1");
        cx.simulate_keystrokes("ctrl-shift-0");
        assert!(crawler.read_with(cx, |c, _| c.color_labels.is_empty()));
        assert!(filtered.read_with(cx, |v, _| v.color_labels().is_empty()));
    }

    #[gpui::test]
    fn color_lines(cx: &mut TestAppContext) {
        use kloggr_core::search::find::Found;
        let log = TempLog::new("color-lines", 9);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| cx.bind_keys(crate::highlighters::key_bindings()));
        let (main, filtered) = crawler.read_with(cx, |c, _| (c.main.clone(), c.filtered.clone()));
        let colors = |cx: &mut VisualTestContext, view: &Entity<LogView>| {
            view.read_with(cx, |v, _| v.color_lines().iter().collect::<Vec<_>>())
        };
        main.update(cx, |v, cx| v.show_found(&Found { row: 1, cols: 0..1 }, cx));

        // Alt+Shift+3 colours the line of the selection, in both views; the
        // same key again removes it.
        cx.simulate_keystrokes("alt-shift-3");
        assert_eq!(colors(cx, &main), [(1, 2)]);
        assert_eq!(colors(cx, &filtered), [(1, 2)]);
        cx.simulate_keystrokes("alt-shift-3");
        assert!(colors(cx, &main).is_empty());

        // Several lines; Alt+Shift+D: the next colour.
        cx.simulate_keystrokes("down shift-down alt-shift-1");
        assert_eq!(colors(cx, &main), [(2, 0), (3, 0)]);
        cx.simulate_keystrokes("alt-shift-d");
        assert_eq!(colors(cx, &main), [(2, 1), (3, 1)]);
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            // What X11, Wayland and macOS send for Alt+Shift+5 and +0.
            cx.simulate_keystrokes("alt-%");
            assert_eq!(colors(cx, &main), [(2, 4), (3, 4)]);
            cx.simulate_keystrokes("alt-)");
            assert!(colors(cx, &main).is_empty());
        }

        // Alt+Shift+0 removes the colour of the selection (where the
        // aliases aren't bound, the lines are still coloured here).
        cx.simulate_keystrokes("alt-shift-0");
        assert!(colors(cx, &main).is_empty());

        // Saved with the file; Alt+Shift+0 clears the selected lines only.
        cx.simulate_keystrokes("alt-shift-2");
        main.update(cx, |v, cx| v.show_found(&Found { row: 2, cols: 0..1 }, cx));
        cx.simulate_keystrokes("alt-shift-0");
        let context = crawler.read_with(cx, |c, cx| c.context(cx));
        assert_eq!(
            context
                .color_lines
                .iter()
                .map(|c| (c.line, c.color))
                .collect::<Vec<_>>(),
            [(3, 1)]
        );
        crawler.update(cx, |c, cx| c.color_lines_op(LineOp::ClearAll, &[], cx));
        assert!(colors(cx, &main).is_empty());
        crawler.update(cx, |c, cx| c.set_context(context, cx));
        assert_eq!(colors(cx, &filtered), [(3, 1)]);

        // Kept on Reload for the lines the file still has; dropped when
        // the file is replaced.
        crawler.update(cx, |c, cx| c.color_lines_op(LineOp::Set(0), &[0, 8], cx));
        std::fs::write(&log.0, "a\nb\nc\nd\n").unwrap();
        crawler.update(cx, |c, cx| c.reload_file(cx));
        cx.run_until_parked();
        assert_eq!(line_count(&crawler, cx), 4);
        assert_eq!(colors(cx, &main), [(0, 0), (3, 1)]);
        std::fs::write(&log.0, "x\n").unwrap();
        file_changed(&crawler, cx);
        assert!(colors(cx, &main).is_empty());
    }

    #[gpui::test]
    fn search_suggestions_from_history(cx: &mut TestAppContext) {
        let log = TempLog::new("suggest", 9);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| {
            SavedSearches::init(None, cx);
            SavedSearches::update(cx, |s| {
                for text in ["ERROR timeout", "WARN", "ERROR 5"] {
                    s.add_recent(text);
                }
            });
        });
        cx.dispatch_action(FocusSearch);
        let suggestions =
            |cx: &mut VisualTestContext| crawler.read_with(cx, |c, _| c.suggestions.clone());
        cx.simulate_input("ERR");
        assert_eq!(suggestions(cx), ["ERROR 5", "ERROR timeout"]);
        // Esc closes them (and doesn't reach Stop).
        cx.simulate_keystrokes("escape");
        assert!(suggestions(cx).is_empty());

        // Down, Down, Enter: the second one is searched.
        cx.simulate_input("O");
        assert_eq!(suggestions(cx).len(), 2);
        cx.simulate_keystrokes("down down enter");
        cx.run_until_parked();
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.search_text(cx)),
            "ERROR timeout"
        );
        assert!(suggestions(cx).is_empty());
        assert_eq!(
            crawler.read_with(cx, |c, _| c.last_pattern.clone().map(|p| p.text)),
            Some("ERROR timeout".to_owned())
        );
        // Case follows the search's option (case-sensitive by default).
        cx.update(|_, cx| SavedSearches::update(cx, |s| s.add_recent("error")));
        crawler.update_in(cx, |c, window, cx| c.set_search_text("", window, cx));
        cx.simulate_input("err");
        assert_eq!(suggestions(cx), ["error"], "not the ERROR ones");
    }

    #[gpui::test]
    fn selection_into_search_filters_and_history(cx: &mut TestAppContext) {
        use kloggr_core::search::find::Found;
        let log = TempLog::new("compose", 9);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| SavedSearches::init(None, cx));
        let main = crawler.read_with(cx, |c, _| c.main.clone());
        let select = |cx: &mut VisualTestContext, row: usize, cols: std::ops::Range<usize>| {
            main.update_in(cx, |v, window, cx| {
                v.show_found(&Found { row, cols }, cx);
                let focus = v.focus_handle(cx);
                window.focus(&focus, cx);
            });
        };
        let text = |cx: &mut VisualTestContext| crawler.read_with(cx, |c, cx| c.search_text(cx));

        // klogg: Shift+A adds, Shift+R replaces, Shift+E excludes.
        select(cx, 0, 7..12);
        cx.simulate_keystrokes("shift-a");
        assert_eq!(text(cx), "ERROR");
        select(cx, 2, 7..10);
        cx.simulate_keystrokes("shift-a");
        assert_eq!(text(cx), r"ERROR|a\.b");
        select(cx, 1, 7..12);
        cx.simulate_keystrokes("shift-r");
        assert_eq!(text(cx), "error");
        select(cx, 0, 0..4);
        cx.simulate_keystrokes("shift-e");
        assert_eq!(text(cx), r#""error" and not("line")"#);
        assert!(crawler.read_with(cx, |c, _| c.options.boolean));

        // Predefined filters: checking them builds the search.
        cx.update(|_, cx| {
            SavedSearches::update(cx, |s| {
                s.filters = vec![
                    PredefinedFilter {
                        name: "Errors".into(),
                        pattern: "ERROR".into(),
                        regex: true,
                        group: String::new(),
                    },
                    PredefinedFilter {
                        name: "Dots".into(),
                        pattern: "a.b".into(),
                        regex: false,
                        group: "Odd".into(),
                    },
                    PredefinedFilter {
                        name: "Lines".into(),
                        pattern: "line".into(),
                        regex: true,
                        group: "Odd".into(),
                    },
                ]
            })
        });
        crawler.update_in(cx, |c, window, cx| {
            c.options.boolean = false;
            c.set_search_pattern(String::new(), window, cx);
            c.toggle_filter(0, window, cx);
            assert_eq!(c.search_text(cx), "ERROR");
            c.toggle_filter(1, window, cx);
            assert_eq!(c.search_text(cx), r"ERROR|a\.b");
            c.toggle_filter(0, window, cx);
            assert_eq!(c.search_text(cx), r"a\.b");
            // A group (#22): one checked, so all get checked; then none.
            c.toggle_filter(0, window, cx);
            c.toggle_filter_group("Odd", window, cx);
            assert_eq!(c.search_text(cx), r"ERROR|a\.b|line");
            c.toggle_filter_group("Odd", window, cx);
            assert_eq!(c.search_text(cx), "ERROR");
            c.toggle_filter_group("None such", window, cx);
            assert_eq!(c.search_text(cx), "ERROR");
            c.toggle_filter(0, window, cx);
            c.toggle_filter(1, window, cx);
        });

        // Searches go into the history; picking one runs it.
        crawler.update_in(cx, |c, window, cx| c.start_search(window, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| SavedSearches::get(cx).history), [r"a\.b"]);
        cx.dispatch_action(UseSearch {
            text: "ERROR".into(),
        });
        cx.run_until_parked();
        assert_eq!(matches(&crawler, cx), [0, 3, 6]);
        assert_eq!(
            cx.update(|_, cx| SavedSearches::get(cx).history),
            ["ERROR", r"a\.b"]
        );
    }

    const LOGBACK: &str = "\
2027-01-02 09:58:00.158 [main] INFO  c.e.Api - started
2027-01-02 09:58:00.392 [worker-1] ERROR c.e.Orders - failed
java.lang.IllegalStateException: boom
\tat c.e.Orders.place(Orders.java:88)
2027-01-02 09:58:01.000 [main] WARN  c.e.Api - slow
";

    /// Table mode (#53): picks the format, draws the table, and off again
    /// gives the lines back; the strip shows only in table mode.
    #[gpui::test]
    fn table_mode_on_and_off(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-on", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        crawler.read_with(cx, |c, cx| {
            assert!(c.is_table_mode());
            let t = c.main.read(cx).table().expect("a table");
            assert_eq!(t.format().id, "builtin:logback-log4j");
            assert!(!t.chosen, "Auto");
            let names: Vec<_> = t.columns().iter().map(|c| t.names()[c.field]).collect();
            assert_eq!(
                names,
                ["time", "level", "logger", "message"],
                "thread hidden"
            );
        });
        assert!(cx.debug_bounds("table-strip").is_some());
        // Select All and copy: the original lines, not the cells.
        let copied = crawler.update(cx, |c, cx| {
            c.main.update(cx, |v, cx| {
                v.select_all(cx);
                v.selected_text_for_test(cx)
            })
        });
        assert_eq!(copied.as_deref(), Some(LOGBACK.trim_end()));
        crawler.update(cx, |c, cx| c.set_table_mode(false, cx));
        cx.run_until_parked();
        crawler.read_with(cx, |c, cx| assert!(c.main.read(cx).table().is_none()));
        assert!(cx.debug_bounds("table-strip").is_none());
    }

    /// Table mode (#53, the owner's choice A): the search keeps the rows
    /// with a match in any of their lines; the search bar is in the strip,
    /// without the results' controls; turning table mode off gives the
    /// results view its matches.
    #[gpui::test]
    fn the_search_filters_rows_in_table_mode(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-search", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        assert_eq!(
            search(&crawler, cx, "main", SearchOptions::default()),
            [0, 4]
        );
        let highlighted = |crawler: &Entity<Crawler>, cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| c.main.read(cx).has_search_highlight())
        };
        let shown = |crawler: &Entity<Crawler>, cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| c.main.read(cx).shown_lines(cx))
        };
        let below = cx.debug_bounds("search-split").unwrap();
        assert!(cx.debug_bounds("table-strip").is_none());

        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        assert!(highlighted(&crawler, cx));
        assert_eq!(shown(&crawler, cx), [0, 4], "the rows with \"main\"");
        // The search bar is in the strip, above the table.
        let strip = cx.debug_bounds("table-strip").unwrap();
        let split = cx.debug_bounds("search-split").unwrap();
        assert!(strip.contains(&split.center()), "{strip:?} {split:?}");
        assert!(split.top() < below.top());
        // Keep results is hidden, and its shortcut does nothing.
        cx.dispatch_action(ToggleKeepResults);
        assert!(!crawler.read_with(cx, |c, _| c.keep_results));
        // A match on a stack trace line keeps its whole row.
        search(&crawler, cx, "boom", SearchOptions::default());
        assert_eq!(shown(&crawler, cx), [1, 2, 3]);
        // Search within results, which makes results, does nothing.
        crawler.update_in(cx, |c, window, cx| c.search_within_results(window, cx));
        cx.run_until_parked();
        assert_eq!(shown(&crawler, cx), [1, 2, 3]);
        // No match: no rows. Clearing the box gives them all back.
        search(&crawler, cx, "nothing here", SearchOptions::default());
        assert_eq!(shown(&crawler, cx), Vec::<usize>::new());
        crawler.update_in(cx, |c, window, cx| c.clear_search_text(window, cx));
        cx.run_until_parked();
        assert_eq!(shown(&crawler, cx), [0, 1, 2, 3, 4]);

        // Off again: every line, and the results view has the matches.
        search(&crawler, cx, "ERROR", SearchOptions::default());
        crawler.update(cx, |c, cx| c.set_table_mode(false, cx));
        cx.run_until_parked();
        assert_eq!(matches(&crawler, cx), [1]);
        assert_eq!(shown(&crawler, cx), [0, 1, 2, 3, 4]);
        assert!(highlighted(&crawler, cx));
        assert!(cx.debug_bounds("table-strip").is_none());
    }

    /// A layout change made in another tab (a column resized there) or a
    /// save that changes nothing keeps this tab's sideways scroll; another
    /// format starts at the left again.
    #[gpui::test]
    fn layout_changes_keep_the_scroll(cx: &mut TestAppContext) {
        let wide = format!(
            "{LOGBACK}2027-01-02 09:58:02.000 [main] INFO  c.e.Api - {}\n",
            "wide ".repeat(200)
        );
        let log = TempLog::with_text("table-scroll", &wide);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let left = |crawler: &Entity<Crawler>, cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| c.main.read(cx).viewport().left())
        };
        crawler.update(cx, |c, cx| c.main.update(cx, |v, _| v.set_left_for_test(7)));
        assert_eq!(left(&crawler, cx), 7);
        // Nothing changed: nothing rebuilt.
        cx.update(|_, cx| crate::table::TableFormats::update(cx, |_| {}));
        cx.run_until_parked();
        assert_eq!(left(&crawler, cx), 7);
        // The level column made wider elsewhere: rebuilt, same place.
        cx.update(|_, cx| {
            let parsers = crate::table::TableFormats::parsers(cx);
            let p = parsers
                .iter()
                .find(|p| p.format().id == "builtin:logback-log4j")
                .unwrap();
            let mut layout =
                crate::table::TableFormats::layout(cx, &p.format().id).unwrap_or_else(|| {
                    kloggr_core::format::Layout {
                        format: p.format().id.clone(),
                        columns: Vec::new(),
                    }
                });
            layout.columns.push(kloggr_core::format::LayoutColumn {
                name: "level".into(),
                width: Some(12),
                ..Default::default()
            });
            crate::table::TableFormats::update(cx, |f| f.set_layout(layout));
        });
        cx.run_until_parked();
        crawler.read_with(cx, |c, cx| {
            let t = c.main.read(cx).table().unwrap();
            let level = t.names().iter().position(|n| *n == "level").unwrap();
            assert_eq!(t.width(level), 12, "the new layout is used");
        });
        assert_eq!(left(&crawler, cx), 7);
        // Another format: back to the start.
        crawler.update(cx, |c, cx| {
            c.set_table_format(Some("builtin:iso-8601".into()), cx)
        });
        cx.run_until_parked();
        assert_eq!(left(&crawler, cx), 0);
    }

    /// Quick find in table mode scrolls to where the match is in the table
    /// (cells are padded, the thread column is hidden), and not at all for
    /// a match in a hidden column.
    #[gpui::test]
    fn quick_find_scrolls_in_table_columns(cx: &mut TestAppContext) {
        let head = "2027-01-02 09:58:00.158 [main] INFO  c.e.Api - ";
        let text = format!("{head}{}needle{}\n", "a ".repeat(300), " b".repeat(300));
        let log = TempLog::with_text("table-find", &text);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let at = text.find("needle").unwrap();
        let found = kloggr_core::search::find::Found {
            row: 0,
            cols: at..at + 6,
        };
        let (table_cols, left, cols) = crawler.update(cx, |c, cx| {
            c.main.update(cx, |v, cx| {
                v.show_found(&found, cx);
                let log = c.log.clone().unwrap();
                let t = v.table().unwrap();
                let row = t.row_once(&log, &log.text_line(0).unwrap());
                let vp = v.viewport();
                (
                    row.to_table(found.cols.clone())[0].clone(),
                    vp.left(),
                    vp.cols(),
                )
            })
        });
        assert_ne!(table_cols.start, at, "cells moved it");
        // Scrolled just enough: the match's table columns end at the right.
        assert_eq!(left + cols, table_cols.end, "{table_cols:?} from {left}");
        // "main" is in the hidden thread column: no scroll.
        let main = text.find("main").unwrap();
        let after = crawler.update(cx, |c, cx| {
            c.main.update(cx, |v, cx| {
                v.show_found(
                    &kloggr_core::search::find::Found {
                        row: 0,
                        cols: main..main + 4,
                    },
                    cx,
                );
                v.viewport().left()
            })
        });
        assert_eq!(after, left);
    }

    /// The header's mouse gestures (#53): drag an edge to resize, double-
    /// click it to fit, drag a name to move (Escape puts it back), and the
    /// right-click menu.
    #[gpui::test]
    fn header_gestures(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, point};
        let log = TempLog::with_text("table-header", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let main = crawler.read_with(cx, |c, _| c.main.clone());
        let header = |cx: &mut VisualTestContext| main.read_with(cx, |v, _| v.header_for_test());
        let names = |cx: &mut VisualTestContext| {
            main.read_with(cx, |v, _| {
                let t = v.table().unwrap();
                t.columns()
                    .iter()
                    .map(|c| t.names()[c.field].to_owned())
                    .collect::<Vec<_>>()
            })
        };
        let width = |cx: &mut VisualTestContext, name: &str| {
            main.read_with(cx, |v, _| {
                let t = v.table().unwrap();
                t.width(t.names().iter().position(|n| *n == name).unwrap())
            })
        };
        let press = |cx: &mut VisualTestContext, x: Pixels, y: Pixels, clicks: usize| {
            cx.simulate_event(MouseDownEvent {
                button: MouseButton::Left,
                position: point(x, y),
                modifiers: Modifiers::none(),
                click_count: clicks,
                first_mouse: false,
            });
        };
        let drag = |cx: &mut VisualTestContext, x: Pixels, y: Pixels| {
            cx.simulate_event(MouseMoveEvent {
                position: point(x, y),
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::none(),
            });
        };
        let release = |cx: &mut VisualTestContext, x: Pixels, y: Pixels| {
            cx.simulate_event(MouseUpEvent {
                button: MouseButton::Left,
                position: point(x, y),
                modifiers: Modifiers::none(),
                click_count: 1,
            });
            cx.run_until_parked();
        };
        assert_eq!(names(cx), ["time", "level", "logger", "message"]);
        // The time column comes first: it is frozen.
        let time_cols = width(cx, "time") + kloggr_core::format::table::GAP;
        assert_eq!(main.read_with(cx, |v, _| v.viewport().frozen()), time_cols);
        let (cols, y) = header(cx);
        assert!(y > px(0.) && cols.len() == 4, "{cols:?}");

        // Resize: drag the level column's right edge 10 characters wider.
        let level = width(cx, "level");
        let (_, _, right) = cols[1];
        let char_w = main.read_with(cx, |v, _| v.char_width_for_test());
        press(cx, right, y, 1);
        drag(cx, right + char_w * 10., y);
        release(cx, right + char_w * 10., y);
        assert_eq!(width(cx, "level"), level + 10);
        let saved =
            cx.update(|_, cx| crate::table::TableFormats::layout(cx, "builtin:logback-log4j"));
        assert!(saved.is_some(), "the resize is kept for the format");
        // Double-click the edge: fitted again.
        let (cols, _) = header(cx);
        press(cx, cols[1].2, y, 2);
        release(cx, cols[1].2, y);
        assert_eq!(width(cx, "level"), level);

        // Move: drag "logger" before "time", but Escape puts it back.
        let (cols, _) = header(cx);
        let logger = (cols[2].1 + cols[2].2) / 2.;
        let target = cols[0].1 + px(2.);
        press(cx, logger, y, 1);
        drag(cx, target, y);
        cx.simulate_keystrokes("escape");
        release(cx, target, y);
        assert_eq!(names(cx), ["time", "level", "logger", "message"]);
        // Without Escape, it moves.
        press(cx, logger, y, 1);
        drag(cx, target, y);
        release(cx, target, y);
        assert_eq!(names(cx), ["logger", "time", "level", "message"]);
        // The time column was frozen while first; now nothing is.
        assert_eq!(main.read_with(cx, |v, _| v.viewport().frozen()), 0);

        // The right-click menu opens on the header.
        let (cols, _) = header(cx);
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Right,
            position: point((cols[1].1 + cols[1].2) / 2., y),
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        cx.run_until_parked();
        assert_eq!(main.read_with(cx, |v, _| v.header_menus_for_test()), 1);
    }

    /// A table with no format (the file had no lines to go by) finds one
    /// when lines are appended.
    #[gpui::test]
    fn table_format_found_when_the_file_grows(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-grow", "starting\n");
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let format = |crawler: &Entity<Crawler>, cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| {
                c.main.read(cx).table().map(|t| t.format().id.clone())
            })
        };
        assert_eq!(format(&crawler, cx), None);
        append(&log, &LOGBACK.repeat(4));
        file_changed(&crawler, cx);
        assert!(line_count(&crawler, cx) > 1);
        assert_eq!(
            format(&crawler, cx).as_deref(),
            Some("builtin:logback-log4j")
        );
    }

    /// Table mode's export (#53, PR 4): the columns shown, the rows the
    /// filter keeps in the sort's order with their stack traces, the byte
    /// order mark and the formula guard; the selected rows; the clipboard.
    #[gpui::test]
    fn exports_the_table(cx: &mut TestAppContext) {
        use crate::table_export::Target;
        use kloggr_core::format::delimited::Delimited;
        let text = LOGBACK.replace("slow", "=HYPERLINK(1)");
        let log = TempLog::with_text("table-export", &text);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let column = |name: &str, cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| {
                let main = c.main.read(cx);
                let t = main.table().unwrap();
                t.parser()
                    .columns()
                    .iter()
                    .position(|c| c.name == name)
                    .unwrap()
            })
        };
        let (level, message) = (column("level", cx), column("message", cx));
        // Only level and message shown, message first.
        crawler.update(cx, |c, cx| {
            c.main.update(cx, |v, cx| {
                let t = v.table_mut_for_test().unwrap();
                let order: Vec<(usize, bool)> = t
                    .order()
                    .iter()
                    .map(|&(k, _)| (k, k != level && k != message))
                    .collect();
                let mut order = order;
                order.sort_by_key(|&(k, _)| (k != message, k != level));
                t.set_order(order);
                cx.notify();
            });
            c.set_table_filter(level, "ERROR|WARN", cx);
            c.table_header_clicked(level, cx);
            c.table_header_clicked(level, cx);
        });
        cx.run_until_parked();
        let target = log.0.with_extension("csv");
        let export = |target: Target, selected: bool, cx: &mut VisualTestContext| {
            crawler.update_in(cx, |c, window, cx| {
                c.export_table_to(target, selected, window, cx)
            });
            cx.run_until_parked();
        };
        export(Target::File(target.clone(), Delimited::Csv), false, cx);
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "\u{feff}message,level\r\n\
             '=HYPERLINK(1),WARN\r\n\
             \"failed\njava.lang.IllegalStateException: boom\n\tat c.e.Orders.place(Orders.java:88)\",ERROR\r\n"
        );
        // The selected rows: the stack trace line selected with its row
        // gives the row once. TSV has no byte order mark.
        crawler.update(cx, |c, cx| {
            c.main.update(cx, |v, cx| {
                v.select_rows_for_test(1, 2, cx);
            })
        });
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.selected_table_rows(cx)),
            Some(crate::table_export::Selected::Rows(1))
        );
        let tsv = target.with_extension("tsv");
        export(Target::File(tsv.clone(), Delimited::Tsv), true, cx);
        assert_eq!(
            std::fs::read_to_string(&tsv).unwrap(),
            "message\tlevel\nfailed\\njava.lang.IllegalStateException: boom\\n\\tat c.e.Orders.place(Orders.java:88)\tERROR\n"
        );
        // The clipboard gets the whole table as TSV; without the formula
        // guard the cell is as written.
        cx.update(|window, cx| {
            let mut o = Preferences::get(cx).clone();
            o.view.table_formula_guard = false;
            Preferences::set(o, Some(window), cx);
        });
        export(Target::Clipboard, false, cx);
        let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert_eq!(
            copied.as_deref().and_then(|t| t.lines().nth(1)),
            Some("=HYPERLINK(1)\tWARN")
        );
        std::fs::remove_file(target).ok();
        std::fs::remove_file(tsv).ok();
    }

    /// #217 review: the export in the app with a multi-range selection
    /// (#52) in table order, fold on, newest first, and Stop (no part file
    /// left). The copy's limits: `workspace::tests::table_copy_limits`.
    #[gpui::test]
    fn exports_selections_orders_and_stops(cx: &mut TestAppContext) {
        use crate::table_export::Target;
        use kloggr_core::format::delimited::Delimited;
        use kloggr_core::selection::Selection as S;
        let log = TempLog::with_text("table-export-2", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let level = crawler.read_with(cx, |c, cx| {
            let main = c.main.read(cx);
            let cols = main.table().unwrap().parser().columns();
            cols.iter().position(|c| c.name == "level").unwrap()
        });
        let out = log.0.with_extension("tsv");
        let export = |selected: bool, cx: &mut VisualTestContext| -> Vec<String> {
            crawler.update_in(cx, |c, window, cx| {
                c.export_table_to(
                    Target::File(out.clone(), Delimited::Tsv),
                    selected,
                    window,
                    cx,
                )
            });
            cx.run_until_parked();
            let text = std::fs::read_to_string(&out).unwrap();
            // Each row's level, then its first message line.
            text.lines()
                .skip(1)
                .map(|l| l.split("\\n").next().unwrap().to_owned())
                .collect()
        };
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        // Sorted by level, ascending: ERROR (rows 0–2 with its trace),
        // INFO (3), WARN (4). Rows 4 and 1 selected (Ctrl+click): in the
        // table's order, ERROR once.
        crawler.update(cx, |c, cx| c.table_header_clicked(level, cx));
        cx.run_until_parked();
        main.update(cx, |v, cx| {
            v.set_selection_for_test(S::Line(1).toggled(4), cx)
        });
        let rows = export(true, cx);
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(
            rows[0].contains("ERROR") && rows[1].contains("WARN"),
            "{rows:?}"
        );
        // Folded: the same rows, the trace still in the message.
        crawler.update(cx, |c, cx| c.set_table_fold(true, cx));
        cx.run_until_parked();
        let folded = export(false, cx);
        assert_eq!(folded.len(), 3);
        assert!(std::fs::read_to_string(&out).unwrap().contains("boom"));
        crawler.update(cx, |c, cx| c.set_table_fold(false, cx));
        // Newest first: the rows backwards.
        let time = crawler.read_with(cx, |c, cx| {
            let main = c.main.read(cx);
            let cols = main.table().unwrap().parser().columns();
            cols.iter().position(|c| c.name == "time").unwrap()
        });
        crawler.update(cx, |c, cx| {
            c.table_header_clicked(level, cx);
            c.table_header_clicked(level, cx);
            c.table_header_clicked(time, cx);
        });
        cx.run_until_parked();
        assert!(crawler.read_with(cx, |c, _| c.table_newest_first()));
        let newest = export(false, cx);
        assert!(
            newest[0].contains("WARN") && newest[2].contains("INFO"),
            "{newest:?}"
        );

        // Stop before the worker runs: no file, no part file.
        std::fs::remove_file(&out).unwrap();
        crawler.update_in(cx, |c, window, cx| {
            c.export_table_to(Target::File(out.clone(), Delimited::Tsv), false, window, cx);
            c.stop(cx);
        });
        cx.run_until_parked();
        assert!(!out.exists());
        let part = out.with_file_name(format!(
            ".{}.kloggr-part",
            out.file_name().unwrap().to_string_lossy()
        ));
        assert!(!part.exists());

        std::fs::remove_file(out).ok();
    }

    /// Table mode (#53): a column filter, the sort by each header click,
    /// newest first and fold, in the session; a growing file's new rows
    /// are filtered and slot into the sort.
    #[gpui::test]
    fn filters_sort_and_fold(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-rows", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let shown = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| c.main.read(cx).shown_lines(cx))
        };
        let column = |name: &str, cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| {
                let main = c.main.read(cx);
                let t = main.table().unwrap();
                t.parser()
                    .columns()
                    .iter()
                    .position(|c| c.name == name)
                    .unwrap()
            })
        };
        let (level, time) = (column("level", cx), column("time", cx));
        let click = |k: usize, cx: &mut VisualTestContext| {
            crawler.update(cx, |c, cx| c.table_header_clicked(k, cx));
            cx.run_until_parked();
        };

        crawler.update(cx, |c, cx| c.set_table_filter(level, "ERROR|WARN", cx));
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 4], "a row with its stack trace");
        // A bad filter: its error, and no filter.
        crawler.update(cx, |c, cx| c.set_table_filter(level, "/(/", cx));
        cx.run_until_parked();
        assert_eq!(shown(cx), [0, 1, 2, 3, 4]);
        assert_eq!(crawler.read_with(cx, |c, _| c.rows.errors.len()), 1);
        crawler.update(cx, |c, cx| c.set_table_filter(level, "", cx));
        cx.run_until_parked();

        // Level ascending (ERROR, INFO, WARN), descending, then file order.
        click(level, cx);
        assert_eq!(shown(cx), [1, 2, 3, 0, 4]);
        // `]` and `[` go by the rows shown (#216 review): marks on lines 4
        // and 1 are rows 4 and 0.
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        crawler.update(cx, |c, cx| {
            c.toggle_marks_for_test(4, cx);
            c.toggle_marks_for_test(1, cx);
        });
        main.update(cx, |v, cx| v.set_selection_for_test(Selection::Line(3), cx));
        cx.simulate_keystrokes("]");
        assert_eq!(selection(&main, cx), Selection::Line(4));
        cx.simulate_keystrokes("] [");
        assert_eq!(selection(&main, cx), Selection::Line(0));
        cx.simulate_keystrokes("[");
        assert_eq!(selection(&main, cx), Selection::Line(0), "none before");
        crawler.update(cx, |c, cx| {
            c.toggle_marks_for_test(4, cx);
            c.toggle_marks_for_test(1, cx);
        });
        click(level, cx);
        assert_eq!(shown(cx), [4, 0, 1, 2, 3]);
        click(level, cx);
        assert_eq!(shown(cx), [0, 1, 2, 3, 4]);
        // The time column: newest first, then oldest first again.
        click(time, cx);
        assert!(crawler.read_with(cx, |c, _| c.table_newest_first()));
        assert_eq!(shown(cx), [4, 1, 2, 3, 0]);
        // Folded: first lines only, newest first too.
        crawler.update(cx, |c, cx| c.set_table_fold(true, cx));
        cx.run_until_parked();
        assert_eq!(shown(cx), [4, 1, 0]);
        click(time, cx);
        assert_eq!(shown(cx), [0, 1, 4]);

        // Kept in the session with the filter, and restored.
        crawler.update(cx, |c, cx| {
            c.set_table_fold(false, cx);
            c.set_table_filter(level, "ERROR|INFO", cx);
            c.table_header_clicked(level, cx);
        });
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 0]);
        let saved = crawler.read_with(cx, |c, _| c.table.clone().unwrap());
        assert_eq!(saved.filters.len(), 1);
        assert_eq!(
            saved.sort.as_ref().and_then(|s| s.column.as_deref()),
            Some("level")
        );
        crawler.update(cx, |c, cx| c.set_table_mode(false, cx));
        cx.run_until_parked();
        assert_eq!(shown(cx), [0, 1, 2, 3, 4]);
        crawler.update(cx, |c, cx| {
            c.table = Some(saved.clone());
            c.apply_table(cx);
        });
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 0]);

        // New rows are filtered and slot into the sort.
        append(
            &log,
            "2027-01-02 09:58:02.000 [main] ERROR c.e.Api - again\n2027-01-02 09:58:03.000 [main] WARN  c.e.Api - no\n",
        );
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 5, 0]);
        // A line still being written isn't a row yet (#216 review): once
        // it ends, it is filtered and sorted as a whole.
        append(&log, "2027-01-02 09:58:04.000 [main] ER");
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 5, 0]);
        append(&log, "ROR c.e.Api - late\n");
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 5, 7, 0]);
    }

    /// #216 review, must-fix 3: rows resolved on a worker (RowMap) are
    /// the view's in every order; Save to file writes the rows' lines in
    /// the file's order, newest first and sorted, whole or selected, and
    /// with several ranges selected under hidden lines (#52).
    #[gpui::test]
    fn rows_map_to_lines_off_the_ui_thread(cx: &mut TestAppContext) {
        use kloggr_core::Selection;
        let log = TempLog::with_text("table-save", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let main = crawler.read_with(cx, |c, _| c.main.clone());
        let agree = |what: &str, cx: &mut VisualTestContext| {
            let (view, map) = main.read_with(cx, |v, cx| v.lines_both_ways(cx));
            assert_eq!(view, map, "{what}");
        };
        let out = log.0.with_extension("saved");
        let save = |selected: bool, cx: &mut VisualTestContext| {
            main.update_in(cx, |v, window, cx| {
                v.save_for_test(selected, out.clone(), window, cx)
            });
            cx.run_until_parked();
            let text = std::fs::read_to_string(&out).unwrap();
            let all: Vec<&str> = LOGBACK.lines().collect();
            text.lines()
                .map(|l| all.iter().position(|a| *a == l).unwrap())
                .collect::<Vec<_>>()
        };
        let (level, time) = crawler.read_with(cx, |c, cx| {
            let t = c.main.read(cx);
            let cols = t.table().unwrap().parser().columns();
            let at = |n: &str| cols.iter().position(|c| c.name == n).unwrap();
            (at("level"), at("time"))
        });
        agree("file order", cx);
        // Newest first: rows 4, 1, 2, 3, 0.
        crawler.update(cx, |c, cx| c.table_header_clicked(time, cx));
        cx.run_until_parked();
        agree("newest first", cx);
        assert_eq!(save(false, cx), [0, 1, 2, 3, 4], "the file's order");
        main.update(cx, |v, cx| {
            v.set_selection_for_test(Selection::range(0, 1), cx)
        });
        assert_eq!(save(true, cx), [1, 4]);
        // Sorted by level, descending: 4, 0, 1, 2, 3.
        crawler.update(cx, |c, cx| {
            c.table_header_clicked(time, cx);
            c.table_header_clicked(level, cx);
            c.table_header_clicked(level, cx);
        });
        cx.run_until_parked();
        agree("sorted", cx);
        assert_eq!(save(false, cx), [0, 1, 2, 3, 4]);
        main.update(cx, |v, cx| {
            v.set_selection_for_test(Selection::range(0, 1), cx)
        });
        assert_eq!(save(true, cx), [0, 4]);
        // File order with rows left out (line 0's) and several ranges
        // selected: rows 0 and 3 are lines 1 and 4.
        crawler.update(cx, |c, cx| {
            c.table_header_clicked(level, cx);
            c.set_table_filter(level, "ERROR|WARN", cx);
        });
        cx.run_until_parked();
        agree("filtered", cx);
        main.update(cx, |v, cx| {
            let s = Selection::range(0, 0).toggled(3);
            v.set_selection_for_test(s, cx)
        });
        assert_eq!(save(true, cx), [1, 4]);
        std::fs::remove_file(out).ok();
    }

    /// #216 review: Stop during a pass puts back the filters, the sort and
    /// the query of the rows shown, so the next growth reads them on for
    /// the same filters.
    #[gpui::test]
    fn stop_keeps_the_rows_and_their_filters(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-stop", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let level = crawler.read_with(cx, |c, cx| {
            let t = c.main.read(cx);
            let cols = t.table().unwrap().parser().columns();
            cols.iter().position(|c| c.name == "level").unwrap()
        });
        let shown = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| c.main.read(cx).shown_lines(cx))
        };
        crawler.update(cx, |c, cx| c.set_table_filter(level, "ERROR", cx));
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3]);
        // Another filter, stopped before its pass ran.
        crawler.update(cx, |c, cx| {
            c.set_table_filter(level, "WARN", cx);
            assert!(c.stop_rows(cx));
        });
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3]);
        let filters = crawler.read_with(cx, |c, _| c.table.clone().unwrap().filters);
        assert_eq!(filters.len(), 1);
        assert_eq!(filters[0].text, "ERROR");
        let texts = crawler.read_with(cx, |c, cx| {
            let main = c.main.read(cx);
            main.pending_filter_texts()
                .map(<[_]>::to_vec)
                .unwrap_or_else(|| vec![(level, main.filter_text(level, cx))])
        });
        assert_eq!(texts, [(level, "ERROR".to_string())], "the box too");
        // The next growth reads on with ERROR.
        append(
            &log,
            "2027-01-02 09:58:02.000 [main] WARN  c.e.Api - w\n2027-01-02 09:58:03.000 [main] ERROR c.e.Api - e\n",
        );
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 6]);
    }

    /// #216 review: a pass reads the rows only as far as the search
    /// covered. With auto-refresh, a new row with a match shows once the
    /// search has read it; without it, the new rows wait for the next
    /// search, as the results do in lines mode.
    #[gpui::test]
    fn new_rows_wait_for_the_search(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-search-grow", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let shown = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| c.main.read(cx).shown_lines(cx))
        };
        let on = SearchOptions {
            auto_refresh: true,
            ..SearchOptions::default()
        };
        search(&crawler, cx, "boom|again", on);
        assert_eq!(shown(cx), [1, 2, 3]);
        append(
            &log,
            "2027-01-02 09:58:02.000 [main] ERROR c.e.Api - again\n",
        );
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 5]);
        // Auto-refresh off: the new row waits for the next search.
        crawler.update(cx, |c, _| c.options.auto_refresh = false);
        append(
            &log,
            "2027-01-02 09:58:03.000 [main] INFO  c.e.Api - again\n2027-01-02 09:58:04.000 [main] INFO  c.e.Api - other\n",
        );
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 5]);
        // Auto-refresh on again: the next growth's search reads the lines
        // since, and line 6's row shows (it wasn't left out while unread).
        crawler.update(cx, |c, _| c.options.auto_refresh = true);
        append(
            &log,
            "2027-01-02 09:58:05.000 [main] INFO  c.e.Api - last\n",
        );
        file_changed(&crawler, cx);
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 5, 6]);
    }

    /// Table mode (#53): text typed in a column's filter box filters the
    /// rows after a pause; a click on a column's name sorts by it and the
    /// header shows it; the strip says how many rows are shown.
    #[gpui::test]
    fn filter_row_and_header_clicks(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, point};
        let log = TempLog::with_text("table-ui", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let main = crawler.read_with(cx, |c, _| c.main.clone());
        let level = crawler.read_with(cx, |c, cx| {
            let main = c.main.read(cx);
            let t = main.table().unwrap();
            t.parser()
                .columns()
                .iter()
                .position(|c| c.name == "level")
                .unwrap()
        });
        let shown = |cx: &mut VisualTestContext| main.read_with(cx, |v, cx| v.shown_lines(cx));
        // The boxes are placed under the columns in the next frame, which
        // the first one asks for.
        cx.run_until_parked();
        let filter = cx
            .debug_bounds(Box::leak(format!("table-filter-{level}").into_boxed_str()))
            .expect("a filter box under the level column");
        let (cols, header_y) = main.read_with(cx, |v, _| v.header_for_test());
        let col = cols.iter().find(|c| c.0 == level).unwrap();
        assert!(filter.left() >= col.1 - px(1.) && filter.top() > header_y);
        assert!(
            cx.debug_bounds("table-rows-note").is_some(),
            "the fold toggle"
        );

        cx.simulate_click(filter.center(), Modifiers::none());
        cx.simulate_input("ERROR|WARN");
        // Not yet: after a pause in the typing.
        assert_eq!(shown(cx), [0, 1, 2, 3, 4]);
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!(shown(cx), [1, 2, 3, 4]);
        let text = crawler.read_with(cx, |c, cx| c.table_filter(level, cx));
        assert_eq!(text, "ERROR|WARN");
        let marks = main.read_with(cx, |v, _| v.table_marks().clone());
        assert_eq!(marks.filtered, [level]);

        // A click on "level" (no drag) sorts by it: ↑ in the header.
        let x = col.1 + px(2.);
        let click = |cx: &mut VisualTestContext| {
            cx.simulate_event(MouseDownEvent {
                button: MouseButton::Left,
                position: point(x, header_y),
                modifiers: Modifiers::none(),
                click_count: 1,
                first_mouse: false,
            });
            cx.simulate_event(MouseUpEvent {
                button: MouseButton::Left,
                position: point(x, header_y),
                modifiers: Modifiers::none(),
                click_count: 1,
            });
            cx.run_until_parked();
        };
        click(cx);
        assert_eq!(shown(cx), [1, 2, 3, 4]);
        assert_eq!(
            crawler.read_with(cx, |c, cx| c.table_sort(cx)),
            Some((level, false))
        );
        click(cx);
        assert_eq!(shown(cx), [4, 1, 2, 3], "WARN before ERROR");
        let header = main.read_with(cx, |v, _| {
            let t = v.table().unwrap();
            t.header_marked(&t.columns(), v.table_marks())
        });
        assert!(header.contains("level ↓⏷"), "{header}");

        // Clear Filters empties the box too.
        crawler.update(cx, |c, cx| c.clear_table_filters(cx));
        cx.run_until_parked();
        assert_eq!(main.read_with(cx, |v, cx| v.filter_text(level, cx)), "");
        assert_eq!(shown(cx), [4, 0, 1, 2, 3]);
    }

    /// The level column's layout width set to `width` in the formats.
    fn set_level_width(width: u16, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            let id = "builtin:logback-log4j".to_owned();
            let mut layout = crate::table::TableFormats::layout(cx, &id).unwrap_or_else(|| {
                kloggr_core::format::Layout {
                    format: id.clone(),
                    columns: Vec::new(),
                }
            });
            layout.columns.retain(|c| c.name != "level");
            layout.columns.push(kloggr_core::format::LayoutColumn {
                name: "level".into(),
                width: Some(width),
                ..Default::default()
            });
            crate::table::TableFormats::update(cx, |f| f.set_layout(layout));
        });
        cx.run_until_parked();
    }

    /// #215 review: a tab showing lines keeps its sideways scroll when
    /// another tab's table layout really changes; a formats update that
    /// changes nothing doesn't tell anyone; a rebuilt table keeps the
    /// widths its columns grew to.
    #[gpui::test]
    fn table_layout_changes_and_other_tabs(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-two", LOGBACK);
        let (table_tab, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        let file = Arc::new(LogFile::open(&log.0).unwrap());
        let lines_tab = cx.update(|window, cx| {
            let c = cx.new(|cx| Crawler::new(window, cx));
            c.update(cx, |c, cx| c.set_log(Some(file), cx));
            c
        });
        table_tab.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let lines_main = lines_tab.read_with(cx, |c, _| c.main.clone());
        lines_main.update(cx, |v, _| v.set_left_for_test(5));

        // Nothing changed: no one is told.
        let told = Rc::new(RefCell::new(0));
        let _watch = cx.update(|_, cx| {
            let told = told.clone();
            cx.observe_global::<crate::table::TableFormats>(move |_| *told.borrow_mut() += 1)
        });
        cx.update(|_, cx| crate::table::TableFormats::update(cx, |_| {}));
        cx.run_until_parked();
        assert_eq!(*told.borrow(), 0);

        // The logger column grew to a wider value drawn since.
        let table_main = table_tab.read_with(cx, |c, _| c.main.clone());
        let logger = |cx: &mut VisualTestContext| {
            table_main.read_with(cx, |v, _| {
                let t = v.table().unwrap();
                t.width(t.names().iter().position(|n| *n == "logger").unwrap())
            })
        };
        let before = logger(cx);
        let wide = b"2027-01-02 09:58:00.158 [main] INFO  c.e.AMuchLongerLoggerName - x";
        table_tab.update(cx, |c, cx| {
            let log = c.log.clone().unwrap();
            c.main.update(cx, |v, cx| {
                v.update_table(|t| assert!(t.grow(&log, wide)), cx)
            });
        });
        let grown = logger(cx);
        assert!(grown > before);

        // A real change: this tab rebuilt, the other one untouched.
        set_level_width(12, cx);
        assert_eq!(*told.borrow(), 1);
        assert_eq!(logger(cx), grown, "kept the width it grew to");
        assert_eq!(lines_main.read_with(cx, |v, _| v.viewport().left()), 5);
        assert!(lines_main.read_with(cx, |v, _| v.table().is_none()));
    }

    /// #215 review: in table mode, showing a search match scrolls to its
    /// cell, and End and Right of Screen scroll by the table's width.
    #[gpui::test]
    fn table_mode_scrolls_by_the_table(cx: &mut TestAppContext) {
        let wide = format!(
            "{LOGBACK}2027-01-02 09:58:02.000 [main] INFO  c.e.Api - {}needle\n",
            "wide ".repeat(100)
        );
        let log = TempLog::with_text("table-scroll-match", &wide);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let main = crawler.read_with(cx, |c, _| c.main.clone());
        let left = |cx: &mut VisualTestContext| main.read_with(cx, |v, _| v.viewport().left());
        search(&crawler, cx, "needle", SearchOptions::default());
        main.update(cx, |v, cx| {
            v.set_left_for_test(0);
            v.show_line_match(5, cx);
        });
        cx.run_until_parked();
        // "needle" starts 500 characters into the message cell, whose
        // start in the table is the columns' widths before it.
        let (start, cols) = main.read_with(cx, |v, _| {
            let t = v.table().unwrap();
            let c = t.columns();
            let starts = kloggr_core::format::table::column_starts(&c);
            (*starts.last().unwrap(), v.viewport().cols())
        });
        let needle = start + 500;
        let at = left(cx);
        assert!(
            at > 0 && at <= needle && needle < at + cols,
            "{at} {needle} {cols}"
        );

        // End on the wide row: its end in the table at the right edge.
        main.update(cx, |v, cx| {
            v.set_left_for_test(0);
            v.select_and_reveal(5, cx);
        });
        cx.dispatch_action(crate::log_view::EndOfLine);
        cx.run_until_parked();
        let end = start + 500 + "needle".len();
        assert_eq!(left(cx), end.saturating_sub(cols));
        main.update(cx, |v, _| v.set_left_for_test(0));
        cx.dispatch_action(crate::log_view::RightOfScreen);
        cx.run_until_parked();
        assert_eq!(left(cx), end.saturating_sub(cols));
    }

    /// #215 review: a press on a header column's edge, let go without a
    /// drag, changes nothing: no layout saved, no sort.
    #[gpui::test]
    fn a_header_edge_press_changes_nothing(cx: &mut TestAppContext) {
        use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, point};
        let log = TempLog::with_text("table-edge", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| c.set_table_mode(true, cx));
        cx.run_until_parked();
        let main = crawler.read_with(cx, |c, _| c.main.clone());
        let events = Rc::new(RefCell::new(Vec::new()));
        let _sub = cx.update(|_, cx| {
            let events = events.clone();
            cx.subscribe(&main, move |_, e: &LogViewEvent, _| {
                if matches!(e, LogViewEvent::TableChanged | LogViewEvent::Table(_)) {
                    events.borrow_mut().push(format!("{e:?}"));
                }
            })
        });
        let (cols, y) = main.read_with(cx, |v, _| v.header_for_test());
        let edge = point(cols[0].2, y);
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: edge,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: edge,
            modifiers: Modifiers::none(),
            click_count: 1,
        });
        cx.run_until_parked();
        assert!(events.borrow().is_empty(), "{:?}", events.borrow());
        assert_eq!(crawler.read_with(cx, |c, cx| c.table_sort(cx)), None);
    }

    /// A followed file with no format is looked at again while its first
    /// lines fill, then when it doubled.
    #[test]
    fn format_detection_is_throttled() {
        let mut rows = crate::table_rows::TableRowsState::default();
        rows.no_format_at = 150;
        assert!(!rows.detect_again(150));
        assert!(rows.detect_again(180), "the first lines still fill");
        let mut rows = crate::table_rows::TableRowsState::default();
        rows.no_format_at = 1000;
        assert!(!rows.detect_again(1500));
        assert!(rows.detect_again(2000));
    }

    /// Values…: the values ticked make an "equals any of" filter, none
    /// when all (or none) are.
    #[test]
    fn values_make_a_filter() {
        use crate::table_dialogs::values_filter;
        let values = vec![
            ("ERROR".to_string(), 3),
            ("INFO".into(), 2),
            ("WARN".into(), 1),
        ];
        assert_eq!(values_filter(&values, &[true, false, true]), "=ERROR|=WARN");
        assert_eq!(values_filter(&values, &[true, true, true]), "");
        assert_eq!(values_filter(&values, &[false, false, false]), "");
    }

    /// Table mode: Ctrl+Shift+T (Cmd+Shift+T on macOS), as typed; no
    /// results view or results tabs, and the search bar's results controls
    /// gone; a click gives the line's column, not the table's.
    #[gpui::test]
    fn table_mode_by_key_and_what_it_shows(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, point};
        let log = TempLog::with_text("table-key", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| {
            crate::table::TableFormats::init(None, cx);
            cx.bind_keys(crate::shortcuts::default_bindings(crate::shortcuts::all()));
        });
        assert!(cx.debug_bounds("results-panel").is_some());
        assert!(cx.debug_bounds("search-bar-lines").is_some());
        assert!(cx.debug_bounds("search-bar-results").is_some());
        cx.simulate_keystrokes("secondary-shift-t");
        cx.run_until_parked();
        assert!(crawler.read_with(cx, |c, _| c.is_table_mode()));
        assert!(cx.debug_bounds("results-panel").is_none());
        assert!(cx.debug_bounds("search-bar-lines").is_none());
        assert!(cx.debug_bounds("search-bar-results").is_none());

        // A click on the first character of the message cell: the line's
        // column of that character.
        let main = crawler.read_with(cx, |c, _| c.main.clone());
        let (cols, _) = main.read_with(cx, |v, _| v.header_for_test());
        let char_w = main.read_with(cx, |v, _| v.char_width_for_test());
        let message = cols.last().unwrap().1 + char_w * 0.5;
        let row_y = main.read_with(cx, |v, _| v.row_y_for_test(1));
        for event in [true, false] {
            if event {
                cx.simulate_event(MouseDownEvent {
                    button: MouseButton::Left,
                    position: point(message, row_y),
                    modifiers: Modifiers::none(),
                    click_count: 1,
                    first_mouse: false,
                });
            } else {
                cx.simulate_event(MouseUpEvent {
                    button: MouseButton::Left,
                    position: point(message, row_y),
                    modifiers: Modifiers::none(),
                    click_count: 1,
                });
            }
        }
        cx.run_until_parked();
        // The second row ("failed" comes later on its line than "started"
        // on the first: the cells line them up).
        let second = LOGBACK.lines().nth(1).unwrap();
        let column = second.find("failed").unwrap() + 1;
        let status = cx.update(|_, cx| main.read(cx).position_status(cx));
        assert_eq!(status, Some(format!("Line 2, column {column}")));

        cx.simulate_keystrokes("secondary-shift-t");
        cx.run_until_parked();
        assert!(!crawler.read_with(cx, |c, _| c.is_table_mode()));
        assert!(cx.debug_bounds("results-panel").is_some());
    }

    /// A session's chosen format that was deleted since: Auto.
    #[gpui::test]
    fn a_deleted_format_falls_back_to_auto(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-gone", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| {
            c.table = Some(Default::default());
            if let Some(t) = c.table.as_mut() {
                t.format = Some("gone-id".into());
            }
            c.apply_table(cx);
        });
        cx.run_until_parked();
        crawler.read_with(cx, |c, cx| {
            assert_eq!(c.table.as_ref().unwrap().format, None, "Auto");
            let t = c.main.read(cx).table().unwrap();
            assert_eq!(t.format().id, "builtin:logback-log4j");
            assert!(!t.chosen);
        });
    }

    /// Table mode (#53): the hidden results view never has the focus, so
    /// the keys keep working.
    #[gpui::test]
    fn table_mode_keeps_the_focus_in_the_table(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-focus", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        let focused = |crawler: &Entity<Crawler>, cx: &mut VisualTestContext| {
            crawler.update_in(cx, |c, window, cx| {
                (
                    c.main.focus_handle(cx).contains_focused(window, cx),
                    c.filtered.focus_handle(cx).contains_focused(window, cx),
                )
            })
        };
        // The results view has the focus when table mode goes on.
        crawler.update_in(cx, |c, window, cx| {
            let focus = c.filtered.focus_handle(cx);
            window.focus(&focus, cx);
        });
        assert_eq!(focused(&crawler, cx), (false, true));
        cx.dispatch_action(crate::table::ToggleTableMode);
        cx.run_until_parked();
        assert_eq!(focused(&crawler, cx), (true, false));
        // Space (exit view) stays in the table.
        crawler.update_in(cx, |c, window, cx| c.exit_view(window, cx));
        assert_eq!(focused(&crawler, cx), (true, false));
        // A search with "focus the results" doesn't move it either.
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.search.focus_results = true;
            Preferences::set(o, None, cx);
        });
        search(&crawler, cx, "main", SearchOptions::default());
        assert_eq!(focused(&crawler, cx), (true, false));
    }

    /// The session keeps table mode and the chosen format; a hidden column
    /// is kept for the format, and Reset drops it.
    #[gpui::test]
    fn table_mode_is_kept(cx: &mut TestAppContext) {
        let log = TempLog::with_text("table-kept", LOGBACK);
        let (crawler, cx) = crawler(cx, &log);
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        crawler.update(cx, |c, cx| {
            c.set_table_mode(true, cx);
            c.set_table_format(Some("builtin:logback-log4j".into()), cx);
        });
        let context = crawler.read_with(cx, |c, cx| c.context(cx));
        assert_eq!(
            context.table.as_ref().and_then(|t| t.format.as_deref()),
            Some("builtin:logback-log4j")
        );
        crawler.update(cx, |c, cx| {
            c.set_table_mode(false, cx);
            c.set_context(context, cx);
        });
        cx.run_until_parked();
        crawler.read_with(cx, |c, cx| {
            let t = c.main.read(cx).table().expect("restored");
            assert!(t.chosen);
        });
        // Hide "level" (field 2): kept for the format.
        crawler.update(cx, |c, cx| c.set_column_hidden(2, true, cx));
        cx.run_until_parked();
        let layout =
            cx.update(|_, cx| crate::table::TableFormats::layout(cx, "builtin:logback-log4j"));
        let level = layout
            .unwrap()
            .columns
            .into_iter()
            .find(|c| c.name == "level");
        assert!(level.unwrap().hidden);
        crawler.read_with(cx, |c, cx| {
            assert!(!c.main.read(cx).table().unwrap().is_default_layout())
        });
        crawler.update(cx, |c, cx| c.reset_table_layout(cx));
        cx.run_until_parked();
        crawler.read_with(cx, |c, cx| {
            assert!(c.main.read(cx).table().unwrap().is_default_layout())
        });
        assert!(
            cx.update(|_, cx| crate::table::TableFormats::layout(cx, "builtin:logback-log4j"))
                .is_none()
        );
    }
}
