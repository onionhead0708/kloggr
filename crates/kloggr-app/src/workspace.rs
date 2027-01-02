//! Main window content: menu bar, tabs of open files, and status line
//! (klogg: `MainWindow`, `TabbedCrawlerWidget`).
//!
//! Files are opened from the command line, File > Open (Ctrl+O), File > Open
//! Recent, or by dropping them on the window, each in its tab. Recent files
//! are kept in the session file (see [`kloggr_core::settings`]).

use crate::dialogs::AlertButtons as _;
use gpui::PromptButton;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Action, App, AppContext, ClipboardItem, Context, Entity, EntityId, ExternalPaths, FocusHandle,
    Focusable, Global, InteractiveElement, IntoElement, Menu, MenuItem, MouseButton, ParentElement,
    PathPromptOptions, PromptLevel, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Task, WeakEntity, Window, actions, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{
    AppMenuBar, ContextMenuExt, DropdownMenu as _, PopupMenu, PopupMenuItem,
};
use gpui_component::tab::{Tab as GuiTab, TabBar};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Disableable, GlobalState, Sizable, WindowExt};
use gpui_component::{h_flex, v_flex};
use kloggr_core::file::OpenError;
use kloggr_core::settings::{FileContext, OpenFile, Session, WindowFiles, WindowGeometry};
use kloggr_core::{Encoding, IndexProgress, LogFile, OpenOptions, encoding};
use kloggr_core::{archive, download, named_sessions};

use crate::archives;
use crate::background;
use crate::crawler::{
    AllFilesSearch, Crawler, CrawlerEvent, EditPredefinedFilters, ToggleFreezeFiltered,
    ToggleFreezeMain, WatchNotice,
};
use crate::follow::{
    ClearSeparators, InsertSeparator, NextSeparator, PreviousSeparator, Reload, Stop, ToggleFollow,
};
use crate::go_to_line;
use crate::help;
use crate::highlighters::{
    DefaultHighlighters, EditHighlighters, Highlighters, NoHighlighters, ToggleHighlighterSet,
};
use crate::highlighters_dialog;
use crate::options_dialog;
use crate::preferences::Preferences;
use crate::remote;
use crate::shortcuts::Shortcut;
use crate::switcher;
use crate::{log_view, part, quick_find};
use crate::{msg, tr};

actions!(
    workspace,
    [
        EditWatchList,
        Open,
        Close,
        Quit,
        ClearRecent,
        NextTab,
        PrevTab,
        LastTab,
        CloseAllTabs,
        CloseOthers,
        CloseLeft,
        CloseRight,
        ShowOptions,
        OpenScratchpad,
        ToggleOverview,
        ToggleLineNumbersMain,
        ToggleLineNumbersFiltered,
        ToggleTextWrap,
        CopyPath,
        OpenContainingFolder,
        OpenInEditor,
        ClearFile,
        OpenClipboard,
        SelectOpenFile,
        OpenUrl,
        NewWindow,
        AddToFavorites,
        RemoveFromFavorites,
        SaveSessionAs,
        RemoveSession,
        ExportSettings,
        ImportSettings,
        ImportFromKlogg,
        ToggleFullScreen,
        MaximizeWindow,
        MinimizeWindow,
        HideApp,
        HideOtherApps,
        ShowAllApps
    ]
);

/// Which platform's menu bar to build (#180): macOS has an application
/// menu, Windows says Exit, Linux Quit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuOs {
    Mac,
    Windows,
    Other,
}

impl MenuOs {
    pub(crate) const CURRENT: MenuOs = if cfg!(target_os = "macos") {
        MenuOs::Mac
    } else if cfg!(windows) {
        MenuOs::Windows
    } else {
        MenuOs::Other
    };
}

/// Encoding > …: decodes the current file with this encoding (its name),
/// or the detected one (`None`, "Auto").
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = workspace, no_json)]
pub struct SetEncoding {
    pub name: Option<String>,
}

/// File > Open Last ▸ N MB… (#57).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = workspace, no_json)]
pub struct OpenLast {
    pub mb: u32,
}

/// Opens a file from File > Open Recent.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = workspace, no_json)]
pub struct OpenRecent {
    pub path: PathBuf,
}

/// Opens a file from the Favorites menu.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = workspace, no_json)]
pub struct OpenFavorite {
    pub path: PathBuf,
}

/// Opens a saved session from File > Sessions, by name.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = workspace, no_json)]
pub struct OpenSession {
    pub name: String,
}

/// Tab actions, from the keyboard (Ctrl+1…8) and the tab context menu.
macro_rules! tab_action {
    ($($name:ident),*) => {$(
        #[derive(Clone, PartialEq, Debug, Action)]
        #[action(namespace = workspace, no_json)]
        pub struct $name {
            pub index: usize,
        }
    )*};
}
tab_action!(
    ActivateTab,
    CloseTab,
    CloseOtherTabs,
    CloseTabsLeft,
    CloseTabsRight,
    CopyTabPath,
    OpenTabFolder,
    RenameTab,
    ResetTabName,
    MoveTabToNewWindow,
    ToggleWatchFile
);

/// The tab context menu's Move to window ▸ (#66): moves tab `index` to the
/// main window whose workspace entity is `target`.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = workspace, no_json)]
pub struct MoveTabToWindow {
    pub index: usize,
    pub target: u64,
}

/// A tab on its way to another window (#66): what it shows and its state.
struct MovedTab {
    path: PathBuf,
    context: FileContext,
    /// The indexed file, not indexed again; `None` while still indexing.
    log: Option<Arc<LogFile>>,
    name: Option<String>,
    color_labels: kloggr_core::highlight::ColorLabels,
    /// Its notes, merged with those the new tab loads from the store.
    notes: Vec<kloggr_core::notes::Note>,
    /// Whole records and context lines (#185).
    view: crate::crawler::ViewState,
}

/// klogg's defaults: `QKeySequence::Open`, `Close`, `Quit`, and the tab keys
/// of `TabbedCrawlerWidget::keyPressEvent`.
pub fn shortcuts() -> Vec<Shortcut> {
    let mut out = vec![
        Shortcut::new(
            "mainwindow.new_window",
            msg!("Open new window"),
            None,
            &[],
            NewWindow,
        ),
        // klogg: no default keys, and Full Screen can't be left; F11 (and
        // macOS's Ctrl+Cmd+F) toggles it here.
        Shortcut::new(
            "mainwindow.fullscreen",
            msg!("Full Screen"),
            None,
            if cfg!(target_os = "macos") {
                &["ctrl-cmd-f"]
            } else {
                &["f11"]
            },
            ToggleFullScreen,
        ),
        Shortcut::new(
            "mainwindow.max_window",
            msg!("Maximize window"),
            None,
            &[],
            MaximizeWindow,
        ),
        Shortcut::new(
            "mainwindow.min_window",
            msg!("Minimize window"),
            None,
            &[],
            MinimizeWindow,
        ),
        Shortcut::new(
            "mainwindow.open_file",
            msg!("Open file"),
            None,
            &["secondary-o"],
            Open,
        ),
        // klogg: `QKeySequence::Paste`. Text inputs keep Ctrl+V for pasting
        // (see `shortcuts::bind`).
        Shortcut::new(
            "mainwindow.open_from_clipboard",
            msg!("Paste text from clipboard"),
            None,
            &["secondary-v"],
            OpenClipboard,
        ),
        Shortcut::new(
            "mainwindow.open_from_url",
            msg!("Open file from URL"),
            None,
            &[],
            OpenUrl,
        ),
        Shortcut::new(
            "mainwindow.select_open_file",
            msg!("Switch to file"),
            None,
            &["secondary-shift-o"],
            SelectOpenFile,
        ),
        Shortcut::new(
            "mainwindow.close_file",
            msg!("Close file"),
            None,
            &["secondary-w"],
            Close,
        ),
        Shortcut::new(
            "mainwindow.close_all",
            msg!("Close all files"),
            None,
            &[],
            CloseAllTabs,
        ),
        // Not in klogg, where these are only in the tab's context menu
        // (klogg issue #752); no default keys.
        Shortcut::new(
            "mainwindow.close_other_files",
            msg!("Close other files"),
            None,
            &[],
            CloseOthers,
        ),
        Shortcut::new(
            "mainwindow.close_files_left",
            msg!("Close files to the left"),
            None,
            &[],
            CloseLeft,
        ),
        Shortcut::new(
            "mainwindow.close_files_right",
            msg!("Close files to the right"),
            None,
            &[],
            CloseRight,
        ),
        Shortcut::new(
            "mainwindow.quit",
            // As the File menu names it (#187).
            if cfg!(target_os = "windows") {
                msg!("Exit")
            } else if cfg!(target_os = "macos") {
                msg!("Quit kloggr")
            } else {
                msg!("Quit")
            },
            None,
            &["secondary-q"],
            Quit,
        ),
        Shortcut::new(
            "mainwindow.preference",
            // Tools > Options…, or Settings… in the macOS application menu.
            if cfg!(target_os = "macos") {
                msg!("Settings")
            } else {
                msg!("Options")
            },
            None,
            // macOS: Settings… ⌘, in the application menu (#180).
            if cfg!(target_os = "macos") {
                &["cmd-,"][..]
            } else {
                &[]
            },
            ShowOptions,
        ),
        Shortcut::new(
            "mainwindow.scratchpad",
            msg!("Open scratchpad"),
            None,
            &[],
            OpenScratchpad,
        ),
        Shortcut::new(
            "mainwindow.copy_path_to_clipboard",
            msg!("Copy file path to clipboard"),
            None,
            &[],
            CopyPath,
        ),
        Shortcut::new(
            "mainwindow.open_containing_folder",
            msg!("Open containing folder"),
            None,
            &[],
            OpenContainingFolder,
        ),
        Shortcut::new(
            "mainwindow.open_in_editor",
            msg!("Open file in editor"),
            None,
            &[],
            OpenInEditor,
        ),
        // klogg: `QKeySequence::Cut`, after a confirmation.
        Shortcut::new(
            "mainwindow.clear_file",
            msg!("Clear file"),
            None,
            &["secondary-x"],
            ClearFile,
        ),
        // klogg: W; in the log views, so that W can be typed elsewhere.
        Shortcut::new(
            "mainwindow.text_wrap",
            msg!("Toggle text wrap"),
            Some(crate::log_view::CONTEXT),
            &["w"],
            ToggleTextWrap,
        ),
        Shortcut::new(
            "mainwindow.next_tab",
            msg!("Next tab"),
            None,
            &["ctrl-tab", "ctrl-pagedown"],
            NextTab,
        ),
        Shortcut::new(
            "mainwindow.prev_tab",
            msg!("Previous tab"),
            None,
            &["ctrl-shift-tab", "ctrl-pageup"],
            PrevTab,
        ),
        Shortcut::new(
            "mainwindow.last_tab",
            msg!("Last tab"),
            None,
            &["secondary-9"],
            LastTab,
        ),
    ];
    const TABS: [(&str, &str); 8] = [
        ("mainwindow.tab_1", msg!("Tab 1")),
        ("mainwindow.tab_2", msg!("Tab 2")),
        ("mainwindow.tab_3", msg!("Tab 3")),
        ("mainwindow.tab_4", msg!("Tab 4")),
        ("mainwindow.tab_5", msg!("Tab 5")),
        ("mainwindow.tab_6", msg!("Tab 6")),
        ("mainwindow.tab_7", msg!("Tab 7")),
        ("mainwindow.tab_8", msg!("Tab 8")),
    ];
    for (index, (id, label)) in TABS.into_iter().enumerate() {
        out.push(Shortcut {
            id,
            label,
            context: None,
            keys: vec![format!("secondary-{}", index + 1)],
            action: Box::new(ActivateTab { index }),
            menu_first: false,
        });
    }
    out
}

#[cfg(test)]
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    crate::shortcuts::default_bindings(shortcuts())
}

/// The names of the Encoding menu's groups (`kloggr_core::encoding::MENU`),
/// for the translation template.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const ENCODING_GROUPS: [&str; 16] = [
    msg!("Unicode"),
    msg!("Arabic"),
    msg!("Baltic"),
    msg!("Celtic"),
    msg!("Cyrillic"),
    msg!("Central European"),
    msg!("Chinese"),
    msg!("Eastern European"),
    msg!("Greek"),
    msg!("Hebrew"),
    msg!("Japanese"),
    msg!("Korean"),
    msg!("Thai"),
    msg!("Turkish"),
    msg!("Western European"),
    msg!("Vietnamese"),
];

/// Messages from the indexing thread.
enum ExtractEvent {
    Progress(u8),
    Done(Result<Vec<PathBuf>, String>),
}

enum DownloadEvent {
    /// Bytes received, and the size if known.
    Progress(u64, Option<u64>),
    /// The file can be shown (#74: a stream as soon as it starts).
    Ready { path: PathBuf, whole: bool },
    /// The download failed, or was cancelled, before the file was ready.
    Failed(download::DownloadError),
}

enum IndexEvent {
    Progress(IndexProgress),
    Done(Result<Arc<LogFile>, OpenError>),
}

/// A tab being dragged to another place in the tab bar.
#[derive(Clone)]
struct DraggedTab {
    index: usize,
    label: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_2()
            .py_1()
            .text_sm()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .shadow_md()
            .child(self.label.clone())
    }
}

/// Where a click on a watch notification goes (#30), by tag.
#[derive(Default)]
struct WatchTargets(std::collections::HashMap<String, WatchTarget>);

impl gpui::Global for WatchTargets {}

struct WatchTarget {
    window: gpui::AnyWindowHandle,
    workspace: gpui::WeakEntity<Workspace>,
    path: PathBuf,
    line: usize,
    /// Matches notified since the last click.
    count: usize,
}

/// Shows the line of a watch notification when it is clicked (#30).
pub fn handle_watch_notifications(cx: &mut App) {
    cx.on_system_notification_response(|response, cx| {
        let Some(target) = cx
            .try_global::<WatchTargets>()
            .is_some()
            .then(|| {
                cx.global_mut::<WatchTargets>()
                    .0
                    .remove(response.tag.as_ref())
            })
            .flatten()
        else {
            return;
        };
        target
            .window
            .update(cx, |_, window, cx| {
                window.activate_window();
                if let Some(ws) = target.workspace.upgrade() {
                    ws.update(cx, |ws, cx| {
                        ws.show_file_line(&target.path, target.line, window, cx)
                    });
                }
            })
            .ok();
    });
}

/// One open file (klogg: a `CrawlerWidget` in `TabbedCrawlerWidget`).
struct Tab {
    path: PathBuf,
    crawler: Entity<Crawler>,
    status: String,
    /// The file changed while the tab was in the background (klogg: the
    /// "new data" tab icon).
    new_data: bool,
    /// Its search found new matches while it was in the background: a red
    /// dot instead (#30; klogg: the "new filtered data" tab icon).
    new_matches: bool,
    /// Searched by Search in all open files from another tab: its match
    /// count shows on the tab until it is shown (#11).
    all_files: bool,
    /// Stops the tab's indexing thread.
    cancel: Arc<AtomicBool>,
    _indexing: Option<Task<()>>,
    _events: Subscription,
}

impl Drop for Tab {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// The main windows' workspaces, in the order the windows opened: their
/// tabs are saved in that order (klogg: "Enable multiple windows").
#[derive(Default)]
struct MainWindows {
    list: Vec<WeakEntity<Workspace>>,
    /// The main window active last, where files from other launches open.
    last_active: Option<WeakEntity<Workspace>>,
    quitting: bool,
}

impl Global for MainWindows {}

impl MainWindows {
    fn live(cx: &App) -> Vec<Entity<Workspace>> {
        cx.try_global::<Self>()
            .map(|w| w.list.iter().filter_map(WeakEntity::upgrade).collect())
            .unwrap_or_default()
    }
}

/// Reads the saved sessions again in every main window, for their File >
/// Sessions menus.
fn refresh_session_menus(cx: &mut App) {
    for ws in MainWindows::live(cx) {
        ws.update(cx, |ws, cx| {
            ws.reload_named_sessions();
            ws.update_menus(cx);
        });
    }
}

/// Opens the saved session `name`, each of its windows in a new window
/// (issue #62). Returns false, and opens nothing, without such a session.
pub fn open_named_session(config_dir: &Path, name: &str, cx: &mut App) -> bool {
    let Some(session) = named_sessions::load(config_dir, name) else {
        tracing::warn!("no session called {name:?}");
        return false;
    };
    for files in session.windows {
        crate::open_main_window(
            Some(config_dir.to_owned()),
            Some(files),
            Vec::new(),
            crate::OpenHow::default(),
            cx,
        );
    }
    true
}

/// Files given to a later kloggr launch, or opened from macOS's Finder:
/// they open in the main window active last, which comes to the front
/// (klogg: `KloggApp::loadFileNonInteractive`). Without a main window, one
/// opens.
pub fn open_from_another_launch(files: Vec<PathBuf>, config_dir: Option<PathBuf>, cx: &mut App) {
    let target = cx
        .try_global::<MainWindows>()
        .and_then(|w| w.last_active.as_ref()?.upgrade())
        .or_else(|| MainWindows::live(cx).into_iter().next());
    let Some(ws) = target else {
        crate::open_main_window(config_dir, None, files, Default::default(), cx);
        return;
    };
    let handle = ws.read(cx).window;
    handle
        .update(cx, |_, window, cx| {
            ws.update(cx, |ws, cx| {
                for file in files {
                    if !ws.came_back(&file, window, cx) {
                        ws.open(file, window, cx);
                    }
                }
            });
            window.activate_window();
        })
        .ok();
}

/// Shows a capture of standard input (`cmd | kloggr -`, #71), followed, in
/// the window active last (or a new one).
pub fn open_stdin(
    capture: kloggr_core::instance::Capture,
    config_dir: Option<PathBuf>,
    cx: &mut App,
) {
    let target = cx
        .try_global::<MainWindows>()
        .and_then(|w| w.last_active.as_ref()?.upgrade())
        .or_else(|| MainWindows::live(cx).into_iter().next());
    let target = target.or_else(|| {
        crate::open_main_window(config_dir, None, Vec::new(), Default::default(), cx)?;
        MainWindows::live(cx).into_iter().last()
    });
    let Some(ws) = target else {
        return;
    };
    let handle = ws.read(cx).window;
    handle
        .update(cx, |_, window, cx| {
            ws.update(cx, |ws, cx| ws.open_capture(capture, window, cx));
            window.activate_window();
        })
        .ok();
}

pub struct Workspace {
    /// This workspace's entity, to find it among the main windows.
    id: EntityId,
    window: gpui::AnyWindowHandle,
    /// The window's size and place, kept up to date for the session.
    geometry: Option<WindowGeometry>,
    tabs: Vec<Tab>,
    active: usize,
    /// New matches arrived while the window was in the background: `●`
    /// before the title until it is active again (#30).
    title_mark: bool,
    /// The window asked for attention since it was last active (#30).
    attention_asked: bool,
    /// In-window menu bar; `None` on macOS, which uses the native one.
    menu_bar: Option<Entity<AppMenuBar>>,
    /// Where the session is saved; `None` if there is no config directory.
    config_dir: Option<PathBuf>,
    session: Session,
    tab_scroll: ScrollHandle,
    /// The last tab context menu, to hide the tabs' path tooltips while it
    /// is open: the menu doesn't hide the tab under it from the mouse.
    tab_menu: Rc<RefCell<Option<WeakEntity<PopupMenu>>>>,
    /// Focused when no tab is open, so that the window's keys still work.
    focus: FocusHandle,
    /// Why the last file could not be opened, when no tab is left to show it.
    error: Option<String>,
    /// The file Open in Editor last gave to the system's default
    /// application, and when: if it comes back to kloggr soon after, kloggr
    /// is that application (see [`Self::came_back`]).
    opened_with_system: Option<(PathBuf, Instant)>,
    /// Enter in the rename dialog's input.
    _prompt: Option<gpui::Subscription>,
    /// "Extracting app.log.gz… 40%", while an archive is opened.
    extracting: Option<String>,
    extract_cancel: Arc<AtomicBool>,
    _extract: Option<Task<()>>,
    /// "Downloading https://…… 40%", while a file is downloaded.
    downloading: Option<String>,
    download_cancel: Arc<AtomicBool>,
    _download: Option<Task<()>>,
    /// The open archive file picker (see `archives::pick`).
    _picker: Option<Entity<archives::ArchivePicker>>,
    /// The open file switcher (Ctrl+Shift+O).
    _switcher: Option<Entity<switcher::FileSwitcher>>,
    /// The saved sessions' names and file counts, for File > Sessions.
    named_sessions: Vec<(String, usize)>,
    /// The tabs' crawlers, most recently used first, for Ctrl+Tab in
    /// most-recently-used order (Options > General).
    mru: Vec<EntityId>,
    /// While Ctrl+Tab is held in that order: the place in `mru` reached.
    /// The order changes only once the modifiers are released, so that
    /// pressing Tab again goes further back.
    mru_cycle: Option<usize>,
    /// "changed 5 s ago", as last shown; a timer updates it.
    age: Option<String>,
    _age_timer: Task<()>,
}

impl Workspace {
    pub fn new(config_dir: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut session = config_dir.as_deref().map(Session::load).unwrap_or_default();
        session
            .recent_files
            .set_shown(Preferences::get(cx).file.recent_files);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let me = cx.entity().downgrade();
        cx.default_global::<MainWindows>().list.push(me);
        cx.on_release(|this, cx| this.released(cx)).detach();
        // Another window may have changed the recent files; the menus are
        // the active window's.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                // Seen: the title loses its mark (#30).
                this.attention_asked = false;
                if this.title_mark {
                    this.title_mark = false;
                    this.update_title(window);
                    cx.notify();
                }
                let me = cx.entity().downgrade();
                cx.default_global::<MainWindows>().last_active = Some(me);
                this.reload_session(cx);
                this.update_menus(cx);
            }
        })
        .detach();
        cx.observe_window_bounds(window, |this, window, cx| {
            let geometry = geometry_of(window);
            let fullscreen_changed =
                this.geometry.map(|g| g.fullscreen) != Some(geometry.fullscreen);
            this.geometry = Some(geometry);
            if fullscreen_changed {
                this.update_menus(cx);
            }
        })
        .detach();
        // Marks and options change without a tab change: save them on exit.
        cx.on_app_quit(|this, cx| {
            cx.default_global::<MainWindows>().quitting = true;
            this.save_open_files(cx);
            // Standard input's captures (#71) go with their tabs.
            this.release_captures(cx);
            this.extract_cancel.store(true, Ordering::Relaxed);
            this.download_cancel.store(true, Ordering::Relaxed);
            // The lock goes last: on Windows the files still mapped can't
            // go, and the folder keeps its lock file, free once kloggr has
            // ended, for the next start to remove (#188).
            kloggr_core::temp_root::remove(&Self::temp_root());
            async {}
        })
        .detach();
        let mut this = Self {
            id: cx.entity_id(),
            window: window.window_handle(),
            geometry: Some(geometry_of(window)),
            tabs: Vec::new(),
            active: 0,
            title_mark: false,
            attention_asked: false,
            menu_bar: (!cfg!(target_os = "macos")).then(|| AppMenuBar::new(cx)),
            config_dir,
            session,
            tab_scroll: ScrollHandle::new(),
            tab_menu: Rc::default(),
            focus,
            error: None,
            opened_with_system: None,
            _prompt: None,
            extracting: None,
            extract_cancel: Arc::default(),
            _extract: None,
            _picker: None,
            _switcher: None,
            named_sessions: Vec::new(),
            mru: Vec::new(),
            mru_cycle: None,
            age: None,
            _age_timer: cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(1))
                        .await;
                    let alive = this.update(cx, |this, cx| {
                        let age = this.file_age(cx);
                        if age != this.age {
                            this.age = age;
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }),
            downloading: None,
            download_cancel: Arc::default(),
            _download: None,
        };
        this.reload_named_sessions();
        this.update_menus(cx);
        // Set names and active sets show in the menus.
        cx.observe_global::<Highlighters>(|this, cx| this.update_menus(cx))
            .detach();
        cx.observe_global::<Preferences>(|this, cx| {
            let shown = Preferences::get(cx).file.recent_files;
            this.session.recent_files.set_shown(shown);
            remote::update_intervals(cx);
            this.update_menus(cx);
        })
        .detach();
        this
    }

    /// The crawler of the current tab.
    pub fn crawler(&self) -> Option<&Entity<Crawler>> {
        self.tabs.get(self.active).map(|t| &t.crawler)
    }

    fn menus(&self, cx: &App) -> Vec<Menu> {
        self.menus_for(MenuOs::CURRENT, cx)
    }

    /// The menu bar on `os`. On macOS the first menu is the application
    /// menu (it gets the app's name there): About, Settings…, Services, Hide,
    /// Quit; File, Tools and Help then leave those out (klogg gets this from
    /// Qt's menu roles).
    pub(crate) fn menus_for(&self, os: MenuOs, cx: &App) -> Vec<Menu> {
        let mac = os == MenuOs::Mac;
        let view = &Preferences::get(cx).view;
        let no_tab = self.crawler().is_none();
        let following = self.crawler().is_some_and(|c| c.read(cx).is_following());
        let table_mode = self.crawler().is_some_and(|c| c.read(cx).is_table_mode());
        let frozen = self
            .crawler()
            .map(|c| c.read(cx).frozen_columns(cx))
            .unwrap_or_default();
        let recent = self.session.recent_files.shown();
        let mut recent_items: Vec<MenuItem> = recent
            .iter()
            .enumerate()
            .map(|(i, path)| {
                MenuItem::action(recent_label(i, path), OpenRecent { path: path.clone() })
            })
            .collect();
        recent_items.push(MenuItem::separator());
        recent_items.push(MenuItem::action(tr!("Clear List"), ClearRecent));
        let mut file = vec![
            MenuItem::action(tr!("New Window"), NewWindow),
            MenuItem::action(tr!("Open…"), Open),
            MenuItem::action(tr!("Open from Clipboard"), OpenClipboard),
            MenuItem::action(tr!("Open from URL…"), OpenUrl),
            MenuItem::submenu(Menu::new(tr!("Open Last")).items(
                Preferences::get(cx).file.open_last_mb.iter().map(|&mb| {
                    MenuItem::action(tr!("Last {size}…", size = mb_text(mb)), OpenLast { mb })
                }),
            )),
            MenuItem::submenu(
                Menu::new(tr!("Open Recent"))
                    .items(recent_items)
                    .disabled(recent.is_empty()),
            ),
            MenuItem::submenu(self.sessions_menu()),
            MenuItem::separator(),
            MenuItem::action(tr!("Close"), Close),
            MenuItem::action(tr!("Close Others"), CloseOthers),
            MenuItem::action(tr!("Close All"), CloseAllTabs),
        ];
        match os {
            MenuOs::Mac => {}
            MenuOs::Windows => {
                file.push(MenuItem::separator());
                file.push(MenuItem::action(tr!("Exit"), Quit));
            }
            MenuOs::Other => {
                file.push(MenuItem::separator());
                file.push(MenuItem::action(tr!("Quit"), Quit));
            }
        }
        let mut menus = Vec::new();
        if mac {
            menus.push(Self::app_menu());
        }
        menus.extend([
            Menu::new(tr!("File")).items(file),
            // klogg: the Edit menu, disabled without a file.
            Menu::new(tr!("Edit"))
                .items([
                    MenuItem::action(tr!("Copy"), log_view::Copy),
                    MenuItem::action(tr!("Select All"), log_view::SelectAll),
                    MenuItem::separator(),
                    MenuItem::action(tr!("Find…"), quick_find::Open),
                    MenuItem::separator(),
                    MenuItem::action(tr!("Go to Line…"), go_to_line::Open),
                    MenuItem::separator(),
                    MenuItem::action(tr!("Copy Path"), CopyPath),
                    MenuItem::action(tr!("Open Containing Folder"), OpenContainingFolder),
                    MenuItem::separator(),
                    MenuItem::action(tr!("Open in Editor"), OpenInEditor),
                    MenuItem::action(tr!("Clear File…"), ClearFile),
                    // #61: hides the lines, the file stays.
                    MenuItem::action(tr!("Clear All Lines So Far"), part::ClearAllLines),
                ])
                .disabled(no_tab),
            // klogg: View > Freeze columns in main / filtered view.
            Menu::new(tr!("View")).items([
                MenuItem::action(tr!("Overview"), ToggleOverview).checked(view.overview),
                MenuItem::action(tr!("Line Numbers in Main View"), ToggleLineNumbersMain)
                    .checked(view.line_numbers_main),
                MenuItem::action(
                    tr!("Line Numbers in Filtered View"),
                    ToggleLineNumbersFiltered,
                )
                .checked(view.line_numbers_filtered),
                MenuItem::separator(),
                // #53.
                MenuItem::action(tr!("Table Mode"), crate::table::ToggleTableMode)
                    .checked(table_mode)
                    .disabled(no_tab),
                MenuItem::action(tr!("Text Wrap"), ToggleTextWrap).checked(view.text_wrap),
                // #10.
                MenuItem::action(tr!("Hide Matching Lines…"), crate::hide::HideMatchingLines)
                    .disabled(no_tab),
                // #56.
                MenuItem::action(tr!("Notes"), crate::notes::ToggleNotes).checked(view.notes),
                // klogg: no frozen columns with text wrap.
                MenuItem::action(tr!("Freeze Columns in Main View"), ToggleFreezeMain)
                    .checked(frozen.0.enabled)
                    .disabled(no_tab || view.text_wrap),
                MenuItem::action(tr!("Freeze Columns in Filtered View"), ToggleFreezeFiltered)
                    .checked(frozen.1.enabled)
                    .disabled(no_tab || view.text_wrap),
                MenuItem::separator(),
                // klogg: View > Follow File, Reload; Stop is on its toolbar.
                MenuItem::action(tr!("Follow File"), ToggleFollow)
                    .checked(following)
                    .disabled(no_tab),
                // kloggr: separators (#48).
                MenuItem::action(tr!("Insert Separator"), InsertSeparator).disabled(no_tab),
                MenuItem::action(tr!("Previous Separator"), PreviousSeparator).disabled(no_tab),
                MenuItem::action(tr!("Next Separator"), NextSeparator).disabled(no_tab),
                MenuItem::action(tr!("Clear Separators"), ClearSeparators).disabled(no_tab),
                MenuItem::separator(),
                MenuItem::action(tr!("Reload"), Reload).disabled(no_tab),
                // #57, #61: the undo of Open Last and Clear Before.
                MenuItem::action(tr!("Show Whole File"), part::ShowWholeFile)
                    .disabled(!self.crawler().is_some_and(|c| c.read(cx).is_part())),
                MenuItem::action(tr!("Stop"), Stop).disabled(no_tab),
                MenuItem::separator(),
                MenuItem::submenu(self.opened_files_menu()),
                MenuItem::separator(),
                MenuItem::action(tr!("Full Screen"), ToggleFullScreen)
                    .checked(self.geometry.is_some_and(|g| g.fullscreen)),
            ]),
            self.encoding_menu(cx),
            Menu::new(tr!("Tools")).items(
                (!mac)
                    .then(|| MenuItem::action(tr!("Options…"), ShowOptions))
                    .into_iter()
                    .chain([
                        MenuItem::action(tr!("Predefined Filters…"), EditPredefinedFilters),
                        MenuItem::action(tr!("Watch List…"), EditWatchList),
                        MenuItem::action(tr!("Scratchpad"), OpenScratchpad),
                        MenuItem::separator(),
                        MenuItem::action(tr!("Highlighters…"), EditHighlighters),
                        // #53.
                        MenuItem::action(tr!("Table Formats…"), crate::table::EditTableFormats),
                        MenuItem::action(tr!("Table Columns…"), crate::table::TableColumns)
                            .disabled(!table_mode),
                        MenuItem::submenu({
                            // The sets of the current file (#39).
                            let crawler = self.crawler().map(|c| c.read(cx));
                            Highlighters::menu(
                                crawler.and_then(|c| c.path()),
                                crawler.and_then(|c| c.highlighter_sets()),
                                cx,
                            )
                        }),
                        MenuItem::separator(),
                        MenuItem::action(tr!("Export Settings…"), ExportSettings),
                        MenuItem::action(tr!("Import Settings…"), ImportSettings),
                        // #133.
                        MenuItem::action(tr!("Import from klogg…"), ImportFromKlogg),
                    ]),
            ),
            self.favorites_menu(),
        ]);
        // klogg: Help > Documentation, Report Issue, About.
        let mut help = vec![
            MenuItem::action(tr!("Documentation"), help::ShowDocumentation),
            MenuItem::separator(),
            MenuItem::action(tr!("Report Issue…"), help::ReportIssue),
        ];
        if !mac {
            help.push(MenuItem::separator());
            help.push(MenuItem::action(tr!("About kloggr"), help::About));
        }
        menus.push(Menu::new(tr!("Help")).items(help));
        menus
    }

    /// macOS's application menu (#180), in the order of Apple's guidelines.
    fn app_menu() -> Menu {
        Menu::new("kloggr").items([
            MenuItem::action(tr!("About kloggr"), help::About),
            MenuItem::separator(),
            MenuItem::action(tr!("Settings…"), ShowOptions),
            MenuItem::separator(),
            MenuItem::os_submenu(tr!("Services"), gpui::SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(tr!("Hide kloggr"), HideApp),
            MenuItem::action(tr!("Hide Others"), HideOtherApps),
            MenuItem::action(tr!("Show All"), ShowAllApps),
            MenuItem::separator(),
            MenuItem::action(tr!("Quit kloggr"), Quit),
        ])
    }

    /// klogg: the Favorites menu (`updateFavoritesMenu`): add the current
    /// file, remove one, then the favorites.
    fn favorites_menu(&self) -> Menu {
        let current = self.tabs.get(self.active).map(|t| t.path.as_path());
        let can_add =
            current.is_some_and(|p| !self.session.is_favorite(p) && !Self::is_temporary(p));
        let mut items = vec![
            MenuItem::action(tr!("Add to Favorites"), AddToFavorites).disabled(!can_add),
            MenuItem::action(tr!("Remove from Favorites…"), RemoveFromFavorites)
                .disabled(self.session.favorites.is_empty()),
        ];
        if !self.session.favorites.is_empty() {
            items.push(MenuItem::separator());
        }
        items.extend(
            self.session.favorites.iter().map(|path| {
                MenuItem::action(path_label(path), OpenFavorite { path: path.clone() })
            }),
        );
        Menu::new(tr!("Favorites")).items(items)
    }

    /// File > Sessions (issue #62): save this window's tabs under a name,
    /// remove a saved session, then the saved sessions, which open in a new
    /// window.
    fn sessions_menu(&self) -> Menu {
        let can_save =
            self.config_dir.is_some() && self.tabs.iter().any(|t| !Self::is_temporary(&t.path));
        let mut items = vec![
            MenuItem::action(tr!("Save Session As…"), SaveSessionAs).disabled(!can_save),
            MenuItem::action(tr!("Remove Session…"), RemoveSession)
                .disabled(self.named_sessions.is_empty()),
        ];
        if !self.named_sessions.is_empty() {
            items.push(MenuItem::separator());
        }
        items.extend(self.named_sessions.iter().map(|(name, count)| {
            let label = if *count == 1 {
                tr!("{name} (1 file)", name = name)
            } else {
                tr!("{name} ({count} files)", name = name, count = count)
            };
            MenuItem::action(label, OpenSession { name: name.clone() })
        }));
        Menu::new(tr!("Sessions")).items(items)
    }

    /// Reads the saved sessions again, for File > Sessions.
    fn reload_named_sessions(&mut self) {
        self.named_sessions = self
            .config_dir
            .as_deref()
            .map(named_sessions::list)
            .unwrap_or_default()
            .into_iter()
            .map(|s| {
                let count = s.file_count();
                (s.name, count)
            })
            .collect();
    }

    /// File > Sessions > Save Session As…: asks for a name, then whether
    /// to replace a session saved under it.
    fn prompt_save_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.config_dir.is_none() {
            return;
        }
        let prompt = Prompt {
            title: tr!("Save session"),
            label: tr!("Name"),
            placeholder: None,
            ok: tr!("Save"),
            accept: |text| named_sessions::valid_name(text).is_some(),
        };
        self.prompt_text(
            prompt,
            String::new(),
            |this, name, window, cx| {
                let Some(dir) = this.config_dir.clone() else {
                    return;
                };
                let Some(name) = named_sessions::valid_name(&name).map(str::to_owned) else {
                    return;
                };
                if !named_sessions::exists(&dir, &name) {
                    this.save_named_session(&name, cx);
                    return;
                }
                let answer = window.prompt(
                    PromptLevel::Warning,
                    &tr!("A session called {name} exists. Replace it?", name = name),
                    None,
                    &[
                        PromptButton::new(tr!("Replace")),
                        PromptButton::cancel(tr!("Cancel")),
                    ],
                    cx,
                );
                cx.spawn_in(window, async move |this, cx| {
                    if answer.await == Ok(0) {
                        this.update(cx, |this, cx| this.save_named_session(&name, cx))
                            .ok();
                    }
                })
                .detach();
            },
            window,
            cx,
        );
    }

    /// Saves this window's tabs as the session `name`.
    pub(crate) fn save_named_session(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(dir) = &self.config_dir else {
            return;
        };
        let session = named_sessions::NamedSession::new(name, self.window_files(cx));
        if let Err(e) = named_sessions::save(dir, &session) {
            tracing::warn!("{e}");
            return;
        }
        // Every window's menu, this one included once its update is over.
        cx.defer(refresh_session_menus);
    }

    /// File > Sessions > Remove Session…: asks which one.
    fn prompt_remove_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let names: Vec<String> = self.named_sessions.iter().map(|(n, _)| n.clone()).collect();
        if names.is_empty() {
            return;
        }
        let Some(dir) = self.config_dir.clone() else {
            return;
        };
        let labels = switcher::Labels {
            title: tr!("Remove session"),
            ok: tr!("Remove"),
        };
        let entries = names
            .iter()
            .map(|name| switcher::Entry {
                name: name.clone(),
                path: dir
                    .join(named_sessions::SESSIONS_DIR)
                    .join(named_sessions::file_name(name)),
            })
            .collect();
        self._switcher = Some(switcher::open(
            labels,
            entries,
            0,
            window,
            cx,
            move |index, _, cx| {
                if let Err(e) = named_sessions::remove(&dir, &names[index]) {
                    tracing::warn!("cannot remove session {:?}: {e}", names[index]);
                }
                cx.defer(refresh_session_menus);
            },
        ));
    }

    /// klogg: View > Opened Files: the switcher, then a tab per file.
    fn opened_files_menu(&self) -> Menu {
        let mut items = vec![
            MenuItem::action(tr!("Switch to File…"), SelectOpenFile),
            MenuItem::separator(),
        ];
        items.extend(self.tabs.iter().enumerate().map(|(index, tab)| {
            MenuItem::action(tab.path.display().to_string(), ActivateTab { index })
                .checked(index == self.active)
        }));
        Menu::new(tr!("Opened Files"))
            .items(items)
            .disabled(self.tabs.is_empty())
    }

    /// klogg: the Encoding menu (`EncodingMenu::generate`): Auto, then the
    /// encodings by group. klogg's "System" entry is left out: kloggr
    /// detects legacy encodings itself (`docs/decisions.md`).
    fn encoding_menu(&self, cx: &App) -> Menu {
        let crawler = self.crawler().map(|c| c.read(cx));
        let chosen = crawler.and_then(|c| c.encoding);
        let mut items = vec![
            MenuItem::action(tr!("Auto"), SetEncoding { name: None })
                .checked(crawler.is_some() && chosen.is_none()),
            MenuItem::separator(),
        ];
        items.extend(encoding::MENU.iter().map(|(group, names)| {
            MenuItem::submenu(
                Menu::new(crate::i18n::tr(group)).items(names.iter().map(|name| {
                    let checked = chosen.is_some_and(|e| e.name() == *name);
                    MenuItem::action(
                        *name,
                        SetEncoding {
                            name: Some((*name).to_owned()),
                        },
                    )
                    .checked(checked)
                })),
            )
        }));
        Menu::new(tr!("Encoding"))
            .items(items)
            .disabled(crawler.is_none())
    }

    /// Publishes the menus: native on macOS, the in-window bar elsewhere.
    fn update_menus(&mut self, cx: &mut Context<Self>) {
        cx.set_menus(self.menus(cx));
        let owned = self.menus(cx).into_iter().map(Menu::owned).collect();
        GlobalState::global_mut(cx).set_app_menus(owned);
        if let Some(bar) = &self.menu_bar {
            bar.update(cx, |bar, cx| bar.reload(cx));
        }
    }

    /// Changes the session and saves it. The file is read again first:
    /// another window may have changed it (recent files, tab names…).
    fn update_session(&mut self, cx: &App, f: impl FnOnce(&mut Session)) {
        self.reload_session(cx);
        f(&mut self.session);
        if let Some(dir) = &self.config_dir
            && let Err(e) = self.session.save(dir)
        {
            tracing::warn!("{e}");
        }
    }

    /// Reads the session file again, for what other windows changed.
    fn reload_session(&mut self, cx: &App) {
        if let Some(dir) = &self.config_dir {
            self.session = Session::load(dir);
            self.session
                .recent_files
                .set_shown(Preferences::get(cx).file.recent_files);
        }
    }

    /// Opens `path` in a new tab, or shows its tab if it is open already
    /// (klogg: `loadFile`). The file is mapped and indexed on a dedicated
    /// thread (indexing itself runs on rayon), with progress in the status
    /// line.
    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let options = Preferences::get(cx).file.clone();
        let kind = if options.extract_archives {
            archive::kind(&path).unwrap_or(archive::Kind::Plain)
        } else {
            archive::Kind::Plain
        };
        if kind.is_plain() {
            self.open_with(path, None, window, cx);
        } else if options.extract_without_confirmation {
            self.extract(path, kind, window, cx);
        } else {
            // klogg: "Extract archive to temp folder?"; No opens nothing.
            // Deferred: a file given on the command line is opened while
            // the window (and its dialog layer) is still being built.
            let this = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                window.open_alert_dialog(cx, move |alert, _, _| {
                    let (this, path) = (this.clone(), path.clone());
                    alert
                        .title(tr!("Open archive"))
                        .description(tr!(
                            "Extract {file} to a temporary folder?",
                            file = file_name(&path),
                        ))
                        .platform_buttons(tr!("Extract"), Some(tr!("Cancel")))
                        .on_ok(move |_, window, cx| {
                            let path = path.clone();
                            this.update(cx, |ws, cx| ws.extract(path, kind, window, cx))
                                .ok();
                            true
                        })
                });
            });
        }
    }

    /// Opens `path`, and follows it with the command line's `-f` (klogg:
    /// `loadInitialFile` with `followFile`), or only its end with
    /// `--last-mb` (#57).
    pub fn open_following(
        &mut self,
        path: PathBuf,
        how: crate::OpenHow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = &Preferences::get(cx).file;
        let archive = options.extract_archives && archive::kind(&path).is_ok_and(|k| !k.is_plain());
        if how == crate::OpenHow::default() || archive {
            self.open(path, window, cx);
            return;
        }
        let mut context = Preferences::get(cx).new_file_context();
        context.follow = how.follow;
        context.part = how.last_mb.map(last_mb_part);
        self.open_with(path, Some(context), window, cx);
    }

    /// Shows a capture of standard input (#71) in a new tab, followed, and
    /// named `stdin` or `--name`'s name. Renaming the tab later keeps it
    /// capturing and following: a tab's name is only its label.
    pub fn open_capture(
        &mut self,
        capture: kloggr_core::instance::Capture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = std::fs::canonicalize(&capture.path).unwrap_or(capture.path);
        // This kloggr shows it: it removes it when the tab closes.
        kloggr_core::stdin::track(&path);
        if let Some(name) = capture.name {
            self.update_session(cx, |s| s.set_tab_name(&path, &name));
        }
        let mut context = Preferences::get(cx).new_file_context();
        context.follow = true;
        self.open_with(path, Some(context), window, cx);
    }

    /// File > Open Last ▸ N MB… (#57): asks for a file, and opens its end.
    /// A file already open shows its end instead.
    fn open_last(&mut self, mb: u32, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr!("Open Last {size}", size = mb_text(mb))),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.open_last_of(path, mb, window, cx)
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn open_last_of(
        &mut self,
        path: PathBuf,
        mb: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        let start = kloggr_core::Start::LastBytes(u64::from(mb) << 20);
        if let Some(index) = self.tabs.iter().position(|t| t.path == path) {
            self.activate(index, window, cx);
            self.tabs[index]
                .crawler
                .update(cx, |c, cx| c.open_part(start, cx));
            return;
        }
        let mut context = Preferences::get(cx).new_file_context();
        context.part = Some(last_mb_part(mb));
        self.open_with(path, Some(context), window, cx);
    }

    /// Where files taken out of archives go; removed when kloggr quits
    /// (klogg: `tempDir_`).
    fn temp_root() -> PathBuf {
        let root = kloggr_core::temp_root::path_in(&std::env::temp_dir());
        // Tests run in parallel threads of one process and remove the
        // folder when done: each test thread gets its own.
        #[cfg(test)]
        let root = tests::TEMP_ROOT.with(|n| root.join(format!("test-{n}")));
        root
    }

    /// File > Open from Clipboard (klogg: `openClipboard`): the clipboard's
    /// text, saved to a temporary file, in a new tab.
    fn open_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|c| c.text());
        let Some(text) = text.filter(|t| !t.is_empty()) else {
            self.error = Some(tr!("The clipboard holds no text").to_string());
            cx.notify();
            return;
        };
        match Self::temp_file("clipboard", ".txt")
            .and_then(|path| std::fs::write(&path, text).map(|_| path))
        {
            Ok(path) => self.open_with(path, None, window, cx),
            Err(e) => {
                self.error = Some(tr!("Cannot save the clipboard: {error}", error = e).to_string());
                cx.notify();
            }
        }
    }

    /// View > Opened Files > Switch to File… (klogg: `selectOpenedFile`).
    fn select_open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        let files = self
            .tabs
            .iter()
            .map(|t| switcher::Entry {
                name: self.tab_label(t),
                path: t.path.clone(),
            })
            .collect();
        let this = cx.entity().downgrade();
        let labels = switcher::Labels {
            title: tr!("Switch to file"),
            ok: tr!("Switch"),
        };
        self._switcher = Some(switcher::open(
            labels,
            files,
            self.active,
            window,
            cx,
            move |index, window, cx| {
                this.update(cx, |ws, cx| ws.activate(index, window, cx))
                    .ok();
            },
        ));
    }

    /// Downloads `url` to the temporary folder, with progress in the status
    /// line, then opens it like any file (klogg: `openRemoteFile`). Stop
    /// (Esc) cancels it.
    #[cfg(test)]
    fn open_url(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_url_with(url, remote::Choice::default(), window, cx);
    }

    /// [`open_url`](Self::open_url), following the file or only its end as
    /// the dialog chose (#74; `kloggr_core::remote`).
    fn open_url_with(
        &mut self,
        url: String,
        choice: remote::Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(url) = download::parse_url(&url) else {
            self.error = Some(
                tr!(
                    "{url} is not an http or https URL",
                    url = download::shown_url(&url)
                )
                .to_string(),
            );
            cx.notify();
            return;
        };
        // A new download replaces the running one.
        self.download_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.download_cancel = cancel.clone();
        let control = Arc::new(kloggr_core::remote::Control::new(
            cancel,
            remote::interval(cx),
        ));
        let pending = remote::Pending::new(&url, control.clone());
        let shown = pending.shown.clone();
        let state = pending.state.clone();
        let dir = Self::temp_root().join("downloads");
        let (tx, rx) = async_channel::unbounded();
        let thread_url = url.clone();
        let fetch = choice.fetch();
        background::spawn_blocking(
            "kloggr-download",
            move || {
                let mut last = None;
                let started =
                    kloggr_core::remote::start(&thread_url, &dir, fetch, &control, |got, total| {
                        // One event per percent, or per MiB without a size.
                        let step = total.map_or(got >> 20, |t| got * 100 / t.max(1));
                        if last.replace(step) != Some(step) {
                            tx.send_blocking(DownloadEvent::Progress(got, total)).ok();
                        }
                    });
                let started = match started {
                    Ok(started) => started,
                    Err(e) => {
                        tx.send_blocking(DownloadEvent::Failed(e)).ok();
                        return;
                    }
                };
                // A window closed (or Esc) meanwhile: nothing to follow.
                if let Some(follower) = started.follower.filter(|_| !control.cancelled()) {
                    let streaming = started.streaming;
                    let ready = kloggr_core::remote::Event::Ready {
                        path: started.path.clone(),
                        streaming,
                        whole: started.whole,
                    };
                    remote::apply(&state, &ready, streaming);
                    // Its own thread, also in tests: it runs until the tab
                    // closes, and only writes the state the windows read.
                    std::thread::Builder::new()
                        .name("kloggr-follow-url".into())
                        .spawn(move || {
                            follower.run(&control, |event| remote::apply(&state, &event, streaming))
                        })
                        .expect("failed to spawn a worker thread");
                }
                tx.send_blocking(DownloadEvent::Ready {
                    path: started.path,
                    whole: started.whole,
                })
                .ok();
            },
            cx,
        );
        remote::refresh_windows_on_changes(cx);
        self.downloading = Some(tr!("Downloading {url}…", url = shown).to_string());
        self.error = None;
        cx.notify();
        let mut pending = Some(pending);
        self._download = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let alive = this.update_in(cx, |this, window, cx| {
                    match event {
                        DownloadEvent::Progress(got, total) => {
                            let done = match total {
                                Some(total) => format!("{}%", got * 100 / total.max(1)),
                                None => archives::human_size(got).to_string(),
                            };
                            this.downloading = Some(
                                tr!("Downloading {url}… {done}", url = shown, done = done)
                                    .to_string(),
                            );
                        }
                        DownloadEvent::Ready { path, whole } => {
                            this.downloading = None;
                            // From now on the tab stops it, not Esc or the
                            // next download.
                            this.download_cancel = Arc::default();
                            let path = std::fs::canonicalize(&path).unwrap_or(path);
                            let Some(pending) = pending.take() else {
                                return;
                            };
                            let options = &Preferences::get(cx).file;
                            let archive = options.extract_archives
                                && archive::kind(&path).is_ok_and(|k| !k.is_plain());
                            if archive {
                                // Extracted: there is nothing to follow.
                                pending.control.cancel.store(true, Ordering::Relaxed);
                                this.open(path, window, cx);
                            } else {
                                pending.register(&path, whole, cx);
                                if choice.follow {
                                    let how = crate::OpenHow {
                                        follow: true,
                                        last_mb: None,
                                    };
                                    this.open_following(path.clone(), how, window, cx);
                                } else {
                                    this.open(path.clone(), window, cx);
                                }
                                // Not opened: no tab stops it.
                                if !this.tabs.iter().any(|t| t.path == path) {
                                    remote::stop(&path, cx);
                                }
                            }
                        }
                        DownloadEvent::Failed(download::DownloadError::Cancelled) => {
                            this.downloading = None;
                        }
                        // klogg: a message box with the error.
                        DownloadEvent::Failed(e) => {
                            this.downloading = None;
                            this.error = Some(
                                tr!(
                                    "Cannot download {url}: {error}",
                                    url = shown,
                                    error = download::describe(&e, &url)
                                )
                                .to_string(),
                            );
                        }
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// A new file name in the temporary folder's `dir`: `{name}{ext}`, else
    /// `{name}-2{ext}`, `-3`…
    pub(crate) fn temp_named(dir: &str, name: &str, ext: &str) -> std::io::Result<PathBuf> {
        let dir = Self::temp_root().join(dir);
        std::fs::create_dir_all(&dir)?;
        Ok(std::iter::once(dir.join(format!("{name}{ext}")))
            .chain((2..).map(|n| dir.join(format!("{name}-{n}{ext}"))))
            .find(|p| !p.exists())
            .expect("a free name"))
    }

    /// A new file name in the temporary folder: `{stem}-1{ext}`, `-2`…
    fn temp_file(stem: &str, ext: &str) -> std::io::Result<PathBuf> {
        let dir = Self::temp_root().join(stem);
        std::fs::create_dir_all(&dir)?;
        Ok((1..)
            .map(|n| dir.join(format!("{stem}-{n}{ext}")))
            .find(|p| !p.exists())
            .expect("a free name"))
    }

    /// Files taken out of an archive aren't remembered: they are gone
    /// after quitting.
    /// Paths are compared resolved too: opened files are canonical, and the
    /// temporary directory may not be (`/var` is `/private/var` on macOS,
    /// Windows has short names and the `\\?\` prefix).
    pub(crate) fn is_temporary(path: &Path) -> bool {
        if kloggr_core::stdin::is_capture(path) {
            return true;
        }
        let root = Self::temp_root();
        let resolved = |p: &Path| std::fs::canonicalize(p).ok();
        path.starts_with(&root)
            || resolved(&root).is_some_and(|root| {
                path.starts_with(&root) || resolved(path).is_some_and(|path| path.starts_with(root))
            })
    }

    /// Decompresses or extracts `path` on a thread, with progress in the
    /// status line, then opens the result (klogg: `extractAndLoadFile`).
    pub fn extract(
        &mut self,
        path: PathBuf,
        kind: archive::Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        let dir = archive::temp_dir_for(&Self::temp_root(), &path);
        let (tx, rx) = async_channel::unbounded();
        let cancel = self.extract_cancel.clone();
        let (thread_path, thread_dir) = (path.clone(), dir.clone());
        background::spawn_blocking(
            "kloggr-extract",
            move || {
                let mut progress = |p: u8| {
                    tx.send_blocking(ExtractEvent::Progress(p)).ok();
                };
                let result = match kind {
                    archive::Kind::Compressed(c) => {
                        archive::decompress(&thread_path, c, &thread_dir, &cancel, &mut progress)
                            .map(|f| vec![f])
                    }
                    _ => archive::extract(&thread_path, kind, &thread_dir, &cancel, &mut progress),
                };
                tx.send_blocking(ExtractEvent::Done(result.map_err(|e| e.to_string())))
                    .ok();
            },
            cx,
        );
        let name = file_name(&path);
        self.extracting = Some(tr!("Extracting {name}…", name = name).to_string());
        self.error = None;
        cx.notify();
        self._extract = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let alive = this.update_in(cx, |this, window, cx| {
                    match event {
                        ExtractEvent::Progress(p) => {
                            this.extracting = Some(
                                tr!("Extracting {name}… {percent}%", name = name, percent = p)
                                    .to_string(),
                            );
                        }
                        ExtractEvent::Done(result) => {
                            this.extracting = None;
                            this.extracted(&path, kind, &dir, result, window, cx);
                        }
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    fn extracted(
        &mut self,
        archive_path: &Path,
        kind: archive::Kind,
        dir: &Path,
        result: Result<Vec<PathBuf>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = match result {
            Ok(files) => files,
            Err(e) => {
                // klogg: "Failed to extract %1".
                self.error = Some(
                    tr!(
                        "Failed to extract {file}: {error}",
                        file = archive_path.display(),
                        error = e
                    )
                    .to_string(),
                );
                return;
            }
        };
        self.add_recent(archive_path, cx);
        // Notes on its files are kept with the archive (#136), unless the
        // archive itself is temporary (downloaded from a URL).
        if !Self::is_temporary(archive_path) {
            archives::ArchiveMembers::record(archive_path, dir, &files, cx);
        }
        match files.as_slice() {
            [] => {
                self.error = Some(tr!("{file} is empty", file = archive_path.display()).to_string())
            }
            [file] => self.open_with(file.clone(), None, window, cx),
            _ if !kind.is_archive() => self.open_with(files[0].clone(), None, window, cx),
            _ => {
                let this = cx.entity().downgrade();
                let picker = archives::pick(
                    dir.to_path_buf(),
                    files,
                    window,
                    cx,
                    move |chosen, window, cx| {
                        this.update(cx, |ws, cx| {
                            for file in chosen {
                                ws.open_with(file, None, window, cx);
                            }
                        })
                        .ok();
                    },
                );
                self._picker = Some(picker);
            }
        }
    }

    /// Like [`open`](Self::open), restoring the file's state from a session.
    fn open_with(
        &mut self,
        path: PathBuf,
        context: Option<FileContext>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_indexed(path, context, None, window, cx);
    }

    /// [`open_with`](Self::open_with), showing `log` if given: a file
    /// already indexed (a tab moved from another window, #66) isn't
    /// indexed again.
    fn open_indexed(
        &mut self,
        path: PathBuf,
        context: Option<FileContext>,
        log: Option<Arc<LogFile>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if let Some(index) = self.tabs.iter().position(|t| t.path == path) {
            self.activate(index, window, cx);
            return;
        }
        let (main_frozen, filtered_frozen) = self.session.frozen_columns(&path);
        // klogg: a new file gets the default search options
        // (`defaultView.*`), a session's file its own.
        let context = context.unwrap_or_else(|| Preferences::get(cx).new_file_context());
        let options = OpenOptions {
            encoding: context.encoding.as_deref().and_then(Encoding::for_label),
            hide_ansi: Preferences::get(cx).view.ansi.strips(),
            start: context.part.as_ref().map_or_default(crate::part::start_of),
            ..OpenOptions::default()
        };
        let crawler = cx.new(|cx| {
            let mut crawler = Crawler::new(window, cx);
            crawler.set_context(context, cx);
            crawler.set_frozen_columns(main_frozen, filtered_frozen, cx);
            crawler
        });
        let events = cx.subscribe_in(
            &crawler,
            window,
            |this, crawler, event: &CrawlerEvent, window, cx| {
                let crawler = crawler.clone();
                match event {
                    CrawlerEvent::OpenFile(path) => {
                        this.open_with(path.clone(), None, window, cx);
                        return;
                    }
                    CrawlerEvent::SessionChanged => {
                        this.save_open_files(cx);
                        return;
                    }
                    CrawlerEvent::FrozenChanged => {
                        // klogg: `saveFrozenColumns`.
                        if let Some(tab) = this.tabs.iter().find(|t| t.crawler == crawler) {
                            let (main, filtered) = crawler.read(cx).frozen_columns(cx);
                            let path = tab.path.clone();
                            this.update_session(cx, |s| {
                                s.set_frozen_columns(&path, main, filtered)
                            });
                        }
                        this.update_menus(cx);
                        return;
                    }
                    CrawlerEvent::Status => {
                        if this.crawler() == Some(&crawler) {
                            this.update_menus(cx);
                        }
                    }
                    CrawlerEvent::NewMatches => {
                        this.new_matches(&crawler, window, cx);
                    }
                    CrawlerEvent::WatchNotify(notice) => {
                        this.watch_notify(&crawler, notice, window, cx);
                        return;
                    }
                    CrawlerEvent::SearchAllFiles(search) => {
                        this.search_all_files(&crawler, search, window, cx);
                        return;
                    }
                    CrawlerEvent::NewData => {
                        let active = this.crawler().cloned();
                        if let Some(tab) = this.tabs.iter_mut().find(|t| t.crawler == crawler)
                            && active.as_ref() != Some(&crawler)
                        {
                            tab.new_data = true;
                        }
                    }
                }
                if let Some(tab) = this.tabs.iter_mut().find(|t| t.crawler == crawler) {
                    tab.status = status_of(&tab.path, crawler.read(cx));
                }
                cx.notify();
            },
        );
        let shown = path.display().to_string();
        // The status line names the file; its tooltip has the path (issue #100).
        let name = file_name(&path);
        let (tx, rx) = async_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let thread_cancel = cancel.clone();
        let thread_path = path.clone();
        if let Some(log) = log {
            tx.try_send(IndexEvent::Done(Ok(log))).ok();
        } else {
            background::spawn_blocking(
                "kloggr-index",
                move || {
                    let result = LogFile::open_with(&thread_path, options, &thread_cancel, |p| {
                        tx.send_blocking(IndexEvent::Progress(p)).ok();
                    });
                    tx.send_blocking(IndexEvent::Done(result.map(Arc::new)))
                        .ok();
                },
                cx,
            );
        }

        let started = Instant::now();
        let tab_crawler = crawler.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let alive = this.update_in(cx, |this, window, cx| {
                    let Some(index) = this.tabs.iter().position(|t| t.crawler == tab_crawler)
                    else {
                        return;
                    };
                    match event {
                        IndexEvent::Progress(p) => {
                            this.tabs[index].status = tr!(
                                "{file} — indexing {percent}%",
                                file = name,
                                percent = p.percent()
                            )
                            .to_string();
                        }
                        IndexEvent::Done(Ok(log)) => {
                            tracing::info!(
                                lines = log.line_count(),
                                index_bytes = log.index().allocated_bytes(),
                                elapsed = ?started.elapsed(),
                                "indexed {shown}"
                            );
                            let tab = &mut this.tabs[index];
                            let path = tab.path.clone();
                            tab.crawler.update(cx, |c, cx| {
                                c.set_log(Some(log), cx);
                                // The session's results tabs (issue #63).
                                c.restore_searches(window, cx);
                            });
                            tab.status = status_of(&path, tab.crawler.read(cx));
                            this.add_recent(&path, cx);
                        }
                        IndexEvent::Done(Err(OpenError::Cancelled(_))) => {}
                        IndexEvent::Done(Err(e)) => {
                            // klogg: the tab of a file that can't be read is
                            // closed, with an error.
                            this.close_tab(index, window, cx);
                            this.error = Some(e.to_string());
                        }
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        self.tabs.push(Tab {
            status: tr!("{file} — indexing…", file = file_name(&path)).to_string(),
            path,
            crawler,
            new_data: false,
            new_matches: false,
            all_files: false,
            cancel,
            _indexing: Some(task),
            _events: events,
        });
        self.error = None;
        self.update_other_files(cx);
        let index = self.tabs.len() - 1;
        self.activate(index, window, cx);
    }

    /// The tab's "Watch this file" (#30): pauses the watch list for it;
    /// saved in the session.
    fn toggle_watch_file(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        tab.crawler.update(cx, |c, cx| {
            c.watch_this_file = !c.watch_this_file;
            // Paused, the lines added meanwhile are not checked later.
            c.watched_to = c.log.as_deref().map_or(0, crate::follow::complete_lines);
            cx.notify();
        });
        self.save_open_files(cx);
        cx.notify();
    }

    /// A desktop notification for a watch that matched (#30): one per
    /// watch and file, replaced by the next with the count of the others
    /// since the last one was clicked; a click shows the line.
    fn watch_notify(
        &mut self,
        crawler: &Entity<Crawler>,
        notice: &WatchNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter().find(|t| &t.crawler == crawler) else {
            return;
        };
        let path = tab.path.clone();
        let file = self.tab_label(tab);
        let pattern = crate::watch_list::WatchLists::get(cx)
            .watches
            .get(notice.watch)
            .map(|w| w.pattern.clone())
            .unwrap_or_default();
        let tag = format!("kloggr-watch-{}-{}", notice.watch, path.display());
        let workspace = cx.entity().downgrade();
        let targets = cx.default_global::<WatchTargets>();
        let earlier = targets.0.get(&tag).map_or(0, |t| t.count);
        let count = earlier + notice.count;
        targets.0.insert(
            tag.clone(),
            WatchTarget {
                window: window.window_handle(),
                workspace,
                path,
                line: notice.line,
                count,
            },
        );
        let mut body = tr!(
            "line {line}: {text}",
            line = notice.line + 1,
            text = notice.text
        )
        .to_string();
        if count > 1 {
            body.push('\n');
            body.push_str(&tr!("+{count} more", count = count - 1));
        }
        cx.show_system_notification(gpui::SystemNotification {
            tag: tag.into(),
            title: tr!(
                "{file}: watch \"{pattern}\"",
                file = file,
                pattern = pattern
            ),
            body: body.into(),
            actions: Vec::new(),
        });
    }

    /// Shows line `line` of the tab of `path` (a click on a watch
    /// notification).
    fn show_file_line(
        &mut self,
        path: &Path,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|t| t.path == path) else {
            return;
        };
        self.activate(index, window, cx);
        let crawler = self.tabs[index].crawler.clone();
        crawler.update(cx, |c, cx| c.show_line_in_views(line, cx));
        cx.notify();
    }

    /// The watch list's last match in the status bar (#30); a click shows
    /// the line.
    fn watch_message(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let crawler = self.crawler().filter(|_| self.error.is_none())?.clone();
        let (text, _) = crawler.read(cx).watch_message.clone()?;
        Some(
            div()
                .id("watch-message")
                .flex_none()
                .max_w(px(360.))
                .truncate()
                .cursor_pointer()
                .text_color(cx.theme().blue)
                .tooltip(|window, cx| Tooltip::new(tr!("Show the line")).build(window, cx))
                .on_click(move |_, _, cx| crawler.update(cx, |c, cx| c.show_watch_match(cx)))
                .debug_selector(|| "watch-message".into())
                .child(text),
        )
    }

    /// Tells each tab whether other files are open, for Search in all open
    /// files (#11).
    fn update_other_files(&self, cx: &mut Context<Self>) {
        let others = self.tabs.len() > 1;
        for tab in &self.tabs {
            tab.crawler.update(cx, |c, cx| {
                if c.other_files != others {
                    c.other_files = others;
                    cx.notify();
                }
            });
        }
    }

    /// Search in all open files (#11; klogg issue #41, not in klogg): runs
    /// the search of tab `from` in every other tab, in a new results tab or
    /// replacing its search (Options > General). Each searches on its own
    /// worker; the tabs show their match counts until they are shown.
    fn search_all_files(
        &mut self,
        from: &Entity<Crawler>,
        search: &AllFilesSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new_tab = Preferences::get(cx).search.all_files_new_tab;
        let others: Vec<Entity<Crawler>> = self
            .tabs
            .iter_mut()
            .filter(|t| &t.crawler != from)
            .map(|t| {
                t.all_files = true;
                t.crawler.clone()
            })
            .collect();
        for crawler in others {
            crawler.update(cx, |c, cx| {
                c.run_all_files_search(search, new_tab, window, cx)
            });
        }
        cx.notify();
    }

    /// The match count on a tab searched by Search in all open files
    /// (#11): "…" while it searches, blue when it found something.
    fn all_files_count(&self, tab: &Tab, cx: &App) -> Option<impl IntoElement + use<>> {
        if !tab.all_files {
            return None;
        }
        let crawler = tab.crawler.read(cx);
        let theme = cx.theme();
        let (text, color) = if crawler.is_searching() || crawler.log.is_none() {
            ("…".to_owned(), theme.muted_foreground)
        } else {
            let n = crawler.filter.read(cx).matches().len();
            let color = if n > 0 {
                theme.blue
            } else {
                theme.muted_foreground
            };
            (n.to_string(), color)
        };
        Some(
            div()
                .flex_none()
                .px_1()
                .rounded_sm()
                .border_1()
                .border_color(color)
                .text_xs()
                .text_color(color)
                .child(text),
        )
    }

    fn add_recent(&mut self, path: &Path, cx: &mut Context<Self>) {
        if Self::is_temporary(path) {
            return;
        }
        self.update_session(cx, |s| s.recent_files.add(path.to_path_buf()));
        self.update_menus(cx);
    }

    /// Reopens the files of the last session, each with its state, and
    /// shows the tab that was current (klogg: `reloadSession`). Files that
    /// are gone are skipped.
    #[cfg(test)]
    pub fn restore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = self.session.all_windows().swap_remove(0);
        self.restore(first, window, cx);
    }

    /// Reopens one window's files from the session.
    pub fn restore(&mut self, files: WindowFiles, window: &mut Window, cx: &mut Context<Self>) {
        let current = files.current_file;
        let mut current_tab = None;
        for (i, file) in files.open_files.into_iter().enumerate() {
            if !file.path.is_file() {
                continue;
            }
            self.open_with(file.path, Some(file.context), window, cx);
            if i <= current {
                current_tab = Some(self.tabs.len() - 1);
            }
        }
        if let Some(index) = current_tab {
            self.activate(index, window, cx);
        }
        self.save_open_files(cx);
    }

    /// Stores the open tabs and their state in the session file (klogg:
    /// `writeSettings`, which does it on exit; here also on every tab change,
    /// so a crash keeps the tabs).
    fn save_open_files(&mut self, cx: &App) {
        // Every main window's tabs, in the order the windows opened.
        let id = self.id;
        let windows = MainWindows::live(cx)
            .iter()
            .map(|ws| {
                if ws.entity_id() == id {
                    self.window_files(cx)
                } else {
                    ws.read(cx).window_files(cx)
                }
            })
            .collect::<Vec<_>>();
        let windows = if windows.is_empty() {
            vec![self.window_files(cx)]
        } else {
            windows
        };
        self.update_session(cx, |s| s.set_windows(windows));
    }

    /// This window's tabs and their state, for the session.
    fn window_files(&self, cx: &App) -> WindowFiles {
        let open_files: Vec<OpenFile> = self
            .tabs
            .iter()
            .filter(|t| !Self::is_temporary(&t.path))
            .map(|t| OpenFile {
                path: t.path.clone(),
                context: t.crawler.read(cx).context(cx),
            })
            .collect();
        // The current tab, counted without the temporary files.
        let current_file = self
            .tabs
            .iter()
            .take(self.active)
            .filter(|t| !Self::is_temporary(&t.path))
            .count()
            .min(open_files.len().saturating_sub(1));
        WindowFiles {
            current_file,
            open_files,
            geometry: self.geometry,
        }
    }

    /// The window closed. If other main windows are left, the session
    /// forgets its tabs; if it was the last, they are what the next start
    /// reopens (klogg: the last closed window is saved).
    /// Removes the captures of standard input shown in this window's tabs
    /// (#71), and forgets their names: the window closes or kloggr quits.
    /// Their copies stop, which closes the pipes.
    fn release_captures(&mut self, cx: &App) {
        let captures: Vec<PathBuf> = self
            .tabs
            .iter()
            .map(|t| t.path.clone())
            .filter(|p| kloggr_core::stdin::is_capture(p))
            .collect();
        if captures.is_empty() {
            return;
        }
        self.update_session(cx, |s| {
            for path in &captures {
                s.set_tab_name(path, "");
            }
        });
        // Their tabs let go of the files first (Windows can't delete a
        // mapped file).
        self.tabs
            .retain(|t| !kloggr_core::stdin::is_capture(&t.path));
        for path in &captures {
            kloggr_core::stdin::remove(path);
        }
    }

    fn released(&mut self, cx: &mut App) {
        // A window closed while others stay open: its captures go too, and
        // its files from URLs stop following (#74).
        self.release_captures(cx);
        // A download still running: a follower would outlive the window.
        self.download_cancel.store(true, Ordering::Relaxed);
        for tab in &self.tabs {
            remote::stop(&tab.path, cx);
        }
        let quitting = cx.try_global::<MainWindows>().is_some_and(|w| w.quitting);
        let id = self.id;
        cx.default_global::<MainWindows>()
            .list
            .retain(|w| w.entity_id() != id);
        if quitting {
            return;
        }
        match MainWindows::live(cx).first() {
            Some(next) => next.update(cx, |ws, cx| ws.save_open_files(cx)),
            None => self.save_open_files(cx),
        }
    }

    /// Shows tab `index` (klogg: `currentTabChanged`).
    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        self.active = index;
        self.error = None;
        tab.new_data = false;
        tab.new_matches = false;
        tab.all_files = false;
        let id = tab.crawler.entity_id();
        if self.mru_cycle.is_none() {
            self.mru.retain(|&m| m != id);
            self.mru.insert(0, id);
        }
        let focus = tab.crawler.focus_handle(cx);
        window.focus(&focus, cx);
        self.tab_scroll.scroll_to_item(index);
        self.update_title(window);
        self.save_open_files(cx);
        self.update_menus(cx);
        cx.notify();
    }

    /// The window's title: the current file, then the app's name.
    fn title(&self) -> String {
        let title = match self.tabs.get(self.active) {
            Some(tab) => format!("{} — kloggr", file_name(&tab.path)),
            None => "kloggr".into(),
        };
        if self.title_mark {
            format!("● {title}")
        } else {
            title
        }
    }

    /// `crawler`'s auto-refreshed search found new matches (#30). Seen if
    /// its tab is shown in the active window with the results view tailing;
    /// otherwise the status bar counts them, a background tab gets a red
    /// dot, and a background window marks its title and asks for attention
    /// once (each an option).
    fn new_matches(
        &mut self,
        crawler: &Entity<Crawler>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.crawler() == Some(crawler);
        let active = window.is_window_active();
        if shown && active && crawler.read(cx).filtered.read(cx).is_following() {
            crawler.update(cx, |c, _| c.new_matches = None);
            return;
        }
        if !shown && let Some(tab) = self.tabs.iter_mut().find(|t| &t.crawler == crawler) {
            tab.new_matches = true;
        }
        if !active {
            let general = Preferences::get(cx).general.clone();
            if general.new_matches_title_mark && !self.title_mark {
                self.title_mark = true;
                self.update_title(window);
            }
            if general.new_matches_attention && !self.attention_asked {
                self.attention_asked = true;
                window.request_attention();
            }
        }
        cx.notify();
    }

    /// The search's state at the end of the status bar, "259 matches found"
    /// (#147; klogg shows it above the results). An error in the pattern is
    /// red, cut short with the whole message in its tooltip.
    fn search_count(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let crawler = self.crawler().filter(|_| self.error.is_none())?;
        let info = crawler.read(cx).info().clone();
        if info.text.is_empty() {
            return None;
        }
        let text: SharedString = info.text.into();
        let theme = cx.theme();
        Some(
            div()
                .id("search-count")
                .flex_none()
                .max_w(px(420.))
                .truncate()
                .text_color(if info.error {
                    theme.danger
                } else {
                    theme.muted_foreground
                })
                .child(text.clone())
                .debug_selector(|| "search-count".into())
                .when(info.error, |count| {
                    let tip: SharedString = info.detail.map_or(text, Into::into);
                    count.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                }),
        )
    }

    /// Export result ▾ at the end of the status bar (#147): the results
    /// view's rows, or its selected lines, to the clipboard or a file.
    fn export_button(&self, cx: &App) -> Option<gpui::AnyElement> {
        let crawler = self.crawler().filter(|_| self.error.is_none())?;
        let c = crawler.read(cx);
        // Table mode has no results view: the table's own export (#53).
        if c.is_table_mode() {
            return Some(Self::table_export_button(crawler.clone()).into_any_element());
        }
        let view = c.filtered.clone();
        let empty = c.filter.read(cx).row_count() == 0;
        Some(
            Button::new("export-result")
                .label(tr!("Export result"))
                .xsmall()
                .ghost()
                .dropdown_caret(true)
                .disabled(empty)
                .debug_selector(|| "export-result".into())
                .dropdown_menu_with_anchor(gpui::Anchor::BottomRight, move |menu, _, cx| {
                    let lines = view.read(cx).selected_lines();
                    let count = match lines {
                        0 => String::new(),
                        1 => tr!(" (1 line)").to_string(),
                        n => tr!(" ({count} lines)", count = n).to_string(),
                    };
                    let item = |label: String,
                                f: fn(
                        &mut log_view::LogView,
                        &mut Window,
                        &mut Context<log_view::LogView>,
                    )| {
                        let view = view.clone();
                        PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            view.update(cx, |v, cx| f(v, window, cx))
                        })
                    };
                    menu.item(item(tr!("Export to Clipboard").to_string(), |v, w, cx| {
                        v.copy_all(w, cx)
                    }))
                    .item(item(tr!("Export to File…").to_string(), |v, w, cx| {
                        v.save_to_file(false, w, cx)
                    }))
                    .separator()
                    .item(
                        item(
                            format!("{}{count}", tr!("Export Selection to Clipboard")),
                            |v, w, cx| v.copy_selection(false, w, cx),
                        )
                        .disabled(lines == 0),
                    )
                    .item(
                        item(
                            format!("{}{count}…", tr!("Export Selection to File")),
                            |v, w, cx| v.save_to_file(true, w, cx),
                        )
                        .disabled(lines == 0),
                    )
                })
                .into_any_element(),
        )
    }

    /// Table mode's Export result ▾ (#53): the table, or its selected
    /// rows, as CSV or TSV, to a file or the clipboard.
    fn table_export_button(crawler: Entity<Crawler>) -> impl IntoElement {
        use crate::table_export::Target;
        use kloggr_core::format::delimited::Delimited;
        Button::new("export-result")
            .label(tr!("Export result"))
            .xsmall()
            .ghost()
            .dropdown_caret(true)
            .debug_selector(|| "export-table".into())
            .dropdown_menu_with_anchor(gpui::Anchor::BottomRight, move |menu, _, cx| {
                use crate::table_export::Selected;
                let (rows, exportable) = {
                    let c = crawler.read(cx);
                    (c.selected_table_rows(cx), c.table_exportable(cx))
                };
                let count = match rows {
                    None => String::new(),
                    Some(Selected::Rows(1)) => tr!(" (1 row)").to_string(),
                    Some(Selected::Rows(n)) => {
                        tr!(" ({count} rows)", count = crate::table_rows::group(n)).to_string()
                    }
                    Some(Selected::Many) => tr!(
                        " ({count}+ rows)",
                        count = crate::table_rows::group(crate::table_export::COUNTED_ROWS)
                    )
                    .to_string(),
                };
                let item = |label: String, target: fn() -> Target, selected: bool| {
                    let crawler = crawler.clone();
                    PopupMenuItem::new(label)
                        .on_click(move |_, window, cx| {
                            crawler.update(cx, |c, cx| match target() {
                                Target::File(_, kind) => {
                                    c.export_table_file(kind, selected, window, cx)
                                }
                                Target::Clipboard => {
                                    c.export_table_to(Target::Clipboard, selected, window, cx)
                                }
                            })
                        })
                        .disabled(!exportable || (selected && rows.is_none()))
                };
                let csv = || Target::File(PathBuf::new(), Delimited::Csv);
                let tsv = || Target::File(PathBuf::new(), Delimited::Tsv);
                // No format matches the file (#217 review): say why the
                // items are greyed.
                menu.when(!exportable, |m| {
                    m.item(
                        PopupMenuItem::new(tr!("No table format matches this file")).disabled(true),
                    )
                    .separator()
                })
                .item(item(tr!("Export Table as CSV…").to_string(), csv, false))
                .item(item(tr!("Export Table as TSV…").to_string(), tsv, false))
                .item(item(
                    tr!("Copy Table as TSV").to_string(),
                    || Target::Clipboard,
                    false,
                ))
                .separator()
                .item(item(
                    format!("{}{count}…", tr!("Export Selected Rows as CSV")),
                    csv,
                    true,
                ))
                .item(item(
                    format!("{}{count}…", tr!("Export Selected Rows as TSV")),
                    tsv,
                    true,
                ))
                .item(item(
                    format!("{}{count}", tr!("Copy Selected Rows as TSV")),
                    || Target::Clipboard,
                    true,
                ))
            })
    }

    /// The status bar's "● 3 new matches" (#30): shows the first one.
    fn new_matches_badge(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let crawler = self.crawler().filter(|_| self.error.is_none())?.clone();
        let new = crawler.read(cx).new_matches?;
        let text = if new.count == 1 {
            tr!("● 1 new match")
        } else {
            tr!("● {count} new matches", count = new.count)
        };
        Some(
            div()
                .id("new-matches")
                .flex_none()
                .cursor_pointer()
                .text_color(cx.theme().danger)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(text)
                .tooltip(|window, cx| {
                    Tooltip::new(tr!("Show the first new match")).build(window, cx)
                })
                .on_click(move |_, _, cx| crawler.update(cx, |c, cx| c.show_new_matches(cx)))
                .debug_selector(|| "new-matches".into()),
        )
    }

    fn update_title(&self, window: &mut Window) {
        window.set_window_title(&self.title());
    }

    /// The other main windows, for the tab menu's Move to window ▸ (#66):
    /// each one's workspace id and the name of its current tab.
    fn other_windows(me: EntityId, cx: &App) -> Vec<(u64, String)> {
        MainWindows::live(cx)
            .into_iter()
            .filter(|w| w.entity_id() != me)
            .map(|w| {
                let ws = w.read(cx);
                let name = ws.tabs.get(ws.active).map_or_else(
                    || tr!("Window without files").to_string(),
                    |t| ws.tab_label(t),
                );
                (w.entity_id().as_u64(), name)
            })
            .collect()
    }

    /// Moves tab `index` to the window of workspace `target`, or to a new
    /// window (#66), with its state: search options and results tabs,
    /// marks, search limits, line colours, color labels, follow, its name
    /// and its notes. The file isn't indexed again; the searches run again.
    fn move_tab_to_window(
        &mut self,
        index: usize,
        target: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let crawler = tab.crawler.clone();
        let path = tab.path.clone();
        let notes = crawler.update(cx, |c, cx| c.notes.update(cx, |n, cx| n.for_move(cx)));
        let moved = {
            let c = crawler.read(cx);
            MovedTab {
                context: c.context(cx),
                log: c.log.clone(),
                name: self.session.tab_name(&path).map(str::to_owned),
                color_labels: c.color_labels.clone(),
                notes,
                view: c.view_state(cx),
                path,
            }
        };
        let target = target.and_then(|id| {
            MainWindows::live(cx)
                .into_iter()
                .find(|w| w.entity_id().as_u64() == id)
        });
        let config_dir = self.config_dir.clone();
        let (source, source_window) = (cx.entity().downgrade(), window.window_handle());
        cx.defer(move |cx| {
            // The target first: if it can't be opened, the tab stays here.
            let target = target.or_else(|| {
                crate::open_main_window(config_dir, None, Vec::new(), Default::default(), cx)?;
                MainWindows::live(cx).into_iter().last()
            });
            let Some(ws) = target else {
                return;
            };
            source_window
                .update(cx, |_, window, cx| {
                    source
                        .update(cx, |this, cx| {
                            if let Some(index) = this.tabs.iter().position(|t| t.crawler == crawler)
                            {
                                this.remove_tab(index, window, cx);
                            }
                        })
                        .ok();
                })
                .ok();
            let handle = ws.read(cx).window;
            handle
                .update(cx, |_, window, cx| {
                    ws.update(cx, |ws, cx| ws.adopt_tab(moved, window, cx));
                    window.activate_window();
                })
                .ok();
        });
    }

    /// Shows a tab moved from another window (see [`move_tab_to_window`](Self::move_tab_to_window)).
    fn adopt_tab(&mut self, moved: MovedTab, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = &moved.name {
            self.update_session(cx, |s| s.set_tab_name(&moved.path, name));
        }
        let before = self.tabs.len();
        let marks = moved.context.marks.clone();
        self.open_indexed(
            moved.path.clone(),
            Some(moved.context),
            moved.log,
            window,
            cx,
        );
        let (labels, notes, view) = (moved.color_labels, moved.notes, moved.view);
        if self.tabs.len() > before
            && let Some(tab) = self.tabs.last()
        {
            tab.crawler.update(cx, |c, cx| {
                c.color_labels = labels;
                c.show_color_labels(cx);
                c.notes.update(cx, |n, cx| n.adopt(notes, cx));
                c.restore_view_state(view, window, cx);
            });
        } else if let Some(tab) = self.tabs.iter().find(|t| t.path == moved.path) {
            // The file is already open here: that tab is shown, and gets the
            // moved tab's marks and notes, so that none is lost. Its own
            // searches, line colours and labels stay.
            tab.crawler.update(cx, |c, cx| {
                c.add_marks(marks, cx);
                c.notes.update(cx, |n, cx| n.adopt(notes, cx));
            });
        }
    }

    /// Closes tab `index`; the next one, or else the previous one, becomes
    /// current (as in Qt's tab widget).
    fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.tabs.get(index).map(|t| t.path.clone()) else {
            return;
        };
        self.remove_tab(index, window, cx);
        // A file from a URL stops following (#74); not in `remove_tab`: a
        // tab moved to another window keeps following.
        remote::stop(&path, cx);
        // Closing standard input's tab ends the input (#71): the copy stops
        // when its capture is gone, which closes the pipe. Here, not in
        // `remove_tab`: a tab moved to another window keeps its input.
        if kloggr_core::stdin::is_capture(&path) {
            self.update_session(cx, |s| s.set_tab_name(&path, ""));
            // Once the tab's views have let go of the file (Windows).
            cx.defer(move |_| kloggr_core::stdin::remove(&path));
        }
    }

    /// Takes tab `index` away (closed, or moved to another window); the
    /// next one, or else the previous one, becomes current.
    fn remove_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        self.update_other_files(cx);
        if self.tabs.is_empty() {
            self.active = 0;
            window.focus(&self.focus, cx);
            self.save_open_files(cx);
            self.update_title(window);
            self.update_menus(cx);
            cx.notify();
            return;
        }
        let active = if index < self.active || self.active >= self.tabs.len() {
            self.active.saturating_sub(1)
        } else {
            self.active
        };
        self.activate(active, window, cx);
    }

    /// Closes the tabs for which `close(index)` is true.
    fn close_tabs(
        &mut self,
        close: impl Fn(usize) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for index in (0..self.tabs.len()).rev() {
            if close(index) {
                self.close_tab(index, window, cx);
            }
        }
    }

    fn cycle_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.tabs.len();
        if n > 0 && Preferences::get(cx).general.tabs_mru {
            let order = self.mru_order();
            let at = self.mru_cycle.unwrap_or(0);
            let at = if forward {
                (at + 1) % n
            } else {
                (at + n - 1) % n
            };
            self.mru = order.clone();
            self.mru_cycle = Some(at);
            if let Some(index) = self
                .tabs
                .iter()
                .position(|t| t.crawler.entity_id() == order[at])
            {
                self.activate(index, window, cx);
            }
        } else if n > 0 {
            let next = if forward {
                (self.active + 1) % n
            } else {
                (self.active + n - 1) % n
            };
            self.activate(next, window, cx);
        }
    }

    /// The open tabs' crawlers, most recently used first; tabs never shown
    /// come last, in tab order.
    fn mru_order(&self) -> Vec<EntityId> {
        let open: Vec<EntityId> = self.tabs.iter().map(|t| t.crawler.entity_id()).collect();
        let mut order: Vec<EntityId> = self
            .mru
            .iter()
            .copied()
            .filter(|id| open.contains(id))
            .collect();
        order.extend(open.into_iter().filter(|id| !self.mru.contains(id)));
        order
    }

    /// The modifiers of Ctrl+Tab were released: the tab reached becomes the
    /// most recently used.
    fn end_mru_cycle(&mut self) {
        if self.mru_cycle.take().is_some()
            && let Some(tab) = self.tabs.get(self.active)
        {
            let id = tab.crawler.entity_id();
            self.mru.retain(|&m| m != id);
            self.mru.insert(0, id);
        }
    }

    fn prompt_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr!("Open")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                for path in paths {
                    this.open(path, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Favorites > Add to Favorites (klogg: `addToFavorites`).
    fn add_to_favorites(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.tabs.get(self.active).map(|t| t.path.clone()) else {
            return;
        };
        if Self::is_temporary(&path) {
            return;
        }
        self.update_session(cx, |s| s.add_favorite(&path));
        self.update_menus(cx);
    }

    /// Favorites > Remove from Favorites… (klogg: `removeFromFavorites`,
    /// which asks which one, the current file first).
    fn prompt_remove_favorite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let files = self.session.favorites.clone();
        if files.is_empty() {
            return;
        }
        let current = self.tabs.get(self.active).map(|t| t.path.as_path());
        let selected = files
            .iter()
            .position(|f| Some(f.as_path()) == current)
            .unwrap_or(0);
        let this = cx.entity().downgrade();
        let labels = switcher::Labels {
            title: tr!("Remove from favorites"),
            ok: tr!("Remove"),
        };
        let chosen_files = files.clone();
        self._switcher = Some(switcher::open(
            labels,
            files.into_iter().map(switcher::Entry::file).collect(),
            selected,
            window,
            cx,
            move |index, _, cx| {
                let path = chosen_files[index].clone();
                this.update(cx, |ws, cx| {
                    ws.update_session(cx, |s| s.remove_favorite(&path));
                    ws.update_menus(cx);
                })
                .ok();
            },
        ));
    }

    /// Opens a favorite, offering to remove it if it is gone (klogg:
    /// `openFileFromFavorites`).
    fn open_favorite(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if std::fs::File::open(&path).is_ok() {
            self.open(path, window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &tr!(
                "Could not read file {file}. Remove it from favorites?",
                file = path.display(),
            ),
            None,
            &[
                PromptButton::new(tr!("Remove")),
                PromptButton::cancel(tr!("Keep")),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| {
                    this.update_session(cx, |s| s.remove_favorite(&path));
                    this.update_menus(cx);
                })
                .ok();
            }
        })
        .detach();
    }

    /// Opens a recent file, offering to forget it if it is gone (klogg:
    /// `openFileFromRecent`).
    fn open_recent(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if std::fs::File::open(&path).is_ok() {
            self.open(path, window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &tr!(
                "Could not read file {file}. Remove it from recent files?",
                file = path.display(),
            ),
            None,
            &[
                PromptButton::new(tr!("Remove")),
                PromptButton::cancel(tr!("Keep")),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| {
                    this.update_session(cx, |s| s.recent_files.remove(&path));
                    this.update_menus(cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn clear_recent(&mut self, cx: &mut Context<Self>) {
        self.update_session(cx, |s| s.recent_files.clear());
        self.update_menus(cx);
    }

    /// Files dropped on the window, each in its tab (klogg: `dropEvent`).
    fn drop_paths(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        for path in paths.paths().iter().filter(|p| p.is_file()) {
            self.open(path.clone(), window, cx);
        }
    }

    /// View > Reload (klogg: `MainWindow::reload`): indexes the current
    /// file again, keeping its marks. Ignored while it is first indexed.
    fn reload(&mut self, cx: &mut Context<Self>) {
        // A file followed from a URL is downloaded again (#74); its
        // replacement is then indexed again like a rotated file.
        if let Some(tab) = self.tabs.get(self.active)
            && remote::reload(&tab.path, cx)
        {
            return;
        }
        if let Some(crawler) = self.crawler().cloned() {
            crawler.update(cx, |c, cx| c.reload_file(cx));
        }
    }

    /// Edit > Copy Path, or the tab's Copy full path (klogg:
    /// `copyFullPath`).
    fn copy_path(&self, index: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get(index) {
            let path = tab.path.display().to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(path));
        }
    }

    /// Edit > Clear File (klogg: `clearLog`): empties the current file on
    /// disk after a warning.
    /// Edit > Open in Editor: the editor command of Options > File, else the
    /// system's default application (klogg: `openFileInDefaultApplication`).
    fn open_in_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let path = tab.path.clone();
        let Some(command) = Preferences::get(cx).file.editor.clone() else {
            cx.open_with_system(&path);
            self.opened_with_system = Some((path, Instant::now()));
            return;
        };
        let line = self
            .crawler()
            .and_then(|c| c.read(cx).main_view().read(cx).selected_line(false, cx))
            .map_or(1, |l| l as u64 + 1);
        if let Err(e) = kloggr_core::editor::open(&command, &path, line) {
            tracing::warn!("cannot start the editor {command:?}: {e}");
            let description = tr!(
                "Cannot start \"{command}\": {error}\n\nCheck the external editor in Options > File.",
                command = command,
                error = e,
            );
            window.open_alert_dialog(cx, move |alert, _, _| {
                alert
                    .title(tr!("Open in Editor"))
                    .description(description.clone())
            });
        }
    }

    /// Whether `file`, just sent by another launch, is the one Open in
    /// Editor gave to the system a moment ago: then kloggr is the system's
    /// default application for it, and says how to choose an editor
    /// (variar/klogg#116).
    fn came_back(&mut self, file: &Path, window: &mut Window, cx: &mut Context<Self>) -> bool {
        const SOON: std::time::Duration = std::time::Duration::from_secs(5);
        let Some((sent, at)) = &self.opened_with_system else {
            return false;
        };
        let same = sent == file
            || std::fs::canonicalize(sent)
                .is_ok_and(|a| std::fs::canonicalize(file).is_ok_and(|b| a == b));
        if !same || at.elapsed() > SOON {
            return false;
        }
        self.opened_with_system = None;
        window.open_alert_dialog(cx, move |alert, _, _| {
            alert
                .title(tr!("kloggr is the default application for this file"))
                .description(tr!(
                    "Open in Editor asked the system to open the file, and the system opened it in kloggr. Set the editor to use in Options > File > External editor."
                ))
                .platform_buttons(tr!("Options…"), Some(tr!("Close")))
                .on_ok(|_, window, cx| {
                    window.dispatch_action(Box::new(ShowOptions), cx);
                    true
                })
        });
        true
    }

    fn clear_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let crawler = tab.crawler.clone();
        if crawler.read(cx).log.is_none() {
            return;
        }
        // #61: Clear View Only hides the lines and keeps the file, for
        // users who expect Ctrl+X to clear the screen.
        let answer = window.prompt(
            PromptLevel::Warning,
            &tr!(
                "Clear file {file}? Its content will be removed from disk. This can't be undone. Clear View Only hides the lines instead, and keeps the file.",
                file = tab.path.display(),
            ),
            None,
            &[
                PromptButton::new(tr!("Clear View Only")),
                PromptButton::new(tr!("Clear")),
                PromptButton::cancel(tr!("Cancel")),
            ],
            cx,
        );
        cx.spawn_in(window, async move |_, cx| {
            match answer.await {
                Ok(0) => {
                    crawler.update(cx, |c, cx| c.clear_all_lines(cx));
                    return;
                }
                Ok(1) => {}
                _ => return,
            }
            let task = crawler.update(cx, |c, cx| c.clear_file(cx));
            if let Err(e) = task.await {
                let message = tr!("Cannot clear the file: {error}", error = e);
                if let Ok(shown) = cx.update(|window, cx| {
                    window.prompt(
                        PromptLevel::Critical,
                        &message,
                        None,
                        &[PromptButton::ok(tr!("OK"))],
                        cx,
                    )
                }) {
                    shown.await.ok();
                }
            }
        })
        .detach();
    }

    /// View > Stop (klogg: `stopLoading`): stops the current tab's search,
    /// and its indexing, which closes the tab as in klogg (an interrupted
    /// load leaves no file to show).
    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.downloading.take().is_some() {
            self.download_cancel.store(true, Ordering::Relaxed);
            self._download = None;
            cx.notify();
            return;
        }
        let index = self.active;
        let Some(crawler) = self.crawler().cloned() else {
            return;
        };
        let first_load = crawler.read(cx).log.is_none();
        let stopped = crawler.update(cx, |c, cx| c.stop(cx));
        if first_load || stopped {
            self.close_tab(index, window, cx);
        }
    }

    fn status(&self) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        if let Some(extracting) = &self.extracting {
            return extracting.clone();
        }
        if let Some(downloading) = &self.downloading {
            return downloading.clone();
        }
        // Empty without a file: the window says what to do (issue #101).
        self.tabs
            .get(self.active)
            .map_or_else(String::new, |t| t.status.clone())
    }

    /// The status line, with what a file from a URL is doing (#74).
    fn status_text(&self, cx: &App) -> String {
        let status = self.status();
        if self.error.is_some() || self.extracting.is_some() || self.downloading.is_some() {
            return status;
        }
        let remote = self
            .tabs
            .get(self.active)
            .and_then(|t| remote::status(&t.path, cx));
        match remote {
            Some(remote) => format!("{status} — {remote}"),
            None => status,
        }
    }

    /// The full path of the file the status line is about, for its tooltip;
    /// after the URL it came from (without its credentials, #74).
    fn status_path(&self, cx: &App) -> Option<SharedString> {
        if self.error.is_some() || self.extracting.is_some() || self.downloading.is_some() {
            return None;
        }
        let tab = self.tabs.get(self.active)?;
        let path = tab.path.display().to_string();
        // The URL's state may be cut off in the status line.
        Some(match remote::status(&tab.path, cx) {
            Some(state) => format!("{state}\n{path}").into(),
            None => path.into(),
        })
    }

    /// The status line's tooltip: the whole line, which a narrow window
    /// cuts (the encoding at its end, #187), then the path.
    fn status_tooltip(&self, cx: &App) -> Option<SharedString> {
        // Same cases as the path alone (a URL's state is in the line).
        self.status_path(cx)?;
        let path = self.tabs.get(self.active)?.path.display().to_string();
        Some(format!("{}\n{path}", self.status_text(cx)).into())
    }

    /// How long ago the current file changed, while under a day (klogg
    /// issue #34).
    fn file_age(&self, cx: &App) -> Option<String> {
        let modified = self.crawler()?.read(cx).log.as_ref()?.modified()?;
        age_text(std::time::SystemTime::now().duration_since(modified).ok()?)
    }

    /// The right part of the status line: where the selection is, and how
    /// long ago the file changed.
    fn position_status(&self, cx: &App) -> String {
        let crawler = self.crawler().filter(|_| self.error.is_none());
        let position = crawler.and_then(|c| c.read(cx).position_status(cx));
        let age = crawler.and_then(|_| self.file_age(cx));
        position
            .into_iter()
            .chain(age)
            .collect::<Vec<_>>()
            .join(" — ")
    }

    /// The tab's text, with the part of the file shown: `app.log [last
    /// 100 MB]` (#57, #61).
    fn tab_text(&self, tab: &Tab, cx: &App) -> String {
        let label = self.tab_label(tab);
        match tab.crawler.read(cx).part_label() {
            Some(part) => format!("{label} [{part}]"),
            None => label,
        }
    }

    /// The tab's text: the name the user gave it, else the file name
    /// (klogg: `TabNameMapping`).
    fn tab_label(&self, tab: &Tab) -> String {
        self.session
            .tab_name(&tab.path)
            .map_or_else(|| file_name(&tab.path), str::to_owned)
    }

    pub fn rename_tab(&mut self, index: usize, name: &str, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get(index) {
            let path = tab.path.clone();
            self.update_session(cx, |s| s.set_tab_name(&path, name));
            cx.notify();
        }
    }

    /// Asks for the tab's new name (klogg: "Rename tab", `QInputDialog`).
    fn prompt_rename(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let current = self.tab_label(tab);
        self.prompt_text(
            Prompt {
                title: tr!("Rename tab"),
                label: tr!("Tab name (empty for the file name)"),
                placeholder: None,
                ok: tr!("OK"),
                accept: |_| true,
            },
            current,
            move |ws, name, _, cx| ws.rename_tab(index, &name, cx),
            window,
            cx,
        );
    }

    /// File > Open from URL… (klogg: `openUrl`, which offers the
    /// clipboard's text if it is a URL).
    fn prompt_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let initial = cx
            .read_from_clipboard()
            .and_then(|c| c.text())
            .filter(|t| download::parse_url(t).is_some())
            .map(|t| t.trim().to_owned())
            .unwrap_or_default();
        let this = cx.entity().downgrade();
        remote::open_dialog(
            initial,
            move |url, choice, window, cx| {
                this.update(cx, |ws, cx| ws.open_url_with(url, choice, window, cx))
                    .ok();
            },
            window,
            cx,
        );
    }

    /// A dialog asking for one line of text; Enter or OK passes it to
    /// `done`, once `prompt.accept` takes it.
    fn prompt_text(
        &mut self,
        prompt: Prompt,
        initial: String,
        done: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + Clone + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Prompt {
            title,
            label,
            placeholder,
            ok,
            accept,
        } = prompt;
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            if let Some(placeholder) = placeholder {
                s = s.placeholder(placeholder);
            }
            s.set_value(initial, window, cx);
            s
        });
        let this = cx.entity().downgrade();
        // Enter confirms.
        let on_enter = done.clone();
        self._prompt = Some(cx.subscribe_in(
            &input,
            window,
            move |ws, input, e: &InputEvent, window, cx| {
                // OK follows the text.
                if let InputEvent::Change = e {
                    window.refresh();
                }
                if let InputEvent::PressEnter { .. } = e {
                    let text = input.read(cx).value().to_string();
                    if !accept(&text) {
                        return;
                    }
                    window.close_dialog(cx);
                    on_enter(ws, text, window, cx);
                }
            },
        ));
        let first = std::cell::Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                input.focus_handle(cx).focus(window, cx);
            }
            let accepted = accept(&input.read(cx).value());
            let on_ok = {
                let (this, input, done) = (this.clone(), input.clone(), done.clone());
                move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    let text = input.read(cx).value().to_string();
                    window.close_dialog(cx);
                    this.update(cx, |ws, cx| done(ws, text, window, cx)).ok();
                }
            };
            dialog
                .title(title.clone())
                .w(px(480.))
                // The dialog's own Enter: the input's handles it, once the
                // text is accepted.
                .on_ok(|_, _, _| false)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_sm().child(label.clone()))
                        .child(Input::new(&input)),
                )
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .children(crate::dialogs::ordered(vec![
                            (
                                crate::dialogs::Role::Cancel,
                                Button::new("prompt-cancel")
                                    .label(tr!("Cancel"))
                                    .small()
                                    .on_click(|_, window, cx| window.close_dialog(cx)),
                            ),
                            (
                                crate::dialogs::Role::Ok,
                                Button::new("prompt-ok")
                                    .label(ok.clone())
                                    .small()
                                    .primary()
                                    .disabled(!accepted)
                                    .on_click(on_ok),
                            ),
                        ])),
                )
        });
    }

    /// Moves tab `from` to `to` (dragged in the tab bar); the current tab
    /// stays current.
    pub(crate) fn move_tab(
        &mut self,
        from: usize,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let n = self.tabs.len();
        if from == to || from >= n || to >= n {
            return;
        }
        let current = self.tabs[self.active].crawler.clone();
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = self
            .tabs
            .iter()
            .position(|t| t.crawler == current)
            .unwrap_or(0);
        self.save_open_files(cx);
        self.update_menus(cx);
        self.update_title(window);
        cx.notify();
    }

    /// The tab bar, shown with two tabs or more (klogg hides it for one).
    /// Whether a tab's context menu is open (it has the focus).
    fn tab_menu_open(&self, window: &Window, cx: &App) -> bool {
        self.tab_menu
            .borrow()
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some_and(|menu| menu.focus_handle(cx).contains_focused(window, cx))
    }

    fn render_tabs(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.tabs.len() < 2 {
            return None;
        }
        // The path tooltip would cover the menu's first item.
        let tooltips = !self.tab_menu_open(window, cx);
        let (accent, drop_bg) = (cx.theme().blue, cx.theme().drop_target);
        let danger = cx.theme().danger;
        // klogg issue #383: no close buttons, against closing by mistake.
        let close_buttons = Preferences::get(cx).view.tab_close_buttons;
        let last = self.tabs.len() - 1;
        let tabs = self.tabs.iter().enumerate().map(|(index, tab)| {
            let active = index == self.active;
            let label = div()
                .id(("tab-label", index))
                .debug_selector(move || format!("tab-label-{index}"))
                // Underlined in the accent colour; the others keep the space
                // so that nothing moves.
                .border_b_2()
                .border_color(if active {
                    accent
                } else {
                    gpui::transparent_black()
                })
                .flex()
                .items_center()
                .gap_1()
                .children((tab.new_matches || tab.new_data).then(|| {
                    // Red for new matches, as klogg's icon (#30).
                    let color = if tab.new_matches { danger } else { accent };
                    div().size(px(6.)).rounded_full().bg(color)
                }))
                .child(tab_text_element(self.tab_text(tab, cx), active))
                .children(self.all_files_count(tab, cx))
                .when(tooltips, |label| {
                    let path: SharedString = tab.path.display().to_string().into();
                    label.tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
                })
                .context_menu({
                    let tab_menu = self.tab_menu.clone();
                    let me = self.id;
                    let watched = tab.crawler.read(cx).watch_this_file;
                    move |menu, window, cx| {
                        *tab_menu.borrow_mut() = Some(cx.entity().downgrade());
                        let menu = menu
                            .menu(tr!("Close This"), Box::new(CloseTab { index }))
                            .menu(tr!("Close Others"), Box::new(CloseOtherTabs { index }))
                            .menu_with_disabled(
                                tr!("Close to the Left"),
                                Box::new(CloseTabsLeft { index }),
                                index == 0,
                            )
                            .menu_with_disabled(
                                tr!("Close to the Right"),
                                Box::new(CloseTabsRight { index }),
                                index == last,
                            )
                            .menu(tr!("Close All"), Box::new(CloseAllTabs))
                            .separator()
                            .menu(tr!("Copy Full Path"), Box::new(CopyTabPath { index }))
                            .menu(
                                tr!("Open Containing Folder"),
                                Box::new(OpenTabFolder { index }),
                            )
                            .separator()
                            .menu_with_check(
                                tr!("Watch This File"),
                                watched,
                                Box::new(ToggleWatchFile { index }),
                            )
                            .separator()
                            .menu(
                                tr!("Move to New Window"),
                                Box::new(MoveTabToNewWindow { index }),
                            );
                        // Move to window ▸, with two windows or more (#66).
                        let others = Workspace::other_windows(me, cx);
                        let menu = if others.is_empty() {
                            menu
                        } else {
                            menu.submenu(
                                tr!("Move to Window"),
                                window,
                                cx,
                                move |mut menu, _, _| {
                                    for (target, name) in &others {
                                        menu = menu.menu(
                                            name.clone(),
                                            Box::new(MoveTabToWindow {
                                                index,
                                                target: *target,
                                            }),
                                        );
                                    }
                                    menu
                                },
                            )
                        };
                        menu.separator()
                            .menu(tr!("Rename Tab"), Box::new(RenameTab { index }))
                            .menu(tr!("Reset Tab Name"), Box::new(ResetTabName { index }))
                    }
                });
            let dragged = DraggedTab {
                index,
                label: self.tab_label(tab).into(),
            };
            GuiTab::new()
                .child(label)
                // klogg: tabs can be moved (`setMovable`).
                .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                .drag_over::<DraggedTab>(move |style, _, _, _| style.bg(drop_bg))
                .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                    this.move_tab(dragged.index, index, window, cx)
                }))
                .when(close_buttons, |tab| {
                    tab.suffix(
                        div()
                            .debug_selector(move || format!("tab-close-{index}"))
                            .child(
                                Button::new(("tab-close", index))
                                    .label("×")
                                    .xsmall()
                                    .ghost()
                                    .tooltip(crate::shortcuts::with_keys(
                                        tr!("Close"),
                                        "mainwindow.close_file",
                                        cx,
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.close_tab(index, window, cx);
                                    })),
                            ),
                    )
                })
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, window, cx| this.close_tab(index, window, cx)),
                )
        });
        Some(
            TabBar::new("tabs")
                .track_scroll(&self.tab_scroll)
                .menu(true)
                .selected_index(self.active)
                .children(tabs)
                .on_click(
                    cx.listener(|this, index: &usize, window, cx| {
                        this.activate(*index, window, cx)
                    }),
                ),
        )
    }
}

/// A tab's text. The current tab's is semibold (issue #99); the weight is set
/// on the text alone, so the tab's context menu keeps the normal weight
/// (#183), and every tab keeps the semibold width, so that the tabs don't
/// move when the current one changes.
fn tab_text_element(text: String, active: bool) -> impl IntoElement {
    div()
        .relative()
        .child(
            div()
                .invisible()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(text.clone()),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .justify_center()
                .when(active, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                .child(text),
        )
}

/// How many recent files the empty window lists.
const EMPTY_RECENT: usize = 10;

impl Workspace {
    /// The window without a file (issue #101): an Open button with its key,
    /// then the recent files and the favorites as links.
    fn render_empty(&self, cx: &mut Context<Self>) -> gpui::Div {
        let theme = cx.theme();
        let (muted, hover) = (theme.muted_foreground, theme.muted);
        let hint = match crate::shortcuts::first_key_text("mainwindow.open_file", cx) {
            Some(key) => tr!("{key}, or drop a file here", key = key),
            None => tr!("or drop a file here"),
        };
        let link = |id: SharedString, path: PathBuf, favorite: bool, cx: &mut Context<Self>| {
            let name = file_name(&path);
            let dir = path
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            h_flex()
                .id(id)
                .w_full()
                .gap_2()
                .px_2()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .hover(|d| d.bg(hover))
                .child(
                    div()
                        .flex_none()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_sm()
                        .text_color(muted)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(dir),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    if favorite {
                        this.open_favorite(path.clone(), window, cx)
                    } else {
                        this.open_recent(path.clone(), window, cx)
                    }
                }))
        };
        let section = |title: SharedString, links: Vec<gpui::Stateful<gpui::Div>>| {
            (!links.is_empty()).then(|| {
                v_flex()
                    .w_full()
                    .gap_0p5()
                    .child(div().px_2().text_sm().text_color(muted).child(title))
                    .children(links)
            })
        };
        let recent: Vec<_> = self
            .session
            .recent_files
            .shown()
            .iter()
            .take(EMPTY_RECENT)
            .enumerate()
            .map(|(i, p)| link(format!("empty-recent-{i}").into(), p.clone(), false, cx))
            .collect();
        let favorites: Vec<_> = self
            .session
            .favorites
            .iter()
            .enumerate()
            .map(|(i, p)| link(format!("empty-favorite-{i}").into(), p.clone(), true, cx))
            .collect();
        div().size_full().flex().justify_center().child(
            v_flex()
                .debug_selector(|| "empty-window".into())
                .w(px(520.))
                .max_w_full()
                .pt(px(80.))
                .gap_4()
                .items_center()
                .child(
                    v_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("empty-open")
                                .primary()
                                .label(tr!("Open File…"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.prompt_open(window, cx)),
                                ),
                        )
                        .child(div().text_sm().text_color(muted).child(hint)),
                )
                .children(section(tr!("Recent files"), recent))
                .children(section(tr!("Favorites"), favorites)),
        )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, drop_bg) = (theme.border, theme.drop_target);
        let content = match self.crawler() {
            Some(crawler) => div().size_full().child(crawler.clone()),
            None => self.render_empty(cx),
        };
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &Open, window, cx| this.prompt_open(window, cx)))
            .on_action(cx.listener(|this, a: &OpenRecent, window, cx| {
                this.open_recent(a.path.clone(), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ClearRecent, _, cx| this.clear_recent(cx)))
            // klogg: `HighlightersMenu::saveCurrentHighlighterFromAction`.
            // With a file, the menus choose its sets (#39); without one, as in
            // klogg, the active sets.
            .on_action(cx.listener(|this, a: &ToggleHighlighterSet, _, cx| {
                let id = a.id.clone();
                if let Some(crawler) = this.crawler().cloned() {
                    crawler.update(cx, |c, cx| c.toggle_highlighter_set(&id, cx));
                } else {
                    Highlighters::update(cx, |sets| {
                        if sets.is_active(&id) {
                            sets.deactivate(&id)
                        } else {
                            sets.activate(&id)
                        }
                    });
                }
                this.update_menus(cx);
            }))
            .on_action(cx.listener(|this, _: &DefaultHighlighters, _, cx| {
                if let Some(crawler) = this.crawler().cloned() {
                    crawler.update(cx, |c, cx| c.set_highlighter_sets(None, cx));
                }
                this.update_menus(cx);
            }))
            .on_action(cx.listener(|_, _: &ShowOptions, window, cx| {
                options_dialog::open(window, cx);
            }))
            .on_action(
                cx.listener(|_, _: &OpenScratchpad, _, cx| {
                    crate::scratchpad::show(cx, |_, _, _| {})
                }),
            )
            .on_action(cx.listener(|_, _: &ExportSettings, window, cx| {
                crate::settings_bundle::export(window, cx)
            }))
            .on_action(cx.listener(|_, _: &ImportSettings, window, cx| {
                crate::settings_bundle::import(window, cx)
            }))
            .on_action(cx.listener(|_, _: &ImportFromKlogg, window, cx| {
                crate::settings_bundle::import_klogg(window, cx)
            }))
            .on_action(cx.listener(|_, _: &EditWatchList, window, cx| {
                crate::watch_list::edit_watch_list(window, cx)
            }))
            .on_action(
                cx.listener(|this, a: &ToggleWatchFile, _, cx| this.toggle_watch_file(a.index, cx)),
            )
            .on_action(cx.listener(|_, _: &EditPredefinedFilters, window, cx| {
                crate::saved_searches::edit_filters(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &crate::table::EditTableFormats, window, cx| {
                    // On the current tab's format, if it is in table mode.
                    let crawler = this.crawler().cloned();
                    let id = crawler.as_ref().and_then(|c| {
                        c.read(cx)
                            .main_view()
                            .read(cx)
                            .table()
                            .map(|t| t.format().id.clone())
                    });
                    crate::table_dialogs::open_formats(id, crawler, window, cx)
                }),
            )
            .on_action(cx.listener(|_, _: &ToggleOverview, window, cx| {
                toggle_view_option(|v| &mut v.overview, window, cx)
            }))
            .on_action(cx.listener(|_, _: &ToggleLineNumbersMain, window, cx| {
                toggle_view_option(|v| &mut v.line_numbers_main, window, cx)
            }))
            .on_action(cx.listener(|_, _: &ToggleLineNumbersFiltered, window, cx| {
                toggle_view_option(|v| &mut v.line_numbers_filtered, window, cx)
            }))
            .on_action(cx.listener(|_, _: &ToggleTextWrap, window, cx| {
                toggle_view_option(|v| &mut v.text_wrap, window, cx)
            }))
            .on_action(cx.listener(|_, _: &EditHighlighters, window, cx| {
                highlighters_dialog::open(window, cx)
            }))
            .on_action(cx.listener(|this, _: &NoHighlighters, _, cx| {
                if let Some(crawler) = this.crawler().cloned() {
                    crawler.update(cx, |c, cx| c.set_highlighter_sets(Some(Vec::new()), cx));
                } else {
                    Highlighters::update(cx, |sets| sets.deactivate_all());
                }
                this.update_menus(cx);
            }))
            .on_action(cx.listener(|this, _: &Close, window, cx| {
                let index = this.active;
                this.close_tab(index, window, cx)
            }))
            .on_action(
                cx.listener(|this, a: &CloseTab, window, cx| this.close_tab(a.index, window, cx)),
            )
            .on_action(cx.listener(|this, a: &CloseOtherTabs, window, cx| {
                let keep = a.index;
                this.close_tabs(|i| i != keep, window, cx)
            }))
            .on_action(cx.listener(|this, a: &CloseTabsLeft, window, cx| {
                let keep = a.index;
                this.close_tabs(|i| i < keep, window, cx)
            }))
            .on_action(cx.listener(|this, a: &CloseTabsRight, window, cx| {
                let keep = a.index;
                this.close_tabs(|i| i > keep, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseAllTabs, window, cx| {
                this.close_tabs(|_| true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseOthers, window, cx| {
                let keep = this.active;
                this.close_tabs(|i| i != keep, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseLeft, window, cx| {
                let keep = this.active;
                this.close_tabs(|i| i < keep, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseRight, window, cx| {
                let keep = this.active;
                this.close_tabs(|i| i > keep, window, cx)
            }))
            .on_action(cx.listener(|this, a: &CopyTabPath, _, cx| this.copy_path(a.index, cx)))
            .on_action(cx.listener(|this, a: &MoveTabToNewWindow, window, cx| {
                this.move_tab_to_window(a.index, None, window, cx)
            }))
            .on_action(cx.listener(|this, a: &MoveTabToWindow, window, cx| {
                this.move_tab_to_window(a.index, Some(a.target), window, cx)
            }))
            .on_action(
                cx.listener(|this, a: &ActivateTab, window, cx| this.activate(a.index, window, cx)),
            )
            .on_action(cx.listener(|this, a: &RenameTab, window, cx| {
                this.prompt_rename(a.index, window, cx)
            }))
            .on_action(
                cx.listener(|this, a: &ResetTabName, _, cx| this.rename_tab(a.index, "", cx)),
            )
            .on_action(cx.listener(|this, a: &OpenTabFolder, _, cx| {
                if let Some(tab) = this.tabs.get(a.index) {
                    cx.reveal_path(&tab.path);
                }
            }))
            .on_action(cx.listener(|this, _: &CopyPath, _, cx| this.copy_path(this.active, cx)))
            .on_action(
                cx.listener(|this, _: &OpenClipboard, window, cx| this.open_clipboard(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OpenUrl, window, cx| this.prompt_url(window, cx)))
            .on_action(cx.listener(|this, _: &AddToFavorites, _, cx| this.add_to_favorites(cx)))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| window.toggle_fullscreen()))
            // klogg: `showMaximized`; here it also restores a maximized window.
            .on_action(cx.listener(|_, _: &MaximizeWindow, window, _| window.zoom_window()))
            .on_action(cx.listener(|_, _: &MinimizeWindow, window, _| window.minimize_window()))
            .on_action(cx.listener(|this, _: &RemoveFromFavorites, window, cx| {
                this.prompt_remove_favorite(window, cx)
            }))
            .on_action(cx.listener(|this, _: &SaveSessionAs, window, cx| {
                this.prompt_save_session(window, cx)
            }))
            .on_action(cx.listener(|this, _: &RemoveSession, window, cx| {
                this.prompt_remove_session(window, cx)
            }))
            .on_action(cx.listener(|this, a: &OpenSession, _, cx| {
                let (Some(dir), name) = (this.config_dir.clone(), a.name.clone()) else {
                    return;
                };
                cx.defer(move |cx| {
                    if !open_named_session(&dir, &name, cx) {
                        refresh_session_menus(cx);
                    }
                });
            }))
            .on_action(cx.listener(|this, a: &OpenFavorite, window, cx| {
                this.open_favorite(a.path.clone(), window, cx)
            }))
            // klogg: File > New Window; it starts empty.
            .on_action(cx.listener(|this, _: &NewWindow, _, cx| {
                let config_dir = this.config_dir.clone();
                cx.defer(move |cx| {
                    crate::open_main_window(config_dir, None, Vec::new(), Default::default(), cx);
                });
            }))
            .on_action(
                cx.listener(|this, _: &SelectOpenFile, window, cx| {
                    this.select_open_file(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &OpenContainingFolder, _, cx| {
                if let Some(tab) = this.tabs.get(this.active) {
                    cx.reveal_path(&tab.path);
                }
            }))
            .on_action(
                cx.listener(|this, _: &OpenInEditor, window, cx| this.open_in_editor(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ClearFile, window, cx| this.clear_file(window, cx)))
            .on_action(
                cx.listener(|this, a: &OpenLast, window, cx| this.open_last(a.mb, window, cx)),
            )
            .on_action(cx.listener(|_, _: &crate::notes::ToggleNotes, window, cx| {
                let on = crate::notes::mode(cx);
                crate::notes::set_mode(!on, window, cx);
            }))
            .on_action(cx.listener(|this, _: &part::ClearAllLines, _, cx| {
                if let Some(c) = this.crawler().cloned() {
                    c.update(cx, |c, cx| c.clear_all_lines(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &part::ShowWholeFile, _, cx| {
                if let Some(c) = this.crawler().cloned() {
                    c.update(cx, |c, cx| c.show_whole_file(cx));
                }
            }))
            .on_action(
                cx.listener(|_, _: &help::ShowDocumentation, _, cx| help::show_documentation(cx)),
            )
            .on_action(cx.listener(|_, _: &help::ReportIssue, _, cx| help::report_issue(cx)))
            .on_action(cx.listener(|_, _: &help::About, window, cx| help::about(window, cx)))
            .on_action(cx.listener(|this, _: &Reload, _, cx| this.reload(cx)))
            .on_action(cx.listener(|this, a: &SetEncoding, _, cx| {
                let encoding = a.name.as_deref().and_then(Encoding::for_label);
                if let Some(crawler) = this.crawler().cloned() {
                    crawler.update(cx, |c, cx| c.set_encoding(encoding, cx));
                    this.save_open_files(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Stop, window, cx| this.stop(window, cx)))
            .on_action(cx.listener(|this, _: &LastTab, window, cx| {
                let last = this.tabs.len().saturating_sub(1);
                this.activate(last, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &NextTab, window, cx| this.cycle_tab(true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PrevTab, window, cx| this.cycle_tab(false, window, cx)),
            )
            .on_modifiers_changed(cx.listener(|this, e: &gpui::ModifiersChangedEvent, _, _| {
                if !e.modifiers.modified() {
                    this.end_mru_cycle();
                }
            }))
            .on_drop(cx.listener(Self::drop_paths))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(drop_bg))
            // Linux: our title bar with the icon, the title and the window
            // controls; Windows and macOS: the native one. Then the menus on
            // their own row, except on macOS where they are in the screen's
            // menu bar.
            .when(crate::OWN_TITLE_BAR, |this| {
                this.child(crate::title_bar(self.title()))
            })
            .when_some(self.menu_bar.clone(), |this, menus| {
                this.child(
                    div()
                        .h(px(32.))
                        .px_1()
                        .flex_none()
                        .border_b_1()
                        .border_color(border)
                        .child(menus),
                )
            })
            .children(self.render_tabs(window, cx))
            .child(div().flex_1().min_h_0().child(content))
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_4()
                    .text_sm()
                    .child(
                        div()
                            .id("status")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.status_text(cx))
                            .when_some(self.status_tooltip(cx), |status, tip| {
                                status.tooltip(move |window, cx| {
                                    Tooltip::new(tip.clone()).build(window, cx)
                                })
                            }),
                    )
                    .children(self.watch_message(cx))
                    .children(self.new_matches_badge(cx))
                    .child(div().flex_none().child(self.position_status(cx)))
                    .children(self.search_count(cx))
                    .children(self.export_button(cx)),
            )
    }
}

/// What [`Workspace::prompt_text`] asks.
struct Prompt {
    title: SharedString,
    label: SharedString,
    placeholder: Option<SharedString>,
    ok: SharedString,
    /// Whether OK and Enter take the text.
    accept: fn(&str) -> bool,
}

/// Flips a View menu option (klogg: View > Overview, Line numbers…).
fn toggle_view_option(
    field: fn(&mut kloggr_core::options::View) -> &mut bool,
    window: &mut Window,
    cx: &mut App,
) {
    let mut options = Preferences::get(cx).clone();
    let value = field(&mut options.view);
    *value = !*value;
    Preferences::set(options, Some(window), cx);
}

/// "path — N lines — encoding", or the indexing progress.
/// The status line of a tab: the file's name first (the path is in the
/// line's tooltip), then its size, date, lines and encoding.
fn status_of(path: &Path, crawler: &Crawler) -> String {
    let shown = file_name(path);
    if let Some(p) = crawler.saving {
        return tr!("{file} — saving {percent}%", file = shown, percent = p).to_string();
    }
    if let Some(p) = crawler.copying {
        return tr!("{file} — copying {percent}%", file = shown, percent = p).to_string();
    }
    match (crawler.reindex_percent(), &crawler.log) {
        (Some(p), _) => tr!("{file} — indexing {percent}%", file = shown, percent = p).to_string(),
        (None, Some(log)) => {
            // klogg: "Detected as …" or "Displayed as …".
            let encoding = log.encoding();
            let how = if crawler.encoding.is_some() {
                tr!("displayed as {encoding}", encoding = encoding)
            } else {
                tr!("detected as {encoding}", encoding = encoding)
            };
            let lines = log.line_count();
            // klogg's toolbar: size, modification date, encoding, lines.
            let size = archives::human_size(log.byte_len() as u64);
            let modified = log
                .modified()
                .map(|t| tr!(" — modified {date}", date = local_time(t)))
                .unwrap_or_default();
            let status = if lines == 1 {
                // Not "1 lines" (#184).
                tr!(
                    "{file} — {size}{modified} — 1 line — {encoding}",
                    file = shown,
                    size = size,
                    modified = modified,
                    encoding = how,
                )
            } else {
                tr!(
                    "{file} — {size}{modified} — {count} lines — {encoding}",
                    file = shown,
                    size = size,
                    modified = modified,
                    count = lines,
                    encoding = how,
                )
            }
            .to_string();
            // "showing the last 100 MB of 9.8 GiB" (#57, #61).
            match crawler.part_status() {
                Some(part) => format!("{status} — {part}"),
                None => status,
            }
        }
        (None, None) => tr!("{file} — indexing…", file = shown).to_string(),
    }
}

/// "changed 5 s ago", "changed 3 min ago", "changed 2 h ago"; `None` from
/// a day on, where the date in the status line says enough.
fn age_text(age: std::time::Duration) -> Option<String> {
    let secs = age.as_secs();
    Some(match secs {
        0..60 => tr!("changed {count} s ago", count = secs).to_string(),
        60..3600 => tr!("changed {count} min ago", count = secs / 60).to_string(),
        3600..86400 => tr!("changed {count} h ago", count = secs / 3600).to_string(),
        _ => return None,
    })
}

/// "2026-11-11 14:02:05", in the local time zone.
fn local_time(time: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(time)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

/// The file name shown for `path`; `stdin` for standard input (#71).
fn file_name(path: &Path) -> String {
    if kloggr_core::stdin::is_capture(path) {
        return "stdin".to_owned();
    }
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The window's size and place, and whether it is maximized or full screen.
fn geometry_of(window: &Window) -> WindowGeometry {
    let (bounds, maximized, fullscreen) = match window.window_bounds() {
        gpui::WindowBounds::Windowed(b) => (b, false, false),
        gpui::WindowBounds::Maximized(b) => (b, true, false),
        gpui::WindowBounds::Fullscreen(b) => (b, false, true),
    };
    WindowGeometry {
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
        maximized,
        fullscreen,
    }
}

/// "1  app.log — /var/log" (klogg numbers recent files 1..9, then a, b, …).
/// "100 MB", "1024 MB": Open Last's sizes.
pub(crate) fn mb_text(mb: u32) -> String {
    format!("{mb} MB")
}

/// The session part of Open Last.
fn last_mb_part(mb: u32) -> kloggr_core::settings::SavedPart {
    kloggr_core::settings::SavedPart {
        last_bytes: Some(u64::from(mb) << 20),
        ..Default::default()
    }
}

fn recent_label(index: usize, path: &Path) -> String {
    let key = match index {
        0..=8 => char::from(b'1' + index as u8),
        _ => char::from(b'a' + (index - 9) as u8),
    };
    format!("{key}  {}", path_label(path))
}

/// "app.log — /var/log", the folder shortened in the middle when long
/// (klogg: `DisplayFilePath`, `shrinkPath`).
fn path_label(path: &Path) -> String {
    const MAX_DIR: usize = 60;
    let dir = path
        .parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    let chars: Vec<char> = dir.chars().collect();
    let dir = if chars.len() > MAX_DIR {
        let keep = (MAX_DIR - 1) / 2;
        let head: String = chars[..keep].iter().collect();
        let tail: String = chars[chars.len() - keep..].iter().collect();
        format!("{head}…{tail}")
    } else {
        dir
    };
    format!("{} — {dir}", file_name(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{FileDropEvent, TestAppContext, VisualTestContext, point};
    use std::sync::atomic::AtomicUsize;

    static TEMP_ROOTS: AtomicUsize = AtomicUsize::new(0);

    thread_local! {
        /// The number of this test thread's `Workspace::temp_root`.
        pub(super) static TEMP_ROOT: usize = TEMP_ROOTS.fetch_add(1, Ordering::Relaxed);
    }

    /// Runs the UI tasks until `done` holds, letting the worker threads
    /// (indexing, downloads, extraction) progress in between. The deadline
    /// is generous: parallel tests load the machine.
    fn wait_until(
        cx: &mut VisualTestContext,
        mut done: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        let deadline = Instant::now() + std::time::Duration::from_secs(60);
        loop {
            cx.run_until_parked();
            if done(cx) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    struct Fixture {
        dir: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("kloggr-ws-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self { dir }
        }

        fn log(&self, name: &str, lines: usize) -> PathBuf {
            let path = self.dir.join(name);
            let text: String = (0..lines).map(|i| format!("{name} {i}\n")).collect();
            std::fs::write(&path, text).unwrap();
            path.canonicalize().unwrap()
        }

        fn config(&self) -> PathBuf {
            self.dir.join("config")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn workspace(
        cx: &mut TestAppContext,
        config: PathBuf,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.bind_keys(crate::log_view::key_bindings());
            cx.bind_keys(crate::crawler::key_bindings());
            cx.bind_keys(crate::follow::key_bindings());
            cx.bind_keys(key_bindings());
        });
        // Dialogs need gpui-component's Root around the window.
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let window = cx.add_window({
            let slot = slot.clone();
            move |window, cx| {
                let ws = cx.new(|cx| Workspace::new(Some(config), window, cx));
                *slot.borrow_mut() = Some(ws.clone());
                gpui_component::Root::new(ws, window, cx)
            }
        });
        let ws = slot.borrow().clone().expect("built");
        (
            ws,
            VisualTestContext::from_window(window.into(), cx).into_mut(),
        )
    }

    /// Indexing runs on a real thread: let it finish, then run the UI tasks.
    fn wait_indexed(ws: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
        let mut lines = None;
        wait_until(cx, |cx| {
            lines = ws.read_with(cx, |ws, cx| {
                ws.crawler()
                    .and_then(|c| c.read(cx).log().map(LogFile::line_count))
            });
            lines.is_some()
        });
        lines.expect("indexed")
    }

    /// As if kloggr started again: the workspaces made so far are no
    /// longer main windows.
    fn forget_windows(cx: &mut VisualTestContext) {
        cx.update(|_, cx| cx.default_global::<MainWindows>().list.clear());
    }

    fn recent(ws: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
        ws.read_with(cx, |ws, _| ws.session.recent_files.files().to_vec())
    }

    fn menu_labels_of(ws: &Workspace, cx: &App) -> Vec<String> {
        ws.menus(cx)
            .into_iter()
            .flat_map(|m| m.items)
            .filter_map(|i| match i {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect()
    }

    fn menu_labels(cx: &mut VisualTestContext) -> Vec<String> {
        fn walk(items: &[gpui::OwnedMenuItem], out: &mut Vec<String>) {
            for item in items {
                match item {
                    gpui::OwnedMenuItem::Action { name, .. } => out.push(name.clone()),
                    gpui::OwnedMenuItem::Submenu(menu) => walk(&menu.items, out),
                    _ => {}
                }
            }
        }
        cx.update(|_, cx| {
            let mut out = Vec::new();
            for menu in GlobalState::global(cx).app_menus() {
                walk(&menu.items, &mut out);
            }
            out
        })
    }

    /// `cmd | kloggr -` (#71): the capture of standard input opens in a
    /// followed, temporary tab, named `stdin` or `--name`'s name; renaming
    /// it keeps it following; closing it deletes the capture.
    #[gpui::test]
    fn stdin_tab(cx: &mut TestAppContext) {
        use kloggr_core::instance::Capture;
        let fx = Fixture::new("stdin");
        let (ws, cx) = workspace(cx, fx.config());
        let named = kloggr_core::stdin::create_capture(&fx.dir).unwrap();
        std::fs::write(&named, "npm test\nok 1\n").unwrap();
        let capture = Capture {
            path: named.clone(),
            name: Some("build log".into()),
        };
        ws.update_in(cx, |ws, window, cx| ws.open_capture(capture, window, cx));
        assert_eq!(wait_indexed(&ws, cx), 2);
        let label = |cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, _| ws.tab_label(&ws.tabs[ws.active]))
        };
        let following = |cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, cx| ws.crawler().unwrap().read(cx).following)
        };
        assert_eq!(label(cx), "build log");
        assert!(following(cx));
        let path = ws.read_with(cx, |ws, _| ws.tabs[0].path.clone());
        assert!(Workspace::is_temporary(&path));
        assert!(recent(&ws, cx).is_empty(), "not a recent file");

        // Renamed while it captures: still followed, and new lines come in.
        ws.update(cx, |ws, cx| ws.rename_tab(0, "npm", cx));
        assert_eq!(label(cx), "npm");
        assert!(following(cx));
        kloggr_core::stdin::pump(&b"ok 2\n"[..], &named).unwrap();
        // (As the file watcher would.)
        let changed = ws.read_with(cx, |ws, cx| {
            ws.crawler()
                .unwrap()
                .read(cx)
                .watch
                .changed
                .clone()
                .unwrap()
        });
        changed.try_send(()).unwrap();
        wait_until(cx, |cx| {
            ws.read_with(cx, |ws, cx| {
                ws.crawler()
                    .unwrap()
                    .read(cx)
                    .log()
                    .map(LogFile::line_count)
                    == Some(3)
            })
        });

        // Without --name it is "stdin".
        let plain = kloggr_core::stdin::create_capture(&fx.dir).unwrap();
        std::fs::write(&plain, "x\n").unwrap();
        ws.update_in(cx, |ws, window, cx| {
            ws.open_capture(
                Capture {
                    path: plain.clone(),
                    name: None,
                },
                window,
                cx,
            )
        });
        wait_until(cx, |cx| ws.read_with(cx, |ws, _| ws.tabs.len() == 2));
        assert_eq!(label(cx), "stdin");

        // Closing a tab deletes its capture and forgets its name.
        ws.update_in(cx, |ws, window, cx| ws.close_tab(0, window, cx));
        cx.run_until_parked();
        assert!(!named.exists() && !named.parent().unwrap().exists());
        assert!(plain.exists());
        assert!(ws.read_with(cx, |ws, _| ws.session.tab_name(&path).is_none()));
        ws.update_in(cx, |ws, window, cx| ws.close_tab(0, window, cx));
        cx.run_until_parked();
        assert!(!plain.exists());
    }

    /// #212: a capture shows what arrives while its writer keeps it open,
    /// with no change notification (macOS sends none until it is closed)
    /// and checking at an interval turned off.
    #[gpui::test]
    fn stdin_tab_updates_without_notifications(cx: &mut TestAppContext) {
        use std::io::Write as _;
        let fx = Fixture::new("stdin-poll");
        let (ws, cx) = workspace(cx, fx.config());
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.file.poll = false;
            Preferences::set(o, None, cx);
        });
        let path = kloggr_core::stdin::create_capture(&fx.dir).unwrap();
        let mut writer = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        writer.write_all(b"one\n").unwrap();
        let capture = kloggr_core::instance::Capture { path, name: None };
        ws.update_in(cx, |ws, window, cx| ws.open_capture(capture, window, cx));
        assert_eq!(wait_indexed(&ws, cx), 1);
        for lines in 2..4 {
            writer.write_all(b"more\n").unwrap();
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(1100));
            cx.run_until_parked();
            let count = ws.read_with(cx, |ws, cx| {
                ws.crawler().unwrap().read(cx).log().unwrap().line_count()
            });
            assert_eq!(count, lines);
        }
        drop(writer);
    }

    /// #71 / #66 review: a standard input tab moved to another window keeps
    /// its capture (the input goes on) and its name; closing it there ends
    /// the input.
    #[gpui::test]
    fn a_moved_stdin_tab_keeps_its_input(cx: &mut TestAppContext) {
        use kloggr_core::instance::Capture;
        let fx = Fixture::new("stdin-move");
        let (ws, cx) = workspace(cx, fx.config());
        let capture = kloggr_core::stdin::create_capture(&fx.dir).unwrap();
        std::fs::write(&capture, "a\n").unwrap();
        ws.update_in(cx, |ws, window, cx| {
            ws.open_capture(
                Capture {
                    path: capture.clone(),
                    name: Some("build".into()),
                },
                window,
                cx,
            )
        });
        wait_indexed(&ws, cx);
        ws.update_in(cx, |ws, window, cx| {
            ws.move_tab_to_window(0, None, window, cx)
        });
        cx.run_until_parked();
        assert!(ws.read_with(cx, |ws, _| ws.tabs.is_empty()));
        assert!(capture.exists(), "moving the tab doesn't end the input");
        let ws2 = cx.update(|_, cx| MainWindows::live(cx).last().cloned().unwrap());
        assert_eq!(
            ws2.read_with(cx, |ws, _| ws.tab_label(&ws.tabs[0])),
            "build"
        );
        let handle = ws2.read_with(cx, |ws, _| ws.window);
        handle
            .update(cx, |_, window, cx| {
                ws2.update(cx, |ws, cx| ws.close_tab(0, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        assert!(!capture.exists(), "closing it in the new window does");
    }

    /// #71 review: closing a window while another stays open removes the
    /// captures of its tabs (their copies stop) and forgets their names;
    /// the other window's capture stays.
    #[gpui::test]
    fn closing_a_window_removes_its_captures(cx: &mut TestAppContext) {
        use kloggr_core::instance::Capture;
        let fx = Fixture::new("stdin-window");
        let (ws, cx) = workspace(cx, fx.config());
        let kept = kloggr_core::stdin::create_capture(&fx.dir).unwrap();
        std::fs::write(&kept, "a\n").unwrap();
        ws.update_in(cx, |ws, window, cx| {
            ws.open_capture(
                Capture {
                    path: kept.clone(),
                    name: None,
                },
                window,
                cx,
            )
        });
        wait_indexed(&ws, cx);

        let config = fx.config();
        cx.update(|_, cx| {
            crate::open_main_window(Some(config), None, Vec::new(), Default::default(), cx)
        })
        .unwrap();
        let ws2 = cx.update(|_, cx| MainWindows::live(cx).last().cloned().unwrap());
        let gone = kloggr_core::stdin::create_capture(&fx.dir).unwrap();
        std::fs::write(&gone, "b\n").unwrap();
        let handle = ws2.read_with(cx, |ws, _| ws.window);
        handle
            .update(cx, |_, window, cx| {
                ws2.update(cx, |ws, cx| {
                    ws.open_capture(
                        Capture {
                            path: gone.clone(),
                            name: Some("build".into()),
                        },
                        window,
                        cx,
                    )
                })
            })
            .unwrap();
        cx.run_until_parked();
        let gone_path = ws2.read_with(cx, |ws, _| ws.tabs[0].path.clone());
        drop(ws2);

        handle
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        assert!(!gone.exists(), "the closed window's capture is removed");
        assert!(kept.exists(), "the other window's stays");
        assert!(
            Session::load(&fx.config()).tab_name(&gone_path).is_none(),
            "its name is forgotten and saved"
        );
        ws.update_in(cx, |ws, window, cx| ws.close_tab(0, window, cx));
        cx.run_until_parked();
        assert!(!kept.exists());
    }

    #[gpui::test]
    fn open_dialog_indexes_and_remembers(cx: &mut TestAppContext) {
        let fx = Fixture::new("dialog");
        let a = fx.log("a.log", 10);
        let (ws, cx) = workspace(cx, fx.config());
        assert!(menu_labels(cx).contains(&"Open…".to_string()));

        cx.simulate_keystrokes("secondary-o");
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| Some(vec![a.clone()]));
        assert_eq!(wait_indexed(&ws, cx), 10);
        assert_eq!(cx.window_title().as_deref(), Some("a.log — kloggr"));
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("10 lines")));

        assert_eq!(recent(&ws, cx), std::slice::from_ref(&a));
        assert_eq!(
            Session::load(&fx.config()).recent_files.files(),
            std::slice::from_ref(&a)
        );
        let labels = menu_labels(cx);
        assert!(
            labels.iter().any(|l| l.starts_with("1  a.log — ")),
            "{labels:?}"
        );

        // A new workspace starts with the saved recent files.
        let config = fx.config();
        forget_windows(cx);
        let ws2 = cx.update(|window, cx| cx.new(|cx| Workspace::new(Some(config), window, cx)));
        assert_eq!(recent(&ws2, cx), [a]);
    }

    #[gpui::test]
    fn open_recent_and_forget_missing(cx: &mut TestAppContext) {
        let fx = Fixture::new("recent");
        let (a, b) = (fx.log("a.log", 3), fx.log("b.log", 4));
        let (ws, cx) = workspace(cx, fx.config());
        for path in [&a, &b] {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
        }
        assert_eq!(recent(&ws, cx), [b.clone(), a.clone()]);

        // Already open: its tab is shown; like klogg, the list stays as is.
        cx.dispatch_action(OpenRecent { path: a.clone() });
        assert_eq!(wait_indexed(&ws, cx), 3);
        assert_eq!(recent(&ws, cx), [b.clone(), a.clone()]);

        // A recent file that disappeared: klogg asks before forgetting it.
        std::fs::remove_file(&b).unwrap();
        cx.dispatch_action(OpenRecent { path: b.clone() });
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Remove");
        cx.run_until_parked();
        assert_eq!(recent(&ws, cx), std::slice::from_ref(&a));
        assert_eq!(Session::load(&fx.config()).recent_files.files(), [a]);

        cx.dispatch_action(ClearRecent);
        assert!(recent(&ws, cx).is_empty());
        // Open Recent is empty and disabled (Opened Files still lists a.log).
        let open_recent = ws.read_with(cx, |ws, cx| {
            ws.menus(cx)
                .into_iter()
                .find(|m| m.name == "File")
                .unwrap()
                .items
                .into_iter()
                .find_map(|i| match i {
                    MenuItem::Submenu(m) if m.name == "Open Recent" => {
                        Some((m.disabled, m.items.len()))
                    }
                    _ => None,
                })
        });
        assert_eq!(
            open_recent,
            Some((true, 2)),
            "only the separator and Clear List"
        );
    }

    #[gpui::test]
    fn drop_opens_file_and_close_clears(cx: &mut TestAppContext) {
        let fx = Fixture::new("drop");
        let a = fx.log("dropped.log", 7);
        let (ws, cx) = workspace(cx, fx.config());
        let at = point(gpui::px(200.), gpui::px(200.));
        cx.simulate_event(FileDropEvent::Entered {
            position: at,
            paths: ExternalPaths(vec![a.clone()].into()),
        });
        cx.simulate_event(FileDropEvent::Submit { position: at });
        assert_eq!(wait_indexed(&ws, cx), 7);
        assert_eq!(recent(&ws, cx), [a]);

        cx.simulate_keystrokes("secondary-w");
        cx.run_until_parked();
        assert!(ws.read_with(cx, |ws, _| ws.crawler().is_none()));
        assert_eq!(ws.read_with(cx, |ws, _| ws.status()), "");
        // The empty window, with the key of Open as the keymap has it.
        assert!(cx.debug_bounds("empty-window").is_some());
        let key = cx.update(|_, cx| crate::shortcuts::first_key_text("mainwindow.open_file", cx));
        assert_eq!(key, Some(crate::shortcuts::display("secondary-o")));
        assert_eq!(cx.window_title().as_deref(), Some("kloggr"));
    }

    fn tab_names(ws: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Vec<String>, usize) {
        ws.read_with(cx, |ws, _| {
            (
                ws.tabs.iter().map(|t| file_name(&t.path)).collect(),
                ws.active,
            )
        })
    }

    #[gpui::test]
    fn tabs(cx: &mut TestAppContext) {
        let fx = Fixture::new("tabs");
        let paths: Vec<PathBuf> = ["a.log", "b.log", "c.log", "d.log"]
            .iter()
            .enumerate()
            .map(|(i, n)| fx.log(n, i + 1))
            .collect();
        let (ws, cx) = workspace(cx, fx.config());
        for path in &paths {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
        }
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            tab_names(&ws, cx),
            (names(&["a.log", "b.log", "c.log", "d.log"]), 3)
        );
        assert_eq!(cx.window_title().as_deref(), Some("d.log — kloggr"));

        // Opening an open file shows its tab.
        ws.update_in(cx, |ws, window, cx| ws.open(paths[1].clone(), window, cx));
        assert_eq!(tab_names(&ws, cx).1, 1);
        assert_eq!(wait_indexed(&ws, cx), 2);

        // klogg's keys: Ctrl+Tab / Ctrl+Shift+Tab cycle, Ctrl+N picks.
        cx.simulate_keystrokes("ctrl-tab");
        assert_eq!(tab_names(&ws, cx).1, 2);
        cx.simulate_keystrokes("ctrl-shift-tab ctrl-shift-tab ctrl-shift-tab");
        assert_eq!(tab_names(&ws, cx).1, 3);
        cx.simulate_keystrokes("secondary-1");
        assert_eq!(tab_names(&ws, cx).1, 0);
        cx.simulate_keystrokes("secondary-9");
        assert_eq!(tab_names(&ws, cx).1, 3);
        cx.simulate_keystrokes("ctrl-pageup");
        assert_eq!(tab_names(&ws, cx).1, 2);
        // The keys reach the tab's views: the focus follows the tab.
        let focused = ws.update_in(cx, |ws, window, cx| {
            ws.crawler()
                .unwrap()
                .focus_handle(cx)
                .contains_focused(window, cx)
        });
        assert!(focused);

        // Ctrl+W closes the current tab; the next one takes its place.
        cx.simulate_keystrokes("secondary-w");
        assert_eq!(tab_names(&ws, cx), (names(&["a.log", "b.log", "d.log"]), 2));
        assert_eq!(cx.window_title().as_deref(), Some("d.log — kloggr"));

        // Context menu actions.
        cx.dispatch_action(CopyTabPath { index: 0 });
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()),
            Some(paths[0].display().to_string())
        );
        cx.dispatch_action(CloseTabsRight { index: 0 });
        assert_eq!(tab_names(&ws, cx), (names(&["a.log"]), 0));
        for path in &paths[2..] {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
        }
        cx.dispatch_action(CloseTabsLeft { index: 1 });
        assert_eq!(tab_names(&ws, cx).0, names(&["c.log", "d.log"]));
        cx.dispatch_action(CloseOtherTabs { index: 1 });
        assert_eq!(tab_names(&ws, cx), (names(&["d.log"]), 0));
        cx.dispatch_action(CloseAllTabs);
        assert!(tab_names(&ws, cx).0.is_empty());
        assert_eq!(cx.window_title().as_deref(), Some("kloggr"));

        // The same for the current tab, from shortcuts (klogg issue #752).
        for path in &paths {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
        }
        cx.dispatch_action(ActivateTab { index: 2 });
        cx.dispatch_action(CloseRight);
        assert_eq!(tab_names(&ws, cx), (names(&["a.log", "b.log", "c.log"]), 2));
        cx.dispatch_action(ActivateTab { index: 1 });
        cx.dispatch_action(CloseLeft);
        assert_eq!(tab_names(&ws, cx), (names(&["b.log", "c.log"]), 0));
        cx.dispatch_action(CloseOthers);
        assert_eq!(tab_names(&ws, cx), (names(&["b.log"]), 0));
    }

    #[gpui::test]
    fn tabs_in_most_recently_used_order(cx: &mut TestAppContext) {
        let fx = Fixture::new("tabs-mru");
        let (ws, cx) = workspace(cx, fx.config());
        for (i, name) in ["a.log", "b.log", "c.log", "d.log"].iter().enumerate() {
            let path = fx.log(name, i + 1);
            ws.update_in(cx, |ws, window, cx| ws.open(path, window, cx));
            wait_indexed(&ws, cx);
        }
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.general.tabs_mru = true;
            Preferences::set(o, None, cx);
        });
        let active = |cx: &mut VisualTestContext| tab_names(&ws, cx).1;
        let release = |cx: &mut VisualTestContext| {
            cx.simulate_modifiers_change(gpui::Modifiers::none());
        };
        // Used: d (last opened), then a, then c.
        cx.simulate_keystrokes("secondary-1");
        cx.simulate_keystrokes("secondary-3");
        release(cx);
        assert_eq!(active(cx), 2);
        // Ctrl+Tab goes back to a; again (Ctrl released) back to c.
        cx.simulate_keystrokes("ctrl-tab");
        assert_eq!(active(cx), 0);
        release(cx);
        cx.simulate_keystrokes("ctrl-tab");
        assert_eq!(active(cx), 2);
        // Holding Ctrl, Tab goes further back: after c (and a before it), d,
        // then b (not shown since it was opened); Shift goes forward again.
        cx.simulate_keystrokes("ctrl-tab");
        assert_eq!(active(cx), 3);
        cx.simulate_keystrokes("ctrl-tab");
        assert_eq!(active(cx), 1);
        cx.simulate_keystrokes("ctrl-shift-tab");
        assert_eq!(active(cx), 3);
        release(cx);
        // d is now the most recent, then a.
        cx.simulate_keystrokes("ctrl-tab");
        assert_eq!(active(cx), 0);
        release(cx);
        // A closed tab leaves the order.
        cx.simulate_keystrokes("secondary-w");
        let names = tab_names(&ws, cx);
        assert_eq!(names.0, ["b.log", "c.log", "d.log"]);
        let current = names.1;
        cx.simulate_keystrokes("ctrl-tab");
        assert_ne!(active(cx), current);
        release(cx);

        // Off (klogg): left to right.
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.general.tabs_mru = false;
            Preferences::set(o, None, cx);
        });
        cx.simulate_keystrokes("secondary-1 ctrl-tab");
        assert_eq!(active(cx), 1);
    }

    /// The tab's path tooltip is hidden while its context menu is open,
    /// which it would cover (issue #89).
    #[gpui::test]
    fn tab_menu_hides_the_tooltip(cx: &mut TestAppContext) {
        let fx = Fixture::new("tab-menu");
        let (ws, cx) = workspace(cx, fx.config());
        for name in ["a.log", "b.log"] {
            let path = fx.log(name, 1);
            ws.update_in(cx, |ws, window, cx| ws.open(path, window, cx));
            wait_indexed(&ws, cx);
        }
        let open = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            ws.update_in(cx, |ws, window, cx| ws.tab_menu_open(window, cx))
        };
        assert!(!open(cx));
        let label = cx.debug_bounds("tab-label-0").expect("drawn").center();
        cx.simulate_event(gpui::MouseDownEvent {
            button: MouseButton::Right,
            position: label,
            modifiers: gpui::Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        assert!(open(cx));
        cx.simulate_keystrokes("escape");
        assert!(!open(cx));
        assert_eq!(
            ws.read_with(cx, |ws, _| ws.tabs.len()),
            2,
            "Esc only closed the menu"
        );
    }

    #[gpui::test]
    fn tab_close_buttons_can_be_hidden(cx: &mut TestAppContext) {
        let fx = Fixture::new("tab-close");
        let (ws, cx) = workspace(cx, fx.config());
        for name in ["a.log", "b.log"] {
            let path = fx.log(name, 1);
            ws.update_in(cx, |ws, window, cx| ws.open(path, window, cx));
            wait_indexed(&ws, cx);
        }
        let shown = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            [
                cx.debug_bounds("tab-close-0"),
                cx.debug_bounds("tab-close-1"),
            ]
            .iter()
            .all(Option::is_some)
        };
        assert!(shown(cx));
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.view.tab_close_buttons = false;
            Preferences::set(o, None, cx);
        });
        assert!(cx.debug_bounds("tab-close-0").is_none());
        assert!(cx.debug_bounds("tab-close-1").is_none());
    }

    #[test]
    fn file_age() {
        let s = |secs| age_text(std::time::Duration::from_secs(secs));
        assert_eq!(s(0).as_deref(), Some("changed 0 s ago"));
        assert_eq!(s(59).as_deref(), Some("changed 59 s ago"));
        assert_eq!(s(60).as_deref(), Some("changed 1 min ago"));
        assert_eq!(s(3599).as_deref(), Some("changed 59 min ago"));
        assert_eq!(s(7200).as_deref(), Some("changed 2 h ago"));
        assert_eq!(s(86400), None);
    }

    #[gpui::test]
    fn status_line_shows_position_and_age(cx: &mut TestAppContext) {
        let fx = Fixture::new("position");
        let path = fx.log("a.log", 3);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(path, window, cx));
        wait_indexed(&ws, cx);
        let status = |cx: &mut VisualTestContext| ws.read_with(cx, |ws, cx| ws.position_status(cx));
        // Just written: no selection yet, and the age.
        assert!(status(cx).starts_with("changed "), "{}", status(cx));
        cx.simulate_keystrokes("j");
        assert!(
            status(cx).starts_with("Line 1 — changed "),
            "{}",
            status(cx)
        );
        cx.simulate_keystrokes("j");
        assert!(status(cx).starts_with("Line 2 — "), "{}", status(cx));
    }

    #[gpui::test]
    fn dropping_several_files_opens_a_tab_each(cx: &mut TestAppContext) {
        let fx = Fixture::new("drop-many");
        let (a, b) = (fx.log("a.log", 2), fx.log("b.log", 3));
        let (ws, cx) = workspace(cx, fx.config());
        let at = point(gpui::px(200.), gpui::px(200.));
        cx.simulate_event(FileDropEvent::Entered {
            position: at,
            paths: ExternalPaths(vec![a, b].into()),
        });
        cx.simulate_event(FileDropEvent::Submit { position: at });
        assert_eq!(wait_indexed(&ws, cx), 3);
        assert_eq!(tab_names(&ws, cx).0, ["a.log", "b.log"]);
    }

    #[gpui::test]
    fn unreadable_file_closes_its_tab(cx: &mut TestAppContext) {
        let fx = Fixture::new("unreadable");
        let a = fx.log("a.log", 2);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        let missing = fx.dir.join("missing.log");
        ws.update_in(cx, |ws, window, cx| ws.open(missing, window, cx));
        wait_until(cx, |cx| ws.read_with(cx, |ws, _| ws.tabs.len()) == 1);
        assert_eq!(tab_names(&ws, cx).0, ["a.log"]);
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("missing.log")));
    }

    #[gpui::test]
    fn reload_and_stop(cx: &mut TestAppContext) {
        let fx = Fixture::new("reload");
        let path = fx.log("a.log", 3);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
        assert_eq!(wait_indexed(&ws, cx), 3);
        let crawler = ws.read_with(cx, |ws, _| ws.crawler().unwrap().clone());
        crawler.update(cx, |c, cx| c.toggle_marks_for_test(1, cx));

        // A search without auto-refresh, which finds nothing yet.
        crawler.update_in(cx, |c, window, cx| {
            c.set_search_text("^4$", window, cx);
            c.start_search(window, cx);
        });
        let matches = |cx: &mut VisualTestContext| -> Vec<usize> {
            for _ in 0..500 {
                cx.run_until_parked();
                if crawler.read_with(cx, |c, _| !c.is_searching()) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            crawler.read_with(cx, |c, cx| c.filter().read(cx).matches().iter().collect())
        };
        assert!(matches(cx).is_empty());

        // F5 indexes the file again. Unlike klogg (`reload`), it keeps the
        // marks and searches again (kloggr #6).
        // (Appended: Windows refuses to rewrite a mapped file.)
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        std::io::Write::write_all(&mut file, b"3\n4\n").unwrap();
        drop(file);
        cx.simulate_keystrokes("f5");
        cx.run_until_parked();
        assert_eq!(wait_indexed(&ws, cx), 5);
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("5 lines")));
        let marks = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter().read(cx).marks().iter().collect())
        };
        assert_eq!(marks(cx), [1]);
        assert_eq!(matches(cx), [4]);
        // A replaced file drops them, as in klogg.
        crawler.update(cx, |c, cx| c.reindex(cx));
        for _ in 0..500 {
            cx.run_until_parked();
            if crawler.read_with(cx, |c, _| c.reindex_percent().is_none()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(marks(cx).is_empty());
        assert!(matches(cx).is_empty());
        assert!(ws.read_with(cx, |ws, cx| {
            menu_labels_of(ws, cx).contains(&"Reload".to_owned())
        }));

        // Esc stops a search and keeps the tab.
        crawler.update_in(cx, |c, window, cx| {
            c.set_search_text("1", window, cx);
            c.start_search(window, cx);
            assert!(c.is_searching());
        });
        cx.simulate_keystrokes("escape");
        assert!(crawler.read_with(cx, |c, _| !c.is_searching()));
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 1);

        // The status line shows the progress of a reindex; stopping it
        // closes the tab, as in klogg.
        crawler.update(cx, |c, cx| c.reindex(cx));
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("indexing 0%")));
        cx.simulate_keystrokes("escape");
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 0);
    }

    /// Tools > Options… opened from the menu answers Escape (Cancel) and
    /// Enter (OK) (#182).
    #[gpui::test]
    fn options_dialog_answers_escape_and_enter(cx: &mut TestAppContext) {
        let fx = Fixture::new("options-keys");
        let (ws, cx) = workspace(cx, fx.config());
        // Opens the dialog and turns the overview off in it.
        let open = |cx: &mut VisualTestContext| {
            // As from the Tools menu: the focus goes back after the action.
            let editor = ws.update_in(cx, |ws, window, cx| {
                let editor = options_dialog::open(window, cx);
                window.focus(&ws.focus, cx);
                editor
            });
            cx.run_until_parked();
            assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
            editor.update(cx, |e, _| e.options_mut().view.overview = false);
        };
        let dialog_open =
            |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
        let overview =
            |cx: &mut VisualTestContext| cx.update(|_, cx| Preferences::get(cx).view.overview);
        assert!(overview(cx));
        // Escape: closed, nothing applied.
        open(cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(overview(cx));
        // Enter: OK (it applies, then closes).
        open(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dialog_open(cx));
        assert!(!overview(cx));
    }

    /// The Options buttons stay in a small window: the tabs scroll (#182).
    #[gpui::test]
    fn options_footer_fits_a_small_window(cx: &mut TestAppContext) {
        let fx = Fixture::new("options-small");
        let (ws, cx) = workspace(cx, fx.config());
        cx.simulate_resize(gpui::size(px(900.), px(480.)));
        ws.update_in(cx, |_, window, cx| {
            options_dialog::open(window, cx);
        });
        cx.run_until_parked();
        let footer = cx.debug_bounds("options-footer").expect("drawn");
        assert!(footer.bottom() <= px(480.), "{footer:?}");
    }

    /// Escape closes Help > About, as it closes the other dialogs (issue #90).
    #[gpui::test]
    fn escape_closes_about(cx: &mut TestAppContext) {
        let fx = Fixture::new("about");
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| {
            ws.open(fx.log("a.log", 3), window, cx);
        });
        wait_indexed(&ws, cx);
        // As from the Help menu: closing, it gives the focus back to where
        // it was, after the action.
        ws.update_in(cx, |ws, window, cx| {
            help::about(window, cx);
            window.focus(&ws.focus, cx);
        });
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 1, "the tab stays");
    }

    #[gpui::test]
    fn table_mode_menu(cx: &mut TestAppContext) {
        let fx = Fixture::new("table-menu");
        let path = fx.log("a.log", 3);
        let (ws, cx) = workspace(cx, fx.config());
        let item = |ws: &Entity<Workspace>, cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, cx| {
                let view = ws.menus(cx).into_iter().find(|m| m.name == "View").unwrap();
                view.items.into_iter().find_map(|i| match i {
                    MenuItem::Action {
                        name,
                        action,
                        checked,
                        disabled,
                        ..
                    } if name == "Table Mode" => {
                        assert!(action.partial_eq(&crate::table::ToggleTableMode));
                        Some((checked, disabled))
                    }
                    _ => None,
                })
            })
        };
        assert_eq!(item(&ws, cx), Some((false, true)), "no tab: disabled");
        ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
        wait_indexed(&ws, cx);
        assert_eq!(item(&ws, cx), Some((false, false)));
        cx.dispatch_action(crate::table::ToggleTableMode);
        cx.run_until_parked();
        assert_eq!(item(&ws, cx), Some((true, false)), "checked");
        // No results: Export result ▾ gives the table's export.
        assert!(cx.debug_bounds("export-result").is_none(), "no results");
        assert!(cx.debug_bounds("export-table").is_some());
        cx.dispatch_action(crate::table::ToggleTableMode);
        cx.run_until_parked();
        assert_eq!(item(&ws, cx), Some((false, false)));
        assert!(cx.debug_bounds("export-result").is_some());
        assert!(cx.debug_bounds("export-table").is_none());
    }

    /// #217 review: Copy Table asks past the question's size (checked on
    /// the text built) and refuses past the most; the clipboard is left
    /// alone until it is answered.
    #[gpui::test]
    fn table_copy_limits(cx: &mut TestAppContext) {
        use crate::table_export::Target;
        let fx = Fixture::new("table-copy");
        let path = fx.dir.join("app.log");
        std::fs::write(
            &path,
            "2027-01-02 09:58:00.158 [main] INFO  c.e.Api - started\n\
             2027-01-02 09:58:01.000 [main] WARN  c.e.Api - slow\n",
        )
        .unwrap();
        let (ws, cx) = workspace(cx, fx.config());
        cx.update(|_, cx| crate::table::TableFormats::init(None, cx));
        ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
        wait_indexed(&ws, cx);
        cx.dispatch_action(crate::table::ToggleTableMode);
        cx.run_until_parked();
        let crawler = ws.read_with(cx, |ws, _| ws.crawler().unwrap().clone());
        let main = crawler.read_with(cx, |c, _| c.main_view().clone());
        let dialog_open =
            |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
        let clipboard =
            |cx: &mut VisualTestContext| cx.update(|_, cx| cx.read_from_clipboard()?.text());
        let copy = |cx: &mut VisualTestContext| {
            crawler.update_in(cx, |c, window, cx| {
                c.export_table_to(Target::Clipboard, false, window, cx)
            });
            cx.run_until_parked();
        };
        cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string("old".into())));
        // Asks: nothing copied until Copy.
        main.update(cx, |v, _| v.set_copy_limits_for_test(10, 1 << 20));
        copy(cx);
        assert!(dialog_open(cx), "asks");
        assert_eq!(clipboard(cx).as_deref(), Some("old"));
        cx.update(|window, cx| window.close_dialog(cx));
        cx.run_until_parked();
        // Refuses.
        main.update(cx, |v, _| v.set_copy_limits_for_test(10, 20));
        copy(cx);
        assert!(dialog_open(cx), "refuses");
        assert_eq!(clipboard(cx).as_deref(), Some("old"));
        cx.update(|window, cx| window.close_dialog(cx));
        cx.run_until_parked();
        // Below the question: copied at once.
        main.update(cx, |v, _| v.set_copy_limits_for_test(1 << 20, 1 << 20));
        copy(cx);
        assert!(!dialog_open(cx));
        assert!(clipboard(cx).is_some_and(|t| t.starts_with("time\t")));
    }

    #[gpui::test]
    fn edit_menu(cx: &mut TestAppContext) {
        let fx = Fixture::new("edit");
        let path = fx.log("a.log", 3);
        let (ws, cx) = workspace(cx, fx.config());
        assert!(ws.read_with(cx, |ws, cx| {
            ws.menus(cx).iter().any(|m| m.name == "Edit" && m.disabled)
        }));
        ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
        assert_eq!(wait_indexed(&ws, cx), 3);
        assert!(ws.read_with(cx, |ws, cx| {
            ws.menus(cx).iter().any(|m| m.name == "Edit" && !m.disabled)
        }));
        let crawler = ws.read_with(cx, |ws, _| ws.crawler().unwrap().clone());

        // From the search box, Select All and Copy work on the log view.
        cx.dispatch_action(crate::crawler::FocusSearch);
        cx.dispatch_action(log_view::SelectAll);
        cx.dispatch_action(log_view::Copy);
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("a.log 0\na.log 1\na.log 2")
        );

        cx.dispatch_action(CopyPath);
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()),
            Some(path.display().to_string())
        );

        // Clear File asks first; Cancel keeps the file.
        cx.dispatch_action(ClearFile);
        cx.run_until_parked();
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 24);

        crawler.update(cx, |c, cx| c.toggle_marks_for_test(1, cx));
        cx.dispatch_action(ClearFile);
        cx.run_until_parked();
        cx.simulate_prompt_answer("Clear");
        assert_eq!(wait_indexed(&ws, cx), 0);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
        assert!(crawler.read_with(cx, |c, cx| c.filter().read(cx).marks().is_empty()));
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("0 lines")));
    }

    #[gpui::test]
    fn open_from_clipboard(cx: &mut TestAppContext) {
        let fx = Fixture::new("clipboard");
        let (ws, cx) = workspace(cx, fx.config());
        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        cx.dispatch_action(OpenClipboard);
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("no text")));

        cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo\n".into()));
        cx.dispatch_action(OpenClipboard);
        assert_eq!(wait_indexed(&ws, cx), 2);
        cx.dispatch_action(OpenClipboard);
        assert_eq!(wait_indexed(&ws, cx), 2);
        let paths: Vec<PathBuf> =
            ws.read_with(cx, |ws, _| ws.tabs.iter().map(|t| t.path.clone()).collect());
        assert_eq!(paths.len(), 2, "each paste opens a new tab");
        assert!(paths.iter().all(|p| Workspace::is_temporary(p)));
        assert!(paths[0].ends_with("clipboard-1.txt"));
        // Not remembered: the file is gone after quitting.
        assert!(recent(&ws, cx).is_empty());
        let _ = std::fs::remove_dir_all(Workspace::temp_root());
    }

    /// Open selection in new tab (issue #69): the selected lines, in a
    /// temporary tab named after them, numbered from 1, not remembered.
    #[gpui::test]
    fn open_selection_in_new_tab(cx: &mut TestAppContext) {
        let fx = Fixture::new("open-selection");
        let (ws, cx) = workspace(cx, fx.config());
        let a = fx.log("a.log", 6);
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        assert_eq!(wait_indexed(&ws, cx), 6);
        let main = ws.read_with(cx, |ws, cx| {
            ws.crawler().unwrap().read(cx).main_view().clone()
        });
        cx.update(|window, cx| {
            let focus = main.focus_handle(cx);
            window.focus(&focus, cx);
        });
        // Lines 2–4.
        cx.simulate_keystrokes("down down shift-down shift-down");
        cx.dispatch_action(crate::log_view::OpenSelectionInTab);
        wait_until(cx, |cx| {
            ws.read_with(cx, |ws, cx| {
                ws.tabs.len() == 2 && ws.crawler().is_some_and(|c| c.read(cx).log().is_some())
            })
        });
        let (path, active) = ws.read_with(cx, |ws, _| (ws.tabs[1].path.clone(), ws.active));
        assert_eq!(active, 1, "the new tab is shown");
        assert!(Workspace::is_temporary(&path));
        assert_eq!(path.file_name().unwrap(), "a lines 2-4.log");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "a.log 1\na.log 2\na.log 3\n"
        );
        assert_eq!(wait_indexed(&ws, cx), 3);
        // Not remembered: the file is gone after quitting.
        assert_eq!(recent(&ws, cx), std::slice::from_ref(&a));
        let saved = ws.read_with(cx, |ws, cx| ws.window_files(cx));
        assert_eq!(saved.open_files.len(), 1);

        // The same lines again: a second tab, with its own file.
        ws.update_in(cx, |ws, window, cx| ws.activate(0, window, cx));
        cx.update(|window, cx| {
            let focus = main.focus_handle(cx);
            window.focus(&focus, cx);
        });
        cx.dispatch_action(crate::log_view::OpenSelectionInTab);
        wait_until(cx, |cx| ws.read_with(cx, |ws, _| ws.tabs.len() == 3));
        let path = ws.read_with(cx, |ws, _| ws.tabs[2].path.clone());
        assert_eq!(path.file_name().unwrap(), "a lines 2-4-2.log");
        let _ = std::fs::remove_dir_all(Workspace::temp_root());
    }

    /// Ctrl+C, X and V edit the text in the search and quick find boxes;
    /// elsewhere Ctrl+V still opens the clipboard. Also after the user cleared or changed
    /// those shortcuts while kloggr runs.
    #[gpui::test]
    fn clipboard_keys_in_text_boxes(cx: &mut TestAppContext) {
        let fx = Fixture::new("clipboard-keys");
        let (ws, cx) = workspace(cx, fx.config());
        let defaults = std::collections::BTreeMap::new();
        cx.update(|_, cx| crate::shortcuts::bind_all(&defaults, cx));
        ws.update_in(cx, |ws, window, cx| {
            ws.open(fx.log("a.log", 3), window, cx);
        });
        assert_eq!(wait_indexed(&ws, cx), 3);
        let crawler = ws.read_with(cx, |ws, _| ws.crawler().unwrap().clone());

        let clipboard = |cx: &mut VisualTestContext| {
            let item = cx.read_from_clipboard();
            item.and_then(|c| c.text()).unwrap_or_default()
        };
        let copy = |cx: &mut VisualTestContext, text: &str| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        };
        let check = |cx: &mut VisualTestContext| {
            crawler.update_in(cx, |c, window, cx| {
                c.open_quick_find(kloggr_core::search::find::Direction::Forward, window, cx)
            });
            for input in crawler.read_with(cx, |c, _| c.inputs_for_test()) {
                let text =
                    |cx: &mut VisualTestContext| input.read_with(cx, |i, _| i.value().to_string());
                input.update_in(cx, |i, window, cx| {
                    i.set_value("", window, cx);
                    i.focus(window, cx);
                });
                cx.run_until_parked();

                copy(cx, "error");
                cx.simulate_keystrokes("secondary-v");
                assert_eq!(text(cx), "error");
                assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 1, "no new tab");

                copy(cx, "other");
                cx.simulate_keystrokes("secondary-a secondary-c");
                assert_eq!(clipboard(cx), "error");
                assert_eq!(text(cx), "error");

                copy(cx, "other");
                cx.simulate_keystrokes("secondary-a secondary-x");
                assert!(!cx.has_pending_prompt(), "Clear File must not ask");
                assert_eq!(clipboard(cx), "error");
                assert_eq!(text(cx), "");
            }
        };
        check(cx);

        // Cleared in Options > Shortcuts, then given to other actions.
        let none = std::collections::BTreeMap::from([
            ("mainwindow.open_from_clipboard".to_owned(), vec![]),
            ("mainwindow.clear_file".to_owned(), vec![]),
        ]);
        cx.update(|_, cx| crate::shortcuts::rebind(&defaults, &none, cx));
        check(cx);
        let mut others = none.clone();
        others.insert(
            "mainwindow.new_window".to_owned(),
            vec!["secondary-v".to_owned(), "secondary-x".to_owned()],
        );
        cx.update(|_, cx| crate::shortcuts::rebind(&none, &others, cx));
        check(cx);
        cx.update(|_, cx| crate::shortcuts::rebind(&others, &defaults, cx));
        check(cx);

        // In the log view, Ctrl+V opens the clipboard in a tab.
        ws.update_in(cx, |ws, window, cx| window.focus(&ws.focus, cx));
        cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo\n".into()));
        cx.simulate_keystrokes("secondary-v");
        assert_eq!(wait_indexed(&ws, cx), 2);
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 2);
    }

    #[gpui::test]
    fn switch_to_open_file(cx: &mut TestAppContext) {
        let fx = Fixture::new("switch");
        let a = fx.log("app.log", 2);
        let b = fx.log("db.log", 2);
        let c = fx.log("web.log", 2);
        let (ws, cx) = workspace(cx, fx.config());
        for path in [&a, &b, &c] {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
        }
        let active = |cx: &mut VisualTestContext| ws.read_with(cx, |ws, _| ws.active);
        assert_eq!(active(cx), 2);
        // View > Opened Files lists the tabs, the current one checked.
        let opened = |cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, _| ws.opened_files_menu())
                .items
                .into_iter()
                .filter_map(|i| match i {
                    MenuItem::Action { name, checked, .. } => Some((name.to_string(), checked)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(opened(cx)[3], (c.display().to_string(), true));

        // Ctrl+Shift+O (Cmd on macOS), a filter, then Enter.
        cx.simulate_keystrokes("secondary-shift-o");
        let switcher = ws.read_with(cx, |ws, _| ws._switcher.clone().unwrap());
        // (Not just "ap*log": Windows' temp folder is under AppData.)
        cx.simulate_input("app.l?g");
        assert_eq!(switcher.read_with(cx, |s, _| s.shown.clone()), vec![0]);
        cx.simulate_keystrokes("enter");
        assert_eq!(active(cx), 0);
        assert!(opened(cx)[1].1);

        // Down moves the selection; the list is filtered anew each time.
        cx.simulate_keystrokes("secondary-shift-o");
        let switcher = ws.read_with(cx, |ws, _| ws._switcher.clone().unwrap());
        cx.simulate_input(".log");
        cx.simulate_keystrokes("down down down enter");
        assert_eq!(switcher.read_with(cx, |s, _| s.selected), 2);
        assert_eq!(active(cx), 2);

        // Without a tab the menu is disabled.
        cx.dispatch_action(CloseAllTabs);
        assert!(ws.read_with(cx, |ws, _| ws.opened_files_menu().disabled));
        assert!(ws.read_with(cx, |ws, cx| {
            ws.menus(cx).iter().any(|m| m.name == "Edit" && m.disabled)
        }));
    }

    /// Serves one HTTP request with `status` and `body` on a thread.
    fn serve_once(status: &'static str, body: &'static [u8]) -> String {
        use std::io::{BufRead, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        });
        format!("http://127.0.0.1:{port}")
    }

    #[gpui::test]
    fn open_from_url(cx: &mut TestAppContext) {
        let fx = Fixture::new("url");
        let (ws, cx) = workspace(cx, fx.config());
        // Without a URL on the clipboard the field starts empty, and Enter
        // waits for a URL (issue #111).
        cx.write_to_clipboard(ClipboardItem::new_string("not a url".into()));
        cx.dispatch_action(OpenUrl);
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
        assert!(ws.read_with(cx, |ws, _| ws.downloading.is_none() && ws.tabs.is_empty()));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        // The dialog offers the URL on the clipboard; Enter downloads it.
        let url = format!(
            "{}/logs/remote.log",
            serve_once("200 OK", b"one\ntwo\nthree\n")
        );
        cx.write_to_clipboard(ClipboardItem::new_string(url));
        cx.dispatch_action(OpenUrl);
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        assert_eq!(wait_indexed(&ws, cx), 3);
        let path = ws.read_with(cx, |ws, _| ws.tabs[0].path.clone());
        assert!(path.ends_with("downloads/remote.log"), "{path:?}");
        assert!(Workspace::is_temporary(&path));
        assert!(recent(&ws, cx).is_empty());

        // Errors show in the status line.
        let url = format!("{}/missing.log", serve_once("404 Not Found", b""));
        ws.update_in(cx, |ws, window, cx| ws.open_url(url, window, cx));
        wait_until(cx, |cx| ws.read_with(cx, |ws, _| ws.downloading.is_none()));
        let status = ws.read_with(cx, |ws, _| ws.status());
        assert!(
            status.contains("Cannot download") && status.contains("404"),
            "{status}"
        );
        ws.update_in(cx, |ws, window, cx| {
            ws.open_url("ftp://x/y".into(), window, cx)
        });
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("not an http")));
        let _ = std::fs::remove_dir_all(Workspace::temp_root());
    }

    /// Serves `body` to every request, honouring `Range: bytes=N-` and
    /// `bytes=-N` (#74); `body` can change meanwhile.
    fn serve_ranges(body: Arc<std::sync::Mutex<Vec<u8>>>) -> String {
        serve_ranges_counted(body).0
    }

    /// [`serve_ranges`], with the number of requests received.
    fn serve_ranges_counted(
        body: Arc<std::sync::Mutex<Vec<u8>>>,
    ) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
        use std::io::{BufRead, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                counted.fetch_add(1, Ordering::Relaxed);
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let mut range = None;
                while reader.read_line(&mut line).unwrap_or(0) > 2 {
                    if let Some(r) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        range = Some(r.trim().to_owned());
                    }
                    line.clear();
                }
                let body = body.lock().unwrap().clone();
                let len = body.len();
                let from = range.and_then(|r| {
                    let (a, b) = r.split_once('-')?;
                    Some(if a.is_empty() {
                        len.saturating_sub(b.parse().ok()?)
                    } else {
                        a.parse().ok()?
                    })
                });
                let (head, part) = match from {
                    None => (
                        format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n"),
                        &body[..],
                    ),
                    Some(f) if f >= len => (
                        format!(
                            "HTTP/1.1 416 No\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\n"
                        ),
                        &[][..],
                    ),
                    Some(f) => (
                        format!(
                            "HTTP/1.1 206 Partial\r\nContent-Range: bytes {f}-{}/{len}\r\nContent-Length: {}\r\n",
                            len - 1,
                            len - f
                        ),
                        &body[f..],
                    ),
                };
                let _ = stream.write_all(format!("{head}Connection: close\r\n\r\n").as_bytes());
                let _ = stream.write_all(part);
            }
        });
        (format!("http://127.0.0.1:{port}"), hits)
    }

    /// #74: Open from URL with Follow shows what the server adds to the
    /// file; the status line names the URL without its credentials; F5
    /// downloads it again; closing the tab stops following.
    #[gpui::test]
    fn follow_a_file_from_a_url(cx: &mut TestAppContext) {
        let fx = Fixture::new("url-follow");
        let (ws, cx) = workspace(cx, fx.config());
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.file.remote_check_interval_s = 1;
            o.file.poll = true;
            o.file.poll_interval_ms = 50;
            Preferences::set(o, None, cx);
        });
        let body = Arc::new(std::sync::Mutex::new(b"one\ntwo\n".to_vec()));
        let server = serve_ranges(body.clone());
        let url = format!(
            "{}/logs/remote.log?sig=abc",
            server.replace("http://", "http://user:secret@")
        );
        // The dialog's last choice: Follow.
        cx.update(|_, cx| {
            cx.set_global(remote::Choice {
                follow: true,
                last_mb: None,
            })
        });
        cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
        cx.dispatch_action(OpenUrl);
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        assert_eq!(wait_indexed(&ws, cx), 2);
        let path = ws.read_with(cx, |ws, _| ws.tabs[0].path.clone());
        assert!(Workspace::is_temporary(&path));
        assert!(ws.read_with(cx, |ws, cx| ws.crawler().unwrap().read(cx).following));
        let status = ws.read_with(cx, |ws, cx| ws.status_text(cx));
        let shown = format!("{server}/logs/remote.log");
        assert!(status.contains(&format!("following {shown}")), "{status}");
        assert!(
            !status.contains("secret") && !status.contains("sig="),
            "{status}"
        );
        let tooltip = ws.read_with(cx, |ws, cx| ws.status_path(cx)).unwrap();
        assert!(
            tooltip.starts_with(&format!("following {shown}")) && !tooltip.contains("secret"),
            "{tooltip}"
        );

        // New lines on the server arrive; the file's watcher (which tests
        // don't run) would then report the change.
        let changed = ws.read_with(cx, |ws, cx| {
            ws.tabs[0].crawler.read(cx).watch.changed.clone().unwrap()
        });
        let lines_are = |n: usize, cx: &mut VisualTestContext| {
            changed.try_send(()).ok();
            ws.read_with(cx, |ws, cx| {
                ws.crawler()
                    .and_then(|c| c.read(cx).log().map(LogFile::line_count))
                    == Some(n)
            })
        };
        body.lock().unwrap().extend_from_slice(b"three\nfour\n");
        wait_until(cx, |cx| lines_are(4, cx));
        wait_until(cx, |cx| {
            ws.read_with(cx, |ws, cx| ws.status_text(cx).contains("checked at"))
        });

        // F5 downloads it again: a rewritten file replaces the copy.
        *body.lock().unwrap() = b"new\n".to_vec();
        cx.dispatch_action(Reload);
        wait_until(cx, |_| std::fs::read(&path).unwrap_or_default() == b"new\n");
        wait_until(cx, |cx| lines_are(1, cx));

        // Closing the tab stops following.
        ws.update_in(cx, |ws, window, cx| ws.close_tab(0, window, cx));
        cx.run_until_parked();
        assert!(cx.update(|_, cx| remote::status(&path, cx).is_none()));
        let _ = std::fs::remove_dir_all(Workspace::temp_root());
    }

    /// #74: a window closed while its Follow download runs leaves nothing
    /// polling the URL.
    #[gpui::test]
    fn a_closed_window_stops_its_url_download(cx: &mut TestAppContext) {
        let fx = Fixture::new("url-closed");
        let (ws, cx) = workspace(cx, fx.config());
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.file.remote_check_interval_s = 1;
            Preferences::set(o, None, cx);
        });
        let body = Arc::new(std::sync::Mutex::new(b"one\ntwo\n".to_vec()));
        let (server, hits) = serve_ranges_counted(body);
        let choice = remote::Choice {
            follow: true,
            last_mb: None,
        };
        ws.update_in(cx, |ws, window, cx| {
            ws.open_url_with(format!("{server}/a.log"), choice, window, cx);
            ws.released(cx);
        });
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_millis(2500) {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(hits.load(Ordering::Relaxed) <= 1, "{hits:?}");
        assert!(ws.read_with(cx, |ws, _| ws.tabs.is_empty()));
        let _ = std::fs::remove_dir_all(Workspace::temp_root());
    }

    /// #74: without Follow, the status line still names the URL; only the
    /// end of the file can be downloaded.
    #[gpui::test]
    fn open_the_end_of_a_url(cx: &mut TestAppContext) {
        let fx = Fixture::new("url-last");
        let (ws, cx) = workspace(cx, fx.config());
        let lines: Vec<u8> = (0..300_000)
            .flat_map(|i| format!("line {i}\n").into_bytes())
            .collect();
        let total = lines.len();
        let body = Arc::new(std::sync::Mutex::new(lines));
        let url = format!("{}/big.log", serve_ranges(body));
        let choice = remote::Choice {
            follow: false,
            last_mb: Some(1),
        };
        ws.update_in(cx, |ws, window, cx| {
            ws.open_url_with(url.clone(), choice, window, cx)
        });
        let count = wait_indexed(&ws, cx);
        let path = ws.read_with(cx, |ws, _| ws.tabs[0].path.clone());
        let copy = std::fs::read(&path).unwrap();
        assert!(
            copy.len() <= 1 << 20 && copy.len() < total,
            "{}",
            copy.len()
        );
        assert!(copy.starts_with(b"line "), "a whole first line");
        assert_eq!(count, copy.iter().filter(|&&b| b == b'\n').count());
        let status = ws.read_with(cx, |ws, cx| ws.status_text(cx));
        assert!(status.contains(&format!("from {url}")), "{status}");
        // Not followed: F5 reads the copy again.
        cx.update(|_, cx| assert!(!remote::reload(&path, cx)));
        let _ = std::fs::remove_dir_all(Workspace::temp_root());
    }

    /// #66: a tab moved to a new window, then to another existing window,
    /// keeps its marks, its notes (saved, and a temporary tab's in
    /// memory), its color labels and its name, and isn't indexed again.
    #[gpui::test]
    fn move_tab_to_another_window(cx: &mut TestAppContext) {
        let fx = Fixture::new("move-tab");
        let a = fx.log("a.log", 5);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        // A temporary tab too (as from the clipboard).
        let temp = Workspace::temp_file("clipboard", ".log").unwrap();
        std::fs::write(&temp, "t 0\nt 1\nt 2\n").unwrap();
        ws.update_in(cx, |ws, window, cx| ws.open(temp.clone(), window, cx));
        wait_indexed(&ws, cx);
        cx.run_until_parked();

        let crawler = |ws: &Entity<Workspace>, i: usize, cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, _| ws.tabs[i].crawler.clone())
        };
        let marks = |c: &Entity<Crawler>, cx: &mut VisualTestContext| -> Vec<usize> {
            c.read_with(cx, |c, cx| c.filter().read(cx).marks().iter().collect())
        };
        let texts = |c: &Entity<Crawler>, cx: &mut VisualTestContext| {
            c.read_with(cx, |c, cx| c.notes.read(cx).texts())
        };
        let note = |c: &Entity<Crawler>, line: usize, text: &str, cx: &mut VisualTestContext| {
            let notes = c.read_with(cx, |c, _| c.notes.clone());
            notes.update(cx, |n, cx| {
                n.add(line, 1, None, cx);
                let id = n.ids().last().cloned().unwrap();
                n.edited(&id, text.into(), cx);
            });
        };
        let first = crawler(&ws, 0, cx);
        first.update(cx, |c, cx| {
            c.toggle_marks_for_test(1, cx);
            c.toggle_marks_for_test(3, cx);
            c.color_label(crate::log_view::LabelOp::Set(2), "a 4", cx);
            c.set_whole_records(true, cx);
            c.context = (1, 2);
            c.apply_context(cx);
        });
        first.update_in(cx, |c, window, cx| {
            c.set_search_text("a.log 2", window, cx);
            c.start_search(window, cx);
        });
        cx.run_until_parked();
        first.update_in(cx, |c, window, cx| {
            c.set_show_exclude(true, window, cx);
            c.keep_results = true;
        });
        let rows = |c: &Entity<Crawler>, cx: &mut VisualTestContext| {
            c.read_with(cx, |c, cx| c.filtered.read(cx).shown_lines(cx))
        };
        assert_eq!(rows(&first, cx), [1, 2, 3, 4], "the match and its context");
        let main = first.read_with(cx, |c, _| c.main.clone());
        main.update(cx, |v, cx| v.show_line(3, cx));
        let position = main.read_with(cx, |v, cx| v.position(cx));
        note(&first, 2, "saved note", cx);
        let second = crawler(&ws, 1, cx);
        second.update(cx, |c, cx| c.toggle_marks_for_test(0, cx));
        note(&second, 1, "memory note", cx);
        ws.update(cx, |ws, cx| {
            ws.update_session(cx, |s| s.set_tab_name(&a, "named"))
        });
        let log = first.read_with(cx, |c, _| c.log.clone().unwrap());
        cx.run_until_parked();

        // Move to new window.
        ws.update_in(cx, |ws, window, cx| {
            ws.move_tab_to_window(0, None, window, cx)
        });
        cx.run_until_parked();
        let ws2 = cx.update(|_, cx| {
            let live = MainWindows::live(cx);
            assert_eq!(live.len(), 2);
            live[1].clone()
        });
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 1);
        assert_eq!(ws2.read_with(cx, |ws, _| ws.tabs.len()), 1);
        let moved = crawler(&ws2, 0, cx);
        assert_eq!(ws2.read_with(cx, |ws, _| ws.tabs[0].path.clone()), a);
        let same = moved.read_with(cx, |c, _| {
            c.log.as_ref().is_some_and(|l| Arc::ptr_eq(l, &log))
        });
        assert!(same, "not indexed again");
        assert_eq!(marks(&moved, cx), [1, 3]);
        assert_eq!(texts(&moved, cx), ["saved note"]);
        // Whole records and the context lines too (#185).
        moved.read_with(cx, |c, cx| {
            assert!(c.whole_records);
            assert_eq!(c.context, (1, 2));
            assert_eq!(c.context_after.read(cx).value(), "2");
            assert!(c.keep_results && c.show_exclude);
        });
        // The results with their context, the current line and the scroll.
        cx.run_until_parked();
        assert_eq!(rows(&moved, cx), [1, 2, 3, 4]);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let moved_main = moved.read_with(cx, |c, _| c.main.clone());
        assert_eq!(moved_main.read_with(cx, |v, cx| v.position(cx)), position);
        assert_eq!(
            moved.read_with(cx, |c, _| c.color_labels.label_of("a 4")),
            Some(2)
        );
        assert_eq!(
            ws2.read_with(cx, |ws, _| ws.tab_label(&ws.tabs[0])),
            "named"
        );

        // Move to window: the temporary tab, into the new window.
        let target = ws2.entity_id().as_u64();
        ws.update_in(cx, |ws, window, cx| {
            ws.move_tab_to_window(0, Some(target), window, cx)
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| MainWindows::live(cx)).len(), 2);
        assert!(ws.read_with(cx, |ws, _| ws.tabs.is_empty()));
        assert_eq!(ws2.read_with(cx, |ws, _| ws.tabs.len()), 2);
        let moved = crawler(&ws2, 1, cx);
        assert_eq!(marks(&moved, cx), [0]);
        assert_eq!(texts(&moved, cx), ["memory note"]);

        // The file already open in the target: that tab gets the moved
        // tab's marks and notes (review of #160), none is lost.
        ws.update_in(cx, |ws, window, cx| ws.open(temp.clone(), window, cx));
        wait_indexed(&ws, cx);
        cx.run_until_parked();
        let again = crawler(&ws, 0, cx);
        again.update(cx, |c, cx| c.toggle_marks_for_test(2, cx));
        note(&again, 2, "second memory note", cx);
        ws.update_in(cx, |ws, window, cx| {
            ws.move_tab_to_window(0, Some(target), window, cx)
        });
        cx.run_until_parked();
        assert!(ws.read_with(cx, |ws, _| ws.tabs.is_empty()));
        assert_eq!(ws2.read_with(cx, |ws, _| ws.tabs.len()), 2);
        assert_eq!(marks(&moved, cx), [0, 2]);
        assert_eq!(texts(&moved, cx), ["memory note", "second memory note"]);
        let _ = std::fs::remove_dir_all(Workspace::temp_root());
    }

    #[gpui::test]
    fn new_window_and_its_session(cx: &mut TestAppContext) {
        let fx = Fixture::new("windows");
        let (a, b) = (fx.log("a.log", 2), fx.log("b.log", 3));
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);

        // File > New Window opens an empty one.
        cx.dispatch_action(NewWindow);
        cx.run_until_parked();
        let ws2 = cx.update(|_, cx| {
            let live = MainWindows::live(cx);
            assert_eq!(live.len(), 2);
            live[1].clone()
        });
        assert!(ws2.read_with(cx, |ws, _| ws.tabs.is_empty()));
        ws2.update_in(cx, |ws, window, cx| ws.open(b.clone(), window, cx));
        wait_indexed(&ws2, cx);

        // Each window's size and place is saved with its tabs.
        let saved = Session::load(&fx.config()).all_windows();
        assert!(
            saved
                .iter()
                .all(|w| w.geometry.is_some_and(|g| g.width > 0.))
        );
        // Each window's tabs, in order; the recent files of both.
        let paths = |w: &WindowFiles| {
            w.open_files
                .iter()
                .map(|f| f.path.clone())
                .collect::<Vec<_>>()
        };
        let saved = Session::load(&fx.config());
        let windows = saved.all_windows();
        assert_eq!(
            windows.iter().map(paths).collect::<Vec<_>>(),
            [vec![a.clone()], vec![b.clone()]]
        );
        assert_eq!(saved.recent_files.files(), [b.clone(), a.clone()]);
        // The first window's menus show the second's recent file once it is
        // active again.
        ws.update(cx, |ws, cx| ws.reload_session(cx));
        assert_eq!(recent(&ws, cx), [b.clone(), a.clone()]);

        // Closing a window while another is open forgets its tabs.
        let second = cx.update(|_, cx| cx.windows()[1]);
        cx.update(|_, cx| {
            second
                .update(cx, |_, window, _| window.remove_window())
                .unwrap();
        });
        drop(ws2);
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| MainWindows::live(cx)).len(), 1);
        let windows = Session::load(&fx.config()).all_windows();
        assert_eq!(
            windows.iter().map(paths).collect::<Vec<_>>(),
            [vec![a.clone()]]
        );
    }

    /// File > Sessions (issue #62): a window's tabs saved under a name open
    /// again in a new window, with their searches.
    #[gpui::test]
    fn named_sessions_save_and_open(cx: &mut TestAppContext) {
        let fx = Fixture::new("named-sessions");
        let (a, b) = (fx.log("a.log", 5), fx.log("b.log", 3));
        let (ws, cx) = workspace(cx, fx.config());
        assert!(ws.read_with(cx, |ws, _| ws.named_sessions.is_empty()));
        ws.update_in(cx, |ws, window, cx| {
            ws.open(a.clone(), window, cx);
            ws.open(b.clone(), window, cx);
        });
        wait_indexed(&ws, cx);
        let crawler = ws.read_with(cx, |ws, _| ws.tabs[1].crawler.clone());
        crawler.update_in(cx, |c, window, cx| {
            c.set_search_text("b.log 2", window, cx);
            c.start_search(window, cx);
        });
        cx.run_until_parked();
        ws.update(cx, |ws, cx| ws.save_named_session(" Work ", cx));
        cx.run_until_parked();
        assert_eq!(
            ws.read_with(cx, |ws, _| ws.named_sessions.clone()),
            [("Work".to_owned(), 2)]
        );
        let saved = named_sessions::load(&fx.config(), "work").unwrap();
        assert_eq!(saved.windows[0].current_file, 1);
        assert_eq!(
            saved.windows[0].open_files[1].context.searches[0].text,
            "b.log 2"
        );

        // It opens in a new window, this one untouched.
        cx.dispatch_action(OpenSession {
            name: "Work".into(),
        });
        cx.run_until_parked();
        let ws2 = cx.update(|_, cx| {
            let live = MainWindows::live(cx);
            assert_eq!(live.len(), 2);
            live[1].clone()
        });
        wait_indexed(&ws2, cx);
        let (paths, active) = ws2.read_with(cx, |ws, _| {
            (
                ws.tabs.iter().map(|t| t.path.clone()).collect::<Vec<_>>(),
                ws.active,
            )
        });
        assert_eq!((paths, active), (vec![a.clone(), b.clone()], 1));
        let crawler = ws2.read_with(cx, |ws, _| ws.tabs[1].crawler.clone());
        wait_until(cx, |cx| {
            crawler.read_with(cx, |c, cx| {
                c.filter().read(cx).matches().iter().collect::<Vec<_>>() == [2]
            })
        });
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 2);

        // Removed, it is gone from both windows' menus; opening it again
        // does nothing.
        named_sessions::remove(&fx.config(), "Work").unwrap();
        cx.update(|_, cx| refresh_session_menus(cx));
        assert!(ws2.read_with(cx, |ws, _| ws.named_sessions.is_empty()));
        assert!(!cx.update(|_, cx| open_named_session(&fx.config(), "Work", cx)));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| MainWindows::live(cx)).len(), 2);
    }

    #[test]
    fn long_folders_are_shortened() {
        assert_eq!(
            path_label(Path::new("/var/log/app.log")),
            "app.log — /var/log"
        );
        let deep = format!("/{}/app.log", "d".repeat(100));
        let label = path_label(Path::new(&deep));
        assert_eq!(label.chars().count(), "app.log — ".chars().count() + 59);
        assert!(label.starts_with("app.log — /ddd") && label.contains('…'));
    }

    #[gpui::test]
    fn favorites(cx: &mut TestAppContext) {
        let fx = Fixture::new("favorites");
        let (a, b) = (fx.log("a.log", 2), fx.log("b.log", 3));
        let (ws, cx) = workspace(cx, fx.config());
        let menu = |cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, _| ws.favorites_menu())
                .items
                .into_iter()
                .filter_map(|i| match i {
                    MenuItem::Action { name, disabled, .. } => Some((name.to_string(), disabled)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        // Nothing to add or remove without a file.
        assert_eq!(
            menu(cx),
            [
                ("Add to Favorites".into(), true),
                ("Remove from Favorites…".into(), true)
            ]
        );
        for path in [&b, &a] {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
            cx.dispatch_action(AddToFavorites);
        }
        // Sorted, and the current file can't be added twice.
        let items = menu(cx);
        assert_eq!(items[0], ("Add to Favorites".into(), true));
        assert_eq!(items[2].0, path_label(&a));
        assert_eq!(items[3].0, path_label(&b));
        assert_eq!(
            Session::load(&fx.config()).favorites,
            [a.clone(), b.clone()]
        );

        // Remove from Favorites… offers the current file first.
        cx.dispatch_action(RemoveFromFavorites);
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        assert_eq!(
            Session::load(&fx.config()).favorites,
            std::slice::from_ref(&b)
        );

        // A favorite that disappeared: asked, then removed.
        ws.update_in(cx, |ws, window, cx| ws.activate(0, window, cx));
        cx.dispatch_action(CloseAllTabs);
        std::fs::remove_file(&b).unwrap();
        cx.dispatch_action(OpenFavorite { path: b.clone() });
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Remove");
        cx.run_until_parked();
        assert!(Session::load(&fx.config()).favorites.is_empty());
        assert!(ws.read_with(cx, |ws, _| ws.session.favorites.is_empty()));
    }

    #[gpui::test]
    fn files_from_another_launch(cx: &mut TestAppContext) {
        let fx = Fixture::new("launch");
        let (a, b) = (fx.log("a.log", 2), fx.log("b.log", 3));
        let (ws, cx) = workspace(cx, fx.config());
        let config = Some(fx.config());
        // From a task, outside any window's update (as `main` does).
        cx.cx
            .update(|cx| open_from_another_launch(vec![a.clone()], config.clone(), cx));
        assert_eq!(wait_indexed(&ws, cx), 2);

        // Into the window active last.
        cx.dispatch_action(NewWindow);
        cx.run_until_parked();
        let ws2 = cx.update(|_, cx| MainWindows::live(cx)[1].clone());
        cx.cx.update(|cx| {
            cx.default_global::<MainWindows>().last_active = Some(ws2.downgrade());
            open_from_another_launch(vec![b.clone()], config.clone(), cx);
        });
        assert_eq!(wait_indexed(&ws2, cx), 3);
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 1);
    }

    #[gpui::test]
    fn open_in_editor_coming_back_explains(cx: &mut TestAppContext) {
        let fx = Fixture::new("editor-back");
        let a = fx.log("a.log", 2);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        let config = Some(fx.config());
        let dialog =
            |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
        // An ordinary second launch with the open file: no message.
        cx.cx
            .update(|cx| open_from_another_launch(vec![a.clone()], config.clone(), cx));
        cx.run_until_parked();
        assert!(!dialog(cx));
        // Just given to the system's default application: kloggr is it.
        ws.update(cx, |ws, _| {
            ws.opened_with_system = Some((a.clone(), Instant::now()));
        });
        cx.cx
            .update(|cx| open_from_another_launch(vec![a.clone()], config.clone(), cx));
        cx.run_until_parked();
        assert!(dialog(cx));
        assert!(ws.read_with(cx, |ws, _| ws.opened_with_system.is_none()));
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 1);
        cx.update(|window, cx| window.close_dialog(cx));
        // Another file, or too late: opened as usual.
        let b = fx.log("b.log", 3);
        ws.update(cx, |ws, _| {
            ws.opened_with_system = Some((a.clone(), Instant::now()));
        });
        cx.cx
            .update(|cx| open_from_another_launch(vec![b.clone()], config.clone(), cx));
        wait_indexed(&ws, cx);
        assert!(!dialog(cx));
        assert_eq!(ws.read_with(cx, |ws, _| ws.tabs.len()), 2);
    }

    #[cfg(unix)]
    #[gpui::test]
    fn open_in_editor_runs_the_command(cx: &mut TestAppContext) {
        let fx = Fixture::new("editor-run");
        let a = fx.log("a.log", 5);
        let out = a.with_file_name("editor-out");
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        let command = format!("sh -c 'echo \"$0 $1\" > {}' {{line}}", out.display());
        cx.update(|window, cx| {
            let mut o = Preferences::get(cx).clone();
            o.file.editor = Some(command);
            Preferences::set(o, Some(window), cx);
        });
        // Line 3 selected in the main view.
        let main = ws.read_with(cx, |ws, cx| {
            ws.crawler().unwrap().read(cx).main_view().clone()
        });
        main.update(cx, |v, cx| v.show_line(2, cx));
        cx.dispatch_action(OpenInEditor);
        cx.run_until_parked();
        let mut text = String::new();
        for _ in 0..100 {
            text = std::fs::read_to_string(&out).unwrap_or_default();
            if !text.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(text, format!("3 {}\n", a.display()));
        assert!(ws.read_with(cx, |ws, _| ws.opened_with_system.is_none()));
    }

    #[gpui::test]
    fn moving_tabs(cx: &mut TestAppContext) {
        let fx = Fixture::new("move");
        let files: Vec<PathBuf> = ["a.log", "b.log", "c.log"]
            .iter()
            .map(|n| fx.log(n, 2))
            .collect();
        let (ws, cx) = workspace(cx, fx.config());
        for path in &files {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
        }
        ws.update_in(cx, |ws, window, cx| ws.activate(1, window, cx));
        let order = |cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, _| {
                let names = ws
                    .tabs
                    .iter()
                    .map(|t| file_name(&t.path))
                    .collect::<Vec<_>>();
                (names, ws.active)
            })
        };
        // a.log goes last; b.log stays current.
        ws.update_in(cx, |ws, window, cx| ws.move_tab(0, 2, window, cx));
        assert_eq!(
            order(cx),
            (vec!["b.log".into(), "c.log".into(), "a.log".into()], 0)
        );
        ws.update_in(cx, |ws, window, cx| ws.move_tab(2, 1, window, cx));
        assert_eq!(
            order(cx),
            (vec!["b.log".into(), "a.log".into(), "c.log".into()], 0)
        );
        // The session keeps the order; Ctrl+3 is now c.log.
        let saved: Vec<PathBuf> = Session::load(&fx.config())
            .open_files
            .iter()
            .map(|f| f.path.clone())
            .collect();
        assert_eq!(
            saved,
            [files[1].clone(), files[0].clone(), files[2].clone()]
        );
        cx.simulate_keystrokes("secondary-3");
        assert_eq!(order(cx).1, 2);
    }

    #[gpui::test]
    fn follow_from_the_command_line(cx: &mut TestAppContext) {
        let fx = Fixture::new("follow-cli");
        let (a, b) = (fx.log("a.log", 3), fx.log("b.log", 3));
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| {
            ws.open_following(
                a.clone(),
                crate::OpenHow {
                    follow: true,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        wait_indexed(&ws, cx);
        ws.update_in(cx, |ws, window, cx| {
            ws.open_following(b.clone(), Default::default(), window, cx)
        });
        wait_indexed(&ws, cx);
        let following = ws.read_with(cx, |ws, cx| {
            ws.tabs
                .iter()
                .map(|t| t.crawler.read(cx).following)
                .collect::<Vec<_>>()
        });
        assert_eq!(following, [true, false]);
    }

    #[gpui::test]
    fn help_menu(cx: &mut TestAppContext) {
        let fx = Fixture::new("help");
        let (_ws, cx) = workspace(cx, fx.config());
        let labels = menu_labels(cx);
        for label in ["Documentation", "Report Issue…", "About kloggr"] {
            assert!(labels.contains(&label.to_owned()), "{label}");
        }
        // Documentation opens one window, and shows it again after that.
        let windows = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.windows().len());
        assert_eq!(windows(cx), 1);
        cx.dispatch_action(help::ShowDocumentation);
        cx.run_until_parked();
        assert_eq!(windows(cx), 2);
        let docs = cx.update(|_, cx| cx.windows()[1]);
        assert!(cx.update(|_, cx| help::is_documentation_window(docs, cx)));
        cx.dispatch_action(help::ShowDocumentation);
        cx.run_until_parked();
        assert_eq!(windows(cx), 2);
        assert!(help::GUIDE.contains("## Edit menu"));
    }

    /// A menu's items as text: names, "-" for separators, "[Name]" for
    /// system menus.
    fn menu_items(menu: &Menu) -> Vec<String> {
        menu.items
            .iter()
            .map(|item| match item {
                MenuItem::Separator => "-".to_owned(),
                MenuItem::Submenu(m) => m.name.to_string(),
                MenuItem::SystemMenu(m) => format!("[{}]", m.name),
                MenuItem::Action { name, .. } => name.to_string(),
            })
            .collect()
    }

    #[gpui::test]
    fn menu_bar_follows_the_platform(cx: &mut TestAppContext) {
        let fx = Fixture::new("menu-bar");
        let (ws, cx) = workspace(cx, fx.config());
        let bar = |os| {
            ws.read_with(cx, |ws, cx| {
                ws.menus_for(os, cx)
                    .iter()
                    .map(|m| (m.name.to_string(), menu_items(m)))
                    .collect::<Vec<_>>()
            })
        };
        let find = |bar: &[(String, Vec<String>)], name: &str| {
            bar.iter().find(|(n, _)| n == name).unwrap().1.clone()
        };

        // macOS: the application menu first; File, Tools and Help leave
        // out what it has.
        let mac = bar(MenuOs::Mac);
        assert_eq!(mac[0].0, "kloggr");
        assert_eq!(
            mac[0].1,
            [
                "About kloggr",
                "-",
                "Settings…",
                "-",
                "[Services]",
                "-",
                "Hide kloggr",
                "Hide Others",
                "Show All",
                "-",
                "Quit kloggr"
            ]
        );
        assert_eq!(mac[1].0, "File");
        let file = find(&mac, "File");
        assert_eq!(file.last().unwrap(), "Close All");
        assert!(!find(&mac, "Tools").contains(&"Options…".to_owned()));
        assert!(!find(&mac, "Help").contains(&"About kloggr".to_owned()));

        // Windows: Exit, Linux: Quit, below a separator.
        for (os, quit) in [(MenuOs::Windows, "Exit"), (MenuOs::Other, "Quit")] {
            let bar = bar(os);
            assert_eq!(bar[0].0, "File");
            let file = find(&bar, "File");
            assert_eq!(file[file.len() - 2..], ["-".to_owned(), quit.to_owned()]);
            assert_eq!(find(&bar, "Tools")[0], "Options…");
            assert_eq!(find(&bar, "Help").last().unwrap(), "About kloggr");
        }
    }

    #[gpui::test]
    fn default_encoding_for_new_files(cx: &mut TestAppContext) {
        let fx = Fixture::new("default-encoding");
        let path = fx.dir.join("latin.log");
        std::fs::write(&path, "caf\u{e9}\n").unwrap();
        let (ws, cx) = workspace(cx, fx.config());
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.file.default_encoding = Some("windows-1252".into());
            Preferences::set(o, None, cx);
        });
        ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
        assert_eq!(wait_indexed(&ws, cx), 1);
        let status = ws.read_with(cx, |ws, _| ws.status());
        assert!(status.contains("displayed as windows-1252"), "{status}");
        let text = ws.read_with(cx, |ws, cx| {
            ws.crawler()
                .unwrap()
                .read(cx)
                .log()
                .unwrap()
                .line_text(0)
                .unwrap()
                .into_owned()
        });
        assert_eq!(text, "caf\u{c3}\u{a9}", "UTF-8 bytes read as Windows-1252");

        // Auto again: new files are detected.
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.file.default_encoding = None;
            Preferences::set(o, None, cx);
        });
        let other = fx.log("new.log", 1);
        ws.update_in(cx, |ws, window, cx| ws.open(other.clone(), window, cx));
        wait_indexed(&ws, cx);
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("detected as")));
        // One line: singular (#184).
        assert!(ws.read_with(cx, |ws, _| ws.status().contains(" — 1 line — ")));
    }

    #[gpui::test]
    fn encoding_menu(cx: &mut TestAppContext) {
        let fx = Fixture::new("encoding");
        let path = fx.dir.join("utf8.log");
        std::fs::write(&path, "caf\u{e9}\nx\n").unwrap();
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
        assert_eq!(wait_indexed(&ws, cx), 2);
        let crawler = ws.read_with(cx, |ws, _| ws.crawler().unwrap().clone());
        let line0 = |cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, _| {
                c.log().unwrap().line_text(0).unwrap().into_owned()
            })
        };
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("detected as UTF-8")));
        // The tooltip has the whole line, which a narrow window cuts (#187).
        let tip = ws.read_with(cx, |ws, cx| ws.status_tooltip(cx)).unwrap();
        assert!(tip.contains("detected as UTF-8\n"), "{tip}");
        crawler.update(cx, |c, cx| c.toggle_marks_for_test(1, cx));

        // A single-byte encoding: decoded again, the marks stay.
        cx.dispatch_action(SetEncoding {
            name: Some("windows-1252".into()),
        });
        cx.run_until_parked();
        assert_eq!(line0(cx), "caf\u{c3}\u{a9}");
        assert!(ws.read_with(cx, |ws, _| {
            ws.status().contains("displayed as windows-1252")
        }));
        assert!(crawler.read_with(cx, |c, cx| c.filter().read(cx).marks().contains(1)));
        assert_eq!(
            Session::load(&fx.config()).open_files[0]
                .context
                .encoding
                .as_deref(),
            Some("windows-1252")
        );

        // UTF-16 lays the lines out differently: indexed again.
        cx.dispatch_action(SetEncoding {
            name: Some("UTF-16LE".into()),
        });
        cx.run_until_parked();
        assert_eq!(wait_indexed(&ws, cx), 1);
        assert!(crawler.read_with(cx, |c, cx| c.filter().read(cx).marks().is_empty()));

        // Auto goes back to the detected encoding.
        cx.dispatch_action(SetEncoding { name: None });
        cx.run_until_parked();
        assert_eq!(line0(cx), "caf\u{e9}");

        // Remembered for the file in the session.
        cx.dispatch_action(SetEncoding {
            name: Some("ISO-8859-15".into()),
        });
        cx.run_until_parked();
        let config = fx.config();
        forget_windows(cx);
        let ws2 = cx.update(|window, cx| {
            cx.new(|cx| {
                let mut ws = Workspace::new(Some(config), window, cx);
                ws.restore_session(window, cx);
                ws
            })
        });
        assert_eq!(wait_indexed(&ws2, cx), 2);
        let restored = ws2.read_with(cx, |ws, cx| {
            ws.crawler()
                .unwrap()
                .read(cx)
                .log()
                .unwrap()
                .encoding()
                .name()
        });
        assert_eq!(restored, "ISO-8859-15");
    }

    /// The search's count and Export result are in the status bar (#147).
    #[gpui::test]
    fn count_and_export_in_the_status_bar(cx: &mut TestAppContext) {
        let fx = Fixture::new("export");
        let a = fx.log("a.log", 5);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        let crawler = ws.read_with(cx, |ws, _| ws.tabs[0].crawler.clone());
        let count = |cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, cx| ws.tabs[0].crawler.read(cx).info().clone())
        };
        cx.run_until_parked();
        assert!(cx.debug_bounds("search-count").is_none(), "no search yet");
        assert!(cx.debug_bounds("export-result").is_some());
        crawler.update_in(cx, |c, window, cx| {
            c.set_search_text("a.log [13]", window, cx);
            c.start_search(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(count(cx).text, "2 matches found");
        assert!(cx.debug_bounds("search-count").is_some());
        // An error: red in the status bar and around the search box.
        crawler.update_in(cx, |c, window, cx| {
            c.set_search_text("(", window, cx);
            c.start_search(window, cx);
        });
        cx.run_until_parked();
        assert!(count(cx).error);
        assert!(cx.debug_bounds("search-count").is_some());
    }

    /// New matches of an auto-refreshed search (#30): a red dot on the
    /// background tab, the status bar badge, and while the window is in the
    /// background, a mark in its title.
    /// Search in all open files (#11): the other tabs run the search, in a
    /// new results tab if they had one, and show their counts until shown.
    #[gpui::test]
    fn search_in_all_open_files(cx: &mut TestAppContext) {
        let fx = Fixture::new("allfiles");
        let (ws, cx) = workspace(cx, fx.config());
        let crawlers: Vec<Entity<Crawler>> = [("a.log", 3), ("b.log", 4), ("c.log", 1)]
            .into_iter()
            .map(|(name, lines)| {
                let path = fx.log(name, lines);
                ws.update_in(cx, |ws, window, cx| ws.open(path, window, cx));
                wait_indexed(&ws, cx);
                ws.read_with(cx, |ws, _| ws.tabs.last().unwrap().crawler.clone())
            })
            .collect();
        let search = |c: &Entity<Crawler>, text: &str, cx: &mut VisualTestContext| {
            c.update_in(cx, |c, window, cx| {
                c.set_search_text(text, window, cx);
                c.start_search(window, cx);
            });
            cx.run_until_parked();
        };
        let state = |c: &Entity<Crawler>, cx: &mut VisualTestContext| {
            c.read_with(cx, |c, cx| {
                let titles: Vec<String> = c.results.iter().map(|r| r.title.clone()).collect();
                (titles, c.filter.read(cx).matches().len())
            })
        };
        // b.log has searched before; c.log hasn't.
        search(&crawlers[1], "0", cx);
        // From a.log, which is shown.
        ws.update_in(cx, |ws, window, cx| ws.activate(0, window, cx));
        crawlers[0].update_in(cx, |c, window, cx| {
            assert!(c.other_files);
            c.set_search_text("log [12]$", window, cx);
            c.search_all_files(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(
            state(&crawlers[0], cx),
            (vec!["Find \"log [12]$\"".into()], 2)
        );
        assert_eq!(
            state(&crawlers[1], cx),
            (vec!["Find \"0\"".into(), "Find \"log [12]$\"".into()], 2)
        );
        assert_eq!(
            state(&crawlers[2], cx),
            (vec!["Find \"log [12]$\"".into()], 0)
        );
        ws.read_with(cx, |ws, _| {
            let marked: Vec<bool> = ws.tabs.iter().map(|t| t.all_files).collect();
            assert_eq!(marked, [false, true, true]);
        });
        // Shown: the count goes.
        ws.update_in(cx, |ws, window, cx| ws.activate(1, window, cx));
        assert!(!ws.read_with(cx, |ws, _| ws.tabs[1].all_files));
        // The option off: each tab's current search is replaced.
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.search.all_files_new_tab = false;
            Preferences::set(o, None, cx);
        });
        crawlers[1].update_in(cx, |c, window, cx| {
            c.set_search_text("log 3", window, cx);
            c.search_all_files(window, cx);
        });
        cx.run_until_parked();
        assert_eq!(state(&crawlers[0], cx), (vec!["Find \"log 3\"".into()], 0));
        assert_eq!(state(&crawlers[1], cx).1, 1);
        assert_eq!(state(&crawlers[2], cx), (vec!["Find \"log 3\"".into()], 0));
        // One tab left: the command is off.
        ws.update_in(cx, |ws, window, cx| {
            ws.close_tab(2, window, cx);
            ws.close_tab(1, window, cx);
        });
        assert!(!crawlers[0].read_with(cx, |c, _| c.other_files));
    }

    /// The watch list (#30 part 2): only lines added after opening are
    /// checked; the actions; Watch this file; Reload and rotation.
    #[gpui::test]
    fn watch_list_checks_new_lines(cx: &mut TestAppContext) {
        use kloggr_core::watch_list::{Watch, WatchList};
        let fx = Fixture::new("watchlist");
        let a = fx.log("a.log", 0);
        std::fs::write(&a, "ERROR at open\nok\n").unwrap();
        let (ws, cx) = workspace(cx, fx.config());
        cx.update(|_, cx| {
            crate::watch_list::WatchLists::set(
                WatchList {
                    watches: vec![
                        Watch {
                            pattern: "ERROR".into(),
                            stop_follow: true,
                            ..Watch::default()
                        },
                        Watch {
                            pattern: "ERROR".into(),
                            files: "*.txt".into(),
                            ..Watch::default()
                        },
                    ],
                },
                cx,
            )
        });
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        let crawler = ws.read_with(cx, |ws, _| ws.tabs[0].crawler.clone());
        crawler.update(cx, |c, cx| c.set_follow(true, cx));
        let marks = |cx: &mut VisualTestContext| -> Vec<usize> {
            crawler.read_with(cx, |c, cx| c.filter.read(cx).marks().iter().collect())
        };
        let changed = |cx: &mut VisualTestContext| {
            let tx = crawler.read_with(cx, |c, _| c.watch.changed.clone().unwrap());
            tx.try_send(()).unwrap();
            cx.run_until_parked();
        };
        let append = |text: &str, cx: &mut VisualTestContext| {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .open(&a)
                .unwrap()
                .write_all(text.as_bytes())
                .unwrap();
            changed(cx);
        };
        // Nothing at open.
        assert!(marks(cx).is_empty());
        // New lines: marked, follow stops at the first, the tab is marked
        // (the badge), a notification, and the status bar message. A line
        // without its line feed yet waits.
        append("ERROR one\nok\nERROR two\nERROR thr", cx);
        assert_eq!(marks(cx), [2, 4]);
        crawler.read_with(cx, |c, cx| {
            assert!(!c.is_following());
            assert_eq!(c.main.read(cx).selected_lines(), 1);
            let new = c.new_matches.unwrap();
            assert_eq!((new.first, new.count), (2, 2));
            let (text, line) = c.watch_message.clone().unwrap();
            assert_eq!((text.as_str(), line), ("Watch \"ERROR\" matched line 3", 2));
        });
        let notified = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                cx.try_global::<WatchTargets>()
                    .map(|t| t.0.values().map(|t| (t.line, t.count)).collect::<Vec<_>>())
                    .unwrap_or_default()
            })
        };
        assert_eq!(notified(cx), [(4, 2)]);
        append("ee\n", cx);
        assert_eq!(marks(cx), [2, 4, 5]);
        // The next notification of the watch replaces it, with the count.
        assert_eq!(notified(cx), [(5, 3)]);
        // A click on the message shows the line.
        crawler.update(cx, |c, cx| c.show_watch_match(cx));
        assert!(crawler.read_with(cx, |c, _| c.watch_message.is_none()));
        // Watch this file off: not checked, then or later.
        ws.update(cx, |ws, cx| ws.toggle_watch_file(0, cx));
        append("ERROR paused\n", cx);
        ws.update(cx, |ws, cx| ws.toggle_watch_file(0, cx));
        append("ok\n", cx);
        assert_eq!(marks(cx), [2, 4, 5]);
        // Reload doesn't check the file again.
        crawler.update(cx, |c, cx| c.reload_file(cx));
        wait_until(cx, |cx| crawler.read_with(cx, |c, _| c.reindex.is_none()));
        cx.run_until_parked();
        assert_eq!(marks(cx), [2, 4, 5]);
        // Rotated: the new file is checked from its start.
        std::fs::write(&a, "ok\nERROR new file\n").unwrap();
        changed(cx);
        wait_until(cx, |cx| crawler.read_with(cx, |c, _| c.reindex.is_none()));
        cx.run_until_parked();
        assert_eq!(marks(cx), [1]);
    }

    #[gpui::test]
    fn new_matches_are_shown(cx: &mut TestAppContext) {
        let fx = Fixture::new("newmatches");
        let (a, b) = (fx.log("a.log", 2), fx.log("b.log", 3));
        let (ws, cx) = workspace(cx, fx.config());
        for path in [&a, &b] {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
        }
        let crawler = ws.read_with(cx, |ws, _| ws.tabs[0].crawler.clone());
        crawler.update_in(cx, |c, window, cx| {
            c.options.auto_refresh = true;
            c.set_search_text("ERROR", window, cx);
            c.start_search(window, cx);
        });
        cx.run_until_parked();
        cx.deactivate_window();
        let append = |text: &[u8], cx: &mut VisualTestContext| {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .open(&a)
                .unwrap()
                .write_all(text)
                .unwrap();
            let tx = crawler.read_with(cx, |c, _| c.watch.changed.clone().unwrap());
            tx.try_send(()).unwrap();
            cx.run_until_parked();
        };
        // New lines without a match: the accent dot only.
        append(b"fine\n", cx);
        ws.read_with(cx, |ws, _| {
            assert!(ws.tabs[0].new_data && !ws.tabs[0].new_matches);
            assert!(!ws.title_mark);
        });
        append(b"ERROR one\nok\nERROR two\n", cx);
        ws.read_with(cx, |ws, cx| {
            assert!(ws.tabs[0].new_matches);
            assert!(ws.title().starts_with("● b.log"), "{}", ws.title());
            let new = ws.tabs[0].crawler.read(cx).new_matches.unwrap();
            assert_eq!((new.first, new.count), (3, 2));
        });
        // Active again: the title loses its mark; the tab keeps its dot.
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        ws.read_with(cx, |ws, _| {
            assert!(!ws.title_mark && ws.tabs[0].new_matches);
        });
        // Shown: the dot goes, the badge stays until clicked.
        cx.simulate_keystrokes("secondary-1");
        cx.run_until_parked();
        assert!(!ws.read_with(cx, |ws, _| ws.tabs[0].new_matches));
        assert!(cx.debug_bounds("new-matches").is_some());
        crawler.update(cx, |c, cx| c.show_new_matches(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("new-matches").is_none());
        assert_eq!(crawler.read_with(cx, |c, _| c.current_line), 3);
        // A new search starts afresh.
        append(b"ERROR three\n", cx);
        assert!(crawler.read_with(cx, |c, _| c.new_matches.is_some()));
        crawler.update_in(cx, |c, window, cx| c.start_search(window, cx));
        assert!(crawler.read_with(cx, |c, _| c.new_matches.is_none()));
    }

    #[gpui::test]
    fn background_tab_shows_new_data(cx: &mut TestAppContext) {
        let fx = Fixture::new("newdata");
        let (a, b) = (fx.log("a.log", 2), fx.log("b.log", 3));
        let (ws, cx) = workspace(cx, fx.config());
        for path in [&a, &b] {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
        }
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&a)
            .unwrap()
            .write_all(b"more\n")
            .unwrap();
        let tx = ws.read_with(cx, |ws, cx| {
            ws.tabs[0].crawler.read(cx).watch.changed.clone().unwrap()
        });
        tx.try_send(()).unwrap();
        cx.run_until_parked();
        let new_data = |cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, _| {
                ws.tabs.iter().map(|t| t.new_data).collect::<Vec<_>>()
            })
        };
        assert_eq!(new_data(cx), [true, false]);
        cx.simulate_keystrokes("secondary-1");
        assert_eq!(new_data(cx), [false, false]);
        assert!(ws.read_with(cx, |ws, _| ws.status().contains("3 lines")));
        // klogg's toolbar fields: the size and the modification date.
        let status = ws.read_with(cx, |ws, _| ws.status());
        let size = std::fs::metadata(ws.read_with(cx, |ws, _| ws.tabs[0].path.clone()))
            .unwrap()
            .len();
        assert!(
            status.contains(&format!("— {size} B — modified 20")),
            "{status}"
        );
        // The file's name first, the path in the tooltip (issue #100).
        let path = ws.read_with(cx, |ws, _| ws.tabs[0].path.clone());
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(status.starts_with(&format!("{name} — ")), "{status}");
        let dir = path.parent().unwrap().display().to_string();
        assert!(!status.contains(&dir), "{status}");
        assert_eq!(
            ws.read_with(cx, |ws, cx| ws.status_path(cx)),
            Some(path.display().to_string().into())
        );
    }

    #[gpui::test]
    fn session_restores_tabs_and_their_state(cx: &mut TestAppContext) {
        let fx = Fixture::new("session");
        let (a, b, c) = (fx.log("a.log", 5), fx.log("b.log", 6), fx.log("c.log", 7));
        let (ws, cx) = workspace(cx, fx.config());
        for path in [&a, &b, &c] {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
        }
        // a: marks and options; b: follow; then c is deleted; b is current.
        ws.update(cx, |ws, cx| {
            ws.tabs[0].crawler.update(cx, |c, cx| {
                c.toggle_marks_for_test(1, cx);
                c.toggle_marks_for_test(3, cx);
                c.options.match_case = false;
                c.options.auto_refresh = true;
            });
            ws.tabs[1]
                .crawler
                .update(cx, |c, cx| c.set_follow(true, cx));
        });
        cx.simulate_keystrokes("secondary-2");
        // What quitting does.
        ws.update(cx, |ws, cx| ws.save_open_files(cx));
        std::fs::remove_file(&c).unwrap();

        let config = fx.config();
        forget_windows(cx);
        let ws2 = cx.update(|window, cx| {
            cx.new(|cx| {
                let mut ws = Workspace::new(Some(config), window, cx);
                ws.restore_session(window, cx);
                ws
            })
        });
        assert_eq!(
            tab_names(&ws2, cx),
            (vec!["a.log".into(), "b.log".into()], 1)
        );
        assert_eq!(wait_indexed(&ws2, cx), 6);
        ws2.update_in(cx, |ws, window, cx| ws.activate(0, window, cx));
        assert_eq!(wait_indexed(&ws2, cx), 5);
        let (marks, options, following) = ws2.read_with(cx, |ws, cx| {
            let a = ws.tabs[0].crawler.read(cx);
            let b = ws.tabs[1].crawler.read(cx);
            (
                a.filter().read(cx).marks().iter().collect::<Vec<_>>(),
                a.options(),
                (a.following, b.following),
            )
        });
        assert_eq!(marks, [1, 3]);
        assert!(!options.match_case && options.auto_refresh && options.regex);
        assert_eq!(following, (false, true));
        // The missing file is dropped from the saved session.
        assert_eq!(Session::load(&fx.config()).open_files.len(), 2);
    }

    /// The session keeps each file's results tabs, their searches and the
    /// search limits (issue #63). After a restart the current tab's search
    /// runs, and another tab's runs when it is first shown.
    #[gpui::test]
    fn session_restores_searches_and_results_tabs(cx: &mut TestAppContext) {
        let fx = Fixture::new("session-searches");
        let a = fx.log("a.log", 10);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        let crawler = ws.read_with(cx, |ws, _| ws.tabs[0].crawler.clone());
        crawler.update_in(cx, |c, window, cx| {
            c.set_search_text("log [13]$", window, cx);
            c.start_search(window, cx);
            c.keep_results = true;
            c.options.match_case = false;
            c.set_search_text("A.LOG [5-7]", window, cx);
            c.start_search(window, cx);
            c.set_search_limits(2..usize::MAX, cx);
            c.toggle_marks_for_test(8, cx);
        });
        cx.run_until_parked();
        // What quitting does.
        ws.update(cx, |ws, cx| ws.save_open_files(cx));
        let saved = Session::load(&fx.config()).all_windows()[0].open_files[0]
            .context
            .clone();
        assert_eq!(saved.searches.len(), 2);
        assert_eq!(saved.searches[0].text, "log [13]$");
        assert!(saved.searches[0].match_case && !saved.searches[1].match_case);
        assert_eq!(saved.current_search, 1);
        assert_eq!(
            saved.search_limits,
            Some(kloggr_core::settings::SearchLimits {
                start: 2,
                end: None
            })
        );

        let restart = |cx: &mut VisualTestContext| {
            let config = fx.config();
            forget_windows(cx);
            let ws = cx.update(|window, cx| {
                cx.new(|cx| {
                    let mut ws = Workspace::new(Some(config), window, cx);
                    ws.restore_session(window, cx);
                    ws
                })
            });
            wait_indexed(&ws, cx);
            let crawler = ws.read_with(cx, |ws, _| ws.tabs[0].crawler.clone());
            (ws, crawler)
        };
        let matches = |crawler: &Entity<Crawler>, cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| {
                c.filter().read(cx).matches().iter().collect::<Vec<_>>()
            })
        };
        let state = |crawler: &Entity<Crawler>, cx: &mut VisualTestContext| {
            crawler.read_with(cx, |c, cx| {
                (
                    c.results
                        .iter()
                        .map(|r| r.title.clone())
                        .collect::<Vec<_>>(),
                    c.current_results,
                    c.input.read(cx).value().to_string(),
                    c.search_limits.clone(),
                )
            })
        };

        let (ws2, crawler) = restart(cx);
        wait_until(cx, |cx| matches(&crawler, cx) == [5, 6, 7]);
        let (titles, current, text, limits) = state(&crawler, cx);
        assert_eq!(titles, ["Find \"log [13]$\"", "Find \"A.LOG [5-7]\""]);
        assert_eq!((current, text.as_str()), (1, "A.LOG [5-7]"));
        assert_eq!(limits, 2..usize::MAX);
        assert!(!crawler.read_with(cx, |c, _| c.options().match_case));
        // The first tab runs when shown, within the limits: line 1 is left out.
        crawler.update_in(cx, |c, window, cx| c.show_results(0, window, cx));
        wait_until(cx, |cx| matches(&crawler, cx) == [3]);
        let (_, _, text, _) = state(&crawler, cx);
        assert_eq!(text, "log [13]$");
        assert!(crawler.read_with(cx, |c, _| c.options().match_case));
        ws2.update(cx, |ws, cx| ws.save_open_files(cx));

        // Options > General > Run the restored searches off: the tabs and
        // the pattern come back, and nothing is searched.
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.general.run_restored_searches = false;
            Preferences::set(o, None, cx);
        });
        let (_ws3, crawler) = restart(cx);
        cx.run_until_parked();
        let (titles, current, text, _) = state(&crawler, cx);
        assert_eq!((titles.len(), current, text.as_str()), (2, 0, "log [13]$"));
        assert!(matches(&crawler, cx).is_empty());
        crawler.update_in(cx, |c, window, cx| c.show_results(1, window, cx));
        cx.run_until_parked();
        assert!(matches(&crawler, cx).is_empty());

        // Restoring saves the session at once, before the file is indexed:
        // the searches and marks not applied yet are kept.
        let config = fx.config();
        forget_windows(cx);
        let ws4 = cx.update(|window, cx| {
            cx.new(|cx| {
                let mut ws = Workspace::new(Some(config), window, cx);
                ws.restore_session(window, cx);
                ws.save_open_files(cx);
                ws
            })
        });
        let saved = Session::load(&fx.config()).all_windows()[0].open_files[0]
            .context
            .clone();
        assert_eq!(saved.searches.len(), 2);
        assert_eq!(saved.marks, [8]);
        assert!(saved.search_limits.is_some());
        wait_indexed(&ws4, cx);
    }

    #[gpui::test]
    fn highlighter_sets_menu(cx: &mut TestAppContext) {
        use kloggr_core::highlight::{Highlighter, HighlighterSet, HighlighterSets};
        let fx = Fixture::new("highlighters");
        let mut set = HighlighterSet::new("Errors");
        set.highlighters.push(Highlighter {
            pattern: "ERROR".into(),
            ..Highlighter::default()
        });
        let id = set.id.clone();
        let mut sets = HighlighterSets::default();
        sets.sets.push(set);
        sets.save(&fx.config()).unwrap();
        cx.update(|cx| Highlighters::init(Some(fx.config()), cx));
        let (_ws, cx) = workspace(cx, fx.config());
        assert!(menu_labels(cx).contains(&"Errors".to_string()));
        let active =
            |cx: &mut VisualTestContext| cx.update(|_, cx| !Highlighters::active(cx).is_empty());
        assert!(!active(cx));

        cx.dispatch_action(ToggleHighlighterSet { id: id.clone() });
        assert!(active(cx));
        // Saved, and checked in the menu.
        assert_eq!(
            HighlighterSets::load(&fx.config()).active,
            std::slice::from_ref(&id)
        );
        let checked = cx.update(|_, cx| {
            GlobalState::global(cx).app_menus().iter().any(|m| {
                m.items.iter().any(|i| match i {
                    gpui::OwnedMenuItem::Submenu(sub) => sub.items.iter().any(|i| {
                        matches!(i, gpui::OwnedMenuItem::Action { name, checked: true, .. } if name == "Errors")
                    }),
                    _ => false,
                })
            })
        });
        assert!(checked);

        cx.dispatch_action(ToggleHighlighterSet { id: id.clone() });
        assert!(!active(cx));
        cx.dispatch_action(ToggleHighlighterSet { id });
        cx.dispatch_action(NoHighlighters);
        assert!(!active(cx));
        assert!(HighlighterSets::load(&fx.config()).active.is_empty());
    }

    /// With a file, the Highlighters menu chooses the file's own sets (#39),
    /// saved in the session; the global sets don't change.
    #[gpui::test]
    fn highlighter_sets_per_file(cx: &mut TestAppContext) {
        use kloggr_core::highlight::{HighlighterSet, HighlighterSets};
        let fx = Fixture::new("highlighters-file");
        let (a, b) = (HighlighterSet::new("A"), HighlighterSet::new("B"));
        let (ida, idb) = (a.id.clone(), b.id.clone());
        let mut sets = HighlighterSets::default();
        sets.sets.extend([a, b]);
        sets.active.push(ida.clone());
        sets.save(&fx.config()).unwrap();
        cx.update(|cx| Highlighters::init(Some(fx.config()), cx));
        let log = fx.log("a.log", 3);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(log.clone(), window, cx));
        wait_indexed(&ws, cx);
        let chosen = |cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, cx| {
                let c = ws.tabs[0].crawler.read(cx);
                let main = c.main_view().read(cx).highlighter_sets_for_test();
                assert_eq!(main, c.highlighter_sets().map(<[String]>::to_vec));
                c.highlighter_sets().map(<[String]>::to_vec)
            })
        };
        let checked = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                GlobalState::global(cx)
                    .app_menus()
                    .iter()
                    .flat_map(|m| m.items.iter())
                    .filter_map(|i| match i {
                        gpui::OwnedMenuItem::Submenu(sub) if sub.name == "Highlighter Sets" => {
                            Some(sub.items.clone())
                        }
                        _ => None,
                    })
                    .flatten()
                    .filter_map(|i| match i {
                        gpui::OwnedMenuItem::Action {
                            name,
                            checked: true,
                            ..
                        } => Some(name.to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(chosen(cx), None);
        assert_eq!(checked(cx), ["Default", "A"]);

        cx.dispatch_action(ToggleHighlighterSet { id: idb.clone() });
        assert_eq!(chosen(cx), Some(vec![ida.clone(), idb.clone()]));
        assert_eq!(checked(cx), ["A", "B"]);
        cx.dispatch_action(ToggleHighlighterSet { id: ida.clone() });
        assert_eq!(chosen(cx), Some(vec![idb.clone()]));
        // The sets on for every file are unchanged.
        assert_eq!(
            HighlighterSets::load(&fx.config()).active,
            std::slice::from_ref(&ida)
        );
        // Saved with the file.
        let context = ws.read_with(cx, |ws, cx| ws.tabs[0].crawler.read(cx).context(cx));
        assert_eq!(context.highlighter_sets, Some(vec![idb.clone()]));

        cx.dispatch_action(NoHighlighters);
        assert_eq!(chosen(cx), Some(vec![]));
        assert!(checked(cx).is_empty());
        cx.dispatch_action(DefaultHighlighters);
        assert_eq!(chosen(cx), None);
        assert_eq!(HighlighterSets::load(&fx.config()).active, [ida]);
    }

    #[gpui::test]
    fn frozen_columns_are_remembered_per_file(cx: &mut TestAppContext) {
        let fx = Fixture::new("frozen");
        let a = fx.log("a.log", 5);
        let (ws, cx) = workspace(cx, fx.config());
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        let frozen = |ws: &Entity<Workspace>, cx: &mut VisualTestContext| {
            ws.read_with(cx, |ws, cx| {
                ws.crawler().unwrap().read(cx).frozen_columns(cx)
            })
        };
        assert!(!frozen(&ws, cx).0.enabled);

        cx.dispatch_action(ToggleFreezeMain);
        assert!(frozen(&ws, cx).0.enabled);
        assert!(!frozen(&ws, cx).1.enabled);
        assert!(Session::load(&fx.config()).frozen_columns(&a).0.enabled);

        // Reopened, the file gets its frozen columns back.
        cx.dispatch_action(Close);
        ws.update_in(cx, |ws, window, cx| ws.open(a.clone(), window, cx));
        wait_indexed(&ws, cx);
        assert!(frozen(&ws, cx).0.enabled);
        cx.dispatch_action(ToggleFreezeFiltered);
        cx.dispatch_action(ToggleFreezeMain);
        let (main, filtered) = Session::load(&fx.config()).frozen_columns(&a);
        assert!(!main.enabled && filtered.enabled);
    }

    #[gpui::test]
    fn rename_tab(cx: &mut TestAppContext) {
        let fx = Fixture::new("rename");
        let (a, b) = (fx.log("a.log", 3), fx.log("b.log", 3));
        // Dialogs need gpui-component's Root around the window.
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.bind_keys(key_bindings());
        });
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let window = cx.add_window({
            let (slot, config) = (slot.clone(), fx.config());
            move |window, cx| {
                let ws = cx.new(|cx| Workspace::new(Some(config), window, cx));
                *slot.borrow_mut() = Some(ws.clone());
                gpui_component::Root::new(ws, window, cx)
            }
        });
        let ws: Entity<Workspace> = slot.borrow().clone().unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        for path in [&a, &b] {
            ws.update_in(cx, |ws, window, cx| ws.open(path.clone(), window, cx));
            wait_indexed(&ws, cx);
        }
        let label = |ws: &Entity<Workspace>, cx: &mut VisualTestContext, i: usize| {
            ws.read_with(cx, |ws, _| ws.tab_label(&ws.tabs[i]))
        };
        assert_eq!(label(&ws, cx, 0), "a.log");

        // klogg: "Rename tab" asks for the name; Enter confirms.
        cx.dispatch_action(RenameTab { index: 0 });
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("API server");
        cx.simulate_keystrokes("enter");
        assert_eq!(label(&ws, cx, 0), "API server");
        assert_eq!(Session::load(&fx.config()).tab_name(&a), Some("API server"));
        // The name stays with the file.
        ws.update_in(cx, |ws, window, cx| {
            ws.close_tab(0, window, cx);
            ws.open(a.clone(), window, cx)
        });
        wait_indexed(&ws, cx);
        assert_eq!(label(&ws, cx, 1), "API server");

        ws.update(cx, |ws, cx| ws.rename_tab(1, "", cx));
        assert_eq!(label(&ws, cx, 1), "a.log");
        assert_eq!(Session::load(&fx.config()).tab_name(&a), None);
    }

    #[gpui::test]
    fn opens_compressed_files(cx: &mut TestAppContext) {
        use std::io::Write as _;
        let fx = Fixture::new("archive");
        let gz = fx.dir.join("app.log.gz");
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(b"one\ntwo ERROR\nthree\n").unwrap();
        std::fs::write(&gz, e.finish().unwrap()).unwrap();
        let gz = gz.canonicalize().unwrap();
        let (ws, cx) = workspace(cx, fx.config());
        cx.update(|_, cx| {
            let mut o = Preferences::get(cx).clone();
            o.file.extract_without_confirmation = true;
            Preferences::set(o, None, cx);
        });
        ws.update_in(cx, |ws, window, cx| ws.open(gz.clone(), window, cx));
        // Decompressing runs on a thread, then indexing.
        assert_eq!(wait_indexed(&ws, cx), 3);
        let tab_path = ws.read_with(cx, |ws, _| ws.tabs[0].path.clone());
        assert!(Workspace::is_temporary(&tab_path), "{tab_path:?}");
        assert_eq!(tab_path.file_name().unwrap(), "app.log");
        // The archive is remembered, not the temporary file.
        assert_eq!(recent(&ws, cx), [gz]);
        ws.update(cx, |ws, cx| ws.save_open_files(cx));
        assert!(Session::load(&fx.config()).open_files.is_empty());
        let _ = std::fs::remove_dir_all(Workspace::temp_root());
    }
}
