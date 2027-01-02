//! The log view: a custom GPUI element drawing the visible part of a
//! [`LogFile`] (klogg: `AbstractLogView`).
//!
//! Only visible rows are decoded and shaped, and only their visible columns
//! (see [`kloggr_core::text::window`]), so a multi-GB file or a multi-MB line
//! costs the same per frame as a small one. Scroll state lives in a
//! [`Viewport`] counted in lines and columns, not pixels.
//!
//! Interaction follows klogg: click selects a line, drag on the same line
//! selects a portion, drag across lines selects whole lines, shift+click
//! extends, double-click selects a word. Keys are bound in [`key_bindings`].
//! Digits typed before `g`, `j` or `k` give a line number or a count, as in
//! klogg (`123g`, `5j`); see `docs/decisions.md`.
//!
//! The same view serves klogg's two panes: the main view shows every line,
//! the filtered view (klogg: `FilteredView`) shows the rows of a
//! [`FilteredLines`]. Both draw klogg's bullet margin: a dot on matching
//! lines, an arrow on marked ones; clicking the margin toggles a mark.
//!
//! Lines are coloured by the active highlighter sets and the tab's color
//! labels (see [`crate::highlighters`]), under the search-match, quick-find
//! and selection highlights.
//!
//! The main view also draws klogg's overview bar between the text and the
//! scrollbar: a tick per pixel row holding matches (red) or marks (blue),
//! and the visible part of the file. Clicking or dragging on it scrolls
//! there.

use crate::dialogs::AlertButtons as _;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, Entity,
    EventEmitter, FocusHandle, Focusable, Font, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, InteractiveElement, IntoElement, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, ScrollWheelEvent,
    ShapedLine, SharedString, StatefulInteractiveElement, Style, Styled, Subscription, TextAlign,
    TextRun, Window, actions, div, fill, point, px, relative, size,
};
use gpui_component::{ActiveTheme, WindowExt, h_flex};

use crate::archives::human_size;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use kloggr_core::highlight::{Color, ColorLabels, ColorLines, Colors, CompiledSet};
use kloggr_core::options::AnsiMode;
use kloggr_core::search::find::{self, Direction, Found};
use kloggr_core::search::overview::{self, Overview};
use kloggr_core::search::{FilteredLines, HiddenLines, LineKind, LineSet, Matcher};
use kloggr_core::settings::FrozenView;
use kloggr_core::text;
use kloggr_core::{DigitsBuffer, Drag, LogFile, Position, Selection, Viewport};

use crate::highlighters::{
    self, ClearAllColorLines, ClearColorLabels, ClearColorLines, Highlighters, NextColorLabel,
    NextColorLine, RemoveColorLabel, SetColorLabel, SetColorLine, hsla,
};
use crate::preferences::Preferences;
use crate::shortcuts::Shortcut;
use crate::table::TableState;
use crate::{msg, tr};
use kloggr_core::format::table::{self as table_rows, TableColumn};

actions!(
    log_view,
    [
        SelectUp,
        SelectDown,
        ExtendUp,
        ExtendDown,
        PageUp,
        PageDown,
        ScrollLeft,
        ScrollRight,
        StartOfLine,
        EndOfLine,
        RightOfScreen,
        Top,
        Bottom,
        SelectAll,
        Copy,
        CopyWithLineNumbers,
        Mark,
        NextMark,
        PrevMark,
        JumpToLineNumber,
        ToggleFreezeColumns,
        AddToSearch,
        ExcludeFromSearch,
        ReplaceSearch,
        SendToScratchpad,
        ReplaceScratchpad,
        SetSearchStart,
        SetSearchEnd,
        ClearSearchLimits,
        SaveToFile,
        SaveSelectedToFile,
        OpenSelectionInTab,
        SaveSplitterPosition,
        SetSelectionStart,
        SetSelectionEnd,
        ExitView,
        ClearBefore,
        AddNote,
    ]
);

/// A note drawn on its lines (#56).
#[derive(Debug, Clone, PartialEq)]
pub struct NoteSpan {
    pub id: SharedString,
    /// File lines of the snapshot shown.
    pub lines: std::ops::Range<usize>,
    /// Display columns `[start, end)` for part of a line.
    pub cols: Option<std::ops::Range<usize>>,
    pub text: SharedString,
    /// The note selected in the notes panel.
    pub selected: bool,
}

impl NoteSpan {
    fn covers(&self, line: usize, col: usize) -> bool {
        self.lines.contains(&line) && self.cols.as_ref().is_none_or(|c| c.contains(&col))
    }
}

pub const CONTEXT: &str = "LogView";

/// klogg's default log view shortcuts (`settings/src/shortcuts.cpp`).
pub fn shortcuts() -> Vec<Shortcut> {
    let c = Some(CONTEXT);
    vec![
        Shortcut::new(
            "logview.selection_up",
            msg!("Move selection up"),
            c,
            &["up", "k"],
            SelectUp,
        ),
        Shortcut::new(
            "logview.selection_down",
            msg!("Move selection down"),
            c,
            &["down", "j"],
            SelectDown,
        ),
        Shortcut::new(
            "logview.select_lines_up",
            msg!("Extend selection up"),
            c,
            &["shift-up"],
            ExtendUp,
        ),
        Shortcut::new(
            "logview.select_lines_down",
            msg!("Extend selection down"),
            c,
            &["shift-down"],
            ExtendDown,
        ),
        Shortcut::new(
            "logview.scroll_up",
            msg!("Page up"),
            c,
            &["pageup", "ctrl-up"],
            PageUp,
        ),
        Shortcut::new(
            "logview.scroll_down",
            msg!("Page down"),
            c,
            &["pagedown", "ctrl-down"],
            PageDown,
        ),
        Shortcut::new(
            "logview.scroll_left",
            msg!("Scroll left"),
            c,
            &["left", "h"],
            ScrollLeft,
        ),
        Shortcut::new(
            "logview.scroll_right",
            msg!("Scroll right"),
            c,
            &["right", "l"],
            ScrollRight,
        ),
        Shortcut::new(
            "logview.jump_to_start_of_line",
            msg!("Jump to start of line"),
            c,
            &["home", "^"],
            StartOfLine,
        ),
        Shortcut::new(
            "logview.jump_to_end_of_line",
            msg!("Jump to end of line"),
            c,
            &["$"],
            EndOfLine,
        ),
        Shortcut::new(
            "logview.jump_to_right",
            msg!("Jump to right of screen"),
            c,
            &["end"],
            RightOfScreen,
        ),
        Shortcut::new(
            "logview.jump_to_top",
            msg!("Jump to top"),
            c,
            &["ctrl-home"],
            Top,
        ),
        Shortcut::new(
            "logview.jump_to_bottom",
            msg!("Jump to bottom"),
            c,
            &["ctrl-end", "shift-g"],
            Bottom,
        ),
        Shortcut::new(
            "mainwindow.select_all",
            msg!("Select all"),
            c,
            &["secondary-a"],
            SelectAll,
        ),
        Shortcut::new(
            "mainwindow.copy_selection",
            msg!("Copy selection"),
            c,
            &["secondary-c"],
            Copy,
        ),
        Shortcut::new(
            "logview.copy_with_line_numbers",
            msg!("Copy with line numbers"),
            c,
            &["secondary-shift-c"],
            CopyWithLineNumbers,
        ),
        Shortcut::new("logview.mark", msg!("Mark selected lines"), c, &["m"], Mark),
        Shortcut::new(
            "logview.exit_view",
            msg!("Release focus from view"),
            c,
            &["space"],
            ExitView,
        ),
        Shortcut::new(
            "logview.next_mark",
            msg!("Jump to next mark"),
            c,
            &["]"],
            NextMark,
        ),
        Shortcut::new(
            "logview.prev_mark",
            msg!("Jump to previous mark"),
            c,
            &["["],
            PrevMark,
        ),
        Shortcut::new(
            "logview.add_to_search",
            msg!("Add selection to search pattern"),
            c,
            &["shift-a"],
            AddToSearch,
        ),
        Shortcut::new(
            "logview.exclude_from_search",
            msg!("Exclude selection from search pattern"),
            c,
            &["shift-e"],
            ExcludeFromSearch,
        ),
        Shortcut::new(
            "logview.replace_search",
            msg!("Replace search pattern with selection"),
            c,
            &["shift-r"],
            ReplaceSearch,
        ),
        Shortcut::new(
            "logview.send_selection_to_scratchpad",
            msg!("Send selection to scratchpad"),
            c,
            &["ctrl-z"],
            SendToScratchpad,
        ),
        Shortcut::new(
            "logview.replace_scratchpad_with_selection",
            msg!("Replace scratchpad with selection"),
            c,
            &["ctrl-shift-z"],
            ReplaceScratchpad,
        ),
        // Not in klogg (klogg issue #778); no default key.
        Shortcut::new(
            "logview.open_selection_in_tab",
            msg!("Open selection in new tab"),
            c,
            &[],
            OpenSelectionInTab,
        ),
        Shortcut::new(
            "logview.jump_to_line_number",
            msg!("Jump to line number typed before"),
            c,
            &["g"],
            JumpToLineNumber,
        ),
    ]
}

#[cfg(test)]
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    crate::shortcuts::default_bindings(shortcuts())
}

/// Selection sizes (raw bytes) above which copying changes. klogg has no
/// limits; see `docs/decisions.md`.
#[derive(Debug, Clone, Copy)]
struct CopyLimits {
    /// Larger copies ask first and are built on a worker thread.
    ask: u64,
    /// Larger selections aren't copied: the clipboard holds the whole text
    /// in memory, often more than once.
    max: u64,
    /// The primary selection, updated on every mouse selection.
    #[cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(dead_code))]
    primary: u64,
    /// Sending to the scratchpad.
    scratchpad: u64,
}

impl Default for CopyLimits {
    fn default() -> Self {
        Self {
            ask: 64 << 20,
            max: 1 << 30,
            primary: 8 << 20,
            scratchpad: 8 << 20,
        }
    }
}

/// `message` has `{size}` and `{max}` placeholders.
/// Copy Table (#53): the table's text is past [`CopyLimits::ask`]: asks
/// before putting it on the clipboard.
fn ask_to_copy(text: String, window: &mut Window, cx: &mut App) {
    let size = human_size(text.len() as u64);
    let text = Rc::new(std::cell::RefCell::new(Some(text)));
    window.open_alert_dialog(cx, move |alert, _, _| {
        let text = text.clone();
        alert
            .title(tr!("Copy"))
            .description(tr!(
                "The table is {size}. Copy it to the clipboard?",
                size = size.clone(),
            ))
            .platform_buttons(tr!("Copy"), Some(tr!("Cancel")))
            .on_ok(move |_, _, cx| {
                if let Some(text) = text.borrow_mut().take() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                true
            })
    });
}

fn too_large(bytes: u64, max: u64, message: &'static str, window: &mut Window, cx: &mut App) {
    let text = kloggr_core::i18n::fill(
        &crate::i18n::tr(message),
        &[("size", &human_size(bytes)), ("max", &human_size(max))],
    );
    window.open_alert_dialog(cx, move |alert, _, _| {
        alert
            .title(tr!("Selection too large"))
            .description(text.clone())
    });
}

/// The most lines one Color Lines key colours: each is kept, and saved in
/// the session.
const MAX_COLOR_LINES: usize = 100_000;

/// Emitted when the user selects a line (klogg: `newSelection`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogViewEvent {
    /// The file line under the keyboard cursor, after a click or a key.
    LineSelected(usize),
    /// The user changed the frozen columns: toggled them, or dragged the
    /// separator (klogg: `frozenColumnsChanged`).
    FreezeChanged(FrozenView),
    /// The selected text goes into the search pattern.
    Search(SearchOp, String),
    /// A color label change for the selected text (klogg: `addColorLabel`,
    /// `clearColorLabels`). The text is empty for [`LabelOp::ClearAll`].
    ColorLabel(LabelOp, String),
    /// The user left the bottom while following, or asked to follow again
    /// by going to the bottom (klogg: `followModeChanged`).
    FollowChanged(bool),
    /// Set search start / end, Clear search limits (klogg:
    /// `changeSearchLimits`, `clearSearchLimits`).
    SearchLimit(LimitOp),
    /// Progress of Save to file, for the status line; `None` when done.
    Saving(Option<u8>),
    /// Progress of Copy Table (#53), for the status line; `None` when done.
    Copying(Option<u8>),
    /// Open selection in new tab: the selected lines were written to this
    /// temporary file, to be opened in a new tab (issue #69).
    OpenFile(PathBuf),
    /// Save splitter position (klogg: `saveDefaultSplitterSizes`).
    SaveSplitterPosition,
    /// Space: focus the other view (klogg: `exitView`).
    ExitView,
    /// The mouse is over this file line in the filtered view's margin, or
    /// left it (klogg: `mouseHoveredOverLine`, `mouseLeftHoveringZone`).
    HoverLine(Option<usize>),
    /// A Color Lines change for the selected file lines (#42). The lines
    /// are empty for [`LineOp::ClearAll`].
    ColorLines(LineOp, Vec<usize>),
    /// Clear Before (#61): show the file from this file line on.
    ClearBefore(usize),
    /// The header's Show whole file (#57, #61).
    ShowWholeFile,
    /// Make a note on `count` file lines from `first`, or on columns
    /// `cols` of that line (#56).
    AddNote {
        first: usize,
        count: usize,
        cols: Option<std::ops::Range<usize>>,
    },
    /// In notes mode, noted text was clicked.
    NoteClicked(SharedString),
    /// Outside notes mode, noted text was double-clicked (#167): open
    /// notes mode and edit that note.
    EditNote(SharedString),
    /// Table mode (#53): the columns were resized, moved or hidden; the
    /// layout to keep is [`LogView::table_layout`].
    TableChanged,
    /// Table mode: a header menu item for the crawler.
    Table(TableRequest),
}

/// Table mode's header menu items handled outside the view (#53).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableRequest {
    /// Table Columns… (the dialog).
    Columns,
    /// Edit Format… (the Table Formats dialog on this format).
    EditFormat,
    /// Reset Columns: the format's own layout.
    ResetColumns,
    /// A click on a column's name: the next sort (parser column).
    Sort(usize),
    /// Sort Ascending / Descending (parser column, descending).
    SortBy(usize, bool),
    /// The file's order (Oldest First for the time column).
    FileOrder,
    /// Newest First.
    NewestFirst,
    /// Values… of a column: its values to tick.
    Values(usize),
    /// Fold Stack Traces on or off.
    Fold,
    /// Show Filter Row on or off.
    FilterRow,
    /// A filter box changed (parser column): its text is
    /// [`LogView::filter_text`].
    Filter(usize),
    /// Clear Filters.
    ClearFilters,
}

/// Table mode's sort, filters and fold, as the header shows them (#53).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableMarks {
    /// The sorted parser column, and whether descending.
    pub sort: Option<(usize, bool)>,
    /// Newest first, on the time column.
    pub newest: bool,
    /// The time column, whose header toggles newest first.
    pub time: Option<usize>,
    /// Parser columns with a filter.
    pub filtered: Vec<usize>,
    /// Filters that can't be used: (parser column, why).
    pub errors: Vec<(usize, String)>,
    pub fold: bool,
    /// Whether the format has stack trace lines to fold.
    pub can_fold: bool,
    pub filter_row: bool,
}

/// The height of table mode's filter row, under the header (#53).
const FILTER_ROW: Pixels = px(28.);

/// What a Color Lines action does (#42).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineOp {
    /// Line colour n (0-based), or none if all the lines have it.
    Set(usize),
    /// The next colour of the cycle.
    Next,
    /// Removes the colour of the lines.
    Clear,
    /// Removes every line colour of the tab.
    ClearAll,
}

/// A table filter box's width at least while it has the focus.
const FILTER_BOX_FOCUSED: Pixels = px(140.);

/// The split checks [`LogView::base_splits`] keeps at most: a few
/// frames' worth.
const SPLITS_SEEN_MAX: usize = 100_000;

/// The lines Save to file writes.
enum SaveLines {
    /// File lines.
    Range(std::ops::Range<usize>),
    /// Rows of the filtered view: the lines of `rows` with ranks in the
    /// range.
    Rows(kloggr_core::search::LineSet, std::ops::Range<usize>),
    /// Rows of a main view hiding lines (#10).
    Shown(Arc<HiddenLines>, std::ops::Range<usize>),
    /// Rows resolved to lines on the worker, saved in the file's order:
    /// several selected ranges (#52), or a table's order (#53). Resolving
    /// newest first's rows reads lines, too slow for the UI thread.
    Mapped(Box<RowMap>, Vec<std::ops::RangeInclusive<usize>>),
}

impl SaveLines {
    /// How many rows are saved.
    fn rows(&self) -> usize {
        match self {
            SaveLines::Range(r) | SaveLines::Rows(_, r) | SaveLines::Shown(_, r) => r.len(),
            SaveLines::Mapped(_, ranges) => ranges.iter().map(|r| r.end() - r.start() + 1).sum(),
        }
    }
}

/// How a view's rows map to file lines: what [`LogView::line_of`] reads,
/// cloned so that many rows can be resolved on a worker thread (#216
/// review: Save to file and big copies in a table's newest first).
#[derive(Clone)]
pub(crate) struct RowMap {
    log: Arc<LogFile>,
    /// The filtered view's rows.
    filtered: Option<LineSet>,
    hidden: Option<Arc<HiddenLines>>,
    /// Rows before the table's order.
    count: usize,
    order: Option<crate::table::RowOrder>,
    parser: Option<kloggr_core::format::Parser>,
}

impl RowMap {
    fn base_line_of(&self, row: usize) -> Option<usize> {
        if row >= self.count {
            return None;
        }
        match &self.hidden {
            Some(h) if row >= h.row_count() => Some(h.line_count() + row - h.row_count()),
            Some(h) => h.line_at(row),
            None => Some(row),
        }
    }

    fn base_splits(&self, k: usize, known: Option<&LineSet>) -> bool {
        let Some(line) = self.base_line_of(k) else {
            return true;
        };
        match (known, &self.parser) {
            (Some(continuations), _) => !continuations.contains(line),
            (None, Some(p)) if p.joins_continuations() => self
                .log
                .text_line_head(line, table_rows::PARSE_LIMIT)
                .is_some_and(|l| p.is_match(self.log.encoding().decode(&l).as_bytes())),
            _ => true,
        }
    }

    /// The file line shown in `row`.
    pub(crate) fn line_of(&self, row: usize) -> Option<usize> {
        if let Some(rows) = &self.filtered {
            return rows.nth(row);
        }
        match &self.order {
            Some(crate::table::RowOrder::Sorted(s)) => s.line_at(row),
            Some(crate::table::RowOrder::Reversed(known)) => {
                let base = kloggr_core::format::rows::reversed_line(
                    self.parser.as_ref()?,
                    row,
                    self.count,
                    |k| self.base_splits(k, known.as_deref()),
                )?;
                self.base_line_of(base)
            }
            None => self.base_line_of(row),
        }
    }

    /// The lines of `rows`, in the file's order.
    pub(crate) fn lines(&self, rows: Vec<std::ops::RangeInclusive<usize>>) -> LineSet {
        rows.into_iter()
            .flatten()
            .filter_map(|r| self.line_of(r))
            .collect()
    }
}

/// A change to the lines a search covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitOp {
    /// Searches start at this file line (`None`: the first).
    Start(Option<usize>),
    /// Searches end with this file line (`None`: the last).
    End(Option<usize>),
    Clear,
}

/// What the selection does to the search (klogg: `addToSearch`,
/// `excludeFromSearch`, `replaceSearch`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOp {
    Add,
    Exclude,
    Replace,
}

/// What a color label action does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelOp {
    Set(usize),
    Remove,
    Next,
    ClearAll,
}

const SCROLLBAR: Pixels = px(12.);
const MIN_THUMB: Pixels = px(24.);
const GUTTER_PAD: Pixels = px(8.);
/// klogg: `BulletAreaWidth`.
const BULLET_WIDTH: Pixels = px(11.);
/// Lines longer than this (in bytes) get no quick-find highlights: finding
/// them would decode the whole line on every frame.
const MAX_HIGHLIGHT_LINE: usize = kloggr_core::html_export::MAX_COLORED_LINE;
/// The last Save to file or Export to file was HTML (#43): the next one
/// suggests a `.html` name.
static LAST_SAVE_HTML: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// klogg: `OverviewWidth`, `OverviewWidget::LINE_MARGIN`.
const OVERVIEW_WIDTH: Pixels = px(27.);
const OVERVIEW_MARGIN: Pixels = px(4.);
/// klogg: `FrozenSeparatorGrabDistance`.
const SEPARATOR_GRAB: Pixels = px(3.);

/// Geometry of the last frame, used to map mouse positions.
#[derive(Debug, Clone, Copy)]
struct Layout {
    text: Bounds<Pixels>,
    /// The bullet margin; a click there toggles a mark.
    bullets: Bounds<Pixels>,
    line_height: Pixels,
    char_width: Pixels,
    vtrack: Bounds<Pixels>,
    vthumb: Bounds<Pixels>,
    htrack: Bounds<Pixels>,
    hthumb: Bounds<Pixels>,
    /// The overview bar (main view only).
    overview: Option<Bounds<Pixels>>,
    /// x of the frozen columns separator, when columns are frozen.
    separator: Option<Pixels>,
    /// Table mode (#53): the header above the rows.
    header: Option<Bounds<Pixels>>,
}

/// How near a header column's edge a press resizes it (#53).
const HEADER_EDGE_GRAB: Pixels = px(4.);

/// A column of the table header in the last frame (#53): the parser
/// column, and the x of its start and end (its rule).
#[derive(Debug, Clone, Copy, PartialEq)]
struct HeaderCol {
    field: usize,
    left: Pixels,
    right: Pixels,
    /// The last shown column (it has no rule to drag).
    last: bool,
}

impl Layout {
    fn over_separator(&self, at: Point<Pixels>) -> bool {
        self.separator.is_some_and(|x| {
            (at.x - x).abs() <= SEPARATOR_GRAB
                && at.y >= self.text.top()
                && at.y < self.text.bottom()
        })
    }
}

#[derive(Debug, Clone, Copy)]
enum MouseGrab {
    Text(Drag),
    /// A block gesture's button pressed on the text (#51): a drag makes a
    /// block. Without one, Shift + right click opens the context menu
    /// (`menu`), and Option + click or a middle click is a plain click.
    PendingBlock {
        start: Position,
        at: Point<Pixels>,
        menu: bool,
    },
    /// Dragging a scrollbar thumb; offset of the grab point in the thumb.
    VThumb(Pixels),
    HThumb(Pixels),
    /// Pressed on the overview bar: scrolls while dragging.
    Overview,
    /// Dragging the frozen columns separator.
    Separator,
    /// Table mode (#53): dragging a header column's edge, from `x0` when
    /// it was `width0` wide.
    HeaderResize {
        field: usize,
        x0: Pixels,
        width0: usize,
    },
    /// Table mode: a header column pressed; dragged sideways, it moves.
    HeaderMove {
        field: usize,
        x0: Pixels,
        at: Pixels,
    },
}

/// The block selection gestures (#51, owner's decision, following Sublime
/// Text): Option + left button on macOS, Shift + right button elsewhere,
/// and the middle button on macOS and Windows (on Linux it pastes).
fn block_with_left(modifiers: &gpui::Modifiers) -> bool {
    cfg!(target_os = "macos") && modifiers.alt && !modifiers.platform && !modifiers.shift
}

fn block_with_right(modifiers: &gpui::Modifiers) -> bool {
    !cfg!(target_os = "macos") && modifiers.shift && !modifiers.control && !modifiers.alt
}

const BLOCK_WITH_MIDDLE: bool = cfg!(any(target_os = "macos", target_os = "windows"));

/// See [`LogView::position`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ViewPosition {
    line: Option<usize>,
    top: f64,
    left: usize,
}

pub struct LogView {
    focus: FocusHandle,
    log: Option<Arc<LogFile>>,
    limits: CopyLimits,
    /// Matches and marks: bullets in both views, the rows of the filtered one.
    filter: Option<Entity<FilteredLines>>,
    /// Whether rows are the filter's rows (the filtered view) or all lines.
    filtered: bool,
    /// The main view's hidden lines (#10): its rows are the other lines.
    /// In table mode also the rows the filters and the search leave out.
    hidden: Option<Arc<HiddenLines>>,
    /// Table mode (#53): the rows sorted, or newest first, over the rows
    /// the hidden lines leave.
    order: Option<crate::table::RowOrder>,
    /// Newest first without a pass: the split checks of the rows read
    /// (file-order row → first line of a row), shared by the rows of a
    /// frame (#216 review). Emptied when the table, the hidden lines or
    /// the line count change.
    splits_seen: std::cell::RefCell<(usize, std::collections::HashMap<usize, bool>)>,
    _observe_filter: Option<Subscription>,
    selection: Selection,
    /// Line moved to by the keyboard (klogg: `selectionCurrentEndPos_`).
    cursor: usize,
    /// Where the text was last clicked (row, display column), for the
    /// column in the status line.
    clicked: Option<Position>,
    viewport: Viewport,
    layout: Option<Layout>,
    grab: Option<MouseGrab>,
    /// Sub-column horizontal wheel motion not applied yet.
    hscroll_carry: Pixels,
    /// Ctrl+wheel scrolled, in lines, until it makes a font size step.
    zoom_carry: f32,
    /// Quick-find pattern: its occurrences on visible rows are highlighted
    /// (klogg: `QuickFindPattern`).
    quick_find: Option<Arc<Matcher>>,
    /// Search pattern: its matches on visible rows are highlighted (klogg:
    /// `searchPattern_`, "main search highlight").
    search_highlight: Option<Arc<Matcher>>,
    /// File lines a search covers; the others are drawn dimmed (klogg:
    /// `searchStart_`, `searchEnd_`).
    search_limits: std::ops::Range<usize>,
    /// Stops a running Save to file.
    save_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Stops the table copy running (#53), apart from a save.
    copy_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Row from Set selection start, for Set selection end (klogg:
    /// `selectionStart_`).
    selection_start: Option<usize>,
    /// Filtered view: the line last reported by [`LogViewEvent::HoverLine`].
    hovered: Option<usize>,
    /// Main view: the line flashed on the overview bar, and the animation
    /// step (klogg: `OverviewWidget::highlightLine`).
    overview_flash: Option<(usize, u8)>,
    _flash: Option<gpui::Task<()>>,
    /// Text wrap was on in the last frame (klogg: `useTextWrap_`).
    wrapping: bool,
    /// With text wrap, the screen rows of the last frame: (y, row, part of
    /// the wrapped line), for mouse hits.
    wrap_rows: Vec<(Pixels, usize, usize)>,
    /// The tab's color labels (klogg: `quickHighlighters_`), and as
    /// highlighters.
    color_labels: ColorLabels,
    labels_compiled: Arc<CompiledSet>,
    /// The highlighter sets chosen for the file (#39); `None`: the default.
    highlighter_sets: Option<Arc<[String]>>,
    /// The tab's Color Lines (#42).
    color_lines: Arc<ColorLines>,
    /// The view stays at the bottom as the file grows (klogg:
    /// `followElasticHook_`).
    following: bool,
    /// The tab follows the file (#49): a view scrolled up stops tailing on
    /// its own and tails again at the bottom, while the other view goes on.
    file_following: bool,
    /// Separators (#48): a line is drawn under each of these file lines,
    /// sorted.
    separators: Arc<[usize]>,
    /// What the part of the file shown leaves out, drawn above the lines
    /// (#57, #61); `None`: the whole file is shown.
    part_header: Option<SharedString>,
    /// Notes on the lines (#56), sorted by first line.
    notes: Arc<[NoteSpan]>,
    /// Notes mode: a text selection made with the mouse makes a note, and
    /// a click on noted text selects its note.
    notes_mode: bool,
    /// The mouse moved while selecting text, since the button went down.
    dragged: bool,
    /// The note under the mouse outside notes mode, shown as a tooltip.
    note_tip: Option<(SharedString, Point<Pixels>)>,
    /// A position to show at the next layout, once the view has its size:
    /// the current file line and the scroll (a tab moved to another window,
    /// #185).
    pending_position: Option<ViewPosition>,
    /// Digits typed before a command (klogg: `digitsBuffer_`).
    digits: DigitsBuffer,
    /// Frozen columns (klogg: `frozenColumnsEnabled_`, `frozenColumn_`).
    freeze: FrozenView,
    /// Overview ticks, with the (filter generation, line count, height) they
    /// were computed for.
    overview: Option<((u64, usize, usize), Arc<Overview>)>,
    /// Table mode (#53): the format and the columns.
    table: Option<TableState>,
    /// Table mode: the header's columns in the last frame.
    header_cols: Vec<HeaderCol>,
    /// Table mode: the header column right-clicked, for its menu.
    header_menu: Option<usize>,
    /// The header menus built, for tests.
    #[cfg(test)]
    header_menus: usize,
    /// Table mode: the sort, filters and fold shown (#53).
    marks: TableMarks,
    /// Table mode, folded: the lines folded under their rows.
    folded: Option<Arc<LineSet>>,
    /// Table mode's filter boxes, by parser column, made at render.
    filter_inputs: Vec<(usize, Entity<gpui_component::input::InputState>)>,
    /// Filter texts to put in the boxes at the next render (a session, a
    /// format, Clear Filters).
    filter_texts: Option<Vec<(usize, String)>>,
    _filter_subs: Vec<Subscription>,
    /// The header's origin and line height in the last frame, to put the
    /// filter boxes under the columns.
    header_origin: Option<(Point<Pixels>, Pixels)>,
    /// The view's own origin in the last frame, under the filter row.
    root_origin: Rc<Cell<Point<Pixels>>>,
}

impl LogView {
    /// The main view: one row per line.
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            log: None,
            limits: CopyLimits::default(),
            filter: None,
            filtered: false,
            hidden: None,
            order: None,
            splits_seen: Default::default(),
            _observe_filter: None,
            selection: Selection::None,
            cursor: 0,
            clicked: None,
            viewport: Viewport::default(),
            layout: None,
            grab: None,
            hscroll_carry: px(0.),
            zoom_carry: 0.,
            quick_find: None,
            search_highlight: None,
            search_limits: 0..usize::MAX,
            wrapping: false,
            wrap_rows: Vec::new(),
            save_cancel: None,
            copy_cancel: None,
            selection_start: None,
            hovered: None,
            overview_flash: None,
            _flash: None,
            color_labels: ColorLabels::new(),
            labels_compiled: Arc::default(),
            highlighter_sets: None,
            color_lines: Arc::default(),
            following: false,
            file_following: false,
            separators: Arc::default(),
            part_header: None,
            notes: Arc::default(),
            notes_mode: false,
            dragged: false,
            note_tip: None,
            pending_position: None,
            digits: DigitsBuffer::new(),
            freeze: FrozenView::default(),
            overview: None,
            table: None,
            header_cols: Vec::new(),
            header_menu: None,
            #[cfg(test)]
            header_menus: 0,
            marks: TableMarks::default(),
            folded: None,
            filter_inputs: Vec::new(),
            filter_texts: None,
            _filter_subs: Vec::new(),
            header_origin: None,
            root_origin: Rc::default(),
        }
    }

    /// The filtered view: one row per line of `filter.rows()`.
    pub fn filtered(cx: &mut Context<Self>) -> Self {
        Self {
            filtered: true,
            ..Self::new(cx)
        }
    }

    pub fn set_log(&mut self, log: Option<Arc<LogFile>>, cx: &mut Context<Self>) {
        self.log = log;
        // Another file or snapshot: its hidden lines are found again.
        self.hidden = None;
        self.order = None;
        self.splits_seen.borrow_mut().1.clear();
        self.reset(cx);
    }

    /// Shows a newer snapshot of the same file (it grew): keeps the
    /// selection and the scroll position.
    pub fn update_log(&mut self, log: Arc<LogFile>, cx: &mut Context<Self>) {
        self.splits_seen.borrow_mut().1.clear();
        self.viewport
            .grow_max_cols(log.index().max_line_len() as usize);
        self.log = Some(log);
        cx.notify();
    }

    /// Turns follow mode on or off; on, the view jumps to the bottom and
    /// stays there.
    pub fn set_following(&mut self, following: bool, cx: &mut Context<Self>) {
        self.following = following;
        self.file_following = following;
        if following {
            self.viewport.set_top(f64::MAX);
        }
        cx.notify();
    }

    /// Whether the view tails the file: then new rows come into view.
    pub fn is_following(&self) -> bool {
        self.following
    }

    #[cfg(test)]
    pub fn separators(&self) -> Arc<[usize]> {
        self.separators.clone()
    }

    /// Scrolls by `lines` as the mouse wheel does.
    #[cfg(test)]
    pub fn scroll_for_test(&mut self, lines: f64, cx: &mut Context<Self>) {
        self.viewport.scroll_lines(lines);
        self.check_follow(cx);
        cx.notify();
    }

    fn at_bottom(&self) -> bool {
        self.viewport.top() >= self.viewport.max_top() - 1e-6
    }

    /// After the user moved the view: leaving the bottom stops this view
    /// tailing (klogg: `disableFollow`, which stops following the file).
    /// While the file is followed, the other view goes on tailing, and this
    /// one tails again once back at the bottom (#49).
    fn check_follow(&mut self, cx: &mut Context<Self>) {
        if self.following && !self.at_bottom() {
            self.following = false;
            cx.emit(LogViewEvent::FollowChanged(false));
        } else if self.file_following && !self.following && self.at_bottom() {
            self.following = true;
            cx.emit(LogViewEvent::FollowChanged(true));
        }
    }

    /// The notes to draw (#56).
    pub fn set_notes(&mut self, notes: Arc<[NoteSpan]>, mode: bool, cx: &mut Context<Self>) {
        if self.notes != notes || self.notes_mode != mode {
            self.notes = notes;
            self.notes_mode = mode;
            if mode {
                self.note_tip = None;
            }
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn notes(&self) -> &[NoteSpan] {
        &self.notes
    }

    /// The selection as a note's lines: the file lines from the first to
    /// the last selected one, or the columns of a part of a line.
    pub fn note_selection(
        &self,
        cx: &App,
    ) -> Option<(usize, usize, Option<std::ops::Range<usize>>)> {
        match self.selection {
            Selection::None => None,
            Selection::Line(row) => Some((self.line_of(row, cx)?, 1, None)),
            Selection::Range { start, end, .. } => {
                let (first, last) = (self.line_of(start, cx)?, self.line_of(end, cx)?);
                Some((first, last.saturating_sub(first) + 1, None))
            }
            Selection::Portion { line, start, end } => {
                Some((self.line_of(line, cx)?, 1, Some(start..end + 1)))
            }
            // Several ranges: the first; a block: its whole lines.
            Selection::Lines { .. } | Selection::Block { .. } => {
                let rows = self.selection.ranges().into_iter().next()?;
                let (first, last) = (
                    self.line_of(*rows.start(), cx)?,
                    self.line_of(*rows.end(), cx)?,
                );
                Some((first, last.saturating_sub(first) + 1, None))
            }
        }
    }

    /// The middle of the character at `col` of view row `row`, once drawn.
    #[cfg(test)]
    pub(crate) fn point_of(&self, row: f32, col: f32) -> Option<Point<Pixels>> {
        let layout = self.layout?;
        Some(point(
            layout.text.left() + layout.char_width * (col + 0.5),
            layout.text.top() + layout.line_height * (row + 0.5),
        ))
    }

    /// The note at a point of the text, if any.
    fn note_at(&self, at: Point<Pixels>, cx: &App) -> Option<&NoteSpan> {
        if self.notes.is_empty() {
            return None;
        }
        let layout = self.layout?;
        if !layout.text.contains(&at) {
            return None;
        }
        let pos = self.position_at(at, &layout, cx)?;
        let line = self.line_of(pos.line, cx)?;
        // Several notes on the text: the one that starts first (#167).
        self.notes
            .iter()
            .filter(|n| n.covers(line, pos.col))
            .min_by_key(|n| (n.lines.start, n.cols.as_ref().map_or(0, |c| c.start)))
    }

    /// The tooltip of the note under the mouse (outside notes mode).
    fn render_note_tip(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let (text, at) = self.note_tip.clone()?;
        let theme = cx.theme();
        Some(gpui::deferred(
            gpui::anchored()
                .position(at + point(px(12.), px(18.)))
                .snap_to_window_with_margin(px(8.))
                .child(
                    div()
                        .debug_selector(|| "note-tip".into())
                        .max_w(px(420.))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.popover)
                        .text_color(theme.popover_foreground)
                        .text_sm()
                        .shadow_md()
                        .child(text),
                ),
        ))
    }

    /// The header above the lines when only part of the file is shown.
    pub fn set_part_header(&mut self, header: Option<SharedString>, cx: &mut Context<Self>) {
        if self.part_header != header {
            self.part_header = header;
            cx.notify();
        }
    }

    /// "⋯ 9.9 GiB skipped · Show whole file": not a line (no number, not
    /// counted, searched, selected or copied), and it stays while the lines
    /// scroll under it.
    fn render_part_header(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let header = self.part_header.clone()?;
        let theme = cx.theme();
        Some(
            h_flex()
                .debug_selector(|| "part-header".into())
                .flex_none()
                .w_full()
                .px_2()
                .gap_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .bg(theme.muted.opacity(0.5))
                .border_b_1()
                .border_color(theme.border)
                .child(format!("⋯ {header} ·"))
                .child(
                    div()
                        .id("show-whole-file")
                        .text_color(theme.link)
                        .cursor_pointer()
                        .hover(|d| d.underline())
                        .child(tr!("Show whole file"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(LogViewEvent::ShowWholeFile))),
                ),
        )
    }

    /// The separators to draw (#48): under these file lines, sorted.
    pub fn set_separators(&mut self, separators: Arc<[usize]>, cx: &mut Context<Self>) {
        self.separators = separators;
        cx.notify();
    }

    /// Jumps to the line after the next or previous separator (`}`, `{`).
    pub fn jump_to_separator(&mut self, next: bool, cx: &mut Context<Self>) {
        let Some(count) = self.log.as_ref().map(|l| l.line_count()) else {
            return;
        };
        let current = self.line_of(self.cursor, cx).unwrap_or(0);
        let after = |s: usize| (s + 1).min(count.saturating_sub(1));
        let target = if next {
            self.separators
                .iter()
                .map(|&s| after(s))
                .find(|&l| l > current)
        } else {
            self.separators
                .iter()
                .rev()
                .map(|&s| after(s))
                .find(|&l| l < current)
        };
        if let Some(line) = target {
            let row = self.row_of(line, cx);
            self.select_and_reveal(row, cx);
        }
    }

    /// Clears the selection and scrolls back to the top, e.g. when the rows
    /// are replaced by a new search.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.viewport = Viewport::default();
        self.viewport.set_freeze(if self.freeze.enabled {
            self.freeze.column
        } else {
            0
        });
        if let Some(log) = &self.log {
            self.viewport
                .grow_max_cols(log.index().max_line_len() as usize);
        }
        self.selection = Selection::None;
        self.cursor = 0;
        self.grab = None;
        cx.notify();
    }

    /// Draws `filter`'s matches and marks; the filtered view also takes its
    /// rows from it. Redraws whenever it changes.
    pub fn set_filter(&mut self, filter: Entity<FilteredLines>, cx: &mut Context<Self>) {
        self._observe_filter = Some(cx.observe(&filter, |this, _, cx| {
            let rows = this.row_count(cx);
            this.selection = this.selection.cropped(rows);
            cx.notify();
        }));
        self.filter = Some(filter);
        cx.notify();
    }

    #[cfg(test)]
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    #[cfg(test)]
    pub fn table_mut_for_test(&mut self) -> Option<&mut TableState> {
        self.table.as_mut()
    }

    /// Copy's question and refusal sizes.
    #[cfg(test)]
    pub fn set_copy_limits_for_test(&mut self, ask: u64, max: u64) {
        self.limits.ask = ask;
        self.limits.max = max;
    }

    /// Selects rows `first` to `last`.
    #[cfg(test)]
    pub fn select_rows_for_test(&mut self, first: usize, last: usize, cx: &mut Context<Self>) {
        self.select(Selection::range(first, last), cx);
    }

    /// Each row's line, as the view finds it and as a [`RowMap`] does.
    #[cfg(test)]
    pub fn lines_both_ways(&self, cx: &App) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
        let map = self.row_map(cx).unwrap();
        let rows = 0..self.row_count(cx) + 1;
        (
            rows.clone().map(|r| self.line_of(r, cx)).collect(),
            rows.map(|r| map.line_of(r)).collect(),
        )
    }

    /// Sets the selection.
    #[cfg(test)]
    pub fn set_selection_for_test(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.select(selection, cx);
    }

    /// Save to file (or Save selected) into `path`, without the prompt.
    #[cfg(test)]
    pub fn save_for_test(
        &mut self,
        selected: bool,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lines = self.lines_to_save(selected, cx).unwrap();
        let log = self.log.clone().unwrap();
        self.start_save(log, path, lines, false, window, cx);
    }

    /// Window points in the margin and in the text of screen row `row`.
    #[cfg(test)]
    pub fn margin_and_text_points(&self, row: f32) -> (Point<Pixels>, Point<Pixels>) {
        let l = self.layout.expect("drawn");
        let y = l.text.top() + l.line_height * (row + 0.5);
        (
            point(l.bullets.left() + px(2.), y),
            point(l.text.left() + l.char_width * 2., y),
        )
    }

    #[cfg(test)]
    pub fn overview_flash(&self) -> Option<usize> {
        self.overview_flash.map(|(line, _)| line)
    }

    #[cfg(test)]
    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    pub(crate) fn row_count(&self, cx: &App) -> usize {
        match (&self.order, self.filtered) {
            (Some(crate::table::RowOrder::Sorted(s)), false) => s.row_count(),
            _ => self.base_row_count(cx),
        }
    }

    /// The rows before a table's order: the lines less the hidden ones.
    fn base_row_count(&self, cx: &App) -> usize {
        match (&self.log, &self.filter) {
            (None, _) => 0,
            (Some(_), Some(filter)) if self.filtered => filter.read(cx).row_count(),
            (Some(_), _) if self.filtered => 0,
            (Some(log), _) => match &self.hidden {
                // Lines added since the hidden lines were found are shown.
                Some(h) => h.row_count() + log.line_count().saturating_sub(h.line_count()),
                None => log.line_count(),
            },
        }
    }

    /// Whether rows aren't the file's lines: the filtered view, or a main
    /// view hiding lines (#10).
    fn mapped(&self) -> bool {
        self.filtered || self.hidden.is_some() || self.order.is_some()
    }

    /// What [`line_of`](Self::line_of) reads, for a worker thread.
    pub(crate) fn row_map(&self, cx: &App) -> Option<RowMap> {
        Some(RowMap {
            log: self.log.clone()?,
            filtered: self
                .filtered
                .then(|| self.filter.as_ref().map(|f| f.read(cx).rows().clone()))
                .flatten(),
            hidden: self.hidden.clone(),
            count: self.base_row_count(cx),
            order: self.order.clone().filter(|_| !self.filtered),
            parser: self.table.as_ref().map(|t| t.parser().clone()),
        })
    }

    /// The file line shown in `row`.
    fn line_of(&self, row: usize, cx: &App) -> Option<usize> {
        if self.filtered {
            return self.filter.as_ref()?.read(cx).line_at(row);
        }
        match &self.order {
            Some(crate::table::RowOrder::Sorted(s)) => s.line_at(row),
            Some(crate::table::RowOrder::Reversed(known)) => {
                let (count, parser) = (self.base_row_count(cx), self.table.as_ref()?.parser());
                let base = kloggr_core::format::rows::reversed_line(parser, row, count, |k| {
                    self.base_splits(k, known.as_deref(), cx)
                })?;
                self.base_line_of(base, cx)
            }
            None => self.base_line_of(row, cx),
        }
    }

    /// Whether base row `k` (file order, less the hidden lines) starts a
    /// table row: not a continuation line.
    fn base_splits(&self, k: usize, known: Option<&LineSet>, cx: &App) -> bool {
        let Some(line) = self.base_line_of(k, cx) else {
            return true;
        };
        match (known, &self.table, &self.log) {
            (Some(continuations), _, _) => !continuations.contains(line),
            (None, Some(t), Some(log)) => {
                // Each row reads up to RECORD_LIMIT lines each way: the
                // rows of a frame share the checks.
                let mut seen = self.splits_seen.borrow_mut();
                let lines = log.line_count();
                if seen.0 != lines || seen.1.len() > SPLITS_SEEN_MAX {
                    *seen = (lines, Default::default());
                }
                *seen.1.entry(k).or_insert_with(|| t.splits(log, line))
            }
            _ => true,
        }
    }

    /// The file line in base row `row` (the rows before a table's order).
    fn base_line_of(&self, row: usize, cx: &App) -> Option<usize> {
        if row >= self.base_row_count(cx) {
            return None;
        }
        match &self.hidden {
            Some(h) if row >= h.row_count() => Some(h.line_count() + row - h.row_count()),
            Some(h) => h.line_at(row),
            None => Some(row),
        }
    }

    /// The row showing `line`, or the closest one before it (in the main
    /// view hiding lines, the next shown line's).
    fn row_of(&self, line: usize, cx: &App) -> usize {
        if !self.filtered {
            match &self.order {
                // A line whose row a sort leaves out: the first row.
                Some(crate::table::RowOrder::Sorted(s)) => return s.row_of(line).unwrap_or(0),
                Some(crate::table::RowOrder::Reversed(known)) => {
                    let count = self.base_row_count(cx);
                    let b = self.base_row_of(line, cx).min(count.saturating_sub(1));
                    let Some(t) = self.table.as_ref() else {
                        return 0;
                    };
                    let r = t
                        .parser()
                        .record_of(b, count, |k| self.base_splits(k, known.as_deref(), cx));
                    // The inverse of `reversed_line`.
                    let q = r.start + r.end - 1 - b;
                    return count.saturating_sub(1).saturating_sub(q);
                }
                None => {}
            }
        }
        self.base_row_of(line, cx)
    }

    /// [`row_of`](Self::row_of) before a table's order.
    fn base_row_of(&self, line: usize, cx: &App) -> usize {
        match (&self.filter, &self.hidden) {
            (Some(filter), _) if self.filtered => filter.read(cx).row_of(line),
            (_, Some(h)) if line >= h.line_count() => h.row_count() + line - h.line_count(),
            (_, Some(h)) => h.row_of(line),
            _ => line,
        }
    }

    /// The hidden lines just before `line` (#10), drawn as a gap.
    fn hidden_before(&self, line: usize) -> usize {
        match &self.hidden {
            // Table mode: the rows filtered out aren't marked (#53).
            _ if self.table.is_some() => 0,
            Some(h) if !self.filtered && line <= h.line_count() => h.hidden_before(line),
            _ => 0,
        }
    }

    /// Hides lines in the main view (#10), or shows them all again
    /// (`None`), keeping the selected line and the top line in place
    /// where they are still shown.
    pub fn set_hidden(&mut self, hidden: Option<Arc<HiddenLines>>, cx: &mut Context<Self>) {
        if self.filtered {
            return;
        }
        let cursor = self.line_of(self.cursor, cx);
        let selected = match &self.selection {
            Selection::None => None,
            _ => cursor,
        };
        let top = self.line_of(self.viewport.first_line(), cx);
        let following = self.following;
        self.hidden = hidden;
        self.splits_seen.borrow_mut().1.clear();
        let rows = self.row_count(cx);
        self.viewport.set_line_count(rows);
        if let Some(line) = cursor {
            self.cursor = self.row_of(line, cx).min(rows.saturating_sub(1));
        }
        self.selection = match selected {
            Some(_) if rows > 0 => Selection::Line(self.cursor),
            _ => Selection::None,
        };
        if following {
            self.viewport.set_top(f64::MAX);
        } else if let Some(top) = top {
            self.viewport.set_top(self.row_of(top, cx) as f64);
        }
        cx.notify();
    }

    /// Table mode (#53): the rows sorted, newest first, or in the file's
    /// order (`None`), keeping the selected line and the top line in place.
    pub fn set_order(&mut self, order: Option<crate::table::RowOrder>, cx: &mut Context<Self>) {
        if self.filtered {
            return;
        }
        let cursor = self.line_of(self.cursor, cx);
        let selected = !matches!(self.selection, Selection::None);
        let top = self.line_of(self.viewport.first_line(), cx);
        let reorders = order.as_ref().map(std::mem::discriminant)
            != self.order.as_ref().map(std::mem::discriminant);
        self.order = order;
        let rows = self.row_count(cx);
        self.viewport.set_line_count(rows);
        if let Some(line) = cursor {
            self.cursor = self.row_of(line, cx).min(rows.saturating_sub(1));
        }
        self.selection = if selected && rows > 0 {
            Selection::Line(self.cursor)
        } else {
            Selection::None
        };
        // A new order starts at its top; the same one keeps its place.
        if reorders {
            self.viewport.set_top(0.0);
            self.following = false;
        } else if self.following && !self.is_reversed() {
            self.viewport.set_top(f64::MAX);
        } else if let Some(top) = top {
            self.viewport.set_top(self.row_of(top, cx) as f64);
        }
        cx.notify();
    }

    /// Newest first (#53): new lines arrive at the top.
    pub fn is_reversed(&self) -> bool {
        matches!(self.order, Some(crate::table::RowOrder::Reversed(_)))
    }

    /// The file line of each row.
    #[cfg(test)]
    pub fn shown_lines(&self, cx: &App) -> Vec<usize> {
        (0..self.row_count(cx))
            .filter_map(|r| self.line_of(r, cx))
            .collect()
    }

    /// The selected text, as copied.
    #[cfg(test)]
    pub fn selected_text_for_test(&self, cx: &App) -> Option<String> {
        self.selected_text(false, cx)
    }

    /// Changes the selection on user input, and tells the crawler.
    fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if selection != self.selection {
            self.selection = selection;
            cx.notify();
        }
        if let Some(line) = self.line_of(self.cursor, cx) {
            cx.emit(LogViewEvent::LineSelected(line));
        }
    }

    /// Where the selection is, for the status line (klogg issue #260):
    /// "Line 12, column 5" after a click, "Line 12, column 5, 8 selected"
    /// for part of a line, "20 lines selected" for whole lines.
    pub fn position_status(&self, cx: &App) -> Option<String> {
        let log = self.log.as_ref()?;
        let number = |row: usize| self.line_of(row, cx).map(|l| l + 1);
        Some(match self.selection {
            Selection::None => return None,
            Selection::Line(row) => {
                let line = number(row)?;
                match self.clicked.filter(|c| c.line == row) {
                    Some(c) => tr!(
                        "Line {line}, column {column}",
                        line = line,
                        column = c.col + 1
                    )
                    .to_string(),
                    None => tr!("Line {line}", line = line).to_string(),
                }
            }
            Selection::Range { start, end, .. } => {
                tr!("{count} lines selected", count = end - start + 1).to_string()
            }
            Selection::Lines { .. } => tr!(
                "{count} lines selected",
                count = self.selection.line_count()
            )
            .to_string(),
            Selection::Block {
                top,
                bottom,
                left,
                right,
            } => tr!(
                "{lines} lines × {columns} columns selected",
                lines = bottom - top + 1,
                columns = right - left + 1
            )
            .to_string(),
            Selection::Portion {
                line: row,
                start,
                end,
            } => {
                let line = self.line_of(row, cx)?;
                // Characters, which differ from columns with tabs and wide
                // characters; columns on lines too long to decode each frame.
                let short = log
                    .index()
                    .line_span(line)
                    .is_some_and(|s| s.len() <= MAX_HIGHLIGHT_LINE);
                let (column, count) = if short {
                    let raw = log.line_text(line).unwrap_or_default();
                    let expanded = text::expand(&raw);
                    let count = text::slice_columns(&expanded, start..end + 1)
                        .chars()
                        .count();
                    // A drag past the line's end: its end, as for a click (#184).
                    (start.min(text::columns_up_to(&raw, start)), count)
                } else {
                    (start, end - start + 1)
                };
                tr!(
                    "Line {line}, column {column}, {count} selected",
                    line = line + 1,
                    column = column + 1,
                    count = count
                )
                .to_string()
            }
        })
    }

    /// Selects `row` and scrolls to it (klogg: `selectAndDisplayLine`).
    pub(crate) fn select_and_reveal(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(last) = self.row_count(cx).checked_sub(1) else {
            return;
        };
        let row = row.min(last);
        self.cursor = row;
        self.select(Selection::Line(row), cx);
        self.viewport.reveal_line(row);
        self.check_follow(cx);
        cx.notify();
    }

    /// The current line and the scroll, for [`set_position`](Self::set_position).
    pub(crate) fn position(&self, cx: &App) -> ViewPosition {
        ViewPosition {
            line: match self.selection {
                Selection::None => None,
                _ => self.line_of(self.cursor, cx),
            },
            top: self.viewport.top(),
            left: self.viewport.left(),
        }
    }

    /// Shows `position` at the next layout.
    pub(crate) fn set_position(&mut self, position: ViewPosition, cx: &mut Context<Self>) {
        self.pending_position = Some(position);
        cx.notify();
    }

    /// Selects and reveals the row of file line `line` (or the closest row
    /// before it), without emitting [`LogViewEvent`]: for syncing the views.
    pub fn show_line(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(last) = self.row_count(cx).checked_sub(1) else {
            return;
        };
        let row = self.row_of(line, cx).min(last);
        self.cursor = row;
        self.selection = Selection::Line(row);
        // Rows added since the last layout (the watch list stops following
        // at a new line, #30).
        self.viewport.set_line_count(last + 1);
        self.viewport.reveal_line(row);
        // Moved off the bottom: this view stops tailing; the file is still
        // followed (#49).
        if self.following && !self.at_bottom() {
            self.following = false;
        }
        cx.notify();
    }

    /// [`show_line`](Self::show_line), also scrolling sideways to the first
    /// match of the search pattern on the line, as quick find does (klogg
    /// issue #767; klogg only shows the line). Not with text wrap, where
    /// the whole line is visible, nor on lines too long to highlight.
    pub fn show_line_match(&mut self, line: usize, cx: &mut Context<Self>) {
        self.show_line(line, cx);
        if self.wrapping {
            return;
        }
        let (Some(log), Some(matcher)) = (&self.log, &self.search_highlight) else {
            return;
        };
        if log.line(line).is_none_or(|b| b.len() > MAX_HIGHLIGHT_LINE) {
            return;
        }
        if let Some(cols) = find::match_columns(log, matcher, line).first().cloned() {
            let row = self.cursor;
            self.reveal_cols(row, cols, cx);
        }
    }

    /// Scrolls sideways to show line columns `cols` of view row `row`: in
    /// table mode, where they are in the table (#53); not at all when they
    /// are in a hidden column.
    fn reveal_cols(&mut self, row: usize, cols: std::ops::Range<usize>, cx: &App) {
        let cols = if self.table.is_some() {
            let Some(shown) = self
                .table_row_of(row, cx)
                .and_then(|r| r.to_table(cols).into_iter().next())
            else {
                return;
            };
            shown
        } else {
            cols
        };
        let last = cols.end.max(cols.start + 1) - 1;
        self.viewport.reveal_col(last);
        self.viewport.reveal_col(cols.start);
    }

    #[cfg(test)]
    pub fn color_labels(&self) -> &ColorLabels {
        &self.color_labels
    }

    #[cfg(test)]
    pub fn has_search_highlight(&self) -> bool {
        self.search_highlight.is_some()
    }

    pub fn set_search_highlight(&mut self, matcher: Option<Arc<Matcher>>, cx: &mut Context<Self>) {
        self.search_highlight = matcher;
        cx.notify();
    }

    pub fn set_search_limits(&mut self, limits: std::ops::Range<usize>, cx: &mut Context<Self>) {
        self.search_limits = limits;
        cx.notify();
    }

    /// Save to file / Save selected to file (klogg: `saveToFile`,
    /// `saveSelectedToFile`): the view's lines (in the filtered view, its
    /// rows) go to a file chosen in a dialog, written on a worker thread.
    pub(crate) fn save_to_file(
        &mut self,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(log), Some(lines)) = (self.log.clone(), self.lines_to_save(selected, cx)) else {
            return;
        };
        let source = log.path().to_path_buf();
        let dir = source.parent().map(Path::to_path_buf).unwrap_or_default();
        let stem = source
            .file_stem()
            .map_or_else(|| "log".into(), |s| s.to_string_lossy().into_owned());
        let ext = source
            .extension()
            .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
        let what = if self.filtered { "filtered" } else { "saved" };
        // HTML with the colours when the name ends in .html or .htm (#43):
        // GPUI's save dialog has no file types. The last choice is offered
        // again.
        let ext = if LAST_SAVE_HTML.load(std::sync::atomic::Ordering::Relaxed) {
            ".html".to_owned()
        } else {
            ext
        };
        let name = format!("{stem}-{what}{ext}");
        let chosen = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let html = kloggr_core::html_export::is_html(&path);
            LAST_SAVE_HTML.store(html, std::sync::atomic::Ordering::Relaxed);
            this.update_in(cx, |v, window, cx| {
                let html = html.then(|| v.html_coloring(cx));
                v.start_save_as(log, path, lines, false, html, window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// The lines Save to file writes: the view's, or the selected ones.
    /// Open selection in new tab (issue #69; klogg issue #778): the
    /// selected lines are written to a temporary file, streamed from the
    /// file like Save selected to file, and opened in a new tab when done.
    /// Its name says where the lines came from: `app lines 12-40.log`, or
    /// `app 9 filtered lines.log` from the filtered view.
    fn open_selection_in_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(log), Some(lines)) = (self.log.clone(), self.lines_to_save(true, cx)) else {
            return;
        };
        let source = log.path();
        let stem = source
            .file_stem()
            .map_or_else(|| "log".into(), |s| s.to_string_lossy().into_owned());
        let ext = source
            .extension()
            .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
        let name = match &lines {
            SaveLines::Range(r) if r.len() == 1 => format!("{stem} line {}", r.start + 1),
            SaveLines::Range(r) => format!("{stem} lines {}-{}", r.start + 1, r.end),
            SaveLines::Rows(_, r) if !self.filtered => format!("{stem} {} lines", r.len()),
            SaveLines::Rows(_, r) => format!("{stem} {} filtered lines", r.len()),
            SaveLines::Shown(_, r) => format!("{stem} {} lines", r.len()),
            SaveLines::Mapped(..) if self.filtered => {
                format!("{stem} {} filtered lines", lines.rows())
            }
            SaveLines::Mapped(..) => format!("{stem} {} lines", lines.rows()),
        };
        match crate::workspace::Workspace::temp_named("selection", &name, &ext) {
            Ok(path) => self.start_save(log, path, lines, true, window, cx),
            Err(e) => {
                let message = tr!("Cannot open the selection: {error}", error = e);
                window.open_alert_dialog(cx, move |alert, _, _| {
                    alert
                        .title(tr!("Open selection in new tab"))
                        .description(message.clone())
                });
            }
        }
    }

    fn lines_to_save(&self, selected: bool, cx: &App) -> Option<SaveLines> {
        let rows = if selected {
            let r = self.selection.lines()?;
            *r.start()..r.end() + 1
        } else {
            0..self.row_count(cx)
        };
        // Several ranges (#52), or a table's sorted rows: resolved on the
        // worker, saved in the file's order.
        let several = selected && matches!(self.selection, Selection::Lines { .. });
        let sorted =
            !self.filtered && matches!(self.order, Some(crate::table::RowOrder::Sorted(_)));
        let reversed =
            !self.filtered && matches!(self.order, Some(crate::table::RowOrder::Reversed(_)));
        if several || sorted || (reversed && selected) {
            let ranges = match rows.end.checked_sub(1) {
                _ if several => self.selection.ranges(),
                Some(last) if !rows.is_empty() => std::iter::once(rows.start..=last).collect(),
                _ => Vec::new(),
            };
            return Some(SaveLines::Mapped(Box::new(self.row_map(cx)?), ranges));
        }
        // Newest first's rows are the file's, backwards: the same lines.
        Some(match (&self.filter, &self.hidden) {
            (Some(filter), _) if self.filtered => {
                SaveLines::Rows(filter.read(cx).rows().clone(), rows)
            }
            (_, Some(h)) => SaveLines::Shown(h.clone(), rows),
            _ => SaveLines::Range(rows),
        })
    }

    fn start_save(
        &mut self,
        log: Arc<LogFile>,
        path: PathBuf,
        lines: SaveLines,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_save_as(log, path, lines, open, None, window, cx);
    }

    /// The colours an HTML export uses (#43): the view's highlighters,
    /// color labels, ANSI colours, line colours and theme.
    pub(crate) fn html_coloring(&self, cx: &App) -> kloggr_core::html_export::Coloring {
        let rgb = |c: Hsla| {
            let c = c.to_rgb();
            let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
            Color {
                r: byte(c.r),
                g: byte(c.g),
                b: byte(c.b),
                a: byte(c.a),
            }
        };
        let colors = Preferences::view_colors(cx);
        kloggr_core::html_export::Coloring {
            highlighters: Highlighters::for_file(
                self.log.as_deref().map(LogFile::path),
                self.highlighter_sets.as_deref(),
                cx,
            ),
            labels: self.labels_compiled.clone(),
            ansi: (Preferences::get(cx).view.ansi == AnsiMode::Colors)
                .then(|| cx.theme().mode.is_dark()),
            color_lines: self.color_lines.clone(),
            line_styles: Highlighters::color_line_styles(cx)
                .iter()
                .map(|s| s.colors())
                .collect(),
            page: Colors {
                fore: Some(rgb(colors.text)),
                back: Some(rgb(colors.background)),
            },
        }
    }

    /// Writes `lines` to `path`: as they are in the file, or with `html`
    /// as an HTML page with those colours (#43).
    #[allow(clippy::too_many_arguments)]
    fn start_save_as(
        &mut self,
        log: Arc<LogFile>,
        path: PathBuf,
        lines: SaveLines,
        open: bool,
        html: Option<kloggr_core::html_export::Coloring>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The file is mapped: writing over it would pull it from under the
        // views.
        let same = |a: &Path, b: &Path| {
            a == b || std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
        };
        if path.exists() && same(&path, log.path()) {
            window.open_alert_dialog(cx, |alert, _, _| {
                alert
                    .title(tr!("Save to file"))
                    .description(tr!("The open file can't be saved over itself."))
            });
            return;
        }
        self.cancel_save();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.save_cancel = Some(cancel.clone());
        enum SaveEvent {
            Progress(u8),
            Done(std::io::Result<()>),
        }
        let (tx, rx) = async_channel::unbounded();
        let target = path.clone();
        crate::background::spawn_blocking(
            "kloggr-save",
            move || {
                let progress = |p| {
                    tx.send_blocking(SaveEvent::Progress(p)).ok();
                };
                let title = log
                    .path()
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let write = |lines: &mut dyn Iterator<Item = usize>, count: usize| match &html {
                    Some(coloring) => kloggr_core::html_export::write_html(
                        &log, &target, lines, count, coloring, &title, &cancel, progress,
                    ),
                    None => log.save_lines(&target, lines, count, &cancel, progress),
                };
                let result = match lines {
                    SaveLines::Range(r) => {
                        let count = r.len();
                        write(&mut r.into_iter(), count)
                    }
                    SaveLines::Rows(set, r) => {
                        let count = r.len();
                        write(&mut set.iter().skip(r.start).take(count), count)
                    }
                    SaveLines::Shown(hidden, r) => {
                        // Lines past the hidden set's count are shown.
                        let first = if r.start < hidden.row_count() {
                            hidden.line_at(r.start).unwrap_or(hidden.line_count())
                        } else {
                            hidden.line_count() + r.start - hidden.row_count()
                        };
                        let count = r.len();
                        let lines = (first..).filter(|&l| !hidden.is_hidden(l)).take(count);
                        log.save_lines(&target, lines, count, &cancel, progress)
                    }
                    SaveLines::Mapped(map, ranges) => {
                        let set = map.lines(ranges);
                        let count = set.len();
                        write(&mut set.iter(), count)
                    }
                };
                tx.send_blocking(SaveEvent::Done(result)).ok();
            },
            cx,
        );
        cx.emit(LogViewEvent::Saving(Some(0)));
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let alive = this.update_in(cx, |v, window, cx| match event {
                    SaveEvent::Progress(p) => cx.emit(LogViewEvent::Saving(Some(p))),
                    SaveEvent::Done(result) => {
                        v.save_cancel = None;
                        cx.emit(LogViewEvent::Saving(None));
                        if result.is_ok() && open {
                            cx.emit(LogViewEvent::OpenFile(path.clone()));
                        }
                        if let Err(e) = result
                            && e.kind() != std::io::ErrorKind::Interrupted
                        {
                            let message = tr!(
                                "Cannot save {file}: {error}",
                                file = path.display(),
                                error = e
                            );
                            window.open_alert_dialog(cx, move |alert, _, _| {
                                alert
                                    .title(tr!("Save to file"))
                                    .description(message.clone())
                            });
                        }
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Stops a running Save to file; the target file is left as it was.
    pub fn cancel_save(&mut self) {
        if let Some(cancel) = self.save_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(cancel) = self.copy_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The selected view rows, as ranges in the view's order (a block
    /// selection's lines, #52, or one range); `None` when nothing is
    /// selected.
    pub(crate) fn selected_row_ranges(&self) -> Option<Vec<std::ops::RangeInclusive<usize>>> {
        match &self.selection {
            Selection::None => None,
            s => Some(s.ranges()),
        }
    }

    /// The rows' order (#53): the view's, shared.
    pub(crate) fn order(&self) -> Option<&crate::table::RowOrder> {
        self.order.as_ref()
    }

    /// The main view's hidden lines, shared.
    pub(crate) fn hidden_lines(&self) -> Option<Arc<HiddenLines>> {
        self.hidden.clone()
    }

    /// Table mode's export (#53): `export` written on a worker thread, with
    /// the progress in the status line and Stop, as Save to file.
    pub(crate) fn start_table_export(
        &mut self,
        export: crate::table_export::Export,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::table_export::Target;
        if let Target::File(path, _) = &export.target {
            let same = |a: &Path, b: &Path| {
                a == b || std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
            };
            if path.exists() && same(path, export.log.path()) {
                window.open_alert_dialog(cx, |alert, _, _| {
                    alert
                        .title(tr!("Export Table"))
                        .description(tr!("The open file can't be saved over itself."))
                });
                return;
            }
        }
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let copying = matches!(export.target, Target::Clipboard);
        // A copy and a save can run side by side; a new one of the same
        // kind replaces the old.
        let slot = if copying {
            &mut self.copy_cancel
        } else {
            &mut self.save_cancel
        };
        if let Some(old) = slot.replace(cancel.clone()) {
            old.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let progress_event = move |p: Option<u8>| {
            if copying {
                LogViewEvent::Copying(p)
            } else {
                LogViewEvent::Saving(p)
            }
        };
        enum Event {
            Progress(u8),
            Done(std::io::Result<Option<String>>),
        }
        let (tx, rx) = async_channel::unbounded();
        let target = export.target.clone();
        let (ask, max) = (self.limits.ask, self.limits.max);
        let mine = cancel.clone();
        crate::background::spawn_blocking(
            "kloggr-export",
            move || {
                let progress = |p| {
                    tx.send_blocking(Event::Progress(p)).ok();
                };
                let result = export.run(max, &cancel, progress);
                tx.send_blocking(Event::Done(result)).ok();
            },
            cx,
        );
        cx.emit(progress_event(Some(0)));
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let alive = this.update_in(cx, |v, window, cx| match event {
                    Event::Progress(p) => cx.emit(progress_event(Some(p))),
                    Event::Done(result) => {
                        let slot = if copying {
                            &mut v.copy_cancel
                        } else {
                            &mut v.save_cancel
                        };
                        if slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, &mine)) {
                            *slot = None;
                        }
                        cx.emit(progress_event(None));
                        match result {
                            // Past the question's size (#217 review: from
                            // the text itself, not guessed from rows).
                            Ok(Some(text)) if text.len() as u64 > ask => {
                                ask_to_copy(text, window, cx)
                            }
                            Ok(Some(text)) => {
                                cx.write_to_clipboard(ClipboardItem::new_string(text))
                            }
                            Ok(None) => {}
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                            Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge => too_large(
                                max + 1,
                                max,
                                msg!("The table is over {max}, the most that can be copied."),
                                window,
                                cx,
                            ),
                            Err(e) => {
                                let message = match &target {
                                    Target::File(path, _) => tr!(
                                        "Cannot save {file}: {error}",
                                        file = path.display(),
                                        error = e
                                    ),
                                    Target::Clipboard => {
                                        tr!("Cannot copy the table: {error}", error = e)
                                    }
                                };
                                window.open_alert_dialog(cx, move |alert, _, _| {
                                    alert
                                        .title(tr!("Export Table"))
                                        .description(message.clone())
                                });
                            }
                        }
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// The file line of the selection's first or last line, for Set search
    /// start / end and Open in Editor (klogg: `selection_.selectedLine()`;
    /// nothing selected means the start or end of the file).
    pub fn selected_line(&self, last: bool, cx: &App) -> Option<usize> {
        let row = match self.selection {
            Selection::None => return None,
            Selection::Line(row) => row,
            Selection::Range { start, end, .. } => {
                if last {
                    end
                } else {
                    start
                }
            }
            Selection::Portion { line, .. } => line,
            Selection::Lines { .. } | Selection::Block { .. } => {
                let rows = self.selection.lines()?;
                if last { *rows.end() } else { *rows.start() }
            }
        };
        self.line_of(row, cx)
    }

    pub fn freeze(&self) -> FrozenView {
        self.freeze
    }

    /// Freezes the first `freeze.column` columns, if enabled (klogg:
    /// `setFrozenColumns`).
    pub fn set_freeze(&mut self, freeze: FrozenView, cx: &mut Context<Self>) {
        self.freeze = freeze;
        self.viewport
            .set_freeze(if freeze.enabled { freeze.column } else { 0 });
        cx.notify();
    }

    /// Table mode (#53): draws the rows as a table of `table`'s columns;
    /// `None` draws lines again.
    pub fn set_table(&mut self, table: Option<TableState>, cx: &mut Context<Self>) {
        let mut table = table;
        let same = match (&self.table, table.as_mut()) {
            (None, None) => return,
            (Some(old), Some(new)) => {
                new.keep_grown(old);
                old.format().id == new.format().id
            }
            _ => false,
        };
        let was = self.table.is_some();
        self.table = table;
        self.splits_seen.borrow_mut().1.clear();
        self.header_cols.clear();
        if was && self.table.is_none() {
            // The frozen columns of lines again.
            self.set_freeze(self.freeze, cx);
        }
        // Another format, or lines again: columns differ, so scroll back to
        // the start. The same format keeps its place.
        if !same {
            self.viewport.set_left(0);
        }
        self.viewport.reset_max_cols_keeping_left();
        cx.notify();
    }

    pub fn table(&self) -> Option<&TableState> {
        self.table.as_ref()
    }

    /// A character's width as drawn.
    #[cfg(test)]
    pub fn char_width_for_test(&self) -> Pixels {
        self.layout.map_or(px(0.), |l| l.char_width)
    }

    /// The header's columns as drawn: (field, left, right), and the
    /// header's middle y.
    #[cfg(test)]
    /// The middle of view row `row` on screen (from the top shown).
    #[cfg(test)]
    pub fn row_y_for_test(&self, row: usize) -> Pixels {
        let l = self.layout.unwrap();
        l.text.top() + l.line_height * (row as f32 + 0.5)
    }

    #[cfg(test)]
    pub fn header_for_test(&self) -> (Vec<(usize, Pixels, Pixels)>, Pixels) {
        let cols = self
            .header_cols
            .iter()
            .map(|c| (c.field, c.left, c.right))
            .collect();
        let y = self
            .layout
            .and_then(|l| l.header)
            .map_or(px(0.), |h| h.center().y);
        (cols, y)
    }

    #[cfg(test)]
    pub fn header_menus_for_test(&self) -> usize {
        self.header_menus
    }

    #[cfg(test)]
    pub fn set_left_for_test(&mut self, left: usize) {
        self.viewport.grow_max_cols(left + 1000);
        self.viewport.set_left(left);
    }

    /// Changes the table's columns (the Table Columns dialog).
    pub fn update_table(&mut self, f: impl FnOnce(&mut TableState), cx: &mut Context<Self>) {
        if let Some(t) = self.table.as_mut() {
            f(t);
            self.viewport.reset_max_cols_keeping_left();
            cx.notify();
        }
    }

    /// Table mode, folded: the stack trace lines, for the rows' "+N
    /// lines" (#53).
    pub fn set_folded(&mut self, folded: Option<Arc<LineSet>>, cx: &mut Context<Self>) {
        self.folded = folded;
        cx.notify();
    }

    /// Table mode: the sort, filters and fold to show (#53).
    pub fn set_table_marks(&mut self, marks: TableMarks, cx: &mut Context<Self>) {
        if self.marks != marks {
            self.marks = marks;
            cx.notify();
        }
    }

    /// Table mode: the texts of the filter boxes, by parser column (a
    /// session, another format, Clear Filters).
    pub fn set_filter_texts(&mut self, texts: Vec<(usize, String)>, cx: &mut Context<Self>) {
        self.filter_texts = Some(texts);
        cx.notify();
    }

    #[cfg(test)]
    pub fn table_marks(&self) -> &TableMarks {
        &self.marks
    }

    /// The filter boxes' texts waiting to be put in (the next frame).
    #[cfg(test)]
    pub fn pending_filter_texts(&self) -> Option<&[(usize, String)]> {
        self.filter_texts.as_deref()
    }

    /// Table mode: the text in parser column `column`'s filter box.
    pub fn filter_text(&self, column: usize, cx: &App) -> String {
        self.filter_inputs
            .iter()
            .find(|(k, _)| *k == column)
            .map(|(_, i)| i.read(cx).value().to_string())
            .unwrap_or_default()
    }

    /// Table mode's filter row: a box under each column shown.
    fn render_filter_row(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        use gpui_component::Sizable as _;
        use gpui_component::input::{Input, InputEvent, InputState};
        let columns = self.table.as_ref().map(|t| t.parser().columns().len());
        let Some(columns) = columns.filter(|_| self.marks.filter_row) else {
            self.filter_inputs.clear();
            self._filter_subs.clear();
            return None;
        };
        // A box per parser column, made when the format changes.
        if self.filter_inputs.len() != columns {
            self.filter_inputs.clear();
            self._filter_subs.clear();
            for k in 0..columns {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Filter")));
                let generation = Rc::new(Cell::new(0u64));
                self._filter_subs.push(cx.subscribe_in(
                    &input,
                    window,
                    move |v, _, event: &InputEvent, _, cx| match event {
                        // Applied after a short pause in the typing.
                        InputEvent::Change => {
                            let g = generation.get() + 1;
                            generation.set(g);
                            let generation = generation.clone();
                            cx.spawn(async move |v, cx| {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(300))
                                    .await;
                                if generation.get() == g {
                                    v.update(cx, |_, cx| {
                                        cx.emit(LogViewEvent::Table(TableRequest::Filter(k)))
                                    })
                                    .ok();
                                }
                            })
                            .detach();
                        }
                        InputEvent::PressEnter { .. } => {
                            generation.set(generation.get() + 1);
                            cx.emit(LogViewEvent::Table(TableRequest::Filter(k)));
                        }
                        _ => {
                            let _ = v;
                        }
                    },
                ));
                self.filter_inputs.push((k, input));
            }
        }
        if let Some(texts) = self.filter_texts.take() {
            for (k, input) in &self.filter_inputs {
                let text = texts
                    .iter()
                    .find(|(c, _)| c == k)
                    .map_or("", |(_, t)| t.as_str());
                if input.read(cx).value() != text {
                    let text = text.to_owned();
                    input.update(cx, |i, cx| i.set_value(text, window, cx));
                }
            }
        }
        let (header, line_height) = self.header_origin?;
        let origin = self.root_origin.get();
        let top = header.y - origin.y + line_height;
        let errors = self.marks.errors.clone();
        let theme = cx.theme();
        let danger = theme.danger;
        let mut boxes = Vec::new();
        let mut focused_box = None;
        for c in &self.header_cols {
            let Some((_, input)) = self.filter_inputs.iter().find(|(k, _)| *k == c.field) else {
                continue;
            };
            let left = c.left - origin.x;
            // A narrow column's box grows while typed in (#216 review: "ERROR|WARN"
            // in the level column), over its neighbours.
            let focused = input.read(cx).focus_handle(cx).is_focused(window);
            let width =
                (c.right - c.left - px(2.)).max(if focused { FILTER_BOX_FOCUSED } else { px(24.) });
            let error = errors
                .iter()
                .find(|(k, _)| *k == c.field)
                .map(|e| e.1.clone());
            let field = c.field;
            let element = div()
                .id(("table-filter", field))
                .debug_selector(move || format!("table-filter-{field}"))
                .absolute()
                .left(left)
                .top(px(2.))
                .w(width)
                .child(
                    Input::new(input)
                        .small()
                        .px(px(4.))
                        .when_some(error.clone(), |i, _| {
                            i.focus_bordered(false).border_color(danger)
                        }),
                )
                .when_some(error, |d, e| {
                    d.tooltip(move |window, cx| {
                        gpui_component::tooltip::Tooltip::new(e.clone()).build(window, cx)
                    })
                });
            if focused {
                focused_box = Some(element);
            } else {
                boxes.push(element);
            }
        }
        // Drawn last: on top.
        boxes.extend(focused_box);
        Some(
            div()
                .id("table-filter-row")
                .debug_selector(|| "table-filter-row".into())
                .absolute()
                .left_0()
                .right_0()
                .top(top)
                .h(FILTER_ROW)
                .occlude()
                .bg(theme.background)
                .border_b_1()
                .border_color(theme.border)
                .children(boxes)
                .into_any_element(),
        )
    }

    /// The column layout to keep for the table's format.
    pub fn table_layout(&self) -> Option<kloggr_core::format::Layout> {
        self.table.as_ref().map(TableState::layout)
    }

    /// Table mode (#53): view row `row` as a table row.
    fn table_row_of(&self, row: usize, cx: &App) -> Option<table_rows::TableRow> {
        let t = self.table.as_ref()?;
        let log = self.log.as_ref()?;
        let bytes = self.line_of(row, cx).and_then(|l| log.text_line(l))?;
        Some(t.row_once(log, &bytes))
    }

    /// The header column at `x`, and whether `x` is on its right edge.
    fn header_col_at(&self, x: Pixels) -> Option<(HeaderCol, bool)> {
        if let Some(c) = self
            .header_cols
            .iter()
            .find(|c| !c.last && (x - c.right).abs() <= HEADER_EDGE_GRAB)
        {
            return Some((*c, true));
        }
        self.header_cols
            .iter()
            .find(|c| x >= c.left && (x < c.right || c.last))
            .map(|c| (*c, false))
    }

    /// Where a header column dropped at `x` goes: the x of the edge it
    /// would be drawn at, and the column it goes before (`None`: the end).
    fn header_drop(&self, x: Pixels) -> Option<(Pixels, Option<usize>)> {
        let cols = &self.header_cols;
        let i = cols
            .iter()
            .position(|c| x < c.right || c.last)
            .unwrap_or(cols.len().checked_sub(1)?);
        let c = cols[i];
        if x < (c.left + c.right) / 2. || c.last && x < c.left + (c.right - c.left).min(px(80.)) {
            Some((c.left, Some(c.field)))
        } else {
            Some((c.right, cols.get(i + 1).map(|n| n.field)))
        }
    }

    /// A press on the table header: on a column's edge it resizes the
    /// column, elsewhere a drag moves it.
    fn header_mouse_down(&mut self, at: Point<Pixels>, click_count: usize, cx: &mut Context<Self>) {
        let Some((col, edge)) = self.header_col_at(at.x) else {
            return;
        };
        if edge && click_count == 2 {
            // Double-click on an edge: fit the column to its values.
            self.header_op(col.field, false, cx);
        } else if edge {
            let width0 = self.table.as_ref().map_or(0, |t| t.width(col.field));
            self.grab = Some(MouseGrab::HeaderResize {
                field: col.field,
                x0: at.x,
                width0,
            });
        } else {
            self.grab = Some(MouseGrab::HeaderMove {
                field: col.field,
                x0: at.x,
                at: at.x,
            });
        }
    }

    /// The header menu's "Hide column", "Fit width".
    fn header_op(&mut self, field: usize, hide: bool, cx: &mut Context<Self>) {
        let log = self.log.clone();
        let Some(t) = self.table.as_mut() else { return };
        let changed = if hide {
            t.set_hidden(field, true)
        } else if let Some(log) = log {
            t.fit(field, &log);
            true
        } else {
            false
        };
        if changed {
            self.viewport.reset_max_cols_keeping_left();
            cx.emit(LogViewEvent::TableChanged);
            cx.notify();
        }
    }

    /// Context menu "Freeze columns".
    fn toggle_freeze(&mut self, cx: &mut Context<Self>) {
        let freeze = FrozenView {
            enabled: !self.freeze.enabled,
            ..self.freeze
        };
        self.set_freeze(freeze, cx);
        cx.emit(LogViewEvent::FreezeChanged(freeze));
    }

    pub fn set_color_labels(
        &mut self,
        labels: ColorLabels,
        compiled: Arc<CompiledSet>,
        cx: &mut Context<Self>,
    ) {
        self.color_labels = labels;
        self.labels_compiled = compiled;
        cx.notify();
    }

    /// The text a color label applies to (klogg: enabled for a portion or a
    /// single selected line): the selected part, or the whole line.
    pub fn label_text(&self, cx: &App) -> Option<String> {
        match (&self.selection, self.selection.lines()) {
            (Selection::Portion { .. }, _) => self.selected_text(false, cx),
            (_, Some(rows)) if rows.start() == rows.end() => self.selected_text(false, cx),
            _ => None,
        }
    }

    /// Emits a color label change for the selected text, if a label can
    /// apply to the selection.
    /// Uses the file's own choice of highlighter sets (#39).
    pub fn set_highlighter_sets(&mut self, chosen: Option<Arc<[String]>>, cx: &mut Context<Self>) {
        self.highlighter_sets = chosen;
        cx.notify();
    }

    /// The tab's Color Lines (#42).
    pub fn set_color_lines(&mut self, lines: Arc<ColorLines>, cx: &mut Context<Self>) {
        self.color_lines = lines;
        cx.notify();
    }

    #[cfg(test)]
    pub fn highlighter_sets_for_test(&self) -> Option<Vec<String>> {
        self.highlighter_sets.as_deref().map(<[String]>::to_vec)
    }

    #[cfg(test)]
    pub fn color_lines(&self) -> &ColorLines {
        &self.color_lines
    }

    /// The file lines of the selection: every selected line, or the line of
    /// a selected portion.
    fn selected_file_lines(&self, cx: &App) -> Vec<usize> {
        self.selection
            .ranges()
            .into_iter()
            .flatten()
            .filter_map(|row| self.line_of(row, cx))
            .collect()
    }

    /// Emits a Color Lines change for the selected lines (#42), at most
    /// [`MAX_COLOR_LINES`] of them.
    fn color_lines_op(&mut self, op: LineOp, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.selection.line_count();
        if op != LineOp::ClearAll && count > MAX_COLOR_LINES {
            let text = tr!(
                "At most {max} lines can be colored at once.",
                max = MAX_COLOR_LINES
            );
            window.open_alert_dialog(cx, move |alert, _, _| {
                alert
                    .title(tr!("Selection too large"))
                    .description(text.clone())
            });
            return;
        }
        let lines = match op {
            LineOp::ClearAll => Vec::new(),
            _ => self.selected_file_lines(cx),
        };
        if lines.is_empty() && op != LineOp::ClearAll {
            return;
        }
        cx.emit(LogViewEvent::ColorLines(op, lines));
    }

    fn color_label(&mut self, op: LabelOp, cx: &mut Context<Self>) {
        let text = match op {
            LabelOp::ClearAll => String::new(),
            _ => match self.label_text(cx) {
                Some(text) if !text.is_empty() => text,
                _ => return,
            },
        };
        cx.emit(LogViewEvent::ColorLabel(op, text));
    }

    /// klogg: `sendSelectionToScratchpad`, `replaceScratchpadWithSelection`.
    fn send_to_scratchpad(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Its text editor holds and lays out all of it.
        let bytes = self.selection_bytes(cx);
        if bytes > self.limits.scratchpad {
            too_large(
                bytes,
                self.limits.scratchpad,
                msg!("The selection is {size}. At most {max} can be sent to the scratchpad."),
                window,
                cx,
            );
            return;
        }
        let Some(text) = self.selected_text(false, cx).filter(|t| !t.is_empty()) else {
            return;
        };
        crate::scratchpad::show(cx, move |pad, window, cx| {
            if replace {
                pad.replace_data(&text, window, cx)
            } else {
                pad.add_data(&text, window, cx)
            }
        });
    }

    fn search_op(&mut self, op: SearchOp, cx: &mut Context<Self>) {
        if let Some(text) = self.label_text(cx).filter(|t| !t.is_empty()) {
            cx.emit(LogViewEvent::Search(op, text));
        }
    }

    pub fn set_quick_find(&mut self, matcher: Option<Arc<Matcher>>, cx: &mut Context<Self>) {
        self.quick_find = matcher;
        cx.notify();
    }

    /// Where a quick find starts, as a row and display column (klogg:
    /// `Selection::getNextPosition`, `getPreviousPosition`): after the
    /// selection going forward, at its start going backward. Without a
    /// selection, from the top of the screen.
    pub fn find_origin(&self, direction: Direction) -> Position {
        let at = |line, col| Position { line, col };
        let forward = direction == Direction::Forward;
        match (&self.selection, self.selection.lines()) {
            (Selection::Portion { line, start, end }, _) => {
                if forward {
                    at(*line, end + 1)
                } else {
                    at(*line, *start)
                }
            }
            (_, Some(rows)) if forward => at(rows.end() + 1, 0),
            (_, Some(rows)) => at(*rows.start(), 0),
            (_, None) => at(self.viewport.first_line(), 0),
        }
    }

    /// Selects a quick-find occurrence and scrolls to it.
    pub fn show_found(&mut self, found: &Found, cx: &mut Context<Self>) {
        self.cursor = found.row;
        let last = found.cols.end.max(found.cols.start + 1) - 1;
        self.select(Selection::portion(found.row, found.cols.start, last), cx);
        self.viewport.reveal_line(found.row);
        self.reveal_cols(found.row, found.cols.clone(), cx);
        self.check_follow(cx);
        cx.notify();
    }

    /// The selected part of a line, for "find selection" (`*`, `/`).
    pub fn selected_portion(&self, cx: &App) -> Option<String> {
        match self.selection {
            Selection::Portion { .. } => self.selected_text(false, cx),
            _ => None,
        }
    }

    /// Toggles marks on the selected lines (klogg: `markSelected`, `m`).
    fn mark_selection(&mut self, cx: &mut Context<Self>) {
        let (Some(filter), Some(log)) = (self.filter.clone(), &self.log) else {
            return;
        };
        let line_count = log.line_count();
        let lines = self.selected_file_lines(cx);
        if lines.is_empty() {
            return;
        }
        filter.update(cx, |f, cx| {
            f.toggle_marks(lines, line_count);
            cx.notify();
        });
    }

    fn toggle_mark(&mut self, line: usize, cx: &mut Context<Self>) {
        let (Some(filter), Some(log)) = (self.filter.clone(), &self.log) else {
            return;
        };
        let line_count = log.line_count();
        filter.update(cx, |f, cx| {
            f.toggle_marks([line], line_count);
            cx.notify();
        });
    }

    /// Jumps to the next or previous mark (klogg: `]` and `[`).
    fn jump_to_mark(&mut self, next: bool, cx: &mut Context<Self>) {
        let Some(filter) = self.filter.clone() else {
            return;
        };
        // A table's order (#216 review): the next and previous marked rows
        // as shown; marks whose rows aren't shown (past the top N, filtered
        // out, folded) are skipped.
        if self.order.is_some() && !self.filtered {
            let marks: Vec<usize> = filter.read(cx).marks().iter().collect();
            let cursor = self.cursor;
            let mut best: Option<usize> = None;
            for line in marks {
                let row = self.row_of(line, cx);
                if self.line_of(row, cx) != Some(line) {
                    continue;
                }
                let better = if next {
                    row > cursor && best.is_none_or(|b| row < b)
                } else {
                    row < cursor && best.is_none_or(|b| row > b)
                };
                if better {
                    best = Some(row);
                }
            }
            if let Some(row) = best {
                self.select_and_reveal(row, cx);
            }
            return;
        }
        let current = self.line_of(self.cursor, cx).unwrap_or(0);
        let target = {
            let f = filter.read(cx);
            if next {
                f.next_mark(current)
            } else {
                f.prev_mark(current)
            }
        };
        if let Some(line) = target {
            let row = self.row_of(line, cx);
            self.select_and_reveal(row, cx);
        }
    }

    /// Moves the selection one line, or as many as the digits typed before
    /// (klogg: `moveSelectionUp`, `moveSelectionDown`).
    fn move_selection(&mut self, up: bool, cx: &mut Context<Self>) {
        let count = self.take_number().unwrap_or(1).max(1);
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        let line = match self.selection.lines() {
            None => self.viewport.first_line(),
            Some(lines) if up => lines.start().saturating_sub(count),
            Some(lines) => lines.end().saturating_add(count),
        };
        self.select_and_reveal(line, cx);
    }

    /// PageUp / PageDown: scrolls a page and moves the selected line by a
    /// page with it, as editors and `less` do, so the next arrow key goes on
    /// from there (klogg issue #440; klogg only scrolls). Without a
    /// selection it only scrolls.
    fn page(&mut self, up: bool, cx: &mut Context<Self>) {
        let page = self.viewport.page();
        self.viewport.scroll_lines(if up { -page } else { page });
        if let Some(lines) = self.selection.lines() {
            let page = page as usize;
            let row = if up {
                lines.start().saturating_sub(page)
            } else {
                lines.end().saturating_add(page)
            };
            self.select_and_reveal(row, cx);
        } else {
            self.check_follow(cx);
            cx.notify();
        }
    }

    fn take_number(&mut self) -> Option<u64> {
        self.digits.take(std::time::Instant::now())
    }

    /// A digit key: adds it to the number being typed, or, for a lone `0`,
    /// scrolls to the start of the line (klogg: `keyPressEvent`).
    /// Escape while a header column is dragged puts it back (#53).
    fn on_capture_key_down(&mut self, event: &gpui::KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape"
            && matches!(self.grab, Some(MouseGrab::HeaderMove { .. }))
        {
            self.grab = None;
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &gpui::KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let mut chars = keystroke.key.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return;
        };
        if keystroke.modifiers.modified() || !c.is_ascii_digit() {
            return;
        }
        let now = std::time::Instant::now();
        if self.digits.add(c, now) {
            cx.stop_propagation();
        } else if c == '0' {
            self.viewport.set_left(0);
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// `[number] g`: selects file line `number` (1-based), or the first
    /// line without a number (klogg: `LogViewJumpToLineNumber`). In the
    /// filtered view, the row of that line or of the closest one before it.
    fn jump_to_line_number(&mut self, cx: &mut Context<Self>) {
        let number = self.take_number().unwrap_or(0);
        let line = usize::try_from(number.saturating_sub(1)).unwrap_or(usize::MAX);
        let row = self.row_of(line, cx);
        self.select_and_reveal(row, cx);
    }

    fn extend_selection(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(last) = self.row_count(cx).checked_sub(1) else {
            return;
        };
        let line = if up {
            self.cursor.saturating_sub(1)
        } else {
            (self.cursor + 1).min(last)
        };
        self.cursor = line;
        self.select(self.selection.extended_to(line), cx);
        self.viewport.reveal_line(line);
        self.check_follow(cx);
        cx.notify();
    }

    fn selected_text(&self, line_numbers: bool, cx: &App) -> Option<String> {
        self.text_of(&self.selection, line_numbers, cx)
    }

    fn text_of(&self, selection: &Selection, line_numbers: bool, cx: &App) -> Option<String> {
        let log = self.log.as_ref()?;
        if selection.is_empty() {
            return None;
        }
        Some(if self.mapped() {
            selection.text_mapped(log, line_numbers, |r| self.line_of(r, cx))
        } else {
            selection.text(log, line_numbers)
        })
    }

    /// About the size of the selected text, from the line index. Counts up
    /// to just past [`CopyLimits::max`] in the filtered view.
    fn selection_bytes(&self, cx: &App) -> u64 {
        self.bytes_of(&self.selection, cx)
    }

    fn bytes_of(&self, selection: &Selection, cx: &App) -> u64 {
        let Some(log) = &self.log else { return 0 };
        if self.filtered {
            selection.byte_len_mapped(log, |r| self.line_of(r, cx), self.limits.max)
        } else {
            selection.byte_len(log)
        }
    }

    /// Selects every row (klogg: `selectAll`).
    pub(crate) fn select_all(&mut self, cx: &mut Context<Self>) {
        if let Some(last) = self.row_count(cx).checked_sub(1) {
            self.select(Selection::range(0, last), cx);
        }
    }

    /// How many whole lines are selected; 0 for none or part of a line.
    pub(crate) fn selected_lines(&self) -> usize {
        self.selection
            .lines()
            .map_or(0, |r| r.end() - r.start() + 1)
    }

    /// Copies every row of the view, leaving the selection as it is: the
    /// status bar's Export to clipboard (#147). Asks, and refuses, as Copy
    /// does for a big selection.
    pub(crate) fn copy_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(last) = self.row_count(cx).checked_sub(1) {
            self.copy(Selection::range(0, last), false, window, cx);
        }
    }

    pub(crate) fn copy_selection(
        &mut self,
        line_numbers: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.copy(self.selection.clone(), line_numbers, window, cx);
    }

    /// klogg copies any selection at once, on the UI thread. Here a big one
    /// asks first and is built on a worker thread; above
    /// [`CopyLimits::max`] it isn't copied (`docs/decisions.md`).
    fn copy(
        &mut self,
        selection: Selection,
        line_numbers: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bytes = self.bytes_of(&selection, cx);
        if bytes <= self.limits.ask {
            if let Some(text) = self.text_of(&selection, line_numbers, cx) {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        } else if bytes > self.limits.max {
            too_large(
                bytes,
                self.limits.max,
                msg!("The selection is {size}. At most {max} can be copied."),
                window,
                cx,
            );
        } else {
            let this = cx.entity().downgrade();
            window.open_alert_dialog(cx, move |alert, _, _| {
                let (this, selection) = (this.clone(), selection.clone());
                alert
                    .title(tr!("Copy"))
                    .description(tr!(
                        "The selection is {size}. Copy it to the clipboard?",
                        size = human_size(bytes),
                    ))
                    .platform_buttons(tr!("Copy"), Some(tr!("Cancel")))
                    .on_ok(move |_, _, cx| {
                        let selection = selection.clone();
                        this.update(cx, |v, cx| {
                            v.copy_in_background(selection, line_numbers, cx)
                        })
                        .ok();
                        true
                    })
            });
        }
    }

    /// Builds the selected text on a worker thread, then puts it on the
    /// clipboard.
    fn copy_in_background(
        &mut self,
        selection: Selection,
        line_numbers: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(log), Some(_)) = (self.log.clone(), selection.lines()) else {
            return;
        };
        // Rows are resolved on the worker (#216 review): newest first's
        // read lines to find them.
        let map = self.mapped().then(|| self.row_map(cx)).flatten();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let text =
                crate::background::run_blocking("kloggr-copy", &executor, move || match map {
                    Some(map) => selection.text_mapped(&log, line_numbers, |r| map.line_of(r)),
                    None => selection.text(&log, line_numbers),
                })
                .await;
            if let Some(text) = text {
                this.update(cx, |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text))
                })
                .ok();
            }
        })
        .detach();
    }

    /// X11/Wayland primary selection (klogg: `updateGlobalSelection`). Set
    /// on every mouse selection, so a big one is left out.
    /// Linux and FreeBSD only: other systems have no primary selection.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn update_primary(&self, cx: &mut Context<Self>) {
        if self.selection_bytes(cx) > self.limits.primary {
            return;
        }
        if let Some(text) = self.selected_text(false, cx) {
            cx.write_to_primary(ClipboardItem::new_string(text));
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    fn update_primary(&self, _: &mut Context<Self>) {}

    /// Widest of `rows`, in display columns (expanded).
    fn rows_width(&self, rows: std::ops::Range<usize>, cx: &App) -> usize {
        let Some(log) = &self.log else { return 0 };
        rows.filter_map(|r| {
            let cols = text::columns(&log.line_text(self.line_of(r, cx)?)?);
            // Table mode (#53): the row's width in the table.
            Some(match &self.table {
                Some(_) => self.table_row_of(r, cx)?.table_cols(cols),
                None => cols,
            })
        })
        .max()
        .unwrap_or(0)
    }

    fn selection_width(&self, cx: &App) -> usize {
        self.selection
            .lines()
            .map_or(0, |rows| self.rows_width(*rows.start()..rows.end() + 1, cx))
    }

    fn visible_width(&self, cx: &App) -> usize {
        self.rows_width(self.viewport.visible_lines(), cx)
    }

    /// `pos` with its column moved back to the end of its line when the
    /// click was past it, for the status line's "column" (#184): the
    /// column after the last character at most, as in a text editor.
    /// Lines longer than [`MAX_HIGHLIGHT_LINE`] bytes aren't measured: a
    /// click must not decode hundreds of MB.
    fn within_line(&self, pos: Position, cx: &App) -> Position {
        let columns = self
            .line_of(pos.line, cx)
            .zip(self.log.as_ref())
            .filter(|(line, log)| {
                log.line(*line)
                    .is_some_and(|b| b.len() <= MAX_HIGHLIGHT_LINE)
            })
            .and_then(|(line, log)| log.line_text(line))
            .map(|text| kloggr_core::text::columns_up_to(&text, pos.col));
        match columns {
            Some(n) => Position {
                col: pos.col.min(n),
                ..pos
            },
            None => pos,
        }
    }

    fn position_at(&self, at: Point<Pixels>, layout: &Layout, cx: &App) -> Option<Position> {
        let last = self.row_count(cx).checked_sub(1)?;
        if self.wrapping && !self.wrap_rows.is_empty() {
            let i = self
                .wrap_rows
                .partition_point(|(y, ..)| *y <= at.y)
                .saturating_sub(1);
            let (_, row, part) = self.wrap_rows[i];
            let cols = ((at.x - layout.text.left()) / layout.char_width).max(0.0) as usize;
            let vp = self.viewport.wrapped(part);
            let cols = self.logical_screen_col(row, &vp, cols.min(vp.cols()), cx);
            return Some(Position {
                line: row.min(last),
                col: part * self.viewport.cols() + cols,
            });
        }
        let rows = (at.y - layout.text.top()) / layout.line_height;
        let line = (self.viewport.top() + f64::from(rows)).max(0.0) as usize;
        let cols = ((at.x - layout.text.left()) / layout.char_width).max(0.0) as usize;
        let line = line.min(last);
        let cols = self.logical_screen_col(line, &self.viewport, cols, cx);
        let col = self.viewport.file_col(cols);
        // Table mode (#53): the table column's column in the line.
        let col = match self.table_row_of(line, cx) {
            Some(t) => t.to_line(col),
            None => col,
        };
        Some(Position { line, col })
    }

    /// The logical screen column of `row` drawn at screen column `visual`,
    /// which differ where right-to-left text is reordered (see
    /// [`text::VisualLine`]).
    fn logical_screen_col(&self, row: usize, vp: &Viewport, visual: usize, cx: &App) -> usize {
        let Some(log) = &self.log else {
            return visual;
        };
        let Some(bytes) = self.line_of(row, cx).and_then(|l| log.text_line(l)) else {
            return visual;
        };
        let (shown, _) = match self.table.as_ref().map(|t| t.row_once(log, &bytes)) {
            Some(t) => screen_text_by(vp, |from, n| t.window(log.encoding(), &bytes, from, n)),
            None => screen_text(log, &bytes, vp),
        };
        let frozen = vp.frozen();
        text::VisualLine::new(&shown, &[frozen][..usize::from(frozen > 0)]).logical_column(visual)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let Some(layout) = self.layout else { return };
        let at = event.position;
        // The middle button only makes blocks, on the text.
        if event.button != MouseButton::Left && !layout.text.contains(&at) {
            return;
        }
        if event.button == MouseButton::Left && layout.header.is_some_and(|h| h.contains(&at)) {
            self.header_mouse_down(at, event.click_count, cx);
        } else if layout.overview.is_some_and(|o| o.contains(&at)) {
            self.grab = Some(MouseGrab::Overview);
            self.scroll_to_overview(at, &layout, cx);
        } else if layout.vtrack.contains(&at) {
            if layout.vthumb.contains(&at) {
                self.grab = Some(MouseGrab::VThumb(at.y - layout.vthumb.top()));
            } else {
                let page = self.viewport.page();
                let up = at.y < layout.vthumb.top();
                self.viewport.scroll_lines(if up { -page } else { page });
            }
        } else if layout.htrack.contains(&at) {
            if layout.hthumb.contains(&at) {
                self.grab = Some(MouseGrab::HThumb(at.x - layout.hthumb.left()));
            } else {
                let page = self.viewport.scroll_page_cols() as isize;
                let left = at.x < layout.hthumb.left();
                self.viewport.scroll_cols(if left { -page } else { page });
            }
        } else if layout.over_separator(at) {
            self.grab = Some(MouseGrab::Separator);
        } else if layout.bullets.contains(&at) {
            // klogg marks a line clicked in the left margin.
            if let Some(line) = self
                .position_at(at, &layout, cx)
                .and_then(|pos| self.line_of(pos.line, cx))
            {
                self.toggle_mark(line, cx);
            }
        } else if let Some(pos) = self.position_at(at, &layout, cx) {
            self.cursor = pos.line;
            if event.button != MouseButton::Left || block_with_left(&event.modifiers) {
                // A block (#51) once the mouse moves; until then a plain
                // click, so a click without a drag leaves no 1×1 block.
                let (_, selection) = Drag::start(pos);
                self.dragged = false;
                self.grab = Some(MouseGrab::PendingBlock {
                    start: pos,
                    at,
                    menu: false,
                });
                self.clicked = Some(self.within_line(pos, cx));
                self.select(selection, cx);
            } else if event.modifiers.secondary() {
                // Ctrl+click (Cmd+click on macOS, where Ctrl+click is the
                // right click) adds or takes off a line (#52); with Shift,
                // the lines from the last one clicked.
                let selection = if event.modifiers.shift {
                    self.selection.extended_with(pos.line)
                } else {
                    self.selection.toggled(pos.line)
                };
                self.select(selection, cx);
                self.update_primary(cx);
            } else if event.modifiers.shift {
                self.select(self.selection.extended_to(pos.line), cx);
            } else if event.click_count == 2
                && !self.notes_mode
                && let Some(id) = self.note_at(at, cx).map(|n| n.id.clone())
            {
                // A double-click on noted text edits its note (#167); on
                // other text it selects a word.
                cx.emit(LogViewEvent::EditNote(id));
            } else if event.click_count == 2 {
                if let Some(word) = self
                    .line_of(pos.line, cx)
                    .zip(self.log.as_ref())
                    .and_then(|(line, log)| log.line_text(line))
                    .and_then(|line| text::word_at(&text::expand(&line), pos.col))
                {
                    self.select(Selection::portion(pos.line, word.start, word.end - 1), cx);
                }
                self.update_primary(cx);
            } else {
                let (drag, selection) = Drag::start(pos);
                self.dragged = false;
                self.grab = Some(MouseGrab::Text(drag));
                self.clicked = Some(self.within_line(pos, cx));
                self.select(selection, cx);
            }
        }
        self.check_follow(cx);
        cx.notify();
    }

    /// A right click on the text outside the selection selects the clicked
    /// line first, so the context menu acts on it (issue #98); inside the
    /// selection it is kept. Runs before the menu is built.
    fn on_right_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = event.position;
        window.focus(&self.focus, cx);
        let Some(layout) = self.layout else { return };
        self.header_menu = None;
        if layout.header.is_some_and(|h| h.contains(&at)) {
            self.header_menu = self.header_col_at(at.x).map(|(c, _)| c.field);
            return;
        }
        if !layout.text.contains(&at) {
            return;
        }
        let Some(pos) = self.position_at(at, &layout, cx) else {
            return;
        };
        // Shift + right button (#51): the menu waits for the button's
        // release, so that a drag can make a block instead.
        if block_with_right(&event.modifiers) {
            cx.stop_propagation();
            self.grab = Some(MouseGrab::PendingBlock {
                start: pos,
                at,
                menu: true,
            });
            return;
        }
        let inside = self.selection.is_line_selected(pos.line)
            || self
                .selection
                .portion_of(pos.line)
                .is_some_and(|cols| cols.contains(&pos.col));
        if !inside {
            self.cursor = pos.line;
            self.select(Selection::Line(pos.line), cx);
            cx.notify();
        }
    }

    /// klogg (`considerMouseHovering`): the filtered view reports the line
    /// under the mouse in its margin, for the overview bar.
    fn hover_margin(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(layout) = self.layout else { return };
        let in_margin = at.x >= layout.bullets.left()
            && at.x < layout.text.left()
            && at.y >= layout.text.top()
            && at.y < layout.text.bottom();
        // Below the last row is not over a line (`position_at` clamps).
        let past_end = !self.wrapping && {
            let rows = (at.y - layout.text.top()) / layout.line_height;
            self.viewport.top() + f64::from(rows) >= self.row_count(cx) as f64
        };
        let line = (in_margin && !past_end)
            .then(|| self.position_at(at, &layout, cx))
            .flatten()
            .and_then(|p| self.line_of(p.line, cx));
        if line != self.hovered {
            self.hovered = line;
            cx.emit(LogViewEvent::HoverLine(line));
        }
    }

    /// Main view: flashes `line` on the overview bar, or stops (klogg:
    /// `highlightLine`, `removeHighlight`). The box shrinks in a few 30 ms
    /// steps, as klogg's pixmaps do.
    pub fn flash_overview(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        self.overview_flash = line.map(|l| (l, 0));
        self._flash = line.map(|_| {
            cx.spawn(async move |this, cx| {
                for _ in 0..OVERVIEW_FLASH_STEPS {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(30))
                        .await;
                    let alive = this.update(cx, |v, cx| {
                        if let Some((_, step)) = &mut v.overview_flash {
                            *step = (*step + 1).min(OVERVIEW_FLASH_STEPS);
                        }
                        cx.notify();
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
        });
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.filtered && event.pressed_button.is_none() {
            self.hover_margin(event.position, cx);
        }
        // Outside notes mode, hovering noted text shows its note (#56).
        if event.pressed_button.is_none() {
            let tip = (!self.notes_mode)
                .then(|| self.note_at(event.position, cx))
                .flatten()
                .filter(|n| !n.text.is_empty())
                .map(|n| (n.text.clone(), event.position));
            let changed = match (&tip, &self.note_tip) {
                (Some((a, _)), Some((b, _))) => a != b,
                (None, None) => false,
                _ => true,
            };
            if changed {
                self.note_tip = tip;
                cx.notify();
            }
        }
        let (Some(layout), Some(grab)) = (self.layout, self.grab.as_mut()) else {
            return;
        };
        let button = match grab {
            MouseGrab::Text(drag) if drag.is_block() => event.pressed_button.is_some(),
            MouseGrab::PendingBlock { menu: true, .. } => {
                event.pressed_button == Some(MouseButton::Right)
            }
            MouseGrab::PendingBlock { menu: false, .. } => event.pressed_button.is_some(),
            _ => event.pressed_button == Some(MouseButton::Left),
        };
        if !button {
            return;
        }
        let at = event.position;
        if let MouseGrab::PendingBlock { start, .. } = *grab {
            let Some(pos) = self.position_at(at, &layout, cx) else {
                return;
            };
            if pos == start {
                return;
            }
            let (drag, selection) = Drag::start_block(start);
            self.cursor = start.line;
            self.clicked = Some(start);
            self.select(selection, cx);
            self.grab = Some(MouseGrab::Text(drag));
        }
        let Some(grab) = self.grab.as_mut() else {
            return;
        };
        match grab {
            MouseGrab::PendingBlock { .. } => {}
            MouseGrab::VThumb(offset) => {
                let free = layout.vtrack.size.height - layout.vthumb.size.height;
                if free > px(0.) {
                    let ratio = ((at.y - *offset - layout.vtrack.top()) / free).clamp(0., 1.);
                    self.viewport
                        .set_top(f64::from(ratio) * self.viewport.max_top());
                }
            }
            MouseGrab::HThumb(offset) => {
                let free = layout.htrack.size.width - layout.hthumb.size.width;
                if free > px(0.) {
                    let ratio = ((at.x - *offset - layout.htrack.left()) / free).clamp(0., 1.);
                    self.viewport
                        .set_left((ratio * self.viewport.max_left() as f32).round() as usize);
                }
            }
            MouseGrab::Overview => self.scroll_to_overview(at, &layout, cx),
            MouseGrab::HeaderResize { field, x0, width0 } => {
                let (field, x0, width0) = (*field, *x0, *width0);
                let cols = ((at.x - x0) / layout.char_width).round() as isize;
                let width = width0.saturating_add_signed(cols);
                if let Some(t) = self.table.as_mut()
                    && t.width(field) != width.max(table_rows::MIN_WIDTH)
                {
                    t.set_width(field, width);
                    self.viewport.reset_max_cols_keeping_left();
                    cx.notify();
                }
            }
            MouseGrab::HeaderMove { at: now, .. } => {
                *now = at.x;
                cx.notify();
            }
            MouseGrab::Separator => {
                // klogg: the nearest column boundary, leaving some columns
                // to scroll.
                let col = ((at.x - layout.text.left()) / layout.char_width)
                    .round()
                    .max(0.) as usize;
                let max = self
                    .viewport
                    .cols()
                    .saturating_sub(kloggr_core::viewport::MIN_SCROLLABLE_COLUMNS);
                let column = col.min(max);
                if column != self.freeze.column {
                    self.set_freeze(
                        FrozenView {
                            column,
                            ..self.freeze
                        },
                        cx,
                    );
                }
            }
            MouseGrab::Text(drag) => {
                let mut drag = *drag;
                // Auto-scroll while dragging outside the text (klogg uses a
                // timer; here each mouse move scrolls by the overshoot).
                let text = layout.text;
                if at.y < text.top() {
                    self.viewport
                        .scroll_lines(-f64::from((text.top() - at.y) / layout.line_height).ceil());
                } else if at.y > text.bottom() {
                    self.viewport.scroll_lines(
                        f64::from((at.y - text.bottom()) / layout.line_height).ceil(),
                    );
                }
                if at.x > text.right() {
                    self.viewport
                        .scroll_cols(((at.x - text.right()) / layout.char_width).ceil() as isize);
                } else if at.x < text.left() && self.viewport.left() > 0 {
                    self.viewport
                        .scroll_cols(-(((text.left() - at.x) / layout.char_width).ceil() as isize));
                }
                let clamped = point(
                    at.x.clamp(text.left(), text.right()),
                    at.y.clamp(text.top(), text.bottom() - px(1.)),
                );
                if let Some(pos) = self.position_at(clamped, &layout, cx) {
                    self.cursor = pos.line;
                    if let Some(selection) = drag.update(pos) {
                        self.dragged |= selection != self.selection;
                        self.selection = selection;
                    }
                }
                self.grab = Some(MouseGrab::Text(drag));
            }
        }
        self.check_follow(cx);
        cx.notify();
    }

    /// Centers the line under `at` on the overview bar (klogg: `lineClicked`
    /// → `jumpToLine`; the selection doesn't change).
    fn scroll_to_overview(&mut self, at: Point<Pixels>, layout: &Layout, cx: &App) {
        let Some(bar) = layout.overview else { return };
        let height = f32::from(bar.size.height).floor().max(1.) as usize;
        let y = f32::from((at.y - bar.top()).max(px(0.))) as usize;
        // The bar shows the file's lines; rows differ with hidden lines.
        let lines = self.log.as_ref().map_or(0, |l| l.line_count());
        let line = overview::line_at_y(y, lines, height);
        let row = self.row_of(line, cx);
        self.viewport
            .set_top(row as f64 - (self.viewport.rows() / 2.).floor());
    }

    /// Overview ticks for a bar `height` pixels tall, cached until the
    /// matches, marks, file or height change.
    fn overview_ticks(&mut self, height: usize, cx: &App) -> Option<Arc<Overview>> {
        let filter = self.filter.as_ref()?.read(cx);
        let line_count = self.log.as_ref()?.line_count();
        let key = (filter.generation(), line_count, height);
        match &self.overview {
            Some((k, ticks)) if *k == key => Some(ticks.clone()),
            _ => {
                let ticks = Arc::new(Overview::new(filter, line_count, height));
                self.overview = Some((key, ticks.clone()));
                Some(ticks)
            }
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A block drag ends with its own button; a left grab with the left.
        let ours = match &self.grab {
            Some(MouseGrab::Text(drag)) if drag.is_block() => {
                event.button != MouseButton::Left
                    || block_with_left(&event.modifiers)
                    || cfg!(target_os = "macos")
            }
            Some(MouseGrab::PendingBlock { menu, .. }) => {
                (event.button == MouseButton::Right) == *menu
            }
            _ => event.button == MouseButton::Left,
        };
        if !ours {
            return;
        }
        match self.grab.take() {
            // Option + click or a middle click without a drag: the plain
            // click made on the press stays.
            Some(MouseGrab::PendingBlock { menu: false, .. }) => self.update_primary(cx),
            Some(MouseGrab::PendingBlock { at, .. }) => {
                // Shift + right click without a drag: the context menu, as
                // for a plain right click.
                window.defer(cx, move |window, cx| {
                    let down = MouseDownEvent {
                        button: MouseButton::Right,
                        position: at,
                        modifiers: gpui::Modifiers::none(),
                        click_count: 1,
                        first_mouse: false,
                    };
                    window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                    let up = MouseUpEvent {
                        button: MouseButton::Right,
                        position: at,
                        modifiers: gpui::Modifiers::none(),
                        click_count: 1,
                    };
                    window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
                });
            }
            Some(MouseGrab::Text(drag)) => {
                self.update_primary(cx);
                // Notes mode (#56): a selection made by dragging makes a
                // note; a click on noted text selects its note. Not blocks.
                if self.notes_mode && !drag.is_block() {
                    if std::mem::take(&mut self.dragged) {
                        if let Some((first, count, cols)) = self.note_selection(cx) {
                            cx.emit(LogViewEvent::AddNote { first, count, cols });
                        }
                    } else if let Some(id) = self.note_at(event.position, cx).map(|n| n.id.clone())
                    {
                        cx.emit(LogViewEvent::NoteClicked(id));
                    }
                }
            }
            Some(MouseGrab::Separator) => cx.emit(LogViewEvent::FreezeChanged(self.freeze)),
            // A press on an edge with no drag changes nothing.
            Some(MouseGrab::HeaderResize { field, width0, .. }) => {
                if self
                    .table
                    .as_ref()
                    .is_some_and(|t| t.width(field) != width0)
                {
                    cx.emit(LogViewEvent::TableChanged);
                }
            }
            Some(MouseGrab::HeaderMove { field, x0, .. }) => {
                let x = event.position.x;
                if (x - x0).abs() <= HEADER_EDGE_GRAB {
                    // A click on a column's name sorts by it.
                    cx.emit(LogViewEvent::Table(TableRequest::Sort(field)));
                } else if let Some((_, before)) = self.header_drop(x)
                    && let Some(t) = self.table.as_mut()
                    && t.move_column(field, before)
                {
                    self.viewport.reset_max_cols_keeping_left();
                    cx.emit(LogViewEvent::TableChanged);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn on_scroll(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = self.layout else { return };
        let delta = event.delta.pixel_delta(layout.line_height);
        // klogg: Ctrl+wheel (Cmd on macOS) changes the font size, one step
        // per wheel notch (which X11 reports as 3 lines); a trackpad's small
        // scrolls add up to a line first.
        if event.modifiers.secondary() {
            self.zoom_carry += match event.delta {
                gpui::ScrollDelta::Lines(lines) if lines.y > 0. => 1.,
                gpui::ScrollDelta::Lines(lines) if lines.y < 0. => -1.,
                gpui::ScrollDelta::Lines(_) => 0.,
                gpui::ScrollDelta::Pixels(_) => delta.y / layout.line_height,
            };
            let steps = self.zoom_carry.trunc();
            if steps != 0. {
                self.zoom_carry -= steps;
                change_font_size(steps, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        // Shift + wheel scrolls sideways (the usual convention), and so does
        // Alt as in klogg (Qt's scroll areas); see `docs/decisions.md`.
        let sideways = event.modifiers.shift || event.modifiers.alt;
        let (dx, dy) = if sideways && delta.x == px(0.) {
            (delta.y, px(0.))
        } else {
            (delta.x, delta.y)
        };
        let lines = -f64::from(dy / layout.line_height);
        // klogg (`allowFollowOnScroll`): scrolling down at the bottom
        // starts following.
        if lines > 0.
            && self.at_bottom()
            && !self.following
            && Preferences::get(cx).file.follow_on_scroll
        {
            cx.emit(LogViewEvent::FollowChanged(true));
        }
        self.viewport.scroll_lines(lines);
        self.check_follow(cx);
        self.hscroll_carry -= dx;
        let cols = (self.hscroll_carry / layout.char_width).trunc();
        if cols != 0. {
            self.hscroll_carry -= layout.char_width * cols;
            self.viewport.scroll_cols(cols as isize);
        }
        cx.notify();
    }
}

/// Changes the log views' font size by `steps` points (klogg:
/// `CrawlerWidget::changeFontSize`), within the options' 4 to 72.
fn change_font_size(steps: f32, window: &mut Window, cx: &mut App) {
    let mut options = Preferences::get(cx).clone();
    let current = options
        .view
        .font_size
        .unwrap_or_else(|| f32::from(cx.theme().mono_font_size));
    let size = (current.round() + steps).clamp(4., 72.);
    if size != current {
        options.view.font_size = Some(size);
        Preferences::set(options, Some(window), cx);
    }
}

impl EventEmitter<LogViewEvent> for LogView {}

impl Focusable for LogView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for LogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Table mode's filter row lies over the view, outside its key and
        // menu handling, so that the boxes get their keys (#53).
        let filters = self.render_filter_row(window, cx);
        let origin = self.root_origin.clone();
        div()
            .relative()
            .size_full()
            .child(
                gpui::canvas(
                    move |bounds, _, _| origin.set(bounds.origin),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(self.render_view(cx))
            .children(filters)
    }
}

impl LogView {
    fn render_view(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("log-view")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .on_action(cx.listener(|v, _: &SelectUp, _, cx| v.move_selection(true, cx)))
            .on_action(cx.listener(|v, _: &SelectDown, _, cx| v.move_selection(false, cx)))
            .on_action(cx.listener(|v, _: &ExtendUp, _, cx| v.extend_selection(true, cx)))
            .on_action(cx.listener(|v, _: &ExtendDown, _, cx| v.extend_selection(false, cx)))
            .on_action(cx.listener(|v, _: &PageUp, _, cx| v.page(true, cx)))
            .on_action(cx.listener(|v, _: &PageDown, _, cx| v.page(false, cx)))
            .on_action(cx.listener(|v, _: &ScrollLeft, _, cx| {
                v.viewport
                    .scroll_cols(-(v.viewport.scroll_page_cols() as isize));
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &ScrollRight, _, cx| {
                v.viewport
                    .scroll_cols(v.viewport.scroll_page_cols() as isize);
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &ToggleFreezeColumns, _, cx| v.toggle_freeze(cx)))
            .on_action(cx.listener(|v, _: &AddToSearch, _, cx| v.search_op(SearchOp::Add, cx)))
            .on_action(cx.listener(|v, _: &SetSearchStart, _, cx| {
                let line = v.selected_line(false, cx);
                cx.emit(LogViewEvent::SearchLimit(LimitOp::Start(line)));
            }))
            .on_action(cx.listener(|v, _: &SetSearchEnd, _, cx| {
                let line = v.selected_line(true, cx);
                cx.emit(LogViewEvent::SearchLimit(LimitOp::End(line)));
            }))
            .on_action(
                cx.listener(|v, _: &SaveToFile, window, cx| v.save_to_file(false, window, cx)),
            )
            .on_action(
                cx.listener(|v, _: &SaveSelectedToFile, window, cx| {
                    v.save_to_file(true, window, cx)
                }),
            )
            .on_action(cx.listener(|v, _: &OpenSelectionInTab, window, cx| {
                v.open_selection_in_tab(window, cx)
            }))
            .on_action(cx.listener(|v, _: &SetSelectionStart, _, _| {
                // klogg: `setSelectionStart`, the selected line.
                v.selection_start = (v.selection != Selection::None).then_some(v.cursor);
            }))
            .on_action(cx.listener(|v, _: &SetSelectionEnd, _, cx| {
                // klogg: `setSelectionEnd` selects from the start to here.
                if let Some(start) = v.selection_start.take()
                    && v.selection != Selection::None
                {
                    let end = v.cursor;
                    v.select(Selection::range(start, end), cx);
                }
            }))
            .on_action(cx.listener(|_, _: &ExitView, _, cx| cx.emit(LogViewEvent::ExitView)))
            .on_action(cx.listener(|_, _: &SaveSplitterPosition, _, cx| {
                cx.emit(LogViewEvent::SaveSplitterPosition)
            }))
            .on_action(cx.listener(|_, _: &ClearSearchLimits, _, cx| {
                cx.emit(LogViewEvent::SearchLimit(LimitOp::Clear));
            }))
            .on_action(
                cx.listener(|v, _: &SendToScratchpad, w, cx| v.send_to_scratchpad(false, w, cx)),
            )
            .on_action(
                cx.listener(|v, _: &ReplaceScratchpad, w, cx| v.send_to_scratchpad(true, w, cx)),
            )
            .on_action(
                cx.listener(|v, _: &ExcludeFromSearch, _, cx| v.search_op(SearchOp::Exclude, cx)),
            )
            .on_action(
                cx.listener(|v, _: &ReplaceSearch, _, cx| v.search_op(SearchOp::Replace, cx)),
            )
            .on_action(cx.listener(|v, _: &StartOfLine, _, cx| {
                v.viewport.set_left(0);
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &EndOfLine, _, cx| {
                let width = v.selection_width(cx);
                v.viewport.grow_max_cols(width);
                v.viewport.set_left(width.saturating_sub(v.viewport.cols()));
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &RightOfScreen, _, cx| {
                let width = v.visible_width(cx);
                v.viewport.grow_max_cols(width);
                v.viewport.set_left(width.saturating_sub(v.viewport.cols()));
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &Top, _, cx| v.select_and_reveal(0, cx)))
            .on_action(cx.listener(|v, _: &Bottom, _, cx| {
                // klogg: at the bottom already, Shift+G starts following.
                // While the file is followed, it brings this view back to
                // tailing at once (#49).
                let was_at_bottom = v.at_bottom();
                v.select_and_reveal(usize::MAX, cx);
                v.viewport.set_top(f64::MAX);
                if (was_at_bottom || v.file_following) && !v.following {
                    v.following = v.file_following;
                    cx.emit(LogViewEvent::FollowChanged(true));
                }
            }))
            .on_action(cx.listener(|v, _: &SelectAll, _, cx| v.select_all(cx)))
            .on_action(cx.listener(|v, _: &Copy, w, cx| v.copy_selection(false, w, cx)))
            .on_action(
                cx.listener(|v, _: &CopyWithLineNumbers, w, cx| v.copy_selection(true, w, cx)),
            )
            .on_action(cx.listener(|v, _: &Mark, _, cx| v.mark_selection(cx)))
            .on_action(cx.listener(|v, _: &NextMark, _, cx| v.jump_to_mark(true, cx)))
            .on_action(cx.listener(|v, _: &PrevMark, _, cx| v.jump_to_mark(false, cx)))
            .on_action(cx.listener(|v, _: &JumpToLineNumber, _, cx| v.jump_to_line_number(cx)))
            .on_action(
                cx.listener(|v, a: &SetColorLabel, _, cx| v.color_label(LabelOp::Set(a.label), cx)),
            )
            .on_action(
                cx.listener(|v, _: &RemoveColorLabel, _, cx| v.color_label(LabelOp::Remove, cx)),
            )
            .on_action(cx.listener(|v, _: &NextColorLabel, _, cx| v.color_label(LabelOp::Next, cx)))
            .on_action(
                cx.listener(|v, _: &ClearColorLabels, _, cx| v.color_label(LabelOp::ClearAll, cx)),
            )
            .on_action(cx.listener(|v, a: &SetColorLine, w, cx| {
                v.color_lines_op(LineOp::Set(a.color), w, cx)
            }))
            .on_action(
                cx.listener(|v, _: &NextColorLine, w, cx| v.color_lines_op(LineOp::Next, w, cx)),
            )
            .on_action(
                cx.listener(|v, _: &ClearColorLines, w, cx| v.color_lines_op(LineOp::Clear, w, cx)),
            )
            .on_action(cx.listener(|v, _: &ClearAllColorLines, w, cx| {
                v.color_lines_op(LineOp::ClearAll, w, cx)
            }))
            .on_action(cx.listener(|v, _: &AddNote, _, cx| {
                if let Some((first, count, cols)) = v.note_selection(cx) {
                    cx.emit(LogViewEvent::AddNote { first, count, cols });
                }
            }))
            .on_action(cx.listener(|v, _: &ClearBefore, _, cx| {
                if let Some(line) = v.selected_line(false, cx) {
                    cx.emit(LogViewEvent::ClearBefore(line));
                }
            }))
            .capture_key_down(cx.listener(|v, event, _, cx| v.on_capture_key_down(event, cx)))
            .on_key_down(cx.listener(|v, event, _, cx| v.on_key_down(event, cx)))
            .flex()
            .flex_col()
            .children(self.render_part_header(cx))
            .children(self.render_note_tip(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(LogElement { view: cx.entity() }),
            )
            .context_menu({
                let view = cx.entity().downgrade();
                move |menu, window, cx| {
                    let Some(view) = view.upgrade() else {
                        return menu;
                    };
                    LogView::context_menu(&view, menu, window, cx)
                }
            })
    }
}

impl LogView {
    /// klogg's log view popup menu (`AbstractLogView::createMenu`): copy,
    /// color labels for the selected text, and the highlighter sets.
    fn context_menu(
        view: &Entity<Self>,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        // Table mode (#53): a right click on the header.
        if let Some(field) = view.update(cx, |v, _| {
            #[cfg(test)]
            {
                v.header_menus += usize::from(v.header_menu.is_some());
            }
            v.header_menu.take()
        }) {
            return Self::header_context_menu(view, field, menu, cx);
        }
        let this = view.read(cx);
        let text = this.label_text(cx).filter(|t| !t.is_empty());
        let current = text.as_deref().and_then(|t| this.color_labels.label_of(t));
        let no_text = text.is_none();
        let (focus, nothing_selected) = (this.focus.clone(), this.selection == Selection::None);
        let frozen = this.freeze.enabled;
        let wrapping = this.wrapping;
        let filtered = this.filtered;
        let limited = this.search_limits != (0..usize::MAX);
        let selection_started = this.selection_start.is_some();
        let styles = Highlighters::color_label_styles(cx);
        let line_styles = Highlighters::color_line_styles(cx);
        // The colour of the first selected line, checked in Color lines.
        let line_color = this
            .selection
            .lines()
            .and_then(|rows| this.line_of(*rows.start(), cx))
            .and_then(|line| this.color_lines.color_of(line));
        let weak = view.downgrade();
        // klogg's order (`AbstractLogView::createMenu`).
        menu.action_context(focus)
            .menu_with_disabled(tr!("Mark"), Box::new(Mark), nothing_selected)
            .separator()
            .menu_with_disabled(tr!("Copy"), Box::new(Copy), nothing_selected)
            .menu_with_disabled(
                tr!("Copy with Line Numbers"),
                Box::new(CopyWithLineNumbers),
                nothing_selected,
            )
            .menu_with_disabled(
                tr!("Send to Scratchpad"),
                Box::new(SendToScratchpad),
                nothing_selected,
            )
            .menu_with_disabled(
                tr!("Replace Scratchpad"),
                Box::new(ReplaceScratchpad),
                nothing_selected,
            )
            .menu_with_disabled(
                tr!("Open Selection in New Tab"),
                Box::new(OpenSelectionInTab),
                nothing_selected,
            )
            .separator()
            .menu_with_disabled(
                tr!("Find Next"),
                Box::new(crate::quick_find::FindSelectionNext),
                no_text,
            )
            .menu_with_disabled(
                tr!("Find Previous"),
                Box::new(crate::quick_find::FindSelectionPrevious),
                no_text,
            )
            .separator()
            .menu_with_disabled(tr!("Replace Search"), Box::new(ReplaceSearch), no_text)
            .menu_with_disabled(tr!("Add to Search"), Box::new(AddToSearch), no_text)
            .menu_with_disabled(
                tr!("Exclude from Search"),
                Box::new(ExcludeFromSearch),
                no_text,
            )
            .separator()
            // The less used items in submenus, to keep the menu short (#98).
            .submenu(tr!("Search Limits"), window, cx, move |menu, _, _| {
                menu.menu(tr!("Set Search Start"), Box::new(SetSearchStart))
                    .menu(tr!("Set Search End"), Box::new(SetSearchEnd))
                    .menu_with_disabled(
                        tr!("Clear Search Limits"),
                        Box::new(ClearSearchLimits),
                        !limited,
                    )
            })
            // #56: a note on the selection.
            .menu_with_disabled(tr!("Add Note"), Box::new(AddNote), nothing_selected)
            // #61: the file from the selected line on.
            .menu_with_disabled(
                tr!("Clear Before This Line"),
                Box::new(ClearBefore),
                nothing_selected,
            )
            .submenu(tr!("Selection"), window, cx, move |menu, _, _| {
                menu.menu_with_disabled(
                    tr!("Set Selection Start"),
                    Box::new(SetSelectionStart),
                    nothing_selected,
                )
                .menu_with_disabled(
                    tr!("Set Selection End"),
                    Box::new(SetSelectionEnd),
                    nothing_selected || !selection_started,
                )
            })
            // The results view's are in the status bar's Export result
            // (#147).
            .when(!filtered, |menu| {
                menu.submenu(tr!("Save"), window, cx, move |menu, _, _| {
                    menu.menu(tr!("Save to File…"), Box::new(SaveToFile))
                        .menu_with_disabled(
                            tr!("Save Selected to File…"),
                            Box::new(SaveSelectedToFile),
                            nothing_selected,
                        )
                })
            })
            .separator()
            .menu_with_check_and_disabled(
                tr!("Freeze Columns"),
                frozen,
                Box::new(ToggleFreezeColumns),
                wrapping,
            )
            .menu(
                tr!("Save Splitter Position"),
                Box::new(SaveSplitterPosition),
            )
            .separator()
            .submenu(tr!("Color Labels"), window, cx, move |menu, _, _| {
                let mut menu = menu
                    .menu_with_check_and_disabled(
                        tr!("None"),
                        current.is_none(),
                        Box::new(RemoveColorLabel),
                        no_text,
                    )
                    .separator();
                for (label, style) in styles.iter().enumerate() {
                    menu = menu.menu_with_check_and_disabled(
                        style.name.clone(),
                        current == Some(label),
                        Box::new(SetColorLabel { label }),
                        no_text,
                    );
                }
                menu.separator()
                    .menu(tr!("Clear All"), Box::new(ClearColorLabels))
            })
            .submenu(tr!("Color Lines"), window, cx, move |menu, _, _| {
                let mut menu = menu;
                for (color, style) in line_styles.iter().enumerate() {
                    menu = menu.menu_with_check_and_disabled(
                        style.name.clone(),
                        line_color == Some(color),
                        Box::new(SetColorLine { color }),
                        nothing_selected,
                    );
                }
                menu.menu_with_disabled(
                    tr!("Next Color"),
                    Box::new(NextColorLine),
                    nothing_selected,
                )
                .separator()
                .menu_with_disabled(
                    tr!("Clear Selected"),
                    Box::new(ClearColorLines),
                    nothing_selected,
                )
                .menu(tr!("Clear All"), Box::new(ClearAllColorLines))
            })
            .submenu(
                tr!("Highlighter Sets"),
                window,
                cx,
                move |menu, window, cx| Self::highlighters_menu(weak.clone(), menu, window, cx),
            )
    }
}

impl LogView {
    /// Table mode's header menu (#53), for column `field`.
    fn header_context_menu(
        view: &Entity<Self>,
        field: usize,
        menu: PopupMenu,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(t) = view.read(cx).table() else {
            return menu;
        };
        let name = t.names().get(field).copied().unwrap_or("").to_owned();
        let shown = t.order().iter().filter(|o| !o.1).count();
        let default_layout = t.is_default_layout();
        let marks = view.read(cx).marks.clone();
        let is_time = marks.time == Some(field);
        let weak = view.downgrade();
        let request = move |r: TableRequest| {
            let weak = weak.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                if let Some(v) = weak.upgrade() {
                    v.update(cx, |_, cx| cx.emit(LogViewEvent::Table(r)));
                }
            }
        };
        // Sorting (#53): the time column reads newest or oldest first.
        let menu = if is_time {
            menu.item(
                PopupMenuItem::new(tr!("Newest First"))
                    .checked(marks.newest)
                    .on_click(request(TableRequest::NewestFirst)),
            )
            .item(
                PopupMenuItem::new(tr!("Oldest First"))
                    .checked(!marks.newest && marks.sort.is_none())
                    .on_click(request(TableRequest::FileOrder)),
            )
        } else {
            menu.item(
                PopupMenuItem::new(tr!("Sort Ascending"))
                    .checked(marks.sort == Some((field, false)))
                    .on_click(request(TableRequest::SortBy(field, false))),
            )
            .item(
                PopupMenuItem::new(tr!("Sort Descending"))
                    .checked(marks.sort == Some((field, true)))
                    .on_click(request(TableRequest::SortBy(field, true))),
            )
            .item(
                PopupMenuItem::new(tr!("File Order"))
                    .disabled(marks.sort.is_none() && !marks.newest)
                    .on_click(request(TableRequest::FileOrder)),
            )
        };
        let menu = menu
            .separator()
            .item(PopupMenuItem::new(tr!("Values…")).on_click(request(TableRequest::Values(field))))
            .item(
                PopupMenuItem::new(tr!("Show Filter Row"))
                    .checked(marks.filter_row)
                    .on_click(request(TableRequest::FilterRow)),
            )
            .item(
                PopupMenuItem::new(tr!("Clear Filters"))
                    .disabled(marks.filtered.is_empty() && marks.errors.is_empty())
                    .on_click(request(TableRequest::ClearFilters)),
            )
            .when(marks.can_fold, |m| {
                m.item(
                    PopupMenuItem::new(tr!("Fold Stack Traces"))
                        .checked(marks.fold)
                        .on_click(request(TableRequest::Fold)),
                )
            })
            .separator();
        let weak = view.downgrade();
        let on = move |f: fn(&mut LogView, &mut Context<LogView>)| {
            let weak = weak.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                if let Some(v) = weak.upgrade() {
                    v.update(cx, f);
                }
            }
        };
        let weak = view.downgrade();
        let op = move |hide: bool| {
            let weak = weak.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                if let Some(v) = weak.upgrade() {
                    v.update(cx, |v, cx| v.header_op(field, hide, cx));
                }
            }
        };
        menu.item(
            PopupMenuItem::new(tr!("Hide \"{name}\"", name = name.clone()))
                .disabled(shown <= 1)
                .on_click(op(true)),
        )
        .item(PopupMenuItem::new(tr!("Fit Width")).on_click(op(false)))
        .separator()
        .item(
            PopupMenuItem::new(tr!("Table Columns…")).on_click(on(|_, cx| {
                cx.emit(LogViewEvent::Table(TableRequest::Columns))
            })),
        )
        .item(
            PopupMenuItem::new(tr!("Edit Format…")).on_click(on(|_, cx| {
                cx.emit(LogViewEvent::Table(TableRequest::EditFormat))
            })),
        )
        .item(
            PopupMenuItem::new(tr!("Reset Columns"))
                .disabled(default_layout)
                .on_click(on(|_, cx| {
                    cx.emit(LogViewEvent::Table(TableRequest::ResetColumns))
                })),
        )
    }

    /// The Highlighters submenu: Default, None, then the sets, checked when
    /// they colour the file (#39). Clicking a set toggles it and keeps the
    /// menu open, to choose several; Enter toggles it and closes the menu.
    fn highlighters_menu(
        view: gpui::WeakEntity<Self>,
        menu: PopupMenu,
        _: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(this) = view.upgrade().map(|v| v.read(cx)) else {
            return menu;
        };
        let path = this.log.as_deref().map(LogFile::path);
        let chosen = this.highlighter_sets.clone();
        let sets = Highlighters::menu_sets(path, chosen.as_deref(), cx);
        let mut menu = menu
            .menu_with_check(
                tr!("Default"),
                chosen.is_none(),
                Box::new(highlighters::DefaultHighlighters),
            )
            .menu(tr!("None"), Box::new(highlighters::NoHighlighters));
        if !sets.is_empty() {
            menu = menu.separator();
        }
        let popup = cx.entity().downgrade();
        for (id, name, on) in sets {
            let action = highlighters::ToggleHighlighterSet { id: id.clone() };
            let enter = Box::new(action.clone());
            let (view, popup) = (view.clone(), popup.clone());
            let item = PopupMenuItem::element(move |_, _| {
                let (view, popup, action) = (view.clone(), popup.clone(), action.clone());
                div()
                    .id(SharedString::from(format!("highlighter-set-{id}")))
                    .flex_1()
                    .child(name.clone())
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        // Through the workspace, like the menu bar; then
                        // the checks are drawn again.
                        window.dispatch_action(Box::new(action.clone()), cx);
                        let (view, popup) = (view.clone(), popup.clone());
                        window.defer(cx, move |window, cx| {
                            popup
                                .update(cx, |menu, cx| {
                                    menu.rebuild(window, cx, |menu, window, cx| {
                                        Self::highlighters_menu(view, menu, window, cx)
                                    })
                                })
                                .ok();
                        });
                    })
            })
            .checked(on)
            .action(enter);
            menu = menu.item(item);
        }
        menu
    }
}

/// Text style of the view, from the theme's monospace settings.
struct Metrics {
    font: Font,
    font_size: Pixels,
    line_height: Pixels,
    char_width: Pixels,
}

impl Metrics {
    fn new(window: &mut Window, cx: &App) -> Self {
        let theme = cx.theme();
        let mut font = gpui::font(theme.mono_font_family.clone());
        // klogg: `mainFont.bold`.
        if Preferences::get(cx).view.font_bold {
            font.weight = gpui::FontWeight::BOLD;
        }
        let font_size = theme.mono_font_size;
        let ts = window.text_system();
        let font_id = ts.resolve_font(&font);
        let char_width = ts
            .advance(font_id, font_size, 'm')
            .map(|s| s.width)
            .unwrap_or(font_size * 0.6);
        Self {
            font,
            font_size,
            line_height: (font_size * 1.4).round(),
            char_width,
        }
    }

    /// Shapes `text` with a colour per byte range: `runs` are (length,
    /// colour) pairs covering the text.
    fn shape_runs(
        &self,
        window: &mut Window,
        text: SharedString,
        runs: &[(usize, Hsla)],
    ) -> ShapedLine {
        let runs: Vec<TextRun> = runs
            .iter()
            .map(|&(len, color)| TextRun {
                len,
                font: self.font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            })
            .collect();
        window
            .text_system()
            .shape_line(text, self.font_size, &runs, None)
    }

    fn shape(&self, window: &mut Window, text: SharedString, color: Hsla) -> ShapedLine {
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(text, self.font_size, &[run], None)
    }
}

struct Row {
    y: Pixels,
    /// The line number, unless hidden.
    number: Option<ShapedLine>,
    /// The text, in pieces drawn at their grid column (see
    /// [`text::grid_segments`]).
    text: Vec<(usize, ShapedLine)>,
    /// Selected screen columns (up to two parts with frozen columns).
    highlight: Vec<(usize, usize)>,
    /// Quick-find occurrences, relative to the first visible column.
    found: Vec<(usize, usize)>,
    /// Search pattern matches, relative to the first visible column.
    searched: Vec<(usize, usize)>,
    /// Background of the whole row, from a whole-line highlighter.
    line_back: Option<Hsla>,
    /// Highlighter and color label backgrounds, relative to the first
    /// visible column.
    colored: Vec<(usize, usize, Hsla)>,
    kind: LineKind,
    /// With context lines, the line isn't the one after the previous row's
    /// (grep's `--`): a line is drawn above it.
    gap: bool,
    /// In the main view hiding lines (#10): "N hidden lines", drawn on the
    /// gap line above the row at the right.
    hidden_label: Option<ShapedLine>,
    /// A separator is drawn under the row (#48).
    separator: bool,
    /// Table mode (#53): the line split into cells, so the rules between
    /// the columns are drawn across it.
    cells: bool,
    /// Table mode, folded: "+N lines" at the right of the row.
    folded_label: Option<ShapedLine>,
}

/// Thickness of a separator (#48).
const SEPARATOR_HEIGHT: Pixels = px(2.);

/// How visible the text of context lines is (#14).
const CONTEXT_OPACITY: f32 = 0.55;

/// Table mode's header in a frame (#53).
struct HeaderFrame {
    bounds: Bounds<Pixels>,
    /// The names, in pieces at their grid column.
    text: Vec<(usize, ShapedLine)>,
    /// x of the rules between columns.
    rules: Vec<Pixels>,
    /// While a column is dragged: where it would go.
    drop: Option<Pixels>,
}

pub struct Frame {
    hitbox: Hitbox,
    layout: Layout,
    header: Option<HeaderFrame>,
    gutter: Bounds<Pixels>,
    rows: Vec<Row>,
    focused: bool,
    overview: Option<OverviewFrame>,
}

pub struct OverviewFrame {
    ticks: Arc<Overview>,
    /// Pixel rows of the first and last visible lines.
    view: (usize, usize),
    /// Pixel row of the flashed line, and the animation step.
    flash: Option<(usize, u8)>,
    /// Pixel rows of the separators (#48).
    separators: Vec<usize>,
}

/// Steps of the overview flash (klogg: `INITIAL_TTL_VALUE` pixmaps).
const OVERVIEW_FLASH_STEPS: u8 = 5;

struct LogElement {
    view: Entity<LogView>,
}

impl IntoElement for LogElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for LogElement {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        let metrics = Metrics::new(window, cx);
        let (fg, muted) = {
            let colors = Preferences::view_colors(cx);
            (colors.text, colors.muted)
        };
        // Notes (#56): a light yellow, darker when selected.
        let note_bg = gpui::hsla(48. / 360., 0.95, 0.55, 0.28);
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let focused = self.view.read(cx).focus.is_focused(window);

        self.view.update(cx, |view, cx| {
            // Line numbers are the file's, so the gutter fits the file's.
            let file_lines = view.log.as_ref().map_or(0, |l| l.line_count());
            let line_count = view.row_count(cx);
            let digits = file_lines.max(1).to_string().len().max(3);
            let options = Preferences::get(cx);
            // klogg: `lineNumbersVisibleInMain`, `...InFiltered`.
            let numbers = if view.filtered {
                options.view.line_numbers_filtered
            } else {
                options.view.line_numbers_main
            };
            let gutter_width = if numbers {
                BULLET_WIDTH + metrics.char_width * digits + GUTTER_PAD * 2.
            } else {
                BULLET_WIDTH + GUTTER_PAD
            };
            let highlight_matches = options.search.highlight_matches;
            // Table mode (#53): no text wrap, a header above the rows.
            let table_mode = view.table.is_some();
            let text_wrap = options.view.text_wrap && !table_mode;
            let header_bottom = bounds.top()
                + if table_mode {
                    metrics.line_height
                } else {
                    px(0.)
                };
            // Table mode's filter row under the header (#53).
            let rows_top = header_bottom
                + if table_mode && view.marks.filter_row {
                    FILTER_ROW
                } else {
                    px(0.)
                };
            let show_overview = options.view.overview;
            let with_overview = show_overview && !view.filtered && view.filter.is_some();
            let text_left = bounds.left() + gutter_width + GUTTER_PAD / 2.;
            let text_right = bounds.right()
                - SCROLLBAR
                - if with_overview {
                    OVERVIEW_WIDTH
                } else {
                    px(0.)
                };
            let cols = ((text_right - text_left) / metrics.char_width).max(0.) as usize;
            // The horizontal scrollbar only when a line is wider than the
            // view: the rows then end above it.
            let hbar = needs_hscrollbar(&view.viewport, cols, text_wrap);
            let bottom = bounds.bottom() - if hbar { SCROLLBAR } else { px(0.) };
            let gutter =
                Bounds::from_corners(bounds.origin, point(bounds.left() + gutter_width, bottom));
            let bullets =
                Bounds::from_corners(bounds.origin, point(bounds.left() + BULLET_WIDTH, bottom));
            let overview_bounds = with_overview.then(|| {
                Bounds::from_corners(
                    point(text_right, bounds.top()),
                    point(bounds.right() - SCROLLBAR, bottom),
                )
            });
            // Whole rows only: what is left, less than a row, stays blank
            // above the scrollbar (klogg draws a cut row there).
            let rows = ((bottom - rows_top) / metrics.line_height).floor().max(0.);
            let text_bounds = Bounds::from_corners(
                point(text_left, rows_top),
                point(text_right, rows_top + metrics.line_height * rows),
            );
            let rows = f64::from(rows);
            view.wrapping = text_wrap;
            // With text wrap, the scroll range ends where the last lines fit
            // at the bottom (klogg: `getNbBottomWrappedVisibleLines`).
            let mut view_rows = rows;
            if text_wrap && let Some(log) = view.log.clone() {
                let mut probe = view.viewport;
                probe.set_size(line_count, rows, cols);
                let screen_rows = rows.floor().max(1.) as usize;
                let (mut used, mut fit) = (0, 0);
                for row in (0..line_count).rev() {
                    let Some(bytes) = view.line_of(row, cx).and_then(|l| log.text_line(l)) else {
                        break;
                    };
                    used += probe.wrapped_rows(wrap_width(&log, &bytes, rows, cols));
                    if used > screen_rows && fit > 0 {
                        break;
                    }
                    fit += 1;
                }
                view_rows = fit as f64;
                // No horizontal scrolling.
                view.viewport.set_left(0);
            }
            view.viewport.set_size(line_count, view_rows, cols);
            if line_count > 0
                && let Some(p) = view.pending_position.take()
            {
                if let Some(line) = p.line {
                    view.cursor = view.row_of(line, cx).min(line_count - 1);
                    view.selection = Selection::Line(view.cursor);
                }
                view.viewport.set_top(p.top);
                view.viewport.set_left(p.left);
            }
            if view.following {
                view.viewport.set_top(f64::MAX);
            }
            // Table mode: fitted columns grow to the values drawn, and the
            // first column is frozen when columns are.
            let mut table_columns: Vec<TableColumn> = Vec::new();
            if let (Some(log), true) = (view.log.clone(), table_mode) {
                let lines: Vec<usize> = view
                    .viewport
                    .visible_lines()
                    .filter_map(|r| view.line_of(r, cx))
                    .collect();
                let mut grew = false;
                if let Some(t) = view.table.as_mut() {
                    for line in lines {
                        if let Some(bytes) = log.text_line(line) {
                            grew |= t.grow(&log, &bytes);
                        }
                    }
                    table_columns = t.columns();
                }
                if grew {
                    view.viewport.reset_max_cols_keeping_left();
                }
                let starts = table_rows::column_starts(&table_columns);
                // The time column stays in place when it comes first (#53,
                // the owner: "the gutter plus the first column"); Frozen
                // columns keeps whichever column is first.
                let time_first = table_columns.first().is_some_and(|c| {
                    view.table.as_ref().is_some_and(|t| {
                        t.parser()
                            .columns()
                            .get(c.field)
                            .is_some_and(|c| c.kind == kloggr_core::format::Kind::Time)
                    })
                });
                let frozen = if (view.freeze.enabled || time_first) && table_columns.len() > 1 {
                    starts[1]
                } else {
                    0
                };
                view.viewport.set_freeze(frozen);
            }

            // Visible rows: decode and shape only the visible columns.
            let mut out = Vec::new();
            if let Some(log) = view.log.clone() {
                let vp = view.viewport;
                let lh = metrics.line_height;
                // The visible screen rows.
                let mut shown: Vec<ScreenRow> = Vec::new();
                if text_wrap {
                    let mut row = vp.first_line();
                    // The scrolled-out fraction of the first line.
                    let frac = vp.top() - row as f64;
                    let mut y = None;
                    while row < line_count {
                        let Some((line, bytes)) = view
                            .line_of(row, cx)
                            .and_then(|l| Some((l, log.text_line(l)?)))
                        else {
                            break;
                        };
                        let parts = vp.wrapped_rows(wrap_width(&log, &bytes, rows, cols));
                        let y0: Pixels = *y.get_or_insert_with(|| {
                            text_bounds.top() - lh * (frac * parts as f64) as f32
                        });
                        for part in 0..parts {
                            let y = y0 + lh * part as f32;
                            if y >= text_bounds.bottom() {
                                break;
                            }
                            shown.push(ScreenRow {
                                row,
                                line,
                                bytes: bytes.clone(),
                                part,
                                last_part: part + 1 == parts,
                                vp: vp.wrapped(part),
                                y,
                            });
                        }
                        let next = y0 + lh * parts as f32;
                        if next >= text_bounds.bottom() {
                            break;
                        }
                        y = Some(next);
                        row += 1;
                    }
                } else {
                    let visible = vp.visible_lines();
                    let y = |row: usize| text_bounds.top() + lh * (row as f64 - vp.top()) as f32;
                    if view.mapped() {
                        for row in visible {
                            if let Some(line) = view.line_of(row, cx)
                                && let Some(bytes) = log.text_line(line)
                            {
                                shown.push(ScreenRow {
                                    row,
                                    line,
                                    bytes,
                                    part: 0,
                                    last_part: true,
                                    vp,
                                    y: y(row),
                                });
                            }
                        }
                    } else {
                        let first = visible.start;
                        for (i, bytes) in log.text_lines(visible).enumerate() {
                            let row = first + i;
                            shown.push(ScreenRow {
                                row,
                                line: row,
                                bytes,
                                part: 0,
                                last_part: true,
                                vp,
                                y: y(row),
                            });
                        }
                    }
                }
                view.wrap_rows = if text_wrap {
                    shown.iter().map(|r| (r.y, r.row, r.part)).collect()
                } else {
                    Vec::new()
                };
                let filter = view.filter.as_ref().map(|f| f.read(cx));
                // Sets chosen by file name join the active ones.
                let highlighters = Highlighters::for_file(
                    view.log.as_deref().map(LogFile::path),
                    view.highlighter_sets.as_deref(),
                    cx,
                );
                let color_lines = view.color_lines.clone();
                let line_styles: Vec<Colors> = if color_lines.is_empty() {
                    Vec::new()
                } else {
                    Highlighters::color_line_styles(cx)
                        .iter()
                        .map(|s| s.colors())
                        .collect()
                };
                let labels = view.labels_compiled.clone();
                let ansi =
                    (Preferences::get(cx).view.ansi == AnsiMode::Colors).then(|| AnsiColors {
                        dark: cx.theme().mode.is_dark(),
                    });
                let colouring = !highlighters.is_empty() || !labels.is_empty() || ansi.is_some();
                for ScreenRow {
                    row,
                    line,
                    bytes,
                    part,
                    last_part,
                    vp,
                    y,
                } in shown
                {
                    let kind = filter.map_or_else(LineKind::default, |f| f.kind(line));
                    // klogg: lines outside the search limits are drawn in
                    // the disabled text colour, without highlighters.
                    let outside = !view.search_limits.contains(&line);
                    // Table mode: the line's columns drawn as cells.
                    let trow = if table_mode && part == 0 {
                        view.table
                            .as_mut()
                            .map(|t| t.row(&log, &bytes, &table_columns))
                    } else {
                        None
                    };
                    let map = |r: std::ops::Range<usize>| -> Vec<std::ops::Range<usize>> {
                        match &trow {
                            Some(t) => t.to_table(r),
                            None => vec![r],
                        }
                    };
                    let (shown_text, seen) = match &trow {
                        Some(t) => {
                            screen_text_by(&vp, |from, n| t.window(log.encoding(), &bytes, from, n))
                        }
                        None => screen_text(&log, &bytes, &vp),
                    };
                    if !text_wrap {
                        view.viewport.grow_max_cols(seen);
                    }
                    let highlight = if view.selection.is_line_selected(row) {
                        vec![(0, vp.cols() + 1)]
                    } else {
                        view.selection
                            .portion_of(row)
                            .map(|cols| {
                                map(*cols.start()..*cols.end() + 1)
                                    .into_iter()
                                    .flat_map(|c| vp.screen_ranges(c))
                                    .collect()
                            })
                            .unwrap_or_default()
                    };
                    // Visible columns of a matcher's matches in the line.
                    let visible_matches = |m: &Matcher| -> Vec<(usize, usize)> {
                        find::match_columns(&log, m, line)
                            .into_iter()
                            .flat_map(&map)
                            .flat_map(|c| vp.screen_ranges(c))
                            .collect()
                    };
                    let short = bytes.len() <= MAX_HIGHLIGHT_LINE;
                    let found = match &view.quick_find {
                        Some(m) if short => visible_matches(m),
                        _ => Vec::new(),
                    };
                    // Only matched lines can hold search matches.
                    let searched = match &view.search_highlight {
                        Some(m) if highlight_matches && short && kind.matched => visible_matches(m),
                        _ => Vec::new(),
                    };
                    // Highlighters and color labels (klogg: not on lines
                    // selected whole, which are drawn reversed).
                    let (line_colors, spans) = if colouring
                        && short
                        && !outside
                        && !view.selection.is_line_selected(row)
                    {
                        colored_columns(&log, line, &highlighters, &labels, ansi, &vp, &map)
                    } else {
                        (None, Vec::new())
                    };
                    // Color Lines (#42): the line's background, and its
                    // text colour unless a highlighter gives one.
                    let line_colors =
                        match color_lines.color_of(line).and_then(|c| line_styles.get(c)) {
                            Some(style) if !outside && !view.selection.is_line_selected(row) => {
                                let found = line_colors.unwrap_or_default();
                                Some(Colors {
                                    fore: found.fore.or(style.fore),
                                    back: style.back.or(found.back),
                                })
                            }
                            _ => line_colors,
                        };
                    let line_fg = if outside {
                        muted
                    } else if kind.context {
                        // Context lines are dimmed; highlighters still show.
                        line_colors
                            .and_then(|c| c.fore)
                            .map_or(fg, hsla)
                            .opacity(CONTEXT_OPACITY)
                    } else {
                        line_colors.and_then(|c| c.fore).map_or(fg, hsla)
                    };
                    let hidden_before = if part == 0 {
                        view.hidden_before(line)
                    } else {
                        0
                    };
                    let gap = hidden_before > 0
                        || view.filtered
                            && part == 0
                            && row > 0
                            && filter.is_some_and(|f| {
                                f.has_extra() && f.line_at(row - 1).is_some_and(|l| l + 1 != line)
                            });
                    // Folded stack traces (#53): how many lines the row has.
                    let folded_label = view
                        .folded
                        .as_ref()
                        .map(|c| {
                            c.iter_from(line + 1)
                                .enumerate()
                                .take_while(|&(i, l)| l == line + 1 + i)
                                .take(kloggr_core::format::RECORD_LIMIT)
                                .count()
                        })
                        .filter(|&n| n > 0)
                        .map(|n| {
                            let text = if n == 1 {
                                tr!("+1 line").to_string()
                            } else {
                                tr!("+{count} lines", count = n).to_string()
                            };
                            metrics.shape(window, text.into(), muted)
                        });
                    let hidden_label = (hidden_before > 0).then(|| {
                        let text = if hidden_before == 1 {
                            tr!("1 hidden line").to_string()
                        } else {
                            tr!("{count} hidden lines", count = hidden_before).to_string()
                        };
                        metrics.shape(window, text.into(), muted)
                    });
                    // A separator under the line, or in the filtered view
                    // under the last line shown before it (#48).
                    let separator = last_part && !view.separators.is_empty() && {
                        let next = if view.mapped() {
                            view.line_of(row + 1, cx).unwrap_or(usize::MAX)
                        } else {
                            line + 1
                        };
                        let i = view.separators.partition_point(|&s| s < line);
                        view.separators.get(i).is_some_and(|&s| s < next)
                    };
                    let runs = text_runs(&shown_text, line_fg, &spans);
                    // Right-to-left text in visual order; the column ranges
                    // above are logical (variar/klogg#839).
                    let frozen = vp.frozen();
                    let visual =
                        text::VisualLine::new(&shown_text, &[frozen][..usize::from(frozen > 0)]);
                    let to_visual = |ranges: Vec<(usize, usize)>| -> Vec<(usize, usize)> {
                        if !visual.is_reordered() {
                            return ranges;
                        }
                        ranges
                            .into_iter()
                            .flat_map(|(from, to)| visual.visual_ranges(from, to))
                            .collect()
                    };
                    let (highlight, found, searched) =
                        (to_visual(highlight), to_visual(found), to_visual(searched));
                    // A wrapped line's number and bullet are on its first row.
                    let first_part = part == 0;
                    out.push(Row {
                        y,
                        number: (numbers && first_part)
                            .then(|| metrics.shape(window, (line + 1).to_string().into(), muted)),
                        text: visual
                            .pieces
                            .iter()
                            .map(|p| {
                                let runs = slice_runs(&runs, p.bytes.clone());
                                let mut piece = shown_text[p.bytes.clone()].to_owned();
                                if let Some(m) = p.mirror {
                                    piece.replace_range(..m.len_utf8(), m.encode_utf8(&mut [0; 4]));
                                }
                                (p.col, metrics.shape_runs(window, piece.into(), &runs))
                            })
                            .collect(),
                        highlight,
                        found,
                        searched,
                        line_back: line_colors.and_then(|c| c.back).map(hsla),
                        colored: spans
                            .iter()
                            .filter_map(|(from, to, c)| Some((*from, *to, hsla(c.back?))))
                            .chain(note_ranges(&view.notes, line, &vp, note_bg, &map))
                            .flat_map(|(from, to, c)| {
                                visual
                                    .visual_ranges(from, to)
                                    .into_iter()
                                    .map(move |(from, to)| (from, to, c))
                            })
                            .collect(),
                        kind: if first_part {
                            kind
                        } else {
                            LineKind::default()
                        },
                        gap,
                        hidden_label,
                        folded_label,
                        separator,
                        cells: trow.as_ref().is_some_and(|t| t.split),
                    });
                }
            }

            // Table mode: the header, and the columns' edges for the mouse.
            let header_bounds = table_mode
                .then(|| Bounds::from_corners(bounds.origin, point(text_right, header_bottom)));
            let header = header_bounds.and_then(|hb| {
                let t = view.table.as_ref()?;
                let vp = view.viewport;
                let names = t.header_marked(&table_columns, &view.marks);
                let (shown, _) = screen_text_by(&vp, |from, n| {
                    text::window(kloggr_core::Encoding::UTF_8, names.as_bytes(), from, n)
                });
                let pieces = text::grid_segments(&shown)
                    .into_iter()
                    .map(|(col, bytes)| {
                        (
                            col,
                            metrics.shape(window, shown[bytes].to_owned().into(), fg),
                        )
                    })
                    .collect();
                let (frozen, left) = (vp.frozen(), vp.left());
                let screen = |t: usize| -> Option<usize> {
                    if t < frozen {
                        Some(t)
                    } else if t >= frozen + left {
                        Some(t - left)
                    } else {
                        None
                    }
                };
                let x_of = |col: f32| text_left + metrics.char_width * col;
                let starts = table_rows::column_starts(&table_columns);
                let n = table_columns.len();
                let mut rules = Vec::new();
                let before = std::mem::take(&mut view.header_cols);
                for (i, c) in table_columns.iter().enumerate() {
                    let last = i + 1 == n;
                    let right = if last {
                        text_right
                    } else {
                        // The middle of the gap after the cell.
                        match screen(starts[i] + c.width + 1) {
                            Some(col) => x_of(col as f32 + 0.5),
                            None => continue,
                        }
                    };
                    let left_x = screen(starts[i]).map_or(x_of(frozen as f32), |c| x_of(c as f32));
                    if left_x >= text_right {
                        break;
                    }
                    if !last && right < text_right {
                        rules.push(right);
                    }
                    view.header_cols.push(HeaderCol {
                        field: c.field,
                        left: left_x,
                        right: right.min(text_right),
                        last,
                    });
                }
                // The filter boxes follow the columns: drawn again when
                // they moved (scrolled, resized).
                let origin = Some((bounds.origin, metrics.line_height));
                if view.marks.filter_row
                    && (before != view.header_cols || view.header_origin != origin)
                {
                    // A notify while drawing is lost with the frame: notify
                    // once it is drawn.
                    let id = cx.entity_id();
                    cx.defer(move |cx| cx.notify(id));
                }
                view.header_origin = origin;
                let drop = match view.grab {
                    Some(MouseGrab::HeaderMove { x0, at, .. })
                        if (at - x0).abs() > HEADER_EDGE_GRAB =>
                    {
                        view.header_drop(at).map(|(x, _)| x)
                    }
                    _ => None,
                };
                Some(HeaderFrame {
                    bounds: hb,
                    text: pieces,
                    rules,
                    drop,
                })
            });

            // Scrollbars: tracks on the right and bottom, thumbs sized by the
            // visible fraction.
            let vp = view.viewport;
            let vtrack = Bounds::from_corners(
                point(bounds.right() - SCROLLBAR, bounds.top()),
                point(bounds.right(), bottom),
            );
            let total = vp.line_count() as f64;
            let vthumb_h = if total > 0. {
                (vtrack.size.height * (vp.rows() / total).min(1.) as f32).max(MIN_THUMB)
            } else {
                vtrack.size.height
            };
            let vratio = if vp.max_top() > 0. {
                (vp.top() / vp.max_top()) as f32
            } else {
                0.
            };
            let vthumb = Bounds::new(
                point(
                    vtrack.left(),
                    vtrack.top() + (vtrack.size.height - vthumb_h) * vratio,
                ),
                size(SCROLLBAR, vthumb_h),
            );
            // Empty without the bar: nothing to draw or click.
            let htrack = Bounds::from_corners(
                point(text_bounds.left(), bottom),
                point(bounds.right() - SCROLLBAR, bounds.bottom()),
            );
            let total_cols = if text_wrap {
                vp.cols().max(1) as f32
            } else {
                vp.max_cols().max(vp.cols()).max(1) as f32
            };
            let hthumb_w =
                (htrack.size.width * (vp.cols() as f32 / total_cols).min(1.)).max(MIN_THUMB);
            let hratio = if vp.max_left() > 0 {
                vp.left() as f32 / vp.max_left() as f32
            } else {
                0.
            };
            let hthumb = Bounds::new(
                point(
                    htrack.left() + (htrack.size.width - hthumb_w) * hratio,
                    htrack.top(),
                ),
                size(hthumb_w, htrack.size.height),
            );

            let layout = Layout {
                text: text_bounds,
                bullets,
                line_height: metrics.line_height,
                char_width: metrics.char_width,
                vtrack,
                vthumb,
                htrack,
                hthumb,
                overview: overview_bounds,
                // klogg: no frozen columns with text wrap.
                separator: (view.freeze.enabled && !text_wrap && !table_mode)
                    .then(|| text_bounds.left() + metrics.char_width * vp.frozen()),
                header: header_bounds,
            };
            view.layout = Some(layout);
            let overview = overview_bounds.and_then(|bar| {
                let height = f32::from(bar.size.height).floor().max(0.) as usize;
                let ticks = view.overview_ticks(height, cx)?;
                // The visible part of the file (klogg: `getViewLines`), in
                // file lines: rows differ when lines are hidden (#10).
                let lines = view.log.as_ref().map_or(0, |l| l.line_count());
                let rows = vp.line_count();
                let first = vp.first_line();
                let shown = (vp.rows().ceil() as usize).min(rows);
                let (top, bottom) = if view.hidden.is_some() || view.order.is_some() {
                    let line = |row: usize| view.line_of(row, cx).unwrap_or(lines);
                    let last = (first + shown).min(rows).saturating_sub(1);
                    // Newest first, the last row shown is the oldest.
                    let (a, b) = (line(first), line(last));
                    (
                        overview::y_of_line(a.min(b), lines, height),
                        overview::y_of_line(a.max(b) + 1, lines, height),
                    )
                } else {
                    let top = overview::y_of_line(first, lines, height);
                    (top, top + overview::y_of_line(shown, lines, height))
                };
                let flash = view
                    .overview_flash
                    .map(|(line, step)| (overview::y_of_line(line, lines, height), step));
                let separators = view
                    .separators
                    .iter()
                    .map(|&s| overview::y_of_line(s, lines, height))
                    .collect();
                Some(OverviewFrame {
                    ticks,
                    view: (top, bottom.min(height.saturating_sub(1))),
                    flash,
                    separators,
                })
            });
            Frame {
                hitbox,
                layout,
                header,
                gutter,
                rows: out,
                focused,
                overview,
            }
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        let colors = Preferences::view_colors(cx);
        let theme = cx.theme();
        let (bg, gutter_bg, border, selection, selection_unfocused, track, thumb) = (
            colors.background,
            colors.gutter,
            colors.border,
            Preferences::selection(theme.selection, cx),
            Preferences::selection(theme.selection, cx).opacity(0.5),
            theme.scrollbar,
            theme.scrollbar_thumb,
        );
        let marked_bg = Preferences::marked_line(theme.blue, cx);
        // Green: blue is the marks' colour.
        let separator_color = theme.green;
        let found_bg = Preferences::quickfind_highlight(theme.yellow, cx);
        let fg = colors.text;
        let search_bg = Preferences::search_highlight(theme.cyan, cx);
        let bullet_colors = BulletColors {
            matched: theme.red,
            marked: Preferences::mark_color(theme.blue, cx),
            both: theme.magenta,
            separator: separator_color,
        };
        let layout = frame.layout;
        let lh = layout.line_height;

        window.paint_quad(fill(bounds, bg));
        window.paint_quad(fill(frame.gutter, gutter_bg));
        for x in [layout.bullets.right(), frame.gutter.right()] {
            window.paint_quad(fill(
                Bounds::new(
                    point(x, bounds.top()),
                    size(px(1.), frame.gutter.size.height),
                ),
                border,
            ));
        }

        let highlight = if frame.focused {
            selection
        } else {
            selection_unfocused
        };
        window.with_content_mask(
            Some(gpui::ContentMask {
                bounds: Bounds::from_corners(bounds.origin, layout.text.bottom_right()),
            }),
            |window| {
                for row in &frame.rows {
                    if let Some(back) = row.line_back {
                        let w = layout.text.size.width;
                        window.paint_quad(fill(
                            Bounds::new(point(layout.text.left(), row.y), size(w, lh)),
                            back,
                        ));
                    }
                    if let Some(back) = marked_bg.filter(|_| row.kind.marked) {
                        let w = layout.text.size.width;
                        window.paint_quad(fill(
                            Bounds::new(point(layout.text.left(), row.y), size(w, lh)),
                            back,
                        ));
                    }
                    for &(from, to, back) in &row.colored {
                        let x = layout.text.left() + layout.char_width * from;
                        let w = layout.char_width * (to - from);
                        window.paint_quad(fill(Bounds::new(point(x, row.y), size(w, lh)), back));
                    }
                    for &(from, to) in &row.searched {
                        let x = layout.text.left() + layout.char_width * from;
                        let w = layout.char_width * (to - from);
                        window
                            .paint_quad(fill(Bounds::new(point(x, row.y), size(w, lh)), search_bg));
                    }
                    for &(from, to) in &row.found {
                        let x = layout.text.left() + layout.char_width * from;
                        let w = layout.char_width * (to - from);
                        window
                            .paint_quad(fill(Bounds::new(point(x, row.y), size(w, lh)), found_bg));
                    }
                    for &(from, to) in &row.highlight {
                        let x = layout.text.left() + layout.char_width * from;
                        let w = layout.char_width * (to - from);
                        window
                            .paint_quad(fill(Bounds::new(point(x, row.y), size(w, lh)), highlight));
                    }
                    paint_bullet(window, &layout, row, &bullet_colors);
                    if row.separator {
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left(), row.y + lh - SEPARATOR_HEIGHT),
                                size(layout.text.right() - bounds.left(), SEPARATOR_HEIGHT),
                            ),
                            separator_color,
                        ));
                    }
                    if row.gap {
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left(), row.y),
                                size(layout.text.right() - bounds.left(), px(1.)),
                            ),
                            border,
                        ));
                    }
                    // On the gap line, at the right, over the text.
                    if let Some(label) = &row.hidden_label {
                        let pad = px(6.);
                        let h = lh * 0.8;
                        let x = layout.text.right() - label.width - pad * 3.;
                        // Inside the view on the first row.
                        let center = row.y.max(layout.text.top() + h / 2.);
                        let top = center - h / 2.;
                        window.paint_quad(
                            fill(
                                Bounds::new(point(x - pad, top), size(label.width + pad * 2., h)),
                                bg,
                            )
                            .corner_radii(h / 2.)
                            .border_widths(px(1.))
                            .border_color(border),
                        );
                        label
                            .paint(
                                point(x, center - lh / 2.),
                                lh,
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            )
                            .ok();
                    }
                    if let Some(label) = &row.folded_label {
                        let pad = px(6.);
                        let h = lh * 0.8;
                        let x = layout.text.right() - label.width - pad * 3.;
                        let top = row.y + (lh - h) / 2.;
                        window.paint_quad(
                            fill(
                                Bounds::new(point(x - pad, top), size(label.width + pad * 2., h)),
                                bg,
                            )
                            .corner_radii(h / 2.)
                            .border_widths(px(1.))
                            .border_color(border),
                        );
                        label
                            .paint(point(x, row.y), lh, TextAlign::Left, None, window, cx)
                            .ok();
                    }
                    if let Some(number) = &row.number {
                        let x = frame.gutter.right() - GUTTER_PAD - number.width;
                        number
                            .paint(point(x, row.y), lh, TextAlign::Left, None, window, cx)
                            .ok();
                    }
                }
            },
        );
        window.with_content_mask(
            Some(gpui::ContentMask {
                bounds: layout.text,
            }),
            |window| {
                for row in &frame.rows {
                    for (col, piece) in &row.text {
                        piece
                            .paint(
                                point(layout.text.left() + layout.char_width * *col, row.y),
                                lh,
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            )
                            .ok();
                    }
                }
            },
        );

        // Table mode (#53): the header, and rules between the columns.
        if let Some(h) = &frame.header {
            window.paint_quad(fill(
                Bounds::from_corners(
                    point(bounds.left(), h.bounds.top()),
                    point(layout.text.right(), h.bounds.bottom()),
                ),
                gutter_bg,
            ));
            window.with_content_mask(
                Some(gpui::ContentMask {
                    bounds: Bounds::from_corners(
                        point(layout.text.left(), h.bounds.top()),
                        h.bounds.bottom_right(),
                    ),
                }),
                |window| {
                    for (col, piece) in &h.text {
                        piece
                            .paint(
                                point(
                                    layout.text.left() + layout.char_width * *col,
                                    h.bounds.top(),
                                ),
                                lh,
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            )
                            .ok();
                    }
                },
            );
            window.paint_quad(fill(
                Bounds::new(
                    point(bounds.left(), h.bounds.bottom() - px(1.)),
                    size(layout.text.right() - bounds.left(), px(1.)),
                ),
                border,
            ));
            // Across the header and the rows that split (not the lines
            // drawn whole, like stack traces).
            let spans = std::iter::once((h.bounds.top(), h.bounds.size.height)).chain(
                frame
                    .rows
                    .iter()
                    .filter(|r| r.cells && r.y < layout.text.bottom())
                    .map(|r| (r.y, lh.min(layout.text.bottom() - r.y))),
            );
            for (y, height) in spans {
                for &x in &h.rules {
                    window.paint_quad(fill(Bounds::new(point(x, y), size(px(1.), height)), border));
                }
            }
            if let Some(x) = h.drop {
                window.paint_quad(fill(
                    Bounds::new(
                        point(x - px(1.), h.bounds.top()),
                        size(px(2.), layout.text.bottom() - h.bounds.top()),
                    ),
                    cx.theme().primary,
                ));
            }
        }

        // klogg draws the frozen part and the scrolled part side by side;
        // a line marks where scrolling starts.
        if let Some(x) = layout.separator {
            window.paint_quad(fill(
                Bounds::new(
                    point(x, layout.text.top()),
                    size(px(1.), layout.text.size.height),
                ),
                fg.opacity(0.4),
            ));
        }

        if let (Some(bar), Some(o)) = (layout.overview, &frame.overview) {
            paint_overview(window, bar, o, &bullet_colors, gutter_bg, border, fg);
        }

        window.paint_quad(fill(layout.vtrack, track));
        window.paint_quad(fill(layout.htrack, track));
        window.paint_quad(fill(layout.vthumb, thumb));
        window.paint_quad(fill(layout.hthumb, thumb));

        if frame.hitbox.is_hovered(window) {
            let over_text = window.mouse_position();
            let view = self.view.read(cx);
            let on_edge = layout.header.is_some_and(|h| h.contains(&over_text))
                && view
                    .header_col_at(over_text.x)
                    .is_some_and(|(_, edge)| edge);
            let style = if layout.over_separator(over_text)
                || on_edge
                || matches!(
                    view.grab,
                    Some(MouseGrab::Separator | MouseGrab::HeaderResize { .. })
                ) {
                CursorStyle::ResizeLeftRight
            } else if layout.text.contains(&over_text) {
                CursorStyle::IBeam
            } else {
                CursorStyle::Arrow
            };
            window.set_cursor_style(style, &frame.hitbox);
        }

        // Mouse handling is registered on the window, not the hitbox, so that
        // drags keep working outside the view.
        let hitbox = frame.hitbox.clone();
        let view = self.view.clone();
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            let button = e.button == MouseButton::Left
                || (e.button == MouseButton::Middle && BLOCK_WITH_MIDDLE);
            if phase.bubble() && button && hitbox.is_hovered(window) {
                view.update(cx, |v, cx| v.on_mouse_down(e, window, cx));
            }
        });
        // Before the context menu's own listener (registered by the parent
        // before this element painted, so it bubbles later).
        let hitbox = frame.hitbox.clone();
        let view = self.view.clone();
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && e.button == MouseButton::Right && hitbox.is_hovered(window) {
                view.update(cx, |v, cx| v.on_right_mouse_down(e, window, cx));
            }
        });
        let view = self.view.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() {
                view.update(cx, |v, cx| v.on_mouse_move(e, window, cx));
            }
        });
        let view = self.view.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase.bubble() {
                view.update(cx, |v, cx| v.on_mouse_up(e, window, cx));
            }
        });
        let hitbox = frame.hitbox.clone();
        let view = self.view.clone();
        window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
            if phase.bubble() && hitbox.should_handle_scroll(window) {
                view.update(cx, |v, cx| v.on_scroll(e, window, cx));
            }
        });
    }
}

/// Highlighter and color-label colours of `line`: the whole line's colours,
/// and the visible coloured parts as screen columns (klogg: the
/// `highlighterMatches` of `drawTextArea`).
/// The screen columns of the notes on `line`, with their background (a
/// stronger one for the selected note).
fn note_ranges(
    notes: &[NoteSpan],
    line: usize,
    vp: &Viewport,
    back: Hsla,
    map: &dyn Fn(std::ops::Range<usize>) -> Vec<std::ops::Range<usize>>,
) -> Vec<(usize, usize, Hsla)> {
    notes
        .iter()
        .filter(|n| n.lines.contains(&line))
        .flat_map(|n| {
            let back = if n.selected { back.opacity(2.) } else { back };
            let ranges = match &n.cols {
                Some(c) => map(c.clone())
                    .into_iter()
                    .flat_map(|c| vp.screen_ranges(c))
                    .collect(),
                None => vec![(0, vp.cols() + 1)],
            };
            ranges.into_iter().map(move |(from, to)| (from, to, back))
        })
        .collect()
}

fn colored_columns(
    log: &LogFile,
    line: usize,
    highlighters: &CompiledSet,
    labels: &CompiledSet,
    ansi: Option<AnsiColors>,
    vp: &Viewport,
    map: &dyn Fn(std::ops::Range<usize>) -> Vec<std::ops::Range<usize>>,
) -> (Option<Colors>, Vec<(usize, usize, Colors)>) {
    let Some(text) = log.line_text(line) else {
        return (None, Vec::new());
    };
    let ansi = ansi.map(|a| {
        move || {
            log.ansi_spans(line)
                .into_iter()
                .map(|s| a.span(s))
                .collect()
        }
    });
    let found = kloggr_core::highlight::color_line(&text, highlighters, labels, ansi);
    let columns = text::column_ranges(&text, &found.spans.ranges());
    let spans = found
        .spans
        .with_ranges(columns)
        .into_vec()
        .into_iter()
        .flat_map(|s| {
            map(s.range)
                .into_iter()
                .flat_map(|c| vp.screen_ranges(c))
                .map(move |(from, to)| (from, to, s.colors))
        })
        .collect();
    (found.line, spans)
}

/// How ANSI colours are drawn (Options > View > ANSI colours > Show
/// colours, #44): on a dark or a light background.
#[derive(Clone, Copy)]
struct AnsiColors {
    dark: bool,
}

impl AnsiColors {
    fn span(self, s: kloggr_core::ansi::AnsiSpan) -> kloggr_core::highlight::Span {
        kloggr_core::ansi::colored_span(s, self.dark)
    }
}

/// The text drawn for a line, one char per screen column: the frozen
/// columns (padded to their width), then the scrolled ones. Also returns
/// the line's width in columns as far as known, to bound scrolling.
/// Whether the horizontal scrollbar is shown: some line is wider than the
/// `cols` on screen, or the view is scrolled sideways. Never with text wrap.
fn needs_hscrollbar(vp: &Viewport, cols: usize, text_wrap: bool) -> bool {
    !text_wrap && (vp.max_cols() > cols || vp.left() > 0)
}

fn screen_text(log: &LogFile, bytes: &[u8], vp: &Viewport) -> (String, usize) {
    screen_text_by(vp, |from, n| text::window(log.encoding(), bytes, from, n))
}

/// [`screen_text`] with `window` giving columns `from..from + n` of the
/// row (a line, or a table row, #53).
fn screen_text_by(
    vp: &Viewport,
    window: impl Fn(usize, usize) -> text::DisplayWindow,
) -> (String, usize) {
    let frozen = vp.frozen();
    let start = frozen + vp.left();
    let scrolled = window(start, vp.window_end() - start);
    let seen = scrolled
        .total_cols
        .unwrap_or(start + text::columns(&scrolled.text) + 1);
    if frozen == 0 {
        return (scrolled.text, seen);
    }
    let mut out = window(0, frozen).text;
    // A wide character cut by the separator would overlap the scrolled part.
    while text::columns(&out) > frozen {
        out.pop();
    }
    let pad = frozen.saturating_sub(text::columns(&out));
    out.extend(std::iter::repeat_n(' ', pad));
    out.push_str(&scrolled.text);
    (out, seen)
}

/// A screen row of a log view: a line, or with text wrap a part of one.
struct ScreenRow<'a> {
    row: usize,
    /// The file line.
    line: usize,
    /// As shown (see [`LogFile::text_line`]).
    bytes: std::borrow::Cow<'a, [u8]>,
    /// Which part of the wrapped line (0 without wrap).
    part: usize,
    /// The last part of the line (always without wrap).
    last_part: bool,
    /// The viewport the part is drawn with (see [`Viewport::wrapped`]).
    vp: Viewport,
    y: Pixels,
}

/// Columns of `bytes` that matter for wrapping: up to what fills the view
/// (`rows` × `cols`), so that a huge line costs no more than a screen.
fn wrap_width(log: &LogFile, bytes: &[u8], rows: f64, cols: usize) -> usize {
    let cap = (rows.ceil() as usize + 1) * cols.max(1);
    let w = text::window(log.encoding(), bytes, 0, cap);
    w.total_cols.unwrap_or(cap).min(cap)
}

/// Text runs for `text` (one char per column): `fg`, except in `spans`
/// (column ranges) with a foreground colour.
fn text_runs(text: &str, fg: Hsla, spans: &[(usize, usize, Colors)]) -> Vec<(usize, Hsla)> {
    let byte = |col: usize| text::byte_at_column(text, col);
    let mut runs = Vec::new();
    let mut at = 0;
    for &(from, to, colors) in spans {
        let Some(fore) = colors.fore else { continue };
        let (start, end) = (byte(from), byte(to));
        if start >= end {
            continue;
        }
        if start > at {
            runs.push((start - at, fg));
        }
        runs.push((end - start, hsla(fore)));
        at = end;
    }
    if at < text.len() || runs.is_empty() {
        runs.push((text.len() - at, fg));
    }
    runs
}

/// The part of `runs` (lengths covering a text) inside byte range `bytes`.
fn slice_runs(runs: &[(usize, Hsla)], bytes: std::ops::Range<usize>) -> Vec<(usize, Hsla)> {
    let mut out = Vec::new();
    let mut at = 0;
    for &(len, color) in runs {
        let (start, end) = (at.max(bytes.start), (at + len).min(bytes.end));
        if start < end {
            out.push((end - start, color));
        }
        at += len;
    }
    out
}

struct BulletColors {
    matched: Hsla,
    marked: Hsla,
    /// Marked and matched (klogg: `markedMatchBrush`).
    both: Hsla,
    /// Separators (#48).
    separator: Hsla,
}

/// klogg's overview bar (`OverviewWidget::paintEvent`): a separator, the
/// match and mark ticks inset by a margin, and lines around the visible part.
fn paint_overview(
    window: &mut Window,
    bar: Bounds<Pixels>,
    frame: &OverviewFrame,
    colors: &BulletColors,
    bg: Hsla,
    border: Hsla,
    fg: Hsla,
) {
    window.paint_quad(fill(bar, bg));
    window.paint_quad(fill(
        Bounds::new(bar.origin, size(px(1.), bar.size.height)),
        border,
    ));
    let tick = |window: &mut Window, y: usize, color: Hsla| {
        let left = bar.left() + px(1.) + OVERVIEW_MARGIN;
        let width = bar.size.width - px(2.) - OVERVIEW_MARGIN * 2.;
        window.paint_quad(fill(
            Bounds::new(point(left, bar.top() + px(y as f32)), size(width, px(1.))),
            color,
        ));
    };
    for t in &frame.ticks.matches {
        tick(window, t.y, colors.matched.opacity(t.opacity()));
    }
    for t in &frame.ticks.marks {
        tick(window, t.y, colors.marked.opacity(t.opacity()));
    }
    // Separators: across the whole bar, 2 px.
    for &y in &frame.separators {
        window.paint_quad(fill(
            Bounds::new(
                point(bar.left() + px(1.), bar.top() + px(y as f32)),
                size(bar.size.width - px(1.), SEPARATOR_HEIGHT),
            ),
            colors.separator,
        ));
    }
    // The visible part: a light band between two lines.
    let (top, bottom) = frame.view;
    let y = |row: usize| bar.top() + px(row as f32);
    window.paint_quad(fill(
        Bounds::from_corners(
            point(bar.left() + px(1.), y(top)),
            point(bar.right(), y(bottom) + px(1.)),
        ),
        fg.opacity(0.08),
    ));
    for row in [top, bottom] {
        window.paint_quad(fill(
            Bounds::new(
                point(bar.left() + px(1.), y(row)),
                size(bar.size.width - px(1.), px(1.)),
            ),
            fg.opacity(0.7),
        ));
    }
    // klogg: a purple box around the line hovered in the filtered view,
    // shrinking from the bar's width.
    if let Some((row, step)) = frame.flash {
        let color: Hsla = gpui::rgb(0x572F80).into();
        let inset = px(1. + f32::from(step) * 1.5).min(bar.size.width / 3.);
        let half_h = px(4. - f32::from(step).min(2.));
        let rect = Bounds::from_corners(
            point(bar.left() + inset, y(row) - half_h),
            point(bar.right() - inset, y(row) + half_h + px(1.)),
        );
        let t = px(2.);
        for edge in [
            Bounds::new(rect.origin, size(rect.size.width, t)),
            Bounds::new(
                point(rect.left(), rect.bottom() - t),
                size(rect.size.width, t),
            ),
            Bounds::new(rect.origin, size(t, rect.size.height)),
            Bounds::new(
                point(rect.right() - t, rect.top()),
                size(t, rect.size.height),
            ),
        ] {
            window.paint_quad(fill(edge, color));
        }
    }
}

/// klogg's bullets (`AbstractLogView::drawTextArea`): an arrow on marked
/// lines, blue or, if the line also matches, magenta; a red dot on lines
/// that only match.
fn paint_bullet(window: &mut Window, layout: &Layout, row: &Row, colors: &BulletColors) {
    let left = layout.bullets.left();
    let mid_x = left + BULLET_WIDTH / 2.;
    let mid_y = row.y + layout.line_height / 2.;
    if row.kind.marked {
        let color = if row.kind.matched {
            colors.both
        } else {
            colors.marked
        };
        // Shaft from the left edge, head pointing at the line number.
        let (shaft, head) = (px(2.), px(4.5));
        let mut arrow = gpui::PathBuilder::fill();
        arrow.move_to(point(left + px(1.), mid_y - shaft));
        arrow.line_to(point(mid_x, mid_y - shaft));
        arrow.line_to(point(mid_x, mid_y - head));
        arrow.line_to(point(layout.bullets.right() - px(1.), mid_y));
        arrow.line_to(point(mid_x, mid_y + head));
        arrow.line_to(point(mid_x, mid_y + shaft));
        arrow.line_to(point(left + px(1.), mid_y + shaft));
        arrow.close();
        if let Ok(path) = arrow.build() {
            window.paint_path(path, color);
        }
    } else if row.kind.matched {
        let r = px(3.);
        let dot = Bounds::from_corners(point(mid_x - r, mid_y - r), point(mid_x + r, mid_y + r));
        window.paint_quad(fill(dot, colors.matched).corner_radii(r));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, ScrollDelta, TestAppContext, VisualTestContext};
    use std::cell::RefCell;
    use std::io::Write;
    use std::rc::Rc;

    /// Show colours (#44): a line's ANSI colours at their columns, under the
    /// highlighters; a whole-line highlighter replaces them.
    #[test]
    fn ansi_colours_at_their_columns() {
        use kloggr_core::ansi::{AnsiColor, to_color};
        use kloggr_core::highlight::{Highlighter, HighlighterSet};
        let path = temp_log(
            "ansi-colours",
            "\t\x1b[31mERROR\x1b[0m ok \x1b[7mrev\nplain \x1b[32mx\n",
        );
        let log = LogFile::open(&path).unwrap().with_hide_ansi(true);
        std::fs::remove_file(path).unwrap();
        let mut vp = Viewport::default();
        vp.grow_max_cols(1000);
        vp.set_size(10, 5.0, 99);
        let ansi = Some(AnsiColors { dark: false });
        let empty = CompiledSet::default();
        let (line, spans) = colored_columns(&log, 0, &empty, &empty, ansi, &vp, &|r| vec![r]);
        assert_eq!(line, None);
        let red = to_color(AnsiColor::Basic(1), false);
        // The tab is 8 columns; "rev" is reversed: white on the text colour.
        let found: Vec<_> = spans.iter().map(|s| (s.0, s.1, s.2.fore)).collect();
        assert_eq!(
            found,
            [
                (8, 13, Some(red)),
                (17, 20, Some(Color::rgb(0xff, 0xff, 0xff)))
            ]
        );
        // Off: no colours.
        let (_, spans) = colored_columns(&log, 0, &empty, &empty, None, &vp, &|r| vec![r]);
        assert!(spans.is_empty());
        // A highlighter over a part wins there; a whole-line one replaces them.
        let mut set = HighlighterSet::new("s");
        set.highlighters.push(Highlighter {
            pattern: "RR".into(),
            match_only: true,
            ..Highlighter::default()
        });
        set.highlighters.push(Highlighter {
            pattern: "plain".into(),
            ..Highlighter::default()
        });
        let (compiled, _) = CompiledSet::compile(&set.highlighters);
        let (_, spans) = colored_columns(&log, 0, &compiled, &empty, ansi, &vp, &|r| vec![r]);
        let cols: Vec<_> = spans.iter().map(|s| (s.0, s.1)).collect();
        assert_eq!(cols, [(8, 9), (9, 11), (11, 13), (17, 20)]);
        let (line, spans) = colored_columns(&log, 1, &compiled, &empty, ansi, &vp, &|r| vec![r]);
        assert!(line.is_some() && spans.is_empty());
    }

    fn temp_log(name: &str, content: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("kloggr-view-{}-{name}", std::process::id()));
        std::fs::File::create(&path)
            .unwrap()
            .write_all(content.as_bytes())
            .unwrap();
        path
    }

    fn numbered(n: usize) -> String {
        (0..n).map(|i| format!("line {i} word_{i}\n")).collect()
    }

    fn open<'a>(
        cx: &'a mut TestAppContext,
        name: &str,
        content: &str,
    ) -> (Entity<LogView>, &'a mut VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.bind_keys(key_bindings());
        });
        let path = temp_log(name, content);
        let log = LogFile::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let (view, cx) = cx.add_window_view(|_, cx| LogView::new(cx));
        view.update_in(cx, |v, window, cx| {
            v.set_log(Some(Arc::new(log)), cx);
            window.focus(&v.focus, cx);
        });
        cx.run_until_parked();
        (view, cx)
    }

    /// Window coordinates of the middle of a display cell.
    fn layout(view: &Entity<LogView>, cx: &mut VisualTestContext) -> Layout {
        view.read_with(cx, |v, _| v.layout.expect("drawn"))
    }

    fn cell(layout: &Layout, row: f32, col: f32) -> Point<Pixels> {
        point(
            layout.text.left() + layout.char_width * (col + 0.5),
            layout.text.top() + layout.line_height * (row + 0.5),
        )
    }

    fn selection(view: &Entity<LogView>, cx: &mut VisualTestContext) -> Selection {
        view.read_with(cx, |v, _| v.selection.clone())
    }

    fn viewport(view: &Entity<LogView>, cx: &mut VisualTestContext) -> Viewport {
        view.read_with(cx, |v, _| v.viewport)
    }

    #[gpui::test]
    fn keyboard_navigation(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "keys.log", &numbered(1000));
        let page = viewport(&view, cx).page();
        assert!(page >= 5.0, "window too small: {page}");

        cx.simulate_keystrokes("down");
        assert_eq!(selection(&view, cx), Selection::Line(0));
        cx.simulate_keystrokes("j j k down");
        assert_eq!(selection(&view, cx), Selection::Line(2));
        cx.simulate_keystrokes("shift-down shift-down");
        assert_eq!(selection(&view, cx), Selection::range(2, 4));
        cx.simulate_keystrokes("shift-up shift-up shift-up");
        assert_eq!(selection(&view, cx), Selection::range(2, 1));

        cx.simulate_keystrokes("ctrl-end");
        cx.run_until_parked();
        assert_eq!(selection(&view, cx), Selection::Line(999));
        let vp = viewport(&view, cx);
        assert_eq!(vp.top(), vp.max_top());
        assert_eq!(vp.visible_lines().end, 1000);

        cx.simulate_keystrokes("ctrl-home");
        assert_eq!(selection(&view, cx), Selection::Line(0));
        assert_eq!(viewport(&view, cx).top(), 0.0);
        cx.simulate_keystrokes("pagedown pagedown pageup");
        assert_eq!(viewport(&view, cx).top(), page);
        // The selected line moves with the page (klogg issue #440), so the
        // arrows go on from there.
        let page_rows = page as usize;
        assert_eq!(selection(&view, cx), Selection::Line(page_rows));
        cx.simulate_keystrokes("down");
        assert_eq!(selection(&view, cx), Selection::Line(page_rows + 1));
        cx.simulate_keystrokes("pageup pageup");
        assert_eq!(selection(&view, cx), Selection::Line(0));
        assert_eq!(viewport(&view, cx).top(), 0.0);
        cx.simulate_keystrokes("shift-g");
        assert_eq!(selection(&view, cx), Selection::Line(999));

        // Moving past the bottom edge recenters (klogg `displayLine`).
        cx.simulate_keystrokes("ctrl-home");
        let rows = viewport(&view, cx).rows().floor() as usize;
        for _ in 0..rows {
            cx.simulate_keystrokes("down");
        }
        let vp = viewport(&view, cx);
        assert!(vp.visible_lines().contains(&rows), "{vp:?}");
        assert!(vp.top() > 0.0);
    }

    #[gpui::test]
    fn position_in_the_status_line(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "position.log", "a\tbé wide 漢字 x\nsecond\nthird\n");
        let l = layout(&view, cx);
        let status = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.position_status(cx));
        assert_eq!(status(cx), None);
        // A click: its line and column (1-based).
        cx.simulate_click(cell(&l, 1., 3.), Modifiers::none());
        assert_eq!(status(cx).as_deref(), Some("Line 2, column 4"));
        // Past the end of "second": after its last character (#184).
        cx.simulate_click(cell(&l, 1., 40.), Modifiers::none());
        assert_eq!(status(cx).as_deref(), Some("Line 2, column 7"));
        // Moved by the keyboard: the column isn't known.
        cx.simulate_keystrokes("down");
        assert_eq!(status(cx).as_deref(), Some("Line 3"));
        // Part of a line: characters, not columns. "a" + tab to column 8,
        // then "bé wide 漢字" (the two CJK characters take two columns each).
        cx.simulate_mouse_down(cell(&l, 0., 8.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(cell(&l, 0., 20.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(cell(&l, 0., 20.), MouseButton::Left, Modifiers::none());
        assert_eq!(selection(&view, cx), Selection::portion(0, 8, 20));
        assert_eq!(status(cx).as_deref(), Some("Line 1, column 9, 11 selected"));
        cx.simulate_keystrokes("shift-down shift-down");
        assert_eq!(status(cx).as_deref(), Some("3 lines selected"));
    }

    /// #52: Ctrl+click adds a line or takes it off, Ctrl+Shift+click adds
    /// the lines from the last one; Copy, Mark and Save selected take every
    /// range.
    #[gpui::test]
    fn ctrl_click_selects_several_ranges(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "ctrl-click.log", &numbered(20));
        let l = layout(&view, cx);
        let ctrl = Modifiers::secondary_key();
        let ctrl_shift = Modifiers {
            shift: true,
            ..Modifiers::secondary_key()
        };
        cx.simulate_click(cell(&l, 1., 1.), Modifiers::none());
        cx.simulate_click(cell(&l, 3., 1.), Modifiers::shift());
        cx.simulate_click(cell(&l, 6., 1.), ctrl);
        assert_eq!(selection(&view, cx).ranges(), vec![1..=3, 6..=6]);
        cx.simulate_click(cell(&l, 8., 1.), ctrl_shift);
        assert_eq!(selection(&view, cx).ranges(), vec![1..=3, 6..=8]);
        // Taken off a range.
        cx.simulate_click(cell(&l, 2., 1.), ctrl);
        assert_eq!(selection(&view, cx).ranges(), vec![1..=1, 3..=3, 6..=8]);
        let text = view
            .read_with(cx, |v, cx| v.selected_text(false, cx))
            .unwrap();
        assert_eq!(
            text,
            "line 1 word_1\nline 3 word_3\nline 6 word_6\nline 7 word_7\nline 8 word_8"
        );
        let status = view.read_with(cx, |v, cx| v.position_status(cx));
        assert_eq!(status.as_deref(), Some("5 lines selected"));
        // Save selected: every range.
        let out = std::env::temp_dir().join(format!("kloggr-view-{}-ranges", std::process::id()));
        view.update_in(cx, |v, window, cx| {
            let lines = v.lines_to_save(true, cx).unwrap();
            let log = v.log.clone().unwrap();
            v.start_save(log, out.clone(), lines, false, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            std::fs::read_to_string(&out).unwrap(),
            "line 1 word_1\nline 3 word_3\nline 6 word_6\nline 7 word_7\nline 8 word_8\n"
        );
        std::fs::remove_file(out).unwrap();
        // A plain click: one line again.
        cx.simulate_click(cell(&l, 5., 1.), Modifiers::none());
        assert_eq!(selection(&view, cx), Selection::Line(5));
        cx.simulate_click(cell(&l, 5., 1.), ctrl);
        assert_eq!(selection(&view, cx), Selection::None);
    }

    /// #51: Shift + right button dragged makes a block, which Copy takes
    /// column by column; a Shift + right click without a drag opens the
    /// menu as a right click does.
    #[cfg(not(target_os = "macos"))]
    #[gpui::test]
    fn shift_right_drag_selects_a_block(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "block.log", &numbered(20));
        let l = layout(&view, cx);
        let shift = Modifiers::shift();
        cx.simulate_mouse_down(cell(&l, 2., 5.), MouseButton::Right, shift);
        cx.simulate_mouse_move(cell(&l, 4., 7.), MouseButton::Right, shift);
        cx.simulate_mouse_up(cell(&l, 4., 7.), MouseButton::Right, shift);
        cx.run_until_parked();
        let block = Selection::Block {
            top: 2,
            bottom: 4,
            left: 5,
            right: 7,
        };
        assert_eq!(selection(&view, cx), block);
        let text = view
            .read_with(cx, |v, cx| v.selected_text(false, cx))
            .unwrap();
        assert_eq!(text, "2 w\n3 w\n4 w");
        let status = view.read_with(cx, |v, cx| v.position_status(cx));
        assert_eq!(status.as_deref(), Some("3 lines × 3 columns selected"));
        // Other items (Mark, Color lines, Save selected) use its whole lines.
        let lines = view.read_with(cx, |v, cx| v.selected_file_lines(cx));
        assert_eq!(lines, [2, 3, 4]);
        // A right click inside the block keeps it.
        cx.simulate_mouse_down(cell(&l, 3., 6.), MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(cell(&l, 3., 6.), MouseButton::Right, Modifiers::none());
        assert_eq!(selection(&view, cx), block);
        cx.simulate_keystrokes("escape");
        // A click without a drag: the menu, and the clicked line selected
        // as for a plain right click outside the selection.
        cx.simulate_mouse_down(cell(&l, 9., 1.), MouseButton::Right, shift);
        cx.simulate_mouse_up(cell(&l, 9., 1.), MouseButton::Right, shift);
        cx.run_until_parked();
        assert_eq!(selection(&view, cx), Selection::Line(9));
        let focus = view.read_with(cx, |v, _| v.focus.clone());
        assert!(
            !cx.update(|window, _| focus.is_focused(window)),
            "the menu has the focus"
        );
    }

    /// #51 review: the middle button (macOS, Windows) makes a block only
    /// once the mouse moves; a click without a drag is a plain click, not a
    /// 1×1 block.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    #[gpui::test]
    fn middle_click_without_a_drag_is_a_plain_click(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "middle.log", &numbered(20));
        let l = layout(&view, cx);
        let none = Modifiers::none();
        cx.simulate_mouse_down(cell(&l, 3., 4.), MouseButton::Middle, none);
        cx.simulate_mouse_up(cell(&l, 3., 4.), MouseButton::Middle, none);
        assert_eq!(selection(&view, cx), Selection::Line(3));
        cx.simulate_mouse_down(cell(&l, 2., 5.), MouseButton::Middle, none);
        cx.simulate_mouse_move(cell(&l, 4., 7.), MouseButton::Middle, none);
        cx.simulate_mouse_up(cell(&l, 4., 7.), MouseButton::Middle, none);
        let block = Selection::Block {
            top: 2,
            bottom: 4,
            left: 5,
            right: 7,
        };
        assert_eq!(selection(&view, cx), block);
    }

    #[gpui::test]
    fn right_click_selects_outside_the_selection(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "right.log", &numbered(100));
        let l = layout(&view, cx);
        let right = |cx: &mut VisualTestContext, row: f32, col: f32| {
            cx.simulate_mouse_down(cell(&l, row, col), MouseButton::Right, Modifiers::none());
            cx.simulate_mouse_up(cell(&l, row, col), MouseButton::Right, Modifiers::none());
        };
        // Nothing selected: the clicked line is.
        right(cx, 4., 1.);
        assert_eq!(selection(&view, cx), Selection::Line(4));
        cx.simulate_keystrokes("escape");
        // Inside a selection of several lines: kept.
        cx.simulate_click(cell(&l, 2., 1.), Modifiers::none());
        cx.simulate_click(cell(&l, 6., 1.), Modifiers::shift());
        right(cx, 3., 1.);
        assert_eq!(selection(&view, cx), Selection::range(2, 6));
        cx.simulate_keystrokes("escape");
        // Outside it: replaced by the clicked line.
        right(cx, 9., 1.);
        assert_eq!(selection(&view, cx), Selection::Line(9));
    }

    #[gpui::test]
    fn mouse_selection(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "mouse.log", &numbered(100));
        let l = layout(&view, cx);

        cx.simulate_click(cell(&l, 3., 2.), Modifiers::none());
        assert_eq!(selection(&view, cx), Selection::Line(3));

        // Drag on the same line: portion; to another line: whole lines.
        let start = cell(&l, 5., 1.);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(cell(&l, 5., 4.), MouseButton::Left, Modifiers::none());
        assert_eq!(selection(&view, cx), Selection::portion(5, 1, 4));
        cx.simulate_mouse_move(cell(&l, 8., 4.), MouseButton::Left, Modifiers::none());
        assert_eq!(selection(&view, cx), Selection::range(5, 8));
        cx.simulate_mouse_up(cell(&l, 8., 4.), MouseButton::Left, Modifiers::none());

        cx.simulate_click(cell(&l, 10., 0.), Modifiers::shift());
        assert_eq!(selection(&view, cx), Selection::range(5, 10));

        // Double click on "word_2" (columns 7..=12 of "line 2 word_2").
        let at = cell(&l, 2., 9.);
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        assert_eq!(selection(&view, cx), Selection::portion(2, 7, 12));

        cx.simulate_keystrokes("secondary-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("word_2")
        );
    }

    #[gpui::test]
    fn bullet_click_toggles_mark(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "bullets.log", &numbered(20));
        let filter = cx.new(|_| FilteredLines::new());
        view.update(cx, |v, cx| v.set_filter(filter.clone(), cx));
        cx.run_until_parked();
        let l = layout(&view, cx);
        let at = point(l.bullets.center().x, cell(&l, 3., 0.).y);
        cx.simulate_click(at, Modifiers::none());
        assert_eq!(
            filter.read_with(cx, |f, _| f.marks().iter().collect::<Vec<_>>()),
            [3]
        );
        // A margin click marks without selecting.
        assert_eq!(selection(&view, cx), Selection::None);
        cx.simulate_click(at, Modifiers::none());
        assert!(filter.read_with(cx, |f, _| f.marks().is_empty()));
    }

    #[gpui::test]
    fn overview_bar(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "overview.log", &numbered(10_000));
        // No filter: no bar.
        assert!(layout(&view, cx).overview.is_none());
        let filter = cx.new(|_| FilteredLines::new());
        view.update(cx, |v, cx| v.set_filter(filter.clone(), cx));
        filter.update(cx, |f, cx| {
            f.add_matches(&[100, 5000]);
            f.toggle_marks([9000], 10_000);
            cx.notify();
        });
        cx.run_until_parked();
        let l = layout(&view, cx);
        let bar = l.overview.expect("main view with a filter has a bar");
        assert!(l.text.right() <= bar.left() && bar.right() <= l.vtrack.left());
        let ticks = view.read_with(cx, |v, _| v.overview.clone().unwrap().1);
        let height = f32::from(bar.size.height).floor() as usize;
        let y = |line| overview::y_of_line(line, 10_000, height);
        assert_eq!(
            ticks.matches.iter().map(|t| t.y).collect::<Vec<_>>(),
            [y(100), y(5000)]
        );
        assert_eq!(
            ticks.marks.iter().map(|t| t.y).collect::<Vec<_>>(),
            [y(9000)]
        );

        // A click scrolls so that the line under it is centered, without
        // selecting; dragging keeps scrolling.
        let at = |frac: f32| point(bar.center().x, bar.top() + bar.size.height * frac);
        cx.simulate_mouse_down(at(0.5), MouseButton::Left, Modifiers::none());
        let vp = viewport(&view, cx);
        let middle = vp.top() + (vp.rows() / 2.).floor();
        assert!((middle - 5000.).abs() < 20., "{middle}");
        assert_eq!(selection(&view, cx), Selection::None);
        cx.simulate_mouse_move(at(0.25), MouseButton::Left, Modifiers::none());
        let vp = viewport(&view, cx);
        let middle = vp.top() + (vp.rows() / 2.).floor();
        assert!((middle - 2500.).abs() < 20., "{middle}");
        cx.simulate_mouse_up(at(0.25), MouseButton::Left, Modifiers::none());

        // New marks are drawn: the cache follows the filter.
        filter.update(cx, |f, cx| {
            f.toggle_marks([0], 10_000);
            cx.notify();
        });
        cx.run_until_parked();
        let ticks = view.read_with(cx, |v, _| v.overview.clone().unwrap().1);
        assert_eq!(ticks.marks.first().map(|t| t.y), Some(0));
    }

    #[gpui::test]
    fn copy_lines(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "copy.log", "a\tb\nsecond\r\nthird\n");
        let l = layout(&view, cx);
        cx.simulate_click(cell(&l, 0., 0.), Modifiers::none());
        cx.simulate_keystrokes("shift-down secondary-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("a\tb\nsecond")
        );
        cx.simulate_keystrokes("secondary-shift-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("1: a\tb\n2: second")
        );
        cx.simulate_keystrokes("secondary-a secondary-c");
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("a\tb\nsecond\nthird")
        );
    }

    #[gpui::test]
    fn big_copy_runs_in_background(cx: &mut TestAppContext) {
        let (_, cx) = open(cx, "unused.log", "");
        let path = temp_log("bigcopy.log", "a\nb ERR\nc\nd ERR\ne\n");
        let log = Arc::new(LogFile::open(&path).unwrap());
        std::fs::remove_file(path).unwrap();
        let filter = cx.new(|_| FilteredLines::new());
        filter.update(cx, |f, _| f.add_matches(&[1, 3]));
        let view = cx.new(|cx| {
            let mut v = LogView::filtered(cx);
            v.set_log(Some(log.clone()), cx);
            v.set_filter(filter.clone(), cx);
            v
        });
        view.update(cx, |v, cx| {
            v.selection = Selection::range(0, 1);
            assert_eq!(v.selection_bytes(cx), 12);
            v.copy_in_background(v.selection.clone(), true, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("2: b ERR\n4: d ERR")
        );
    }

    /// Export result's commands (#147): every row of the results, or the
    /// selected lines, whatever the selection.
    #[gpui::test]
    fn copy_all_rows_keeps_the_selection(cx: &mut TestAppContext) {
        let (_, cx) = open(cx, "unused2.log", "");
        let path = temp_log("copyall.log", "a ERR\nb\nc ERR\nd ERR\n");
        let log = Arc::new(LogFile::open(&path).unwrap());
        std::fs::remove_file(path).unwrap();
        let filter = cx.new(|_| FilteredLines::new());
        filter.update(cx, |f, _| f.add_matches(&[0, 2, 3]));
        let view = cx.new(|cx| {
            let mut v = LogView::filtered(cx);
            v.set_log(Some(log.clone()), cx);
            v.set_filter(filter.clone(), cx);
            v
        });
        let clipboard =
            |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|c| c.text());
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                assert_eq!(v.selected_lines(), 0);
                v.selection = Selection::range(1, 2);
                assert_eq!(v.selected_lines(), 2);
                v.copy_all(window, cx);
            })
        });
        assert_eq!(clipboard(cx).as_deref(), Some("a ERR\nc ERR\nd ERR"));
        assert_eq!(
            view.read_with(cx, |v, _| v.selection.clone()),
            Selection::range(1, 2)
        );
        cx.update(|window, cx| view.update(cx, |v, cx| v.copy_selection(false, window, cx)));
        assert_eq!(clipboard(cx).as_deref(), Some("c ERR\nd ERR"));
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    #[gpui::test]
    fn big_selection_skips_primary(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "primary.log", &numbered(10));
        view.update(cx, |v, cx| {
            v.limits.primary = 20;
            v.selection = Selection::range(0, 9);
            v.update_primary(cx);
        });
        assert_eq!(cx.update(|_, cx| cx.read_from_primary()), None);
        view.update(cx, |v, cx| {
            v.selection = Selection::Line(1);
            v.update_primary(cx);
        });
        assert_eq!(
            cx.update(|_, cx| cx.read_from_primary())
                .and_then(|c| c.text())
                .as_deref(),
            Some("line 1 word_1")
        );
    }

    #[gpui::test]
    fn wheel_sideways_with_shift_or_alt(cx: &mut TestAppContext) {
        let text: String = (0..100)
            .map(|i| format!("{i} {}\n", "x".repeat(500)))
            .collect();
        let (view, cx) = open(cx, "wide.log", &text);
        let l = layout(&view, cx);
        let at = cell(&l, 1., 1.);
        // Shift or Alt + wheel scrolls sideways (klogg: Alt).
        for modifiers in [Modifiers::shift(), Modifiers::alt()] {
            cx.simulate_event(ScrollWheelEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(0.), -l.char_width * 4.)),
                modifiers,
                ..Default::default()
            });
            assert_eq!(viewport(&view, cx).top(), 0.0, "not scrolled down");
            assert_eq!(viewport(&view, cx).left(), 4);
            cx.simulate_event(ScrollWheelEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(0.), l.char_width * 4.)),
                modifiers,
                ..Default::default()
            });
            assert_eq!(viewport(&view, cx).left(), 0);
        }
    }

    #[gpui::test]
    fn wheel_and_scrollbar(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "wheel.log", &numbered(10_000));
        let l = layout(&view, cx);
        let at = cell(&l, 1., 1.);
        cx.simulate_event(ScrollWheelEvent {
            position: at,
            delta: ScrollDelta::Lines(point(0., -3.)),
            ..Default::default()
        });
        assert_eq!(viewport(&view, cx).top(), 3.0);
        cx.simulate_event(ScrollWheelEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), l.line_height * 1.5)),
            ..Default::default()
        });
        assert_eq!(viewport(&view, cx).top(), 1.5);

        // Ctrl (Cmd) + wheel changes the font size instead of scrolling.
        let size =
            |cx: &mut VisualTestContext| cx.update(|_, cx| f32::from(cx.theme().mono_font_size));
        let before = size(cx);
        let zoom = |cx: &mut VisualTestContext, lines: f32| {
            cx.simulate_event(ScrollWheelEvent {
                position: at,
                delta: ScrollDelta::Lines(point(0., lines)),
                modifiers: gpui::Modifiers::secondary_key(),
                ..Default::default()
            })
        };
        // A wheel notch is one step, however many lines it scrolls.
        zoom(cx, 3.);
        assert_eq!(size(cx), before + 1.);
        assert_eq!(viewport(&view, cx).top(), 1.5, "not scrolled");
        zoom(cx, -3.);
        zoom(cx, -3.);
        zoom(cx, -3.);
        assert_eq!(size(cx), before - 2.);
        // A trackpad's pixels add up to a line per step.
        let pixels = |cx: &mut VisualTestContext, lines: f32| {
            cx.simulate_event(ScrollWheelEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(0.), l.line_height * lines)),
                modifiers: gpui::Modifiers::secondary_key(),
                ..Default::default()
            })
        };
        pixels(cx, 0.6);
        assert_eq!(size(cx), before - 2., "not a line yet");
        pixels(cx, 0.6);
        assert_eq!(size(cx), before - 1.);
        cx.update(|_, cx| assert_eq!(Preferences::get(cx).view.font_size, Some(before - 1.)));

        // Drag the vertical thumb to the bottom of its track.
        cx.run_until_parked();
        let layout = layout(&view, cx);
        let thumb = layout.vthumb.center();
        cx.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::none());
        let below = point(thumb.x, layout.vtrack.bottom() + px(50.));
        cx.simulate_mouse_move(below, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::none());
        let vp = viewport(&view, cx);
        assert_eq!(vp.top(), vp.max_top());
        assert_eq!(selection(&view, cx), Selection::None);
    }

    /// The text area holds whole rows and ends less than a row above
    /// `bottom` (issue #93).
    fn assert_whole_rows_above(l: &Layout, bottom: Pixels) {
        let rows = l.text.size.height / l.line_height;
        assert!((rows - rows.round()).abs() < 1e-3, "{rows} rows");
        assert!(l.text.bottom() <= bottom, "{l:?}");
        assert!(bottom - l.text.bottom() < l.line_height, "{l:?}");
    }

    /// No horizontal scrollbar when every line fits: the rows go down to
    /// the bottom (issue #93).
    #[gpui::test]
    fn no_hscrollbar_for_short_lines(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "short.log", &numbered(1000));
        let l = layout(&view, cx);
        assert_eq!(l.htrack.size.height, px(0.));
        assert_eq!(l.hthumb.size.height, px(0.));
        assert_whole_rows_above(&l, l.vtrack.bottom());
        // Nothing to grab where the bar would be.
        let below = point(l.text.left() + px(5.), l.text.bottom() - px(2.));
        cx.simulate_mouse_down(below, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(below, MouseButton::Left, Modifiers::none());
        assert_eq!(viewport(&view, cx).left(), 0);
    }

    #[gpui::test]
    fn long_lines_scroll_horizontally(cx: &mut TestAppContext) {
        let long: String = (0..200_000)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect();
        let (view, cx) = open(cx, "long.log", &format!("short\n{long}\n"));
        let l = layout(&view, cx);
        let vp = viewport(&view, cx);
        assert!(vp.max_left() >= 200_000 - vp.cols(), "{vp:?}");
        // The horizontal scrollbar, below the rows (issue #93).
        assert_eq!(l.htrack.size.height, SCROLLBAR);
        assert_whole_rows_above(&l, l.htrack.top());

        cx.simulate_keystrokes("end");
        cx.run_until_parked();
        let vp = viewport(&view, cx);
        assert_eq!(vp.left(), 200_000 - vp.cols());
        cx.simulate_keystrokes("home");
        assert_eq!(viewport(&view, cx).left(), 0);
        cx.simulate_keystrokes("right l");
        assert_eq!(viewport(&view, cx).left(), 2 * vp.cols());
        cx.simulate_keystrokes("h");
        assert_eq!(viewport(&view, cx).left(), vp.cols());

        // `$` scrolls to the end of the selected line.
        cx.simulate_click(cell(&l, 0., 0.), Modifiers::none());
        cx.simulate_keystrokes("$");
        assert_eq!(viewport(&view, cx).left(), 0);
        cx.simulate_keystrokes("down $");
        assert_eq!(viewport(&view, cx).left(), 200_000 - vp.cols());
    }

    #[gpui::test]
    fn save_to_file(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "save.log", &numbered(5));
        let out = std::env::temp_dir().join(format!("kloggr-view-{}-saved", std::process::id()));
        let save = |selected: bool, cx: &mut VisualTestContext| {
            let target = out.clone();
            view.update_in(cx, |v, window, cx| {
                let lines = v.lines_to_save(selected, cx).unwrap();
                let log = v.log.clone().unwrap();
                v.start_save(log, target, lines, false, window, cx);
            });
            cx.run_until_parked();
            std::fs::read_to_string(&out).unwrap()
        };
        assert_eq!(save(false, cx), numbered(5));
        cx.simulate_keystrokes("down shift-down");
        assert_eq!(save(true, cx), "line 0 word_0\nline 1 word_1\n");
        assert!(view.read_with(cx, |v, _| v.save_cancel.is_none()));
        std::fs::remove_file(out).unwrap();
    }

    /// #43: saved as HTML, with the line colours and no line numbers.
    #[gpui::test]
    fn save_as_html(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "save-html.log", &numbered(3));
        let out =
            std::env::temp_dir().join(format!("kloggr-view-{}-saved.html", std::process::id()));
        view.update_in(cx, |v, window, cx| {
            let mut lines = ColorLines::default();
            lines.set([1], 0);
            v.color_lines = Arc::new(lines);
            let coloring = v.html_coloring(cx);
            assert!(coloring.page.back.is_some());
            let lines = v.lines_to_save(false, cx).unwrap();
            let log = v.log.clone().unwrap();
            v.start_save_as(log, out.clone(), lines, false, Some(coloring), window, cx);
        });
        cx.run_until_parked();
        let html = std::fs::read_to_string(&out).unwrap();
        assert!(html.contains("save-html.log</title>"), "{html}");
        assert!(html.contains("<div>line 0 word_0</div>"), "{html}");
        assert!(html.contains("background:"), "{html}");
        assert!(html.contains("\">line 1 word_1</div>"), "{html}");
        std::fs::remove_file(out).unwrap();
    }

    #[gpui::test]
    fn mark_and_selection_colours(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, "colours.log", &numbered(3));
        let blue = gpui::blue();
        let selection = gpui::green();
        // Defaults: the theme's colours, marked lines not coloured.
        cx.update(|_, cx| {
            assert_eq!(Preferences::mark_color(blue, cx), blue);
            assert_eq!(Preferences::marked_line(blue, cx), None);
            assert_eq!(Preferences::selection(selection, cx), selection);
        });
        cx.update(|window, cx| {
            let mut options = Preferences::get(cx).clone();
            options.view.mark_color = kloggr_core::highlight::Color::parse("#ff0000");
            options.view.selection_color = kloggr_core::highlight::Color::parse("#8000ff00");
            options.view.mark_lines = true;
            Preferences::set(options, Some(window), cx);
        });
        cx.update(|_, cx| {
            let red = gpui::red();
            assert_eq!(Preferences::mark_color(blue, cx), red);
            // Translucent, so that highlighters still show.
            assert_eq!(
                Preferences::marked_line(blue, cx),
                Some(red.opacity(crate::preferences::MARKED_LINE_OPACITY))
            );
            let chosen = Preferences::selection(selection, cx);
            assert!((chosen.a - 128. / 255.).abs() < 1e-3, "{chosen:?}");
        });
    }

    /// The views' background and text colours (#37): the theme's, else the
    /// options', with a gutter a little off the background.
    #[gpui::test]
    fn view_colours(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, "view-colours.log", &numbered(3));
        cx.update(|_, cx| {
            let theme = cx.theme();
            let colors = Preferences::view_colors(cx);
            assert_eq!(colors.background, theme.background);
            assert_eq!(colors.gutter, theme.muted);
            assert_eq!(colors.border, theme.border);
            assert_eq!(colors.text, theme.foreground);
            assert_eq!(colors.muted, theme.muted_foreground);
        });
        let set = |cx: &mut VisualTestContext, bg: &str, fg: &str| {
            cx.update(|window, cx| {
                let mut options = Preferences::get(cx).clone();
                options.view.view_background = kloggr_core::highlight::Color::parse(bg);
                options.view.view_foreground = kloggr_core::highlight::Color::parse(fg);
                Preferences::set(options, Some(window), cx);
            });
            cx.update(|_, cx| Preferences::view_colors(cx))
        };
        let dark = set(cx, "#1e1e1e", "#d4d4d4");
        assert!(dark.background.l < 0.15 && dark.gutter.l > dark.background.l);
        assert!(dark.text.l > 0.8 && dark.muted.a < 1.);
        let light = set(cx, "#fffff0", "#000000");
        assert!(light.gutter.l < light.background.l);
    }

    #[gpui::test]
    fn text_wrap(cx: &mut TestAppContext) {
        let long: String = (0..200_000)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect();
        let (view, cx) = open(cx, "wrap.log", &format!("short\n{long}\nlast\n"));
        cx.update(|window, cx| {
            let mut options = Preferences::get(cx).clone();
            options.view.text_wrap = true;
            Preferences::set(options, Some(window), cx);
        });
        view.update(cx, |v, cx| {
            v.set_freeze(
                FrozenView {
                    enabled: true,
                    column: 3,
                },
                cx,
            )
        });
        cx.run_until_parked();
        let l = layout(&view, cx);
        let cols = viewport(&view, cx).cols();
        let parts = |cx: &mut VisualTestContext| {
            view.read_with(cx, |v, _| {
                v.wrap_rows
                    .iter()
                    .map(|&(_, row, part)| (row, part))
                    .collect::<Vec<_>>()
            })
        };
        // The long line fills the rest of the screen; no frozen columns.
        let shown = parts(cx);
        assert_eq!(shown[..3], [(0, 0), (1, 0), (1, 1)]);
        assert!(shown[1..].iter().all(|&(row, _)| row == 1));
        assert!(l.separator.is_none());

        // A click on the third screen row is in the long line's second part.
        let at = view.read_with(cx, |v, cx| v.position_at(cell(&l, 2., 3.), &l, cx));
        assert_eq!(
            at,
            Some(Position {
                line: 1,
                col: cols + 3
            })
        );

        // No horizontal scrolling; the last line can be reached.
        cx.simulate_keystrokes("end");
        assert_eq!(viewport(&view, cx).left(), 0);
        cx.simulate_keystrokes("shift-g");
        cx.run_until_parked();
        assert_eq!(parts(cx).last(), Some(&(2, 0)));
    }

    #[gpui::test]
    fn right_to_left_text_is_clicked_where_drawn(cx: &mut TestAppContext) {
        // variar/klogg#839: אבג is drawn reversed at columns 3..6, so a
        // click on its rightmost column is on its first letter.
        let (view, cx) = open(cx, "rtl.log", "ab אבג cd\nplain\n");
        let l = layout(&view, cx);
        let at = |cx: &mut VisualTestContext, row: f32, col: f32| {
            view.read_with(cx, |v, cx| {
                v.position_at(cell(&l, row, col), &l, cx).unwrap().col
            })
        };
        assert_eq!(at(cx, 0., 5.), 3);
        assert_eq!(at(cx, 0., 3.), 5);
        assert_eq!(at(cx, 0., 1.), 1);
        assert_eq!(at(cx, 0., 8.), 8);
        assert_eq!(at(cx, 1., 3.), 3);
    }

    #[gpui::test]
    fn frozen_columns(cx: &mut TestAppContext) {
        let long: String = (0..2000)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect();
        let (view, cx) = open(cx, "frozen.log", &format!("{long}\nshort\n"));
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let events = events.clone();
            cx.subscribe(&view, move |_, e: &LogViewEvent, _| {
                events.borrow_mut().push(e.clone())
            })
            .detach()
        });
        let on = |column| FrozenView {
            enabled: true,
            column,
        };
        view.update(cx, |v, cx| {
            v.set_freeze(on(10), cx);
            // A new search or file resets the view, not the frozen columns.
            v.reset(cx)
        });
        cx.run_until_parked();
        let vp = viewport(&view, cx);
        assert_eq!(vp.frozen(), 10);
        // A page scrolls the columns that aren't frozen.
        cx.simulate_keystrokes("right");
        let vp = viewport(&view, cx);
        assert_eq!(vp.left(), vp.cols() - 10);

        // Rows show the frozen columns, then the scrolled ones; short lines
        // are padded.
        let log = view.read_with(cx, |v, _| v.log.clone().unwrap());
        let (text, _) = screen_text(&log, &log.line(0).unwrap(), &vp);
        assert!(text.starts_with(&long[..10]));
        assert_eq!(&text[10..20], &long[10 + vp.left()..20 + vp.left()]);
        let (text, _) = screen_text(&log, &log.line(1).unwrap(), &vp);
        assert_eq!(text, "short     ");
        // A wide character cut by the separator is left out of the frozen
        // part.
        let path = temp_log("frozen-wide", "abcdefghi日本\n");
        let wide = LogFile::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let (text, seen) = screen_text(&wide, &wide.line(0).unwrap(), &vp);
        assert!(text.starts_with("abcdefghi "), "{text:?}");
        assert_eq!(seen, 13);

        // Clicks map screen columns to file columns.
        let l = layout(&view, cx);
        cx.simulate_click(cell(&l, 0., 3.), Modifiers::none());
        cx.simulate_keystrokes("secondary-c");
        let at = |cx: &mut VisualTestContext, col: f32| {
            view.read_with(cx, |v, cx| {
                v.position_at(cell(&l, 0., col), &l, cx).unwrap().col
            })
        };
        assert_eq!(at(cx, 3.), 3);
        assert_eq!(at(cx, 12.), 12 + vp.left());

        // Dragging the separator moves it to the nearest column boundary.
        let x = l.separator.unwrap();
        assert_eq!(x, l.text.left() + l.char_width * 10.);
        let y = cell(&l, 1., 0.).y;
        cx.simulate_mouse_down(point(x + px(1.), y), MouseButton::Left, Modifiers::none());
        let to = point(l.text.left() + l.char_width * 4.2, y);
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        assert_eq!(view.read_with(cx, |v, _| v.freeze()), on(4));
        assert_eq!(
            events.borrow().last(),
            Some(&LogViewEvent::FreezeChanged(on(4)))
        );
        // The separator press selected nothing.
        assert_eq!(selection(&view, cx), Selection::Line(0));

        // The context menu's toggle keeps the column.
        view.update(cx, |v, cx| v.toggle_freeze(cx));
        assert_eq!(viewport(&view, cx).frozen(), 0);
        assert_eq!(
            events.borrow().last(),
            Some(&LogViewEvent::FreezeChanged(FrozenView {
                enabled: false,
                column: 4
            }))
        );
    }

    #[test]
    fn text_runs_colour_spans() {
        use kloggr_core::highlight::Color;
        let fg = gpui::black();
        let red = Colors {
            fore: Some(Color::rgb(255, 0, 0)),
            back: None,
        };
        let back_only = Colors {
            fore: None,
            back: Some(Color::rgb(0, 0, 255)),
        };
        let r = hsla(Color::rgb(255, 0, 0));
        assert_eq!(
            text_runs("abcdef", fg, &[(1, 3, red), (3, 4, back_only)]),
            [(1, fg), (2, r), (3, fg)]
        );
        // Columns are chars: "é" is two bytes.
        assert_eq!(text_runs("éab", fg, &[(0, 2, red)]), [(3, r), (1, fg)]);
        // Spans past the end are clipped; empty text gets one run.
        assert_eq!(text_runs("ab", fg, &[(1, 9, red)]), [(1, fg), (1, r)]);
        assert_eq!(text_runs("", fg, &[]), [(0, fg)]);
        // A wide character takes two columns; a span can't split it.
        assert_eq!(
            text_runs("a日b", fg, &[(1, 3, red)]),
            [(1, fg), (3, r), (1, fg)]
        );
        assert_eq!(text_runs("a日b", fg, &[(2, 3, red)]), [(5, fg)]);
        // Runs cut to a piece of the text.
        assert_eq!(slice_runs(&[(1, fg), (3, r), (1, fg)], 1..4), [(3, r)]);
        assert_eq!(
            slice_runs(&[(1, fg), (3, r), (1, fg)], 0..2),
            [(1, fg), (1, r)]
        );
    }

    #[test]
    fn colored_columns_map_bytes_to_visible_columns() {
        use kloggr_core::highlight::{Highlighter, HighlighterSet};
        let path = temp_log("colored", "\tERROR é x\nplain\n");
        let log = LogFile::open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let mut set = HighlighterSet::new("s");
        set.highlighters.push(Highlighter {
            pattern: "ERROR".into(),
            match_only: true,
            ..Highlighter::default()
        });
        set.highlighters.push(Highlighter {
            pattern: "plain".into(),
            ..Highlighter::default()
        });
        let (compiled, _) = CompiledSet::compile(&set.highlighters);
        let mut labels = ColorLabels::new();
        labels.set(0, "x");
        let styles = kloggr_core::highlight::ColorLabelStyle::defaults();
        let labels = labels.compile(&styles);

        // The tab expands to 8 columns: ERROR is 8..13, "x" (after "é ") 16..17.
        let viewport = |left: usize, cols: usize, freeze: usize| {
            let mut v = Viewport::default();
            v.grow_max_cols(1000);
            v.set_size(10, 5.0, cols);
            v.set_left(left);
            v.set_freeze(freeze);
            v
        };
        let (line, spans) = colored_columns(
            &log,
            0,
            &compiled,
            &labels,
            None,
            &viewport(0, 99, 0),
            &|r| vec![r],
        );
        assert_eq!(line, None);
        let cols: Vec<_> = spans.iter().map(|s| (s.0, s.1)).collect();
        assert_eq!(cols, [(8, 13), (16, 17)]);
        assert_eq!(spans[1].2, styles[0].colors());
        // Scrolled to column 10, 4 columns wide.
        let (_, spans) = colored_columns(
            &log,
            0,
            &compiled,
            &labels,
            None,
            &viewport(10, 3, 0),
            &|r| vec![r],
        );
        let cols: Vec<_> = spans.iter().map(|s| (s.0, s.1)).collect();
        assert_eq!(cols, [(0, 3)]);
        // 6 frozen columns, scrolled by 2: file column 8 is screen column 6.
        let (_, spans) = colored_columns(
            &log,
            0,
            &compiled,
            &labels,
            None,
            &viewport(2, 20, 6),
            &|r| vec![r],
        );
        let cols: Vec<_> = spans.iter().map(|s| (s.0, s.1)).collect();
        assert_eq!(cols, [(6, 11), (14, 15)]);
        // A whole-line highlighter.
        let (line, spans) = colored_columns(
            &log,
            1,
            &compiled,
            &labels,
            None,
            &viewport(0, 99, 0),
            &|r| vec![r],
        );
        assert_eq!(line, Some(Highlighter::default().colors()));
        assert!(spans.is_empty());
    }
}
