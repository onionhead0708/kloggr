//! User options (klogg: `Configuration`, edited in the options dialog).
//!
//! Saved in `settings.toml` next to the session. Defaults are klogg's
//! (`settings/include/configuration.h`), except where `docs/decisions.md`
//! says otherwise. Options for features kloggr doesn't have (text wrap,
//! archives, regex engine, buffers) are left out until they exist.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::highlight::Color;
use crate::settings::{self, FileContext, SettingsError};

const OPTIONS_FILE: &str = "settings.toml";
const OPTIONS_VERSION: u32 = 1;

/// Light or dark colours (klogg: `view.style`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Follow the desktop's appearance.
    #[default]
    System,
    Light,
    Dark,
}

/// How text is smoothed (klogg: `mainFont.antialiasing`, which forces
/// antialiasing on). GPUI always antialiases text, so the choice is between
/// subpixel and grayscale smoothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextRendering {
    /// What the system recommends for the font and size.
    #[default]
    System,
    /// Subpixel (ClearType-style) smoothing, on displays that support it.
    Subpixel,
    /// Grayscale smoothing.
    Grayscale,
}

/// How ANSI colour sequences in a line are shown (klogg:
/// `view.hideAnsiColorSequences`, which only hides them; #44).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnsiMode {
    /// The codes are text, searched and shown like any other.
    #[default]
    Text,
    /// The codes are removed before the line is shown and searched.
    Hide,
    /// Removed as with `Hide`, and their colours drawn, within each line.
    Colors,
}

impl AnsiMode {
    /// The codes are removed from the text shown and searched.
    pub fn strips(self) -> bool {
        self != Self::Text
    }
}

/// How C0 control characters are drawn (#45). Display only: search and
/// copy keep the real characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlChars {
    /// Unicode control pictures: `␁` for SOH.
    #[default]
    Pictures,
    /// Caret notation, two columns: `^A` for SOH.
    Caret,
    /// A vertical bar, as FIX messages are often written.
    Bar,
}

/// The options dialog's General tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Reopen the files of the last session (klogg: `session.loadLast`).
    pub load_last_session: bool,
    /// Follow files when they are opened (klogg: `session.followOnLoad`).
    pub follow_on_load: bool,
    /// Ask GitHub for a newer release once a week (klogg:
    /// `versionchecker.enabled`, also on by default).
    pub check_for_updates: bool,
    /// Write a log file, from the next start (klogg:
    /// `logging.enableLogging`).
    pub log_file: bool,
    /// How much it says (klogg: `logging.verbosity`, 4 = info).
    pub log_level: LogLevel,
    /// The interface's language, a BCP 47 tag such as `"de"`; `None`: the
    /// system's (klogg: `language`). Applies from the next start.
    pub language: Option<String>,
    /// Ctrl+Tab goes to the tab used before, in most-recently-used order,
    /// instead of the next tab to the right (klogg issue #214; klogg cycles
    /// left to right).
    pub tabs_mru: bool,
    /// When the last session is reopened, run the searches of its results
    /// tabs again: the current tab's at once, each other tab's when it is
    /// first shown (issue #63; klogg keeps no searches). Off: the tabs and
    /// their patterns come back, and nothing runs until a search is started.
    pub run_restored_searches: bool,
    /// While the window is in the background, put a `●` before its title
    /// when an auto-refreshed search finds new matches (#30; klogg only
    /// marks the tab).
    pub new_matches_title_mark: bool,
    /// ... and ask for attention once (taskbar flash, dock bounce) until
    /// the window is active again (#30).
    pub new_matches_attention: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            load_last_session: true,
            follow_on_load: false,
            check_for_updates: true,
            log_file: false,
            log_level: LogLevel::Info,
            language: None,
            tabs_mru: false,
            run_restored_searches: true,
            new_matches_title_mark: true,
            new_matches_attention: true,
        }
    }
}

/// How much the log says (klogg: `LogLevel`, without None and Fatal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warning,
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    pub const ALL: [Self; 5] = [
        Self::Error,
        Self::Warning,
        Self::Info,
        Self::Debug,
        Self::Trace,
    ];

    /// The level after `steps` more `-d` options, from Warning (klogg:
    /// `log_level = 3` plus one per `-d`).
    pub fn from_debug_flags(steps: usize) -> Self {
        Self::ALL[(1 + steps).min(Self::ALL.len() - 1)]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warning => "Warning",
            Self::Info => "Info",
            Self::Debug => "Debug",
            Self::Trace => "Trace",
        }
    }

    /// The `tracing` / `RUST_LOG` name.
    pub fn directive(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

/// Search options, and the defaults of the search bar for a new file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    /// klogg: `!defaultView.searchIgnoreCase`.
    pub match_case: bool,
    /// Regular expressions, or plain text (klogg: `regexpType.main`).
    pub regex: bool,
    /// klogg: `defaultView.searchLogicalCombining`.
    pub boolean: bool,
    /// klogg: `defaultView.searchAutoRefresh`.
    pub auto_refresh: bool,
    /// After Enter in the search box, the focus goes to the filtered view so
    /// the arrow keys go through the results. Not in klogg (klogg issue
    /// #171), off by default.
    pub focus_results: bool,
    /// Search in all open files (#11) opens a new results tab in each other
    /// file, so their searches stay; off: it replaces each tab's current
    /// search. Not in klogg, on by default.
    pub all_files_new_tab: bool,
    /// Highlight the search pattern's matches in the text (klogg:
    /// `regexpType.mainHighlight`, off there; on in kloggr).
    pub highlight_matches: bool,
    /// Their background (klogg: `regexpType.mainBackColor`); `None`: a
    /// translucent gray that suits light and dark styles.
    #[serde(with = "crate::highlight::color::optional")]
    pub highlight_color: Option<Color>,
    /// Quick find searches as you type (klogg: `quickfind.incremental`).
    pub quickfind_incremental: bool,
    /// Quick find takes regular expressions (klogg: `regexpType.quickfind`,
    /// plain text by default).
    pub quickfind_regex: bool,
    /// klogg: `!quickfind.ignore_case`.
    pub quickfind_match_case: bool,
    /// Quick find goes on from the other end of the file when it reaches
    /// the end (or start) without an occurrence. Not in klogg (klogg issue
    /// #48), off by default as klogg stops there.
    pub quickfind_wrap: bool,
    /// Background of quick-find occurrences (klogg:
    /// `regexpType.quickfindBackColor`); `None`: the theme's yellow.
    #[serde(with = "crate::highlight::color::optional")]
    pub quickfind_color: Option<Color>,
    /// Quick find counts the occurrences up to this many ("3 of 10000+");
    /// a search shows them all. Not in klogg, which doesn't count.
    pub quickfind_count_limit: u64,
    /// Lines shown before each match in the filtered view, like `grep -B`
    /// (klogg issue #266; not in klogg); the search bar changes it for the
    /// current search.
    pub context_before: usize,
    /// Lines shown after each match, like `grep -A`.
    pub context_after: usize,
    /// Whole records (#16): each match shows the multi-line record it is
    /// in. The search bar's default, changed there for the current search;
    /// not in klogg, off by default.
    pub whole_records: bool,
    /// The regular expression a record's first line matches (by default, a
    /// line starting with a date).
    pub record_start: String,
    /// A record is cut after this many lines.
    pub record_lines: usize,
}

/// The context lines a search can show before or after each match.
pub const CONTEXT_LINES: std::ops::RangeInclusive<usize> = 0..=99;

/// Reads a number of context lines: empty is 0; `None` if it is not a
/// number in [`CONTEXT_LINES`].
pub fn parse_context_lines(text: &str) -> Option<usize> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    text.parse().ok().filter(|n| CONTEXT_LINES.contains(n))
}

impl Default for Search {
    fn default() -> Self {
        Self {
            match_case: true,
            regex: true,
            boolean: false,
            auto_refresh: false,
            focus_results: false,
            all_files_new_tab: true,
            highlight_matches: true,
            highlight_color: None,
            quickfind_incremental: true,
            quickfind_regex: false,
            quickfind_match_case: true,
            quickfind_wrap: false,
            quickfind_color: None,
            quickfind_count_limit: QUICKFIND_COUNT_LIMIT,
            context_before: 0,
            context_after: 0,
            whole_records: false,
            record_start: crate::search::records::DEFAULT_RECORD_START.to_owned(),
            record_lines: crate::search::records::DEFAULT_RECORD_LINES,
        }
    }
}

/// The View tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// View > Notes: the notes panel, and making notes by selecting (#56).
    pub notes: bool,
    /// Monospace font of the log views; `None`: the theme's.
    pub font_family: Option<String>,
    /// In points; `None`: the theme's.
    pub font_size: Option<f32>,
    /// Bold text in the log views (klogg: `mainFont.bold`).
    pub font_bold: bool,
    /// Text smoothing in every window (klogg: `mainFont.antialiasing`).
    pub text_rendering: TextRendering,
    pub style: Style,
    /// klogg: `view.overviewVisible`.
    pub overview: bool,
    /// klogg: `view.lineNumbersVisibleInMain`, off there.
    pub line_numbers_main: bool,
    /// klogg: `view.lineNumbersVisibleInFiltered`.
    pub line_numbers_filtered: bool,
    /// Long lines wrap at the view's width (klogg: `view.textWrap`).
    pub text_wrap: bool,
    /// Height of the filtered view in a new tab, in pixels (klogg: "Save
    /// splitter position", `splitterSizes`).
    pub filtered_height: f32,
    /// ANSI colour sequences: shown as text, hidden, or drawn as colours
    /// (#44).
    pub ansi: AnsiMode,
    /// Before #44: klogg's `view.hideAnsiColorSequences`; loads as
    /// [`AnsiMode::Hide`] and is no longer written.
    #[serde(skip_serializing)]
    pub hide_ansi: bool,
    /// How control characters are drawn (#45).
    pub control_chars: ControlChars,
    /// A close button on every tab (klogg always has them; issue #383).
    /// Middle-click and Ctrl+W close tabs either way.
    pub tab_close_buttons: bool,
    /// The colour of mark bullets (klogg: a fixed blue); `None`: the
    /// theme's blue.
    #[serde(with = "crate::highlight::color::optional")]
    pub mark_color: Option<Color>,
    /// Marked lines also get a background of the mark colour (klogg issues
    /// #387, #708; klogg only draws the bullet).
    pub mark_lines: bool,
    /// The background of the selection (klogg: the palette's highlight);
    /// `None`: the theme's.
    #[serde(with = "crate::highlight::color::optional")]
    pub selection_color: Option<Color>,
    /// The background of both log views (klogg issues #550, #650; klogg
    /// uses the style's palette); `None`: the theme's. One colour whatever
    /// the light/dark style.
    #[serde(with = "crate::highlight::color::optional")]
    pub view_background: Option<Color>,
    /// The text colour of both log views; `None`: the theme's.
    #[serde(with = "crate::highlight::color::optional")]
    pub view_foreground: Option<Color>,
    /// Table mode (#53): the most rows a column sort keeps. With more rows,
    /// the table shows the first this many in that order (the top N).
    pub table_sort_limit: usize,
    /// Table mode's CSV/TSV export (#53): `'` before cells a spreadsheet
    /// could run as a formula (`=`, `+`, `-`, `@`), unless they are
    /// numbers. Log text is untrusted.
    pub table_formula_guard: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            notes: false,
            font_family: None,
            font_size: None,
            font_bold: false,
            text_rendering: TextRendering::System,
            style: Style::System,
            overview: true,
            line_numbers_main: true,
            line_numbers_filtered: true,
            text_wrap: false,
            filtered_height: 260.,
            ansi: AnsiMode::Text,
            hide_ansi: false,
            control_chars: ControlChars::Pictures,
            tab_close_buttons: true,
            mark_color: None,
            mark_lines: false,
            selection_color: None,
            view_background: None,
            view_foreground: None,
            table_sort_limit: crate::format::rows::DEFAULT_SORT_LIMIT,
            table_formula_guard: true,
        }
    }
}

/// The File tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    /// Scrolling down at the bottom of a file starts following it (klogg:
    /// `filewatch.allowFollowOnScroll`).
    pub follow_on_scroll: bool,
    /// Recent files shown in the File menu (klogg: `RecentFiles`'
    /// "Show the number of recently opened files").
    pub recent_files: usize,
    /// Open compressed files and archives by extracting them to a
    /// temporary folder (klogg: `archives.extract`).
    pub extract_archives: bool,
    /// Without asking first (klogg: `archives.extractAlways`).
    pub extract_without_confirmation: bool,
    /// Watch files with the system's change notifications (klogg:
    /// `filewatch.useNative`).
    pub native_watch: bool,
    /// Also check files every [`poll_interval_ms`](Self::poll_interval_ms)
    /// (klogg: `filewatch.usePolling`, on by default on Windows): for network
    /// shares and mounts where notifications don't arrive. On by default on
    /// macOS too, which reports a change only when the writer closes the
    /// file (`docs/decisions.md`).
    pub poll: bool,
    /// klogg: `filewatch.pollingIntervalMs`, 2000 there; 1000 in kloggr
    /// (`docs/decisions.md`).
    pub poll_interval_ms: u32,
    /// How often a file followed from a URL is checked for new data, in
    /// seconds (#74; not in klogg). Longer than
    /// [`poll_interval_ms`](Self::poll_interval_ms): each check is a request
    /// to a web server.
    pub remote_check_interval_s: u32,
    /// The encoding of files opened for the first time, by name; `None`:
    /// detected (klogg: `defaultView.encodingMib`, "Auto").
    pub default_encoding: Option<String>,
    /// The command of Edit > Open in Editor, with `{file}` and `{line}`
    /// placeholders (`kloggr_core::editor`); `None`: the system's default
    /// application, as in klogg.
    pub editor: Option<String>,
    /// The sizes of File > Open Last, in MB (#57).
    pub open_last_mb: Vec<u32>,
    /// Notes of files not opened for this many days are deleted (#56);
    /// 0 keeps them.
    pub notes_keep_days: u32,
}

/// The default of [`File::notes_keep_days`], and the most allowed.
pub const NOTES_KEEP_DAYS: u32 = 30;
pub const NOTES_KEEP_DAYS_MAX: u32 = 36_500;

/// The sizes of File > Open Last by default, in MB.
pub const OPEN_LAST_MB: [u32; 3] = [10, 100, 1024];

/// The sizes allowed in [`File::open_last_mb`], in MB, and how many.
pub const OPEN_LAST_MB_RANGE: std::ops::RangeInclusive<u32> = 1..=1_048_576;
pub const OPEN_LAST_MB_MAX: usize = 5;

/// The default of [`Search::quickfind_count_limit`].
pub const QUICKFIND_COUNT_LIMIT: u64 = 10_000;

/// The quick-find count limits allowed.
pub const QUICKFIND_COUNT_LIMITS: std::ops::RangeInclusive<u64> = 1..=1_000_000_000;

/// Polling intervals allowed, in milliseconds (klogg: `PollIntervalMin`,
/// `PollIntervalMax`).
pub const POLL_INTERVAL_MS: std::ops::RangeInclusive<u32> = 10..=3_600_000;

/// Remote check intervals allowed, in seconds (#74).
pub const REMOTE_CHECK_INTERVAL_S: std::ops::RangeInclusive<u32> = 1..=3600;

/// The default remote check interval (#74).
pub const DEFAULT_REMOTE_CHECK_INTERVAL_S: u32 = 5;

/// The default polling interval: half klogg's 2 s, so that a log on a share
/// shows new lines within a second. Checking is a `stat` and, if the file
/// grew, reading the new part.
pub const DEFAULT_POLL_INTERVAL_MS: u32 = 1000;

impl Default for File {
    fn default() -> Self {
        Self {
            follow_on_scroll: true,
            recent_files: settings::DEFAULT_RECENT_SHOWN,
            extract_archives: true,
            extract_without_confirmation: false,
            native_watch: true,
            poll: cfg!(any(windows, target_os = "macos")),
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            remote_check_interval_s: DEFAULT_REMOTE_CHECK_INTERVAL_S,
            default_encoding: None,
            editor: None,
            open_last_mb: OPEN_LAST_MB.to_vec(),
            notes_keep_days: NOTES_KEEP_DAYS,
        }
    }
}

/// Everything in `settings.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    version: u32,
    pub general: General,
    pub search: Search,
    pub view: View,
    pub file: File,
    /// Keys of the actions whose shortcuts were changed, by action id
    /// (klogg: `shortcuts.mapping`). An empty list removes the shortcut.
    pub shortcuts: BTreeMap<String, Vec<String>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            version: OPTIONS_VERSION,
            general: General::default(),
            search: Search::default(),
            view: View::default(),
            file: File::default(),
            shortcuts: BTreeMap::new(),
        }
    }
}

impl Options {
    /// The search bar's state for a newly opened file (klogg:
    /// `defaultView.*`).
    pub fn new_file_context(&self) -> FileContext {
        let s = &self.search;
        FileContext {
            match_case: s.match_case,
            regex: s.regex,
            boolean: s.boolean,
            auto_refresh: s.auto_refresh,
            follow: self.general.follow_on_load,
            encoding: self.file.default_encoding.clone(),
            ..FileContext::default()
        }
    }

    /// Loads from `dir`; a missing, unreadable or unknown-version file
    /// gives the defaults (logged).
    pub fn load(dir: &Path) -> Self {
        let mut options = settings::load_toml::<Self>(dir, OPTIONS_FILE)
            .filter(|o| {
                let known = o.version == OPTIONS_VERSION;
                if !known {
                    tracing::warn!("ignoring {OPTIONS_FILE}: unknown version {}", o.version);
                }
                known
            })
            .unwrap_or_default();
        options.sanitize();
        options
    }

    /// Whether this is the format this kloggr reads (a file or a settings
    /// bundle from a newer kloggr may not be).
    pub(crate) fn known_version(&self) -> bool {
        self.version == OPTIONS_VERSION
    }

    /// Drops values out of range and migrates old ones, as after loading.
    pub(crate) fn sanitize(&mut self) {
        let options = self;
        options.view.font_size = options
            .view
            .font_size
            .filter(|s| s.is_finite() && (4.0..=72.0).contains(s));
        options.view.font_family = options
            .view
            .font_family
            .take()
            .filter(|f| !f.trim().is_empty());
        options.file.editor = options.file.editor.take().filter(|e| !e.trim().is_empty());
        if std::mem::take(&mut options.view.hide_ansi) && options.view.ansi == AnsiMode::Text {
            options.view.ansi = AnsiMode::Hide;
        }
        options.file.recent_files = options
            .file
            .recent_files
            .clamp(1, settings::MAX_RECENT_FILES);
        options.file.notes_keep_days = options.file.notes_keep_days.min(NOTES_KEEP_DAYS_MAX);
        // A hand-edited 0 would check (or send requests) without a pause.
        options.file.poll_interval_ms = options
            .file
            .poll_interval_ms
            .clamp(*POLL_INTERVAL_MS.start(), *POLL_INTERVAL_MS.end());
        options.file.remote_check_interval_s = options.file.remote_check_interval_s.clamp(
            *REMOTE_CHECK_INTERVAL_S.start(),
            *REMOTE_CHECK_INTERVAL_S.end(),
        );
        // Two digits, the search bar's boxes (the owner's decision, #195);
        // before 0.7.0 a default could be up to 1,000.
        let max = *CONTEXT_LINES.end();
        options.search.context_before = options.search.context_before.min(max);
        options.search.context_after = options.search.context_after.min(max);
        let sizes = &mut options.file.open_last_mb;
        sizes.retain(|n| OPEN_LAST_MB_RANGE.contains(n));
        sizes.sort_unstable();
        sizes.dedup();
        sizes.truncate(OPEN_LAST_MB_MAX);
        if sizes.is_empty() {
            *sizes = OPEN_LAST_MB.to_vec();
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), SettingsError> {
        settings::save_toml(self, dir, OPTIONS_FILE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The old `hide_ansi = true` loads as Hide, and isn't written again.
    #[test]
    fn old_hide_ansi_loads_as_hide() {
        let dir = std::env::temp_dir().join(format!("kloggr-ansi-opt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = format!("version = {OPTIONS_VERSION}\n[view]\nhide_ansi = true\n");
        std::fs::write(dir.join(OPTIONS_FILE), text).unwrap();
        let o = Options::load(&dir);
        assert_eq!(o.view.ansi, AnsiMode::Hide);
        assert!(!o.view.hide_ansi);
        o.save(&dir).unwrap();
        let saved = std::fs::read_to_string(dir.join(OPTIONS_FILE)).unwrap();
        assert!(saved.contains("ansi = \"hide\"") && !saved.contains("hide_ansi"));
        assert_eq!(Options::load(&dir).view.ansi, AnsiMode::Hide);
        assert_eq!(o.view.control_chars, ControlChars::Pictures);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn log_levels() {
        assert_eq!(LogLevel::from_debug_flags(0), LogLevel::Warning);
        assert_eq!(LogLevel::from_debug_flags(1), LogLevel::Info);
        assert_eq!(LogLevel::from_debug_flags(2), LogLevel::Debug);
        assert_eq!(LogLevel::from_debug_flags(9), LogLevel::Trace);
        assert!(LogLevel::Debug > LogLevel::Info);
        let mut o = Options::default();
        o.general.log_file = true;
        o.general.log_level = LogLevel::Debug;
        let text = toml::to_string(&o).unwrap();
        assert!(text.contains("log_level = \"debug\""), "{text}");
        assert_eq!(toml::from_str::<Options>(&text).unwrap().general, o.general);
    }

    /// Table mode's export (#53): the formula guard is on by default, and
    /// turned off it is saved and read back; an old file without it keeps
    /// it on.
    #[test]
    fn table_formula_guard_is_saved() {
        assert!(Options::default().view.table_formula_guard);
        let mut o = Options::default();
        o.view.table_formula_guard = false;
        let text = toml::to_string(&o).unwrap();
        assert!(text.contains("table_formula_guard = false"), "{text}");
        assert!(
            !toml::from_str::<Options>(&text)
                .unwrap()
                .view
                .table_formula_guard
        );
        assert!(
            toml::from_str::<Options>("[view]\n")
                .unwrap()
                .view
                .table_formula_guard
        );
    }

    #[test]
    fn defaults_follow_klogg() {
        let o = Options::default();
        assert!(o.general.load_last_session && !o.general.follow_on_load);
        assert!(o.general.check_for_updates);
        assert!(o.search.match_case && o.search.regex && !o.search.boolean);
        assert!(!o.search.auto_refresh);
        assert!(o.search.quickfind_incremental && !o.search.quickfind_regex);
        assert_eq!(o.search.quickfind_count_limit, 10_000);
        assert!(o.view.overview && o.view.line_numbers_filtered);
        assert!(o.file.follow_on_scroll);
        assert!(o.file.extract_archives && !o.file.extract_without_confirmation);
        assert_eq!(o.file.editor, None);
        assert_eq!(o.new_file_context(), FileContext::default());
        // Not klogg's 2000 ms (`docs/decisions.md`).
        assert_eq!(o.file.poll_interval_ms, 1000);
        // Not in klogg for macOS (#212).
        assert_eq!(o.file.poll, !cfg!(target_os = "linux"));
        assert!(POLL_INTERVAL_MS.contains(&o.file.poll_interval_ms));
        assert_eq!(o.file.remote_check_interval_s, 5);
        assert!(o.view.tab_close_buttons && !o.general.tabs_mru);
        // Not in klogg (issue #63).
        assert!(o.general.run_restored_searches);
        assert!(o.general.new_matches_title_mark && o.general.new_matches_attention);
        assert!(o.search.all_files_new_tab);
        assert!(!o.search.whole_records);
        assert_eq!(o.search.record_lines, 1000);
        assert!(!o.view.mark_lines && o.view.mark_color.is_none());
        assert!(o.view.selection_color.is_none());
        assert!(o.view.view_background.is_none() && o.view.view_foreground.is_none());
    }

    #[test]
    fn new_file_context_uses_the_defaults() {
        let mut o = Options::default();
        o.search.match_case = false;
        o.search.boolean = true;
        o.general.follow_on_load = true;
        let c = o.new_file_context();
        assert!(!c.match_case && c.boolean && c.follow && c.regex);
    }

    #[test]
    fn save_load_and_sanitize() {
        let dir = std::env::temp_dir().join(format!("kloggr-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Options::load(&dir), Options::default());
        let mut o = Options::default();
        o.view.font_family = Some("JetBrains Mono".into());
        o.view.font_size = Some(13.0);
        o.view.style = Style::Dark;
        o.view.font_bold = true;
        o.general.language = Some("zh-CN".into());
        o.file.editor = Some("code -g {file}:{line}".into());
        o.view.text_rendering = TextRendering::Grayscale;
        o.search.highlight_color = Color::parse("#80c0c0c0");
        o.view.mark_color = Color::parse("#ff8000");
        o.view.selection_color = Color::parse("#ff4060c0");
        o.search.context_before = 2;
        o.search.context_after = 5;
        o.view.view_background = Color::parse("#1e1e1e");
        o.view.view_foreground = Color::parse("#d4d4d4");
        o.view.mark_lines = true;
        o.view.tab_close_buttons = false;
        o.general.tabs_mru = true;
        o.general.run_restored_searches = false;
        o.shortcuts
            .insert("logview.mark".into(), vec!["ctrl-m".into(), "m".into()]);
        o.shortcuts.insert("quickfind.open".into(), vec![]);
        o.save(&dir).unwrap();
        assert_eq!(Options::load(&dir), o);

        // Partial and out-of-range values.
        std::fs::write(
            dir.join(OPTIONS_FILE),
            "version = 1\n[view]\nfont_size = 900.0\nfont_family = \" \"\n[search]\nregex = false\n[file]\neditor = \"  \"\n",
        )
        .unwrap();
        let o = Options::load(&dir);
        assert_eq!(o.view.font_size, None);
        assert_eq!(o.view.font_family, None);
        assert_eq!(o.file.editor, None);
        assert!(!o.search.regex && o.search.match_case);
        for (poll, remote, want) in [(0, 0, (10, 1)), (u32::MAX, 100_000, (3_600_000, 3600))] {
            std::fs::write(
                dir.join(OPTIONS_FILE),
                format!(
                    "version = 1\n[file]\npoll_interval_ms = {poll}\nremote_check_interval_s = {remote}\n"
                ),
            )
            .unwrap();
            let o = Options::load(&dir);
            assert_eq!(
                (o.file.poll_interval_ms, o.file.remote_check_interval_s),
                want
            );
        }
        std::fs::write(dir.join(OPTIONS_FILE), "version = 3\n").unwrap();
        assert_eq!(Options::load(&dir), Options::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn context_lines() {
        assert_eq!(parse_context_lines(""), Some(0));
        assert_eq!(parse_context_lines(" 3 "), Some(3));
        assert_eq!(parse_context_lines("99"), Some(99));
        assert_eq!(parse_context_lines("100"), None);
        assert_eq!(parse_context_lines("1000"), None);
        assert_eq!(parse_context_lines("-1"), None);
        assert_eq!(parse_context_lines("x"), None);
        let o = Options::default();
        assert_eq!((o.search.context_before, o.search.context_after), (0, 0));
        // A larger saved default is cut to 99.
        let mut o = Options::default();
        o.search.context_before = 500;
        o.search.context_after = 7;
        o.sanitize();
        assert_eq!((o.search.context_before, o.search.context_after), (99, 7));
    }
}
