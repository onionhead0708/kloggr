//! The options dialog (klogg: `OptionsDialog`, Tools > Options…): General,
//! View, File and Shortcuts tabs, with OK, Apply and Cancel.
//!
//! Edits go to a copy of the options; Apply and OK install it through
//! [`Preferences::set`].

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, Hsla, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    div, prelude::FluentBuilder, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::radio::{Radio, RadioGroup};
use gpui_component::select::{Select, SelectState};
use gpui_component::tab::{Tab, TabBar};
use gpui_component::{ActiveTheme, Disableable, Sizable, WindowExt, h_flex, v_flex};
use kloggr_core::encoding;
use kloggr_core::highlight::Color;
use kloggr_core::options::{AnsiMode, ControlChars, LogLevel, Options, Style, TextRendering};

use crate::dialogs::{AlertButtons as _, Role};
use crate::fonts::{self, FontList};
use crate::highlighters::hsla;
use crate::icons::Lucide;
use crate::key_capture;
use crate::preferences::Preferences;
use crate::saved_searches::SavedSearches;
use crate::shortcuts::{self, Shortcut};
use crate::{msg, tr};
use gpui_component::scroll::ScrollableElement as _;

/// Emitted when the dialog should close.
pub struct Close;

impl EventEmitter<Close> for OptionsEditor {}

const TEXT_RENDERINGS: [(TextRendering, &str); 3] = [
    (TextRendering::System, msg!("System")),
    (TextRendering::Subpixel, msg!("Subpixel")),
    (TextRendering::Grayscale, msg!("Grayscale")),
];

/// Options > View > ANSI colours (#44).
const ANSI_MODES: [(AnsiMode, &str); 3] = [
    (AnsiMode::Text, msg!("As text")),
    (AnsiMode::Hide, msg!("Hide")),
    (AnsiMode::Colors, msg!("Show colors")),
];

/// Options > View > Control characters (#45): how SOH is drawn.
const CONTROL_CHARS: [(ControlChars, &str); 3] = [
    (ControlChars::Pictures, "␁"),
    (ControlChars::Caret, "^A"),
    (ControlChars::Bar, "|"),
];

const STYLES: [(Style, &str); 3] = [
    (Style::System, msg!("System")),
    (Style::Light, msg!("Light")),
    (Style::Dark, msg!("Dark")),
];

/// One row of the Shortcuts tab: the action and its primary and secondary
/// keys (klogg: `PRIMARY_COL`, `SECONDARY_COL`).
struct ShortcutRow {
    shortcut: Shortcut,
    keys: [Option<String>; 2],
}

fn slots(keys: &[String]) -> [Option<String>; 2] {
    [keys.first().cloned(), keys.get(1).cloned()]
}

pub struct OptionsEditor {
    options: Options,
    tab: usize,
    /// The tab's body scrolls, under the tabs and above the buttons (#182).
    scroll: gpui::ScrollHandle,
    /// The installed fonts, monospace first (issue #105).
    font_family: Entity<SelectState<fonts::FontItems>>,
    font_size: Entity<InputState>,
    recent_files: Entity<InputState>,
    /// Table mode's sort limit (#53).
    sort_limit: Entity<InputState>,
    poll_interval: Entity<InputState>,
    remote_interval: Entity<InputState>,
    open_last: Entity<InputState>,
    notes_days: Entity<InputState>,
    editor: Entity<InputState>,
    /// klogg: "Search history size" (kept with the history).
    history_size: Entity<InputState>,
    /// Quick find counts up to this many occurrences (issue #96).
    count_limit: Entity<InputState>,
    context_before: Entity<InputState>,
    context_after: Entity<InputState>,
    record_start: Entity<InputState>,
    record_lines: Entity<InputState>,
    search_color: Entity<ColorPickerState>,
    quickfind_color: Entity<ColorPickerState>,
    mark_color: Entity<ColorPickerState>,
    selection_color: Entity<ColorPickerState>,
    view_background: Entity<ColorPickerState>,
    view_foreground: Entity<ColorPickerState>,
    shortcuts: Vec<ShortcutRow>,
    /// Filters the Shortcuts tab on the action or the key (issue #106).
    shortcut_filter: Entity<InputState>,
    /// Why the last Apply was refused.
    error: Option<String>,
    /// The open key dialog (see [`key_capture::open`]).
    capture: Option<Entity<key_capture::KeyCapture>>,
    /// The translations to choose from: (tag, name).
    languages: Vec<(String, String)>,
    _subscriptions: Vec<Subscription>,
}

impl OptionsEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let options = Preferences::get(cx).clone();
        let input =
            |text: String, placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
                let placeholder = SharedString::from(placeholder.to_owned());
                cx.new(|cx| {
                    let mut s = InputState::new(window, cx).placeholder(placeholder);
                    s.set_value(text, window, cx);
                    s
                })
            };
        let theme_font = cx.theme().mono_font_family.to_string();
        let theme_size = f32::from(cx.theme().mono_font_size).to_string();
        let current_font = options.view.font_family.clone();
        let font_items =
            |list: &fonts::FontList| fonts::items(list, &theme_font, current_font.as_deref());
        let initial = fonts::cached(cx).map_or_else(FontList::default, |l| (*l).clone());
        let font_family = cx.new(|cx| {
            let mut state =
                SelectState::new(font_items(&initial), None, window, cx).searchable(true);
            state.set_selected_value(&current_font.clone().unwrap_or_default(), window, cx);
            state
        });
        // Measured once per run; the list fills when it's done.
        if fonts::cached(cx).is_none() {
            let (theme_font, current_font) = (theme_font.clone(), current_font.clone());
            fonts::load(
                cx,
                move |this: &mut Self, list, window, cx| {
                    let selected = this
                        .font_family
                        .read(cx)
                        .selected_value()
                        .cloned()
                        .unwrap_or_default();
                    let items = fonts::items(&list, &theme_font, current_font.as_deref());
                    this.font_family.update(cx, |s, cx| {
                        s.set_items(items, window, cx);
                        s.set_selected_value(&selected, window, cx);
                    });
                    cx.notify();
                },
                window,
            );
        }
        let font_size = input(
            options
                .view
                .font_size
                .map(|s| s.to_string())
                .unwrap_or_default(),
            &theme_size,
            window,
            cx,
        );
        let recent_files = input(options.file.recent_files.to_string(), "", window, cx);
        let sort_limit = input(
            crate::table_rows::group(options.view.table_sort_limit),
            "",
            window,
            cx,
        );
        let poll_interval = input(options.file.poll_interval_ms.to_string(), "", window, cx);
        let remote_interval = input(
            options.file.remote_check_interval_s.to_string(),
            "",
            window,
            cx,
        );
        let notes_days = input(options.file.notes_keep_days.to_string(), "", window, cx);
        let open_last = input(
            options
                .file
                .open_last_mb
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            "",
            window,
            cx,
        );
        let editor = input(
            options.file.editor.clone().unwrap_or_default(),
            &tr!("The system's default application"),
            window,
            cx,
        );
        let count_limit = input(
            options.search.quickfind_count_limit.to_string(),
            "",
            window,
            cx,
        );
        // Empty is 0, no context.
        let context = |n: usize| if n == 0 { String::new() } else { n.to_string() };
        let context_before = input(context(options.search.context_before), "0", window, cx);
        let context_after = input(context(options.search.context_after), "0", window, cx);
        let record_start = input(
            options.search.record_start.clone(),
            kloggr_core::search::records::DEFAULT_RECORD_START,
            window,
            cx,
        );
        let record_lines = input(options.search.record_lines.to_string(), "", window, cx);
        let history_size = input(
            SavedSearches::get(cx).history_size.to_string(),
            "",
            window,
            cx,
        );
        // The swatch shows the colour in use: the option's, else the
        // default one (issue #104). Setting it sends no change.
        let picker =
            |color: Option<Color>, default: Hsla, window: &mut Window, cx: &mut Context<Self>| {
                cx.new(|cx| {
                    let mut s = ColorPickerState::new(window, cx);
                    s.set_value(color.map_or(default, hsla), window, cx);
                    s
                })
            };
        let defaults = DefaultColors::of(cx);
        let search_color = picker(options.search.highlight_color, defaults.search, window, cx);
        let quickfind_color = picker(
            options.search.quickfind_color,
            defaults.quickfind,
            window,
            cx,
        );
        let mark_color = picker(options.view.mark_color, defaults.mark, window, cx);
        let selection_color = picker(options.view.selection_color, defaults.selection, window, cx);
        let view_background = picker(
            options.view.view_background,
            defaults.background,
            window,
            cx,
        );
        let view_foreground = picker(
            options.view.view_foreground,
            defaults.foreground,
            window,
            cx,
        );
        // klogg's table is sorted by action name.
        let mut shortcuts: Vec<ShortcutRow> = shortcuts::all()
            .into_iter()
            .map(|shortcut| ShortcutRow {
                keys: slots(shortcut.keys(&options.shortcuts)),
                shortcut,
            })
            .collect();
        shortcuts.sort_by_key(|r| crate::i18n::tr(r.shortcut.label).to_lowercase());
        let shortcut_filter = input(String::new(), &tr!("Filter by action or key"), window, cx);
        let subscriptions = vec![
            cx.subscribe(&shortcut_filter, |_, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&search_color, |this, _, e: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(c) = e;
                this.options.search.highlight_color = c.map(to_color);
                cx.notify();
            }),
            cx.subscribe(&quickfind_color, |this, _, e: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(c) = e;
                this.options.search.quickfind_color = c.map(to_color);
                cx.notify();
            }),
            cx.subscribe(&mark_color, |this, _, e: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(c) = e;
                this.options.view.mark_color = c.map(to_color);
                cx.notify();
            }),
            cx.subscribe(&selection_color, |this, _, e: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(c) = e;
                this.options.view.selection_color = c.map(to_color);
                cx.notify();
            }),
            cx.subscribe(&view_background, |this, _, e: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(c) = e;
                this.options.view.view_background = c.map(to_color);
                cx.notify();
            }),
            cx.subscribe(&view_foreground, |this, _, e: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(c) = e;
                this.options.view.view_foreground = c.map(to_color);
                cx.notify();
            }),
        ];
        Self {
            options,
            tab: 0,
            scroll: gpui::ScrollHandle::new(),
            font_family,
            font_size,
            recent_files,
            sort_limit,
            poll_interval,
            remote_interval,
            open_last,
            notes_days,
            editor,
            history_size,
            count_limit,
            context_before,
            context_after,
            record_start,
            record_lines,
            search_color,
            quickfind_color,
            mark_color,
            selection_color,
            view_background,
            view_foreground,
            shortcuts,
            shortcut_filter,
            error: None,
            capture: None,
            languages: crate::i18n::available(Preferences::config_dir(cx).as_deref())
                .into_iter()
                .map(|c| (c.language, c.name))
                .collect(),
            _subscriptions: subscriptions,
        }
    }

    /// The options as edited, with the text fields read; an error if one
    /// is invalid.
    pub fn edited(&self, cx: &App) -> Result<Options, String> {
        let mut o = self.options.clone();
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        o.view.font_family = self
            .font_family
            .read(cx)
            .selected_value()
            .filter(|f| !f.is_empty())
            .cloned();
        let size = text(&self.font_size);
        o.view.font_size = if size.is_empty() {
            None
        } else {
            match size.parse::<f32>() {
                Ok(s) if (4.0..=72.0).contains(&s) => Some(s),
                _ => {
                    return Err(tr!(
                        "Font size: \"{size}\" is not a size from 4 to 72",
                        size = size
                    )
                    .to_string());
                }
            }
        };
        let limit = text(&self.sort_limit).replace([',', '_', ' '], "");
        let limits = kloggr_core::format::rows::SORT_LIMITS;
        o.view.table_sort_limit = match limit.parse::<usize>() {
            Ok(n) if limits.contains(&n) => n,
            _ => {
                return Err(tr!(
                    "Sort up to: \"{value}\" is not a number from {min} to {max}",
                    value = limit,
                    min = limits.start(),
                    max = limits.end(),
                )
                .to_string());
            }
        };
        let recent = text(&self.recent_files);
        o.file.recent_files = match recent.parse::<usize>() {
            Ok(n) if (1..=kloggr_core::settings::MAX_RECENT_FILES).contains(&n) => n,
            _ => {
                return Err(tr!(
                    "Recent files: \"{value}\" is not a number from 1 to {max}",
                    value = recent,
                    max = kloggr_core::settings::MAX_RECENT_FILES,
                )
                .to_string());
            }
        };
        let days = text(&self.notes_days);
        let max_days = kloggr_core::options::NOTES_KEEP_DAYS_MAX;
        o.file.notes_keep_days = match days.parse::<u32>() {
            Ok(n) if n <= max_days => n,
            _ => {
                return Err(tr!(
                    "Notes: \"{value}\" is not a number of days from 0 to {max}",
                    value = days,
                    max = max_days,
                )
                .to_string());
            }
        };
        let limit = text(&self.count_limit);
        o.search.quickfind_count_limit = match limit.parse::<u64>() {
            Ok(n) if kloggr_core::options::QUICKFIND_COUNT_LIMITS.contains(&n) => n,
            _ => {
                let range = kloggr_core::options::QUICKFIND_COUNT_LIMITS;
                return Err(tr!(
                    "Quick find count: \"{value}\" is not a number from {min} to {max}",
                    value = limit,
                    min = range.start(),
                    max = range.end(),
                )
                .to_string());
            }
        };
        for (input, field, name) in [
            (
                &self.context_before,
                &mut o.search.context_before,
                tr!("Lines before"),
            ),
            (
                &self.context_after,
                &mut o.search.context_after,
                tr!("Lines after"),
            ),
        ] {
            let value = text(input);
            *field = kloggr_core::options::parse_context_lines(&value).ok_or_else(|| {
                let range = kloggr_core::options::CONTEXT_LINES;
                tr!(
                    "{name}: \"{value}\" is not a number from {min} to {max}",
                    name = name,
                    value = value,
                    min = range.start(),
                    max = range.end(),
                )
                .to_string()
            })?;
        }
        // Whole records (#16): empty is the default record start.
        let start = text(&self.record_start);
        o.search.record_start = if start.is_empty() {
            kloggr_core::search::records::DEFAULT_RECORD_START.to_owned()
        } else {
            start
        };
        if let Err(e) = kloggr_core::search::records::Records::new(&o.search.record_start, 1) {
            return Err(tr!(
                "Record start: {error}",
                error = crate::crawler::error_gist(&e.to_string())
            )
            .to_string());
        }
        let lines = text(&self.record_lines);
        let range = kloggr_core::search::records::RECORD_LINES;
        o.search.record_lines = match lines.parse::<usize>() {
            Ok(n) if range.contains(&n) => n,
            _ => {
                return Err(tr!(
                    "Longest record: \"{value}\" is not a number from {min} to {max}",
                    value = lines,
                    min = range.start(),
                    max = range.end(),
                )
                .to_string());
            }
        };
        let interval = text(&self.poll_interval);
        o.file.poll_interval_ms = match interval.parse::<u32>() {
            Ok(ms) if kloggr_core::options::POLL_INTERVAL_MS.contains(&ms) => ms,
            _ => {
                let range = kloggr_core::options::POLL_INTERVAL_MS;
                return Err(tr!(
                    "Polling interval: \"{value}\" is not a number of milliseconds from {min} to {max}",
                    value = interval,
                    min = range.start(),
                    max = range.end(),
                )
                .to_string());
            }
        };
        let remote = text(&self.remote_interval);
        o.file.remote_check_interval_s = match remote.parse::<u32>() {
            Ok(s) if kloggr_core::options::REMOTE_CHECK_INTERVAL_S.contains(&s) => s,
            _ => {
                let range = kloggr_core::options::REMOTE_CHECK_INTERVAL_S;
                return Err(tr!(
                    "Remote check interval: \"{value}\" is not a number of seconds from {min} to {max}",
                    value = remote,
                    min = range.start(),
                    max = range.end(),
                )
                .to_string());
            }
        };
        let sizes = text(&self.open_last);
        let range = kloggr_core::options::OPEN_LAST_MB_RANGE;
        let parsed: Option<Vec<u32>> = sizes
            .split([',', ' '])
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u32>().ok().filter(|n| range.contains(n)))
            .collect();
        o.file.open_last_mb = match parsed {
            Some(mut v) if !v.is_empty() && v.len() <= kloggr_core::options::OPEN_LAST_MB_MAX => {
                v.sort_unstable();
                v.dedup();
                v
            }
            _ => {
                return Err(tr!(
                    "Open Last sizes: \"{value}\" is not 1 to {count} numbers of MB from {min} to {max}",
                    value = sizes,
                    count = kloggr_core::options::OPEN_LAST_MB_MAX,
                    min = range.start(),
                    max = range.end(),
                )
                .to_string());
            }
        };
        let editor = text(&self.editor);
        o.file.editor = (!editor.is_empty()).then_some(editor);
        if let Some(key) = self.duplicates().first() {
            return Err(tr!(
                "{key} is used by more than one action",
                key = shortcuts::display(key),
            )
            .to_string());
        }
        o.shortcuts.clear();
        for row in &self.shortcuts {
            let keys: Vec<String> = row.keys.iter().flatten().cloned().collect();
            if keys != row.shortcut.keys {
                o.shortcuts.insert(row.shortcut.id.to_owned(), keys);
            }
        }
        Ok(o)
    }

    /// Keys given to more than one slot (klogg: `checkShortcutsOnDuplicate`,
    /// which shows them in red and disables OK and Apply).
    fn duplicates(&self) -> Vec<String> {
        let mut count = std::collections::BTreeMap::<String, usize>::new();
        for key in self.shortcuts.iter().flat_map(|r| r.keys.iter().flatten()) {
            *count.entry(shortcuts::normalize(key)).or_default() += 1;
        }
        count
            .into_iter()
            .filter(|(_, n)| *n > 1)
            .map(|(k, _)| k)
            .collect()
    }

    /// Sets one key of a row (`slot` 0: primary, 1: secondary).
    pub fn set_key(&mut self, id: &str, slot: usize, key: Option<String>, cx: &mut Context<Self>) {
        if let Some(row) = self.shortcuts.iter_mut().find(|r| r.shortcut.id == id) {
            row.keys[slot] = key;
            // Keep a lone key in the primary column.
            if row.keys[0].is_none() {
                row.keys.swap(0, 1);
            }
        }
        self.error = None;
        cx.notify();
    }

    /// Opens the key dialog for one slot (klogg: the "..." button).
    fn edit_key(
        &mut self,
        id: &'static str,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self
            .shortcuts
            .iter()
            .find(|r| r.shortcut.id == id)
            .and_then(|r| r.keys[slot].clone());
        let this = cx.entity().downgrade();
        let capture = key_capture::open(current, window, cx, move |key, _, cx| {
            this.update(cx, |this, cx| this.set_key(id, slot, key, cx))
                .ok();
        });
        self.capture = Some(capture);
    }

    /// Installs the edited options; false if a field is invalid.
    /// OK, or Enter (#182): applies, and closes unless something is wrong.
    pub fn ok(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.duplicates().is_empty() && self.apply(window, cx) {
            cx.emit(Close);
        }
        false
    }

    pub fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let size = self.history_size.read(cx).value().trim().to_owned();
        let history_size = match size.parse::<usize>() {
            Ok(n) if (1..=1000).contains(&n) => n,
            _ => {
                self.error = Some(
                    tr!(
                        "Search history size: \"{value}\" is not a number from 1 to 1000",
                        value = size,
                    )
                    .to_string(),
                );
                cx.notify();
                return false;
            }
        };
        match self.edited(cx) {
            Ok(options) => {
                if SavedSearches::get(cx).history_size != history_size {
                    SavedSearches::update(cx, |s| s.set_history_size(history_size));
                }
                self.options = options.clone();
                self.error = None;
                Preferences::set(options, Some(window), cx);
                true
            }
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                false
            }
        }
    }

    fn restore_default_shortcuts(&mut self, cx: &mut Context<Self>) {
        for row in &mut self.shortcuts {
            row.keys = slots(&row.shortcut.keys);
        }
        self.error = None;
        cx.notify();
    }

    /// klogg asks first: "Do you want to restore default shortcuts?"
    fn confirm_restore_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let this = this.clone();
            alert
                .title(tr!("Restore Default Shortcuts"))
                .description(tr!("Do you want to restore default shortcuts?"))
                .platform_buttons(tr!("OK"), Some(tr!("Cancel")))
                .on_ok(move |_, _, cx| {
                    this.update(cx, |this, cx| this.restore_default_shortcuts(cx))
                        .ok();
                    true
                })
        });
    }

    #[cfg(test)]
    pub fn options_mut(&mut self) -> &mut Options {
        &mut self.options
    }

    fn check(
        &self,
        id: &'static str,
        label: SharedString,
        value: bool,
        f: fn(&mut Options, bool),
        cx: &mut Context<Self>,
    ) -> Checkbox {
        Checkbox::new(id)
            .label(label)
            .checked(value)
            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                f(&mut this.options, *checked);
                cx.notify();
            }))
    }

    /// A colour option: its swatch, and Default, which goes back to the
    /// default colour (disabled while it is in use).
    fn color_row(
        &self,
        id: &'static str,
        label: SharedString,
        state: &Entity<ColorPickerState>,
        field: fn(&mut Options) -> &mut Option<Color>,
        default: fn(&DefaultColors) -> Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let state_for_reset = state.clone();
        let is_default = field(&mut self.options.clone()).is_none();
        h_flex()
            .gap_2()
            .child(div().w(px(160.)).text_sm().child(label))
            .child(ColorPicker::new(state).small())
            .child(
                Button::new(id)
                    .label(tr!("Default"))
                    .xsmall()
                    .ghost()
                    .disabled(is_default)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        *field(&mut this.options) = None;
                        let color = default(&DefaultColors::of(cx));
                        state_for_reset.update(cx, |s, cx| s.set_value(color, window, cx));
                        cx.notify();
                    })),
            )
    }

    fn render_general(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let o = &self.options;
        v_flex()
            .gap_2()
            .child(heading(tr!("Session")))
            .child(self.check(
                "load-last",
                tr!("Load last session"),
                o.general.load_last_session,
                |o, v| o.general.load_last_session = v,
                cx,
            ))
            .child(self.check(
                "run-restored-searches",
                tr!("Run the restored searches"),
                o.general.run_restored_searches,
                |o, v| o.general.run_restored_searches = v,
                cx,
            ))
            .child(self.check(
                "follow-on-load",
                tr!("Follow file on load"),
                o.general.follow_on_load,
                |o, v| o.general.follow_on_load = v,
                cx,
            ))
            .child(heading(tr!("New matches in the background")))
            .child(self.check(
                "new-matches-title",
                tr!("Mark the window title"),
                o.general.new_matches_title_mark,
                |o, v| o.general.new_matches_title_mark = v,
                cx,
            ))
            .child(self.check(
                "new-matches-attention",
                tr!("Flash the taskbar"),
                o.general.new_matches_attention,
                |o, v| o.general.new_matches_attention = v,
                cx,
            ))
            .child(heading(tr!("Language")))
            .child(
                h_flex().gap_2().child(self.language_button(cx)).child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr!("from the next start")),
                ),
            )
            .child(heading(tr!("Updates")))
            .child(self.check(
                "check-updates",
                tr!("Check for new versions once a week"),
                o.general.check_for_updates,
                |o, v| o.general.check_for_updates = v,
                cx,
            ))
            // klogg: Options > Advanced > logging, and its verbosity.
            .child(heading(tr!("Logging")))
            .child(
                h_flex()
                    .gap_4()
                    .child(self.check(
                        "log-file",
                        tr!("Write a log file (from the next start)"),
                        o.general.log_file,
                        |o, v| o.general.log_file = v,
                        cx,
                    ))
                    .child(
                        RadioGroup::horizontal("log-level")
                            .children(
                                LogLevel::ALL
                                    .iter()
                                    .map(|l| Radio::new(l.label()).label(log_level_label(*l))),
                            )
                            .selected_index(
                                LogLevel::ALL.iter().position(|l| *l == o.general.log_level),
                            )
                            .disabled(off(o).log_levels)
                            .on_click(cx.listener(|this, index: &usize, _, cx| {
                                this.options.general.log_level = LogLevel::ALL[*index];
                                cx.notify();
                            })),
                    ),
            )
            .child(heading(tr!("Search options for new files")))
            .child(
                h_flex()
                    .gap_4()
                    .child(self.check(
                        "match-case",
                        tr!("Case sensitive"),
                        o.search.match_case,
                        |o, v| o.search.match_case = v,
                        cx,
                    ))
                    .child(self.check(
                        "regex",
                        tr!("Regular expressions"),
                        o.search.regex,
                        |o, v| o.search.regex = v,
                        cx,
                    ))
                    .child(self.check(
                        "boolean",
                        tr!("Logical combining"),
                        o.search.boolean,
                        |o, v| o.search.boolean = v,
                        cx,
                    ))
                    .child(self.check(
                        "auto-refresh",
                        tr!("Auto refresh"),
                        o.search.auto_refresh,
                        |o, v| o.search.auto_refresh = v,
                        cx,
                    )),
            )
            .child(self.check(
                "focus-results",
                tr!("Focus the results after a search"),
                o.search.focus_results,
                |o, v| o.search.focus_results = v,
                cx,
            ))
            .child(self.check(
                "all-files-new-tab",
                tr!("Search in all open files opens new results tabs"),
                o.search.all_files_new_tab,
                |o, v| o.search.all_files_new_tab = v,
                cx,
            ))
            .child(self.check(
                "highlight",
                tr!("Highlight matches"),
                o.search.highlight_matches,
                |o, v| o.search.highlight_matches = v,
                cx,
            ))
            .child(self.color_row(
                "search-color-default",
                tr!("Match highlight color"),
                &self.search_color,
                |o| &mut o.search.highlight_color,
                |d| d.search,
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .child(tr!("Search history size")),
                    )
                    .child(
                        div()
                            .w(px(64.))
                            .child(Input::new(&self.history_size).small()),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(160.)).text_sm().child(tr!("Context lines")))
                    .child(div().text_sm().child(tr!("before")))
                    .child(
                        div()
                            .w(px(64.))
                            .child(Input::new(&self.context_before).small()),
                    )
                    .child(div().text_sm().child(tr!("after")))
                    .child(
                        div()
                            .w(px(64.))
                            .child(Input::new(&self.context_after).small()),
                    ),
            )
            .child(self.check(
                "whole-records",
                tr!("Whole records (a match shows its stack trace and other lines)"),
                o.search.whole_records,
                |o, v| o.search.whole_records = v,
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .child(tr!("Record start (regex)")),
                    )
                    .child(
                        div()
                            .w(px(300.))
                            .child(Input::new(&self.record_start).small()),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .w(px(160.))
                            .text_sm()
                            .child(tr!("Longest record (lines)")),
                    )
                    .child(
                        div()
                            .w(px(64.))
                            .child(Input::new(&self.record_lines).small()),
                    ),
            )
            .child(heading(tr!("Quick find")))
            .child(
                h_flex()
                    .gap_4()
                    .child(self.check(
                        "qf-incremental",
                        tr!("Incremental"),
                        o.search.quickfind_incremental,
                        |o, v| o.search.quickfind_incremental = v,
                        cx,
                    ))
                    .child(self.check(
                        "qf-match-case",
                        tr!("Case sensitive"),
                        o.search.quickfind_match_case,
                        |o, v| o.search.quickfind_match_case = v,
                        cx,
                    ))
                    .child(self.check(
                        "qf-regex",
                        tr!("Regular expressions"),
                        o.search.quickfind_regex,
                        |o, v| o.search.quickfind_regex = v,
                        cx,
                    ))
                    .child(self.check(
                        "qf-wrap",
                        tr!("Wrap around"),
                        o.search.quickfind_wrap,
                        |o, v| o.search.quickfind_wrap = v,
                        cx,
                    )),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(160.)).text_sm().child(tr!("Count up to")))
                    .child(
                        div()
                            .w(px(100.))
                            .child(Input::new(&self.count_limit).small()),
                    ),
            )
            .child(self.color_row(
                "qf-color-default",
                tr!("Occurrence color"),
                &self.quickfind_color,
                |o| &mut o.search.quickfind_color,
                |d| d.quickfind,
                cx,
            ))
    }

    fn render_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let o = &self.options;
        let row = |label: SharedString, child: gpui::AnyElement| {
            h_flex()
                .gap_2()
                .child(div().w(px(160.)).text_sm().child(label))
                .child(child)
        };
        let style_index = STYLES.iter().position(|(s, _)| *s == o.view.style);
        let ansi_index = ANSI_MODES.iter().position(|(m, _)| *m == o.view.ansi);
        let control_index = CONTROL_CHARS
            .iter()
            .position(|(c, _)| *c == o.view.control_chars);
        let rendering_index = TEXT_RENDERINGS
            .iter()
            .position(|(r, _)| *r == o.view.text_rendering);
        let tabs_and_marks = v_flex()
            .gap_2()
            .child(heading(tr!("Tabs")))
            .child(self.check(
                "tab-close-buttons",
                tr!("Close buttons on the tabs"),
                o.view.tab_close_buttons,
                |o, v| o.view.tab_close_buttons = v,
                cx,
            ))
            .child(self.check(
                "tabs-mru",
                // The saved key, as the keymap has it: a key changed in the
                // Shortcuts tab shows here once applied. Only the first, as
                // the guide quotes it ("Ctrl+Tab: …").
                match crate::shortcuts::first_key_text("mainwindow.next_tab", cx) {
                    Some(keys) => tr!("{keys}: most recently used first", keys = keys),
                    None => tr!("Next tab: most recently used first"),
                },
                o.general.tabs_mru,
                |o, v| o.general.tabs_mru = v,
                cx,
            ))
            .child(heading(tr!("Marks and selection")))
            .child(self.color_row(
                "mark-color-default",
                tr!("Mark color"),
                &self.mark_color,
                |o| &mut o.view.mark_color,
                |d| d.mark,
                cx,
            ))
            .child(self.check(
                "mark-lines",
                tr!("Color the background of marked lines"),
                o.view.mark_lines,
                |o, v| o.view.mark_lines = v,
                cx,
            ))
            .child(self.color_row(
                "selection-color-default",
                tr!("Selection color"),
                &self.selection_color,
                |o| &mut o.view.selection_color,
                |d| d.selection,
                cx,
            ))
            // Table mode (#53): a column sort reads all the rows up to this
            // many, else the top ones.
            .child(heading(tr!("Table mode")))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_sm().child(tr!("Sort up to")))
                    .child(div().w(px(96.)).child(Input::new(&self.sort_limit).small()))
                    .child(div().text_sm().child(tr!("rows, else the top ones"))),
            )
            .child(self.check(
                "table-formula-guard",
                tr!("Keep formulas from running in exports"),
                o.view.table_formula_guard,
                |o, v| o.view.table_formula_guard = v,
                cx,
            ));
        let appearance = v_flex()
            .gap_2()
            .child(row(
                tr!("Font family"),
                div()
                    .w(px(260.))
                    .child(
                        Select::new(&self.font_family)
                            .small()
                            .menu_max_h(px(320.))
                            .search_placeholder(tr!("Search fonts")),
                    )
                    .into_any_element(),
            ))
            .child(row(
                tr!("Font size"),
                div()
                    .w(px(80.))
                    .child(Input::new(&self.font_size).small())
                    .into_any_element(),
            ))
            .child(self.check(
                "font-bold",
                tr!("Bold font"),
                o.view.font_bold,
                |o, v| o.view.font_bold = v,
                cx,
            ))
            .child(row(
                tr!("Text smoothing"),
                RadioGroup::horizontal("text-rendering")
                    .children(
                        TEXT_RENDERINGS
                            .iter()
                            .map(|(_, label)| Radio::new(*label).label(crate::i18n::tr(label))),
                    )
                    .selected_index(rendering_index)
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        this.options.view.text_rendering = TEXT_RENDERINGS[*index].0;
                        cx.notify();
                    }))
                    .into_any_element(),
            ))
            .child(row(
                tr!("Style"),
                RadioGroup::horizontal("style")
                    .children(
                        STYLES
                            .iter()
                            .map(|(_, label)| Radio::new(*label).label(crate::i18n::tr(label))),
                    )
                    .selected_index(style_index)
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        this.options.view.style = STYLES[*index].0;
                        cx.notify();
                    }))
                    .into_any_element(),
            ))
            // One pair whatever the style (#37): a set colour doesn't follow
            // the light/dark switch.
            .child(self.color_row(
                "view-background-default",
                tr!("Background"),
                &self.view_background,
                |o| &mut o.view.view_background,
                |d| d.background,
                cx,
            ))
            .child(self.color_row(
                "view-foreground-default",
                tr!("Text color"),
                &self.view_foreground,
                |o| &mut o.view.view_foreground,
                |d| d.foreground,
                cx,
            ))
            .child(self.check(
                "overview",
                tr!("Show the overview bar"),
                o.view.overview,
                |o, v| o.view.overview = v,
                cx,
            ))
            .child(self.check(
                "numbers-main",
                tr!("Line numbers in main view"),
                o.view.line_numbers_main,
                |o, v| o.view.line_numbers_main = v,
                cx,
            ))
            .child(self.check(
                "numbers-filtered",
                tr!("Line numbers in filtered view"),
                o.view.line_numbers_filtered,
                |o, v| o.view.line_numbers_filtered = v,
                cx,
            ))
            .child(row(
                tr!("ANSI colors"),
                RadioGroup::horizontal("ansi")
                    .children(
                        ANSI_MODES
                            .iter()
                            .map(|(_, label)| Radio::new(*label).label(crate::i18n::tr(label))),
                    )
                    .selected_index(ansi_index)
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        this.options.view.ansi = ANSI_MODES[*index].0;
                        cx.notify();
                    }))
                    .into_any_element(),
            ))
            .child(row(
                tr!("Control characters"),
                RadioGroup::horizontal("control-chars")
                    .children(
                        CONTROL_CHARS
                            .iter()
                            .map(|(_, label)| Radio::new(*label).label(*label)),
                    )
                    .selected_index(control_index)
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        this.options.view.control_chars = CONTROL_CHARS[*index].0;
                        cx.notify();
                    }))
                    .into_any_element(),
            ));
        h_flex()
            .items_start()
            .gap_6()
            .child(appearance.flex_none())
            .child(tabs_and_marks)
    }

    fn render_file(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let o = &self.options;
        v_flex()
            .gap_2()
            .child(self.check(
                "follow-on-scroll",
                tr!("Turn on follow on scroll past the end"),
                o.file.follow_on_scroll,
                |o, v| o.file.follow_on_scroll = v,
                cx,
            ))
            .child(self.check(
                "extract-archives",
                tr!("Extract archives"),
                o.file.extract_archives,
                |o, v| o.file.extract_archives = v,
                cx,
            ))
            .child(
                self.check(
                    "extract-always",
                    tr!("Extract archives without confirmation"),
                    o.file.extract_without_confirmation,
                    |o, v| o.file.extract_without_confirmation = v,
                    cx,
                )
                .disabled(off(o).extract_without_confirmation),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .child(tr!("Show the number of recently opened files")),
                    )
                    .child(
                        div()
                            .w(px(64.))
                            .child(Input::new(&self.recent_files).small()),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_sm().child(tr!("Encoding of new files")))
                    .child(self.encoding_button(cx)),
            )
            // Notes (#56).
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .child(tr!("Delete the notes of files not opened for (days, 0: never)")),
                    )
                    .child(div().w(px(64.)).child(Input::new(&self.notes_days).small())),
            )
            // File > Open Last (#57).
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_sm().child(tr!("Open Last sizes (MB)")))
                    .child(div().w(px(160.)).child(Input::new(&self.open_last).small())),
            )
            // Not in klogg, which always uses the system's default
            // application (variar/klogg#116).
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_sm().child(tr!("External editor")))
                    .child(div().w(px(420.)).child(Input::new(&self.editor).small())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr!(
                        "For Edit > Open in Editor. {file} is the file and {line} the selected line, e.g. code -g {file}:{line}"
                    )),
            )
            .child(heading(tr!("File change monitoring")))
            .child(self.check(
                "native-watch",
                tr!("Use the system's change notifications"),
                o.file.native_watch,
                |o, v| o.file.native_watch = v,
                cx,
            ))
            .child(self.check(
                "poll",
                tr!("Check files at an interval (for network shares)"),
                o.file.poll,
                |o, v| o.file.poll = v,
                cx,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .when(off(o).poll_interval, |d| {
                                d.text_color(cx.theme().muted_foreground)
                            })
                            .child(tr!("Interval (ms)")),
                    )
                    .child(
                        div().w(px(96.)).child(
                            Input::new(&self.poll_interval)
                                .small()
                                .disabled(off(o).poll_interval),
                        ),
                    ),
            )
            // Not in klogg (#74): files followed from File > Open from URL.
            .child(
                h_flex()
                    .gap_2()
                    .child(div().text_sm().child(tr!("Files from URLs: check every (s)")))
                    .child(div().w(px(96.)).child(Input::new(&self.remote_interval).small())),
            )
    }

    /// klogg: Options > General > Language: the system's, English, or a
    /// translation (built in, or in the configuration folder).
    fn language_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.options.general.language.clone();
        let languages = self.languages.clone();
        let this = cx.entity().downgrade();
        let set = move |tag: Option<String>| {
            let this = this.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                let tag = tag.clone();
                this.update(cx, |e, cx| {
                    e.options.general.language = tag;
                    cx.notify();
                })
                .ok();
            }
        };
        let label = match chosen.as_deref() {
            None => tr!("System"),
            Some(tag) if tag.eq_ignore_ascii_case("en") => "English".into(),
            Some(tag) => languages
                .iter()
                .find(|(t, _)| t.eq_ignore_ascii_case(tag))
                .map_or_else(
                    || SharedString::from(tag.to_owned()),
                    |(_, n)| n.clone().into(),
                ),
        };
        Button::new("language")
            .label(label)
            .small()
            .outline()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let is = |tag: &str| {
                    chosen
                        .as_deref()
                        .is_some_and(|c| c.eq_ignore_ascii_case(tag))
                };
                let mut menu = menu
                    .item(
                        PopupMenuItem::new(tr!("System"))
                            .checked(chosen.is_none())
                            .on_click(set(None)),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new("English")
                            .checked(is("en"))
                            .on_click(set(Some("en".into()))),
                    );
                for (tag, name) in &languages {
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(is(tag))
                            .on_click(set(Some(tag.clone()))),
                    );
                }
                menu
            })
    }

    /// klogg: Options > File > Encoding: "Auto" or an encoding, from the
    /// Encoding menu's groups.
    fn encoding_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.options.file.default_encoding.clone();
        let this = cx.entity().downgrade();
        let set = move |name: Option<String>| {
            let this = this.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                let name = name.clone();
                this.update(cx, |e, cx| {
                    e.options.file.default_encoding = name;
                    cx.notify();
                })
                .ok();
            }
        };
        Button::new("default-encoding")
            .label(
                chosen
                    .clone()
                    .map_or_else(|| tr!("Auto"), SharedString::from),
            )
            .small()
            .outline()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, window, cx| {
                let mut menu = menu
                    .item(
                        PopupMenuItem::new(tr!("Auto"))
                            .checked(chosen.is_none())
                            .on_click(set(None)),
                    )
                    .separator();
                for (group, names) in encoding::MENU {
                    let (chosen, set) = (chosen.clone(), set.clone());
                    menu =
                        menu.submenu(crate::i18n::tr(group), window, cx, move |mut sub, _, _| {
                            for name in names.iter() {
                                sub = sub.item(
                                    PopupMenuItem::new(*name)
                                        .checked(chosen.as_deref() == Some(*name))
                                        .on_click(set(Some((*name).to_owned()))),
                                );
                            }
                            sub
                        });
                }
                menu
            })
    }

    /// The indices of the shortcut rows matching the filter text: in the
    /// action's name (translated or its id) or in a key as shown.
    fn shown_shortcuts(&self, filter: &str) -> Vec<usize> {
        let filter = filter.trim().to_lowercase();
        self.shortcuts
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                filter.is_empty()
                    || crate::i18n::tr(row.shortcut.label)
                        .to_lowercase()
                        .contains(&filter)
                    || row.shortcut.id.to_lowercase().contains(&filter)
                    || row.keys.iter().flatten().any(|k| {
                        shortcuts::display(k).to_lowercase().contains(&filter)
                            || k.to_lowercase().contains(&filter)
                    })
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn render_shortcuts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border, danger) = (theme.muted_foreground, theme.border, theme.danger);
        let duplicates = self.duplicates();
        let shown = self.shown_shortcuts(&self.shortcut_filter.read(cx).value());
        let header = h_flex()
            .gap_2()
            .px_2()
            .text_sm()
            .text_color(muted)
            .child(div().flex_1().min_w_0().child(tr!("Action")))
            .child(div().w(px(240.)).child(tr!("Primary shortcut")))
            .child(div().w(px(200.)).child(tr!("Secondary shortcut")));
        let empty = shown.is_empty().then(|| {
            crate::highlighters_dialog::empty_hint(tr!("No action or key matches the filter"), cx)
        });
        let rows = shown.into_iter().map(|i| {
            let row = &self.shortcuts[i];
            let id = row.shortcut.id;
            let cell = |slot: usize, width: f32| {
                let key = row.keys[slot].as_deref();
                let duplicate = key.is_some_and(|k| duplicates.contains(&shortcuts::normalize(k)));
                h_flex()
                    .w(px(width))
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_1()
                            .rounded_sm()
                            .text_sm()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .when(duplicate, |d| d.bg(danger.opacity(0.35)))
                            .child(key.map(shortcuts::display).unwrap_or_default()),
                    )
                    .child(
                        Button::new(SharedString::from(format!("key-{i}-{slot}")))
                            .icon(Lucide::Pencil)
                            .small()
                            .ghost()
                            .tooltip(tr!("Change…"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.edit_key(id, slot, window, cx)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("clear-key-{i}-{slot}")))
                            .icon(Lucide::X)
                            .small()
                            .ghost()
                            .tooltip(tr!("Clear"))
                            .disabled(key.is_none())
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.set_key(id, slot, None, cx)),
                            ),
                    )
            };
            h_flex()
                .gap_2()
                .px_2()
                .py_0p5()
                .border_b_1()
                .border_color(border)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(crate::i18n::tr(row.shortcut.label)),
                )
                .child(cell(0, 240.))
                .child(cell(1, 200.))
        });
        v_flex()
            .gap_2()
            .child(Input::new(&self.shortcut_filter).small().cleanable(true))
            .child(header)
            .child(
                v_flex()
                    .id("shortcut-rows")
                    .h(px(380.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .children(empty)
                    .children(rows),
            )
            .child(
                h_flex().child(
                    Button::new("restore-shortcuts")
                        .label(tr!("Restore defaults"))
                        .small()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.confirm_restore_defaults(window, cx)
                        })),
                ),
            )
    }
}

fn to_color(c: gpui::Hsla) -> Color {
    let rgba = c.to_rgb();
    let channel = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    Color {
        r: channel(rgba.r),
        g: channel(rgba.g),
        b: channel(rgba.b),
        a: channel(rgba.a),
    }
}

impl Render for OptionsEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let danger = cx.theme().danger;
        let has_duplicates = !self.duplicates().is_empty();
        // The dialog's title, paddings and margins take the rest: the
        // buttons stay in view in a low window (#182).
        let height = (window.viewport_size().height - px(150.)).max(px(240.));
        let body = match self.tab {
            0 => self.render_general(cx).into_any_element(),
            1 => self.render_view(cx).into_any_element(),
            2 => self.render_file(cx).into_any_element(),
            _ => self.render_shortcuts(cx).into_any_element(),
        };
        v_flex()
            .id("options-editor")
            .max_h(height)
            .gap_3()
            .child(
                TabBar::new("options-tabs")
                    .underline()
                    .small()
                    .selected_index(self.tab)
                    .child(Tab::new().label(tr!("General")))
                    .child(Tab::new().label(tr!("View")))
                    .child(Tab::new().label(tr!("File")))
                    .child(Tab::new().label(tr!("Shortcuts")))
                    .on_click(cx.listener(|this, index: &usize, window, cx| {
                        this.tab = *index;
                        this.scroll.set_offset(gpui::point(px(0.), px(0.)));
                        // Shortcuts: type to filter right away.
                        if *index == 3 {
                            this.shortcut_filter.update(cx, |s, cx| s.focus(window, cx));
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(440.).min(height - px(100.)))
                    .child(
                        div()
                            .id("options-body")
                            .debug_selector(|| "options-body".into())
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(body),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
            .child(
                h_flex()
                    .gap_2()
                    .children(
                        self.error
                            .clone()
                            .map(|e| div().text_sm().text_color(danger).child(e)),
                    )
                    .debug_selector(|| "options-footer".into())
                    .child(div().flex_1())
                    .children(crate::dialogs::ordered(vec![
                        (
                            Role::Cancel,
                            Button::new("cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
                        ),
                        (
                            Role::Apply,
                            Button::new("apply")
                                .label(tr!("Apply"))
                                .small()
                                .disabled(has_duplicates)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply(window, cx);
                                })),
                        ),
                        (
                            Role::Ok,
                            Button::new("ok")
                                .label(tr!("OK"))
                                .small()
                                .primary()
                                .disabled(has_duplicates)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.ok(window, cx);
                                })),
                        ),
                    ])),
            )
    }
}

/// Opens the dialog (klogg: Tools > Options…); returns its editor (for
/// tests).
pub fn open(window: &mut Window, cx: &mut App) -> Entity<OptionsEditor> {
    let editor = cx.new(|cx| OptionsEditor::new(window, cx));
    window
        .subscribe(&editor, cx, |_, _: &Close, window, cx| {
            window.close_dialog(cx)
        })
        .detach();
    crate::dialogs::open_editor(
        tr!("Options"),
        860.,
        editor.clone(),
        |e, window, cx| e.update(cx, |e, cx| e.ok(window, cx)),
        window,
        cx,
    );
    editor
}

/// The colours used while a colour option is unset, as the log views
/// draw them (`Preferences::search_highlight` and the others).
struct DefaultColors {
    search: Hsla,
    quickfind: Hsla,
    mark: Hsla,
    selection: Hsla,
    background: Hsla,
    foreground: Hsla,
}

impl DefaultColors {
    fn of(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            search: theme
                .cyan
                .opacity(crate::preferences::SEARCH_HIGHLIGHT_OPACITY),
            quickfind: theme.yellow.opacity(crate::preferences::QUICKFIND_OPACITY),
            mark: theme.blue,
            selection: theme.selection,
            background: theme.background,
            foreground: theme.foreground,
        }
    }
}

/// The settings that don't apply because the one they depend on is off;
/// they are drawn disabled (issue #103).
#[derive(Debug, PartialEq, Eq)]
struct Off {
    /// The log levels, without a log file.
    log_levels: bool,
    /// Without confirmation, when archives aren't extracted.
    extract_without_confirmation: bool,
    /// The polling interval, without polling.
    poll_interval: bool,
}

fn off(o: &Options) -> Off {
    Off {
        log_levels: !o.general.log_file,
        extract_without_confirmation: !o.file.extract_archives,
        poll_interval: !o.file.poll,
    }
}

/// A section title in a tab.
fn heading(text: SharedString) -> gpui::Div {
    div()
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(text)
}

/// The name of a log level in the interface's language.
fn log_level_label(level: LogLevel) -> SharedString {
    match level {
        LogLevel::Error => tr!("Error"),
        LogLevel::Warning => tr!("Warning"),
        LogLevel::Info => tr!("Info"),
        LogLevel::Debug => tr!("Debug"),
        LogLevel::Trace => tr!("Trace"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crawler::Crawler;
    use gpui::{Focusable, TestAppContext, VisualTestContext};
    use kloggr_core::LogFile;
    use std::sync::Arc;

    fn setup(cx: &mut TestAppContext) -> (Entity<Crawler>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            Preferences::init(None, cx);
            crate::highlighters::Highlighters::init(None, cx);
        });
        // A name per call: tests run in parallel in one process.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("kloggr-options-{}-{n}.log", std::process::id()));
        std::fs::write(&path, "a\nb\nc\n").unwrap();
        let log = Arc::new(LogFile::open(&path).unwrap());
        std::fs::remove_file(&path).unwrap();
        let (crawler, cx) = cx.add_window_view(Crawler::new);
        crawler.update_in(cx, |c, window, cx| {
            c.set_log(Some(log), cx);
            let focus = c.main.focus_handle(cx);
            window.focus(&focus, cx);
        });
        cx.run_until_parked();
        (crawler, cx)
    }

    fn marks(crawler: &Entity<Crawler>, cx: &mut VisualTestContext) -> Vec<usize> {
        crawler.read_with(cx, |c, cx| c.filter().read(cx).marks().iter().collect())
    }

    /// Settings that depend on another are disabled while it is off (#103).
    #[test]
    fn dependent_settings_are_off() {
        let mut o = Options::default();
        o.general.log_file = false;
        o.file.extract_archives = true;
        o.file.poll = false;
        assert_eq!(
            off(&o),
            Off {
                log_levels: true,
                extract_without_confirmation: false,
                poll_interval: true
            }
        );
        o.general.log_file = true;
        o.file.extract_archives = false;
        o.file.poll = true;
        assert_eq!(
            off(&o),
            Off {
                log_levels: false,
                extract_without_confirmation: true,
                poll_interval: false
            }
        );
    }

    /// An unset colour shows its default in the swatch, without setting
    /// it; Default goes back to it (#104).
    #[gpui::test]
    fn default_colours_are_shown(cx: &mut TestAppContext) {
        let (_, cx) = setup(cx);
        let (editor, cx): (Entity<OptionsEditor>, &mut VisualTestContext) =
            cx.add_window_view(OptionsEditor::new);
        editor.update(cx, |e, cx| {
            let defaults = DefaultColors::of(cx);
            assert_eq!(e.options.search.highlight_color, None);
            assert_eq!(e.search_color.read(cx).value(), Some(defaults.search));
            assert_eq!(e.mark_color.read(cx).value(), Some(defaults.mark));
            assert_eq!(e.selection_color.read(cx).value(), Some(defaults.selection));
            assert_eq!(e.quickfind_color.read(cx).value(), Some(defaults.quickfind));
            assert_eq!(
                e.view_background.read(cx).value(),
                Some(defaults.background)
            );
            assert_eq!(
                e.view_foreground.read(cx).value(),
                Some(defaults.foreground)
            );
            assert_eq!(e.options.view.view_background, None);
        });
    }

    #[gpui::test]
    fn changed_shortcuts_apply_at_once(cx: &mut TestAppContext) {
        let (crawler, cx) = setup(cx);
        cx.simulate_keystrokes("down m");
        assert_eq!(marks(&crawler, cx), [0]);

        let editor = cx.update(|window, cx| cx.new(|cx| OptionsEditor::new(window, cx)));
        editor.update_in(cx, |e, window, cx| {
            e.set_key("logview.mark", 0, Some("x".into()), cx);
            assert!(e.apply(window, cx));
        });
        let options = cx.update(|_, cx| Preferences::get(cx).clone());
        assert_eq!(options.shortcuts["logview.mark"], ["x"]);
        // Focus is back on the view; `m` no longer marks, `x` does.
        crawler.update_in(cx, |c, window, cx| {
            let focus = c.main.focus_handle(cx);
            window.focus(&focus, cx);
        });
        cx.simulate_keystrokes("down m");
        assert_eq!(marks(&crawler, cx), [0]);
        cx.simulate_keystrokes("x");
        assert_eq!(marks(&crawler, cx), [0, 1]);

        // Back to the default: no override is kept.
        editor.update_in(cx, |e, window, cx| {
            e.restore_default_shortcuts(cx);
            assert!(e.apply(window, cx));
        });
        assert!(cx.update(|_, cx| Preferences::get(cx).shortcuts.is_empty()));
        cx.simulate_keystrokes("down m");
        assert_eq!(marks(&crawler, cx), [0, 1, 2]);
    }

    /// The Shortcuts tab filters on the action or the key, and a key can be
    /// cleared (#106).
    #[gpui::test]
    fn shortcuts_filter_and_clear(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            Preferences::init(None, cx);
        });
        let (editor, cx) = cx.add_window_view(OptionsEditor::new);
        let label = |e: &OptionsEditor, i: usize| crate::i18n::tr(e.shortcuts[i].shortcut.label);
        editor.update(cx, |e, _| {
            let all = e.shown_shortcuts("");
            assert_eq!(all.len(), e.shortcuts.len());
            // By the action's name, case ignored.
            let marks = e.shown_shortcuts("MARK");
            assert!(!marks.is_empty() && marks.len() < all.len());
            assert!(
                marks
                    .iter()
                    .all(|&i| label(e, i).to_lowercase().contains("mark")
                        || e.shortcuts[i].shortcut.id.contains("mark"))
            );
            // By the key as shown.
            let f10 = e.shown_shortcuts("f10");
            assert!(
                f10.iter()
                    .any(|&i| e.shortcuts[i].shortcut.id == "logview.toggle_follow"
                        || label(e, i).to_lowercase().contains("follow")),
                "{f10:?}"
            );
            assert!(e.shown_shortcuts("no such action or key").is_empty());
        });
        editor.update(cx, |e, cx| e.set_key("logview.mark", 0, None, cx));
        let keys = editor.read_with(cx, |e, _| {
            e.shortcuts
                .iter()
                .find(|r| r.shortcut.id == "logview.mark")
                .unwrap()
                .keys
                .clone()
        });
        assert_eq!(keys, [None, None]);
    }

    #[gpui::test]
    fn key_dialog_sets_a_slot(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            Preferences::init(None, cx);
        });
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let window = cx.add_window({
            let slot = slot.clone();
            move |window, cx| {
                let editor = cx.new(|cx| OptionsEditor::new(window, cx));
                *slot.borrow_mut() = Some(editor.clone());
                gpui_component::Root::new(editor, window, cx)
            }
        });
        let editor: Entity<OptionsEditor> = slot.borrow().clone().unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        editor.update_in(cx, |e, window, cx| {
            e.edit_key("logview.mark", 1, window, cx)
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-shift-m");
        // As the OK button does: the dialog closes in the same update.
        let capture = editor.read_with(cx, |e, _| e.capture.clone().unwrap());
        capture.update_in(cx, |c, window, cx| {
            cx.emit(key_capture::Done(c.key().map(str::to_owned)));
            window.close_dialog(cx);
        });
        drop(capture);
        cx.run_until_parked();
        let keys = editor.read_with(cx, |e, _| {
            e.shortcuts
                .iter()
                .find(|r| r.shortcut.id == "logview.mark")
                .unwrap()
                .keys
                .clone()
        });
        assert_eq!(
            keys,
            [Some("m".to_owned()), Some("ctrl-shift-m".to_owned())]
        );
    }

    #[gpui::test]
    fn invalid_fields_are_refused(cx: &mut TestAppContext) {
        let (_, cx) = setup(cx);
        let editor = cx.update(|window, cx| cx.new(|cx| OptionsEditor::new(window, cx)));
        editor.update_in(cx, |e, window, cx| {
            // A key used twice (klogg: shown in red, OK disabled).
            e.set_key("logview.mark", 1, Some("ctrl-d".into()), cx);
            assert_eq!(e.duplicates(), ["ctrl-d"]);
            assert!(!e.apply(window, cx));
            assert!(
                e.error
                    .as_ref()
                    .unwrap()
                    .contains(&crate::shortcuts::display("ctrl-d"))
            );
            e.set_key("logview.mark", 1, None, cx);
            // Clearing the primary key moves the secondary one up.
            e.set_key("qf.find_next", 0, None, cx);
            let row = e
                .shortcuts
                .iter()
                .find(|r| r.shortcut.id == "qf.find_next")
                .unwrap();
            assert_eq!(row.keys, [Some("secondary-g".to_owned()), None]);
            e.font_size
                .update(cx, |s, cx| s.set_value("900", window, cx));
            assert!(!e.apply(window, cx));
            e.font_size.update(cx, |s, cx| s.set_value("", window, cx));
            e.count_limit
                .update(cx, |s, cx| s.set_value("0", window, cx));
            assert!(!e.apply(window, cx));
            assert!(e.error.as_ref().unwrap().contains("Quick find count"));
            e.count_limit
                .update(cx, |s, cx| s.set_value("500", window, cx));
            e.context_after
                .update(cx, |s, cx| s.set_value("x", window, cx));
            assert!(!e.apply(window, cx));
            assert!(e.error.as_ref().unwrap().contains("Lines after"));
            e.context_after
                .update(cx, |s, cx| s.set_value("3", window, cx));
            // Whole records (#16): a bad pattern, a bad length; empty is
            // the default record start.
            e.record_start
                .update(cx, |s, cx| s.set_value("^(", window, cx));
            assert!(!e.apply(window, cx));
            assert!(e.error.as_ref().unwrap().contains("Record start"));
            e.record_start
                .update(cx, |s, cx| s.set_value("", window, cx));
            e.record_lines
                .update(cx, |s, cx| s.set_value("1", window, cx));
            assert!(!e.apply(window, cx));
            assert!(e.error.as_ref().unwrap().contains("Longest record"));
            e.record_lines
                .update(cx, |s, cx| s.set_value("50", window, cx));
            e.options_mut().search.match_case = false;
            e.options_mut().view.line_numbers_main = false;
            assert!(e.apply(window, cx));
        });
        let options = cx.update(|_, cx| Preferences::get(cx).clone());
        assert!(!options.search.match_case && !options.view.line_numbers_main);
        assert_eq!(options.search.quickfind_count_limit, 500);
        assert_eq!(options.search.record_lines, 50);
        assert_eq!(
            options.search.record_start,
            kloggr_core::search::records::DEFAULT_RECORD_START
        );
        assert_eq!(
            (options.search.context_before, options.search.context_after),
            (0, 3)
        );
        assert!(!options.new_file_context().match_case);
    }
}
