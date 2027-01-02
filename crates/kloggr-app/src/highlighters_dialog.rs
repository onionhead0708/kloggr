//! The highlighters dialog (klogg: `HighlightersDialog`, `HighlighterSetEdit`,
//! `HighlighterEdit`): edit highlighter sets, their highlighters and the
//! color label styles; import and export klogg `.conf` files.
//!
//! Edits go to a working copy of the global [`HighlighterSets`]; Apply and
//! OK install it (klogg: `resolveDialog`), Cancel drops it.
//!
//! Not in klogg: duplicating, copying and pasting sets and highlighters
//! (as [`Clip`] text, so they paste into another set, window or kloggr),
//! keys in the two lists, the built-in sets, importing from a URL, and the
//! file patterns that choose a set by file name.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use gpui::{
    App, AppContext, ClickEvent, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Hsla,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, PathPromptOptions, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, actions, div,
    prelude::FluentBuilder, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::DropdownMenu;
use gpui_component::tab::{Tab, TabBar};
use gpui_component::{ActiveTheme, Disableable, Sizable, WindowExt, h_flex, v_flex};
use kloggr_core::download;
use kloggr_core::highlight::{
    COLOR_LABELS, COLOR_LINES, Clip, Color, Highlighter, HighlighterSet, HighlighterSets,
    builtin_sets, import_text, klogg_conf,
};

use crate::dialogs::Role;
use crate::highlighters::{Highlighters, hsla};
use crate::icons::Lucide;
use crate::{msg, tr};

/// klogg: `DEFAULT_NAME`, `DEFAULT_PATTERN`.
const NEW_SET_NAME: &str = msg!("New Highlighter set");
/// The background of a new highlighter: a visible light yellow (klogg:
/// black on white, which changes nothing visibly; issue #107).
const NEW_BACKGROUND: &str = "#fff3a0";

actions!(
    highlighters_dialog,
    [
        ListAdd,
        ListRemove,
        ListDuplicate,
        ListMoveUp,
        ListMoveDown,
        ListCopy,
        ListPaste,
        ListPrevious,
        ListNext,
        ListToggle
    ]
);

/// The key context of the sets and highlighters lists.
pub const LIST_CONTEXT: &str = "HighlighterList";

/// Keys of the two lists (owner's choice, issue #38). They are bound in the
/// lists only, so the text fields keep Ctrl+C and Ctrl+V.
pub fn key_bindings() -> Vec<KeyBinding> {
    let c = Some(LIST_CONTEXT);
    vec![
        KeyBinding::new("insert", ListAdd, c),
        KeyBinding::new("delete", ListRemove, c),
        KeyBinding::new("secondary-d", ListDuplicate, c),
        KeyBinding::new("alt-up", ListMoveUp, c),
        KeyBinding::new("alt-down", ListMoveDown, c),
        KeyBinding::new("secondary-c", ListCopy, c),
        KeyBinding::new("secondary-v", ListPaste, c),
        KeyBinding::new("up", ListPrevious, c),
        KeyBinding::new("down", ListNext, c),
        KeyBinding::new("space", ListToggle, c),
    ]
}

/// One of the dialog's two lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum List {
    Sets,
    Highlighters,
}

/// What a list key or button does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Add,
    Remove,
    Duplicate,
    Up,
    Down,
    Copy,
    Paste,
    Previous,
    Next,
    /// Space: turns the selected set on or off (#39).
    Toggle,
}

/// Emitted when the dialog should close.
pub struct Close;

impl EventEmitter<Close> for HighlightersEditor {}

/// One color picker bound to an optional colour.
struct ColorField {
    state: Entity<ColorPickerState>,
}

impl ColorField {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            state: cx.new(|cx| ColorPickerState::new(window, cx)),
        }
    }

    fn set(&self, color: Option<Color>, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |s, cx| match color {
            Some(c) => s.set_value(hsla(c), window, cx),
            None => s.clear_value(window, cx),
        });
    }
}

/// Which part of the edited data a field belongs to.
#[derive(Clone, Copy)]
enum Target {
    HighlighterFore,
    HighlighterBack,
    LabelFore(usize),
    LabelBack(usize),
    LineFore(usize),
    LineBack(usize),
}

pub struct HighlightersEditor {
    sets: HighlighterSets,
    tab: usize,
    set: Option<usize>,
    highlighter: Option<usize>,
    set_name: Entity<InputState>,
    /// The set's file patterns, separated by `;`.
    files: Entity<InputState>,
    sets_focus: FocusHandle,
    highlighters_focus: FocusHandle,
    /// The URL field of Import from URL, while it is shown.
    url: Option<Entity<InputState>>,
    downloading: bool,
    _download: Option<Task<()>>,
    _url_subscription: Option<Subscription>,
    pattern: Entity<InputState>,
    variance: Entity<InputState>,
    fore: ColorField,
    back: ColorField,
    label_names: Vec<Entity<InputState>>,
    label_colors: Vec<(ColorField, ColorField)>,
    /// Color Lines (#42).
    line_names: Vec<Entity<InputState>>,
    line_colors: Vec<(ColorField, ColorField)>,
    /// Why the selected pattern doesn't compile.
    pattern_error: Option<String>,
    /// Result of the last import or export.
    message: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl HighlightersEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sets = cx
            .try_global::<Highlighters>()
            .map(|h| h.sets.clone())
            .unwrap_or_default();
        let input =
            |window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| InputState::new(window, cx));
        let set_name = input(window, cx);
        let files = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr!("e.g. **/nginx/*.log; /var/log/syslog*"))
        });
        let pattern = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr!("Text or regular expression to colour"))
        });
        let variance = input(window, cx);
        let fore = ColorField::new(window, cx);
        let back = ColorField::new(window, cx);
        let label_names: Vec<_> = (0..COLOR_LABELS).map(|_| input(window, cx)).collect();
        let label_colors: Vec<_> = (0..COLOR_LABELS)
            .map(|_| (ColorField::new(window, cx), ColorField::new(window, cx)))
            .collect();
        let line_names: Vec<_> = (0..COLOR_LINES).map(|_| input(window, cx)).collect();
        let line_colors: Vec<_> = (0..COLOR_LINES)
            .map(|_| (ColorField::new(window, cx), ColorField::new(window, cx)))
            .collect();

        let mut subs = vec![
            cx.subscribe(&set_name, |this, input, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    let name = input.read(cx).value().to_string();
                    if let Some(set) = this.current_set_mut() {
                        set.name = name;
                    }
                    cx.notify();
                }
            }),
            cx.subscribe(&files, |this, input, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    let patterns = split_patterns(&input.read(cx).value());
                    if let Some(set) = this.current_set_mut() {
                        set.file_patterns = patterns;
                    }
                    cx.notify();
                }
            }),
            cx.subscribe(&pattern, |this, input, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    this.edit_highlighter(|h| h.pattern = text, cx);
                }
            }),
            cx.subscribe(&variance, |this, input, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change)
                    && let Ok(v) = input.read(cx).value().trim().parse::<u32>()
                {
                    this.edit_highlighter(|h| h.color_variance = v.min(100), cx);
                }
            }),
        ];
        let mut watch_color =
            |state: &Entity<ColorPickerState>, target: Target, cx: &mut Context<Self>| {
                subs.push(
                    cx.subscribe(state, move |this, _, e: &ColorPickerEvent, cx| {
                        let ColorPickerEvent::Change(value) = e;
                        this.set_color(target, value.map(to_color), cx);
                    }),
                );
            };
        watch_color(&fore.state, Target::HighlighterFore, cx);
        watch_color(&back.state, Target::HighlighterBack, cx);
        for (i, (f, b)) in label_colors.iter().enumerate() {
            watch_color(&f.state, Target::LabelFore(i), cx);
            watch_color(&b.state, Target::LabelBack(i), cx);
        }
        for (i, (f, b)) in line_colors.iter().enumerate() {
            watch_color(&f.state, Target::LineFore(i), cx);
            watch_color(&b.state, Target::LineBack(i), cx);
        }
        for (i, name) in line_names.iter().enumerate() {
            subs.push(cx.subscribe(name, move |this, input, e: &InputEvent, cx| {
                let text = input.read(cx).value().to_string();
                if matches!(e, InputEvent::Change) && !text.is_empty() {
                    this.sets.color_lines[i].name = text;
                }
            }));
        }
        for (i, name) in label_names.iter().enumerate() {
            subs.push(cx.subscribe(name, move |this, input, e: &InputEvent, cx| {
                // klogg ignores an empty name.
                let text = input.read(cx).value().to_string();
                if matches!(e, InputEvent::Change) && !text.is_empty() {
                    this.sets.color_labels[i].name = text;
                }
            }));
        }

        let mut this = Self {
            set: (!sets.sets.is_empty()).then_some(0),
            sets,
            tab: 0,
            highlighter: None,
            set_name,
            files,
            sets_focus: cx.focus_handle(),
            highlighters_focus: cx.focus_handle(),
            url: None,
            downloading: false,
            _download: None,
            _url_subscription: None,
            pattern,
            variance,
            fore,
            back,
            label_names,
            label_colors,
            line_names,
            line_colors,
            pattern_error: None,
            message: None,
            _subscriptions: subs,
        };
        this.highlighter = this
            .current_set()
            .and_then(|s| (!s.highlighters.is_empty()).then_some(0));
        this.load_set(window, cx);
        this.load_labels(window, cx);
        this
    }

    /// The edited copy.
    #[cfg(test)]
    pub fn sets(&self) -> &HighlighterSets {
        &self.sets
    }

    fn current_set(&self) -> Option<&HighlighterSet> {
        self.sets.sets.get(self.set?)
    }

    fn current_set_mut(&mut self) -> Option<&mut HighlighterSet> {
        self.sets.sets.get_mut(self.set?)
    }

    fn current_highlighter(&self) -> Option<&Highlighter> {
        self.current_set()?.highlighters.get(self.highlighter?)
    }

    fn edit_highlighter(&mut self, f: impl FnOnce(&mut Highlighter), cx: &mut Context<Self>) {
        let index = self.highlighter;
        if let Some(h) = self
            .current_set_mut()
            .and_then(|s| s.highlighters.get_mut(index?))
        {
            f(h);
        }
        self.check_pattern();
        cx.notify();
    }

    fn check_pattern(&mut self) {
        self.pattern_error = self
            .current_highlighter()
            .and_then(|h| h.compile().err())
            .map(|e| e.to_string());
    }

    fn set_color(&mut self, target: Target, color: Option<Color>, cx: &mut Context<Self>) {
        match target {
            Target::HighlighterFore => self.edit_highlighter(|h| h.fore_color = color, cx),
            Target::HighlighterBack => self.edit_highlighter(|h| h.back_color = color, cx),
            Target::LabelFore(i) => self.sets.color_labels[i].fore_color = color,
            Target::LabelBack(i) => self.sets.color_labels[i].back_color = color,
            Target::LineFore(i) => self.sets.color_lines[i].fore_color = color,
            Target::LineBack(i) => self.sets.color_lines[i].back_color = color,
        }
        cx.notify();
    }

    /// Fills the set fields from the selected set, then its highlighter.
    fn load_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .current_set()
            .map(|s| s.name.clone())
            .unwrap_or_default();
        self.set_name
            .update(cx, |s, cx| s.set_value(name, window, cx));
        let files = self
            .current_set()
            .map(|s| s.file_patterns.join("; "))
            .unwrap_or_default();
        self.files
            .update(cx, |s, cx| s.set_value(files, window, cx));
        self.load_highlighter(window, cx);
    }

    fn load_highlighter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let h = self.current_highlighter().cloned().unwrap_or_default();
        self.pattern
            .update(cx, |s, cx| s.set_value(h.pattern.clone(), window, cx));
        self.variance.update(cx, |s, cx| {
            s.set_value(h.color_variance.to_string(), window, cx)
        });
        self.fore.set(h.fore_color, window, cx);
        self.back.set(h.back_color, window, cx);
        self.check_pattern();
        cx.notify();
    }

    fn load_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (i, label) in self.sets.color_labels.iter().enumerate() {
            let name = label.name.clone();
            self.label_names[i].update(cx, |s, cx| s.set_value(name, window, cx));
            self.label_colors[i].0.set(label.fore_color, window, cx);
            self.label_colors[i].1.set(label.back_color, window, cx);
        }
        for (i, line) in self.sets.color_lines.iter().enumerate() {
            let name = line.name.clone();
            self.line_names[i].update(cx, |s, cx| s.set_value(name, window, cx));
            self.line_colors[i].0.set(line.fore_color, window, cx);
            self.line_colors[i].1.set(line.back_color, window, cx);
        }
    }

    fn select_set(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.set = Some(index);
        self.highlighter = self
            .current_set()
            .and_then(|s| (!s.highlighters.is_empty()).then_some(0));
        self.load_set(window, cx);
    }

    fn select_highlighter(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.highlighter = Some(index);
        self.load_highlighter(window, cx);
    }

    pub fn add_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sets.sets.push(HighlighterSet::new(
            crate::i18n::tr(NEW_SET_NAME).to_string(),
        ));
        self.select_set(self.sets.sets.len() - 1, window, cx);
    }

    fn remove_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.set else { return };
        let removed = self.sets.sets.remove(i);
        self.sets.deactivate(&removed.id);
        self.set = (!self.sets.sets.is_empty()).then(|| i.min(self.sets.sets.len() - 1));
        match self.set {
            Some(i) => self.select_set(i, window, cx),
            None => {
                self.highlighter = None;
                self.load_set(window, cx);
            }
        }
    }

    fn move_set(&mut self, up: bool, cx: &mut Context<Self>) {
        if let Some(to) = move_item(&mut self.sets.sets, self.set, up) {
            self.set = Some(to);
            cx.notify();
        }
    }

    pub fn add_highlighter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(set) = self.current_set_mut() else {
            return;
        };
        // An empty pattern (it matches nothing until typed) in a visible
        // colour, with the cursor in the pattern.
        set.highlighters.push(new_highlighter());
        let last = set.highlighters.len() - 1;
        self.select_highlighter(last, window, cx);
        self.pattern.update(cx, |s, cx| s.focus(window, cx));
    }

    fn remove_highlighter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.highlighter;
        let Some(set) = self.current_set_mut() else {
            return;
        };
        let Some(i) = index.filter(|&i| i < set.highlighters.len()) else {
            return;
        };
        set.highlighters.remove(i);
        let len = set.highlighters.len();
        self.highlighter = (len > 0).then(|| i.min(len - 1));
        self.load_highlighter(window, cx);
    }

    fn move_highlighter(&mut self, up: bool, cx: &mut Context<Self>) {
        let index = self.highlighter;
        if let Some(set) = self.current_set_mut()
            && let Some(to) = move_item(&mut set.highlighters, index, up)
        {
            self.highlighter = Some(to);
            cx.notify();
        }
    }

    /// A list key or button (issue #38).
    pub fn list_op(&mut self, list: List, op: Op, window: &mut Window, cx: &mut Context<Self>) {
        match (list, op) {
            (List::Sets, Op::Add) => self.add_set(window, cx),
            (List::Sets, Op::Remove) => self.remove_set(window, cx),
            (List::Sets, Op::Up) => self.move_set(true, cx),
            (List::Sets, Op::Down) => self.move_set(false, cx),
            (List::Highlighters, Op::Add) => self.add_highlighter(window, cx),
            (List::Highlighters, Op::Remove) => self.remove_highlighter(window, cx),
            (List::Highlighters, Op::Up) => self.move_highlighter(true, cx),
            (List::Highlighters, Op::Down) => self.move_highlighter(false, cx),
            (list, Op::Duplicate) => self.duplicate(list, window, cx),
            (list, Op::Copy) => self.copy(list, cx),
            (list, Op::Paste) => {
                let text = cx.read_from_clipboard().and_then(|c| c.text());
                self.paste(list, text.as_deref().unwrap_or_default(), window, cx)
            }
            (list, Op::Previous) => self.select_step(list, false, window, cx),
            (list, Op::Next) => self.select_step(list, true, window, cx),
            (List::Sets, Op::Toggle) => {
                if let Some(id) = self.current_set().map(|s| s.id.clone()) {
                    self.toggle_active(&id, cx);
                }
            }
            (List::Highlighters, Op::Toggle) => {}
        }
    }

    /// Turns a set on or off for every file (klogg: the set's check box in
    /// the Highlighters menu).
    fn toggle_active(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.sets.is_active(id) {
            self.sets.deactivate(id);
        } else {
            self.sets.activate(id);
        }
        cx.notify();
    }

    fn select_step(&mut self, list: List, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (current, len) = match list {
            List::Sets => (self.set, self.sets.sets.len()),
            List::Highlighters => (
                self.highlighter,
                self.current_set().map_or(0, |s| s.highlighters.len()),
            ),
        };
        if len == 0 {
            return;
        }
        let next = match (current, down) {
            (None, _) => 0,
            (Some(i), true) => (i + 1).min(len - 1),
            (Some(i), false) => i.saturating_sub(1),
        };
        match list {
            List::Sets => self.select_set(next, window, cx),
            List::Highlighters => self.select_highlighter(next, window, cx),
        }
    }

    /// A copy of the selected set or highlighter, after it.
    pub fn duplicate(&mut self, list: List, window: &mut Window, cx: &mut Context<Self>) {
        match list {
            List::Sets => {
                let Some(i) = self.set else { return };
                let mut copy = self.sets.sets[i].clone();
                copy.id = kloggr_core::highlight::new_id();
                copy.name = tr!("{name} (copy)", name = copy.name).to_string();
                self.sets.sets.insert(i + 1, copy);
                self.select_set(i + 1, window, cx);
            }
            List::Highlighters => {
                let index = self.highlighter;
                let Some(set) = self.current_set_mut() else {
                    return;
                };
                let Some(i) = index.filter(|&i| i < set.highlighters.len()) else {
                    return;
                };
                let copy = set.highlighters[i].clone();
                set.highlighters.insert(i + 1, copy);
                self.select_highlighter(i + 1, window, cx);
            }
        }
    }

    /// The selected set or highlighter as [`Clip`] text, for the clipboard.
    pub fn copied(&self, list: List) -> Option<String> {
        let clip = match list {
            List::Sets => Clip::sets(vec![self.current_set()?.clone()]),
            List::Highlighters => Clip::highlighters(vec![self.current_highlighter()?.clone()]),
        };
        Some(clip.to_text())
    }

    fn copy(&mut self, list: List, cx: &mut Context<Self>) {
        if let Some(text) = self.copied(list) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.message = Some(tr!("Copied to the clipboard").to_string());
            cx.notify();
        }
    }

    /// Pastes `text` (from the clipboard) after the selection: sets into
    /// the sets list, highlighters (also those of copied sets) into the
    /// selected set.
    pub fn paste(&mut self, list: List, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let clip = Clip::from_text(text);
        match (list, clip) {
            (List::Sets, Some(clip)) if !clip.sets.is_empty() => {
                let at = self.set.map_or(self.sets.sets.len(), |i| i + 1);
                let count = clip.sets.len();
                self.sets.sets.splice(at..at, clip.sets);
                self.select_set(at + count - 1, window, cx);
            }
            (List::Highlighters, Some(clip)) if self.set.is_some() => {
                let index = self.highlighter;
                let highlighters = clip.all_highlighters();
                let Some(set) = self.current_set_mut() else {
                    return;
                };
                let at = index.map_or(set.highlighters.len(), |i| i + 1);
                let count = highlighters.len();
                set.highlighters.splice(at..at, highlighters);
                self.select_highlighter(at + count - 1, window, cx);
            }
            _ => {
                self.message = Some(
                    match list {
                        List::Sets => tr!("The clipboard has no highlighter set to paste"),
                        List::Highlighters => tr!("The clipboard has no highlighters to paste"),
                    }
                    .to_string(),
                );
                cx.notify();
            }
        }
    }

    /// Adds a copy of the built-in set `index` (issue #32).
    pub fn add_builtin(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(set) = builtin_sets().into_iter().nth(index) {
            let name = set.name.clone();
            self.sets.sets.push(set);
            self.select_set(self.sets.sets.len() - 1, window, cx);
            self.message = Some(tr!("Added the built-in set {name}", name = name).to_string());
        }
    }

    /// Shows the URL field of Import from URL.
    fn ask_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://example.com/highlighters.toml")
        });
        input.update(cx, |s, cx| s.focus(window, cx));
        self._url_subscription =
            Some(
                cx.subscribe_in(&input, window, |this, input, e: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = e {
                        let url = input.read(cx).value().to_string();
                        this.import_url(url, window, cx);
                    }
                }),
            );
        self.url = Some(input);
        cx.notify();
    }

    /// Downloads `url` on a worker thread and imports the sets it holds,
    /// in any format [`import_text`] reads (issue #32).
    pub fn import_url(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        if download::parse_url(&url).is_none() {
            self.message =
                Some(tr!("{url} is not an http or https URL", url = url.trim()).to_string());
            cx.notify();
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        let dir = std::env::temp_dir().join(format!("kloggr-{}-highlighters", std::process::id()));
        let thread_url = url.clone();
        crate::background::spawn_blocking(
            "kloggr-highlighters-download",
            move || {
                let cancel = AtomicBool::new(false);
                let result = download::download(&thread_url, &dir, &cancel, |_, _| {})
                    .map_err(|e| e.to_string())
                    .and_then(|path| {
                        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string());
                        std::fs::remove_file(&path).ok();
                        text
                    });
                tx.send_blocking(result).ok();
            },
            cx,
        );
        self.downloading = true;
        self.message = Some(tr!("Downloading {url}…", url = url).to_string());
        cx.notify();
        self._download = Some(cx.spawn_in(window, async move |this, cx| {
            let Ok(result) = rx.recv().await else { return };
            this.update_in(cx, |this, window, cx| {
                this.downloading = false;
                match result {
                    Ok(text) => {
                        this.import_sets(import_text(&text), window, cx);
                        this.url = None;
                    }
                    Err(e) => {
                        this.message = Some(
                            tr!("Cannot download {url}: {error}", url = url, error = e).to_string(),
                        )
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Adds the new sets among `sets` (as Import… does) and says how many.
    fn import_sets(
        &mut self,
        sets: Vec<HighlighterSet>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let added = self.sets.merge_sets(sets);
        self.message = Some(tr!("Imported {count} highlighter set(s)", count = added).to_string());
        if added > 0 {
            self.select_set(self.sets.sets.len() - 1, window, cx);
        }
        cx.notify();
    }

    /// Installs the edited sets (klogg: Apply).
    /// OK, or Enter (#182).
    pub fn ok(&mut self, cx: &mut Context<Self>) -> bool {
        self.apply(cx);
        cx.emit(Close);
        false
    }

    pub fn apply(&mut self, cx: &mut Context<Self>) {
        let sets = self.sets.clone();
        Highlighters::update(cx, |s| *s = sets);
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr!("Import")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| this.import_files(&paths, window, cx))
                .ok();
        })
        .detach();
    }

    /// Adds the new sets of klogg `.conf` files (klogg:
    /// `importHighlighters`).
    pub fn import_files(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let mut added = 0;
        let mut errors = Vec::new();
        for path in paths {
            match std::fs::read_to_string(path) {
                Ok(text) => added += self.sets.merge_sets(import_text(&text)),
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
        self.message = Some(if errors.is_empty() {
            tr!("Imported {count} highlighter set(s)", count = added).to_string()
        } else {
            errors.join("; ")
        });
        if self.set.is_none() && !self.sets.sets.is_empty() {
            self.select_set(0, window, cx);
        }
        cx.notify();
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&dir, Some("highlighters.conf"));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            this.update(cx, |this, cx| this.export_to(path, cx)).ok();
        })
        .detach();
    }

    /// Writes the edited sets as a klogg `.conf` file (klogg adds the
    /// extension if missing).
    pub fn export_to(&mut self, mut path: PathBuf, cx: &mut Context<Self>) {
        if path.extension().is_none_or(|e| e != "conf") {
            path.as_mut_os_string().push(".conf");
        }
        self.message = Some(
            match std::fs::write(&path, klogg_conf::export(&self.sets)) {
                Ok(()) => tr!("Exported to {file}", file = path.display()).to_string(),
                Err(e) => format!("{}: {e}", path.display()),
            },
        );
        cx.notify();
    }
}

/// Moves `items[index]` up or down one place; returns its new index.
fn move_item<T>(items: &mut [T], index: Option<usize>, up: bool) -> Option<usize> {
    let i = index?;
    let to = if up { i.checked_sub(1)? } else { i + 1 };
    if to >= items.len() || i >= items.len() {
        return None;
    }
    items.swap(i, to);
    Some(to)
}

fn to_color(c: Hsla) -> Color {
    let rgba = c.to_rgb();
    let channel = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    Color {
        r: channel(rgba.r),
        g: channel(rgba.g),
        b: channel(rgba.b),
        a: channel(rgba.a),
    }
}

/// A label's name in its colours, as a labelled line shows it; bordered so
/// that a background close to the dialog's still shows its extent.
fn label_sample(name: String, fg: Option<Hsla>, bg: Option<Hsla>, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    div()
        .px_1()
        .text_sm()
        .rounded_sm()
        .border_1()
        .border_color(theme.border)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(fg.unwrap_or(theme.foreground))
        .when_some(bg, |d, bg| d.bg(bg))
        .child(if name.is_empty() {
            tr!("Sample").to_string()
        } else {
            name
        })
}

/// A selectable row of a list.
/// A new highlighter (issue #107): no pattern yet, the text's own colour on
/// a light yellow.
fn new_highlighter() -> Highlighter {
    Highlighter {
        fore_color: None,
        back_color: Color::parse(NEW_BACKGROUND),
        ..Highlighter::default()
    }
}

fn list_row(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    swatch: Option<(Option<Hsla>, Option<Hsla>)>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let (fg, bg) = swatch.unwrap_or((None, None));
    div()
        .id(id.into())
        .px_2()
        .py_0p5()
        .rounded_sm()
        .cursor_pointer()
        .text_sm()
        .border_1()
        .when(selected, |d| d.bg(theme.accent).border_color(theme.primary))
        .when(!selected, |d| {
            d.border_color(gpui::transparent_black())
                .hover(|d| d.bg(theme.muted))
        })
        .child(
            div()
                .px_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .when_some(bg, |d, bg| d.bg(bg))
                .when_some(fg, |d, fg| d.text_color(fg))
                .child(label.into()),
        )
}

fn list_buttons(
    prefix: &'static str,
    can_edit: bool,
    can_up: bool,
    can_down: bool,
    on: impl Fn(&'static str, &ClickEvent, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let button = |name: &'static str, icon: Lucide, enabled: bool, tooltip: SharedString| {
        let on = on.clone();
        Button::new(SharedString::from(format!("{prefix}-{name}")))
            .icon(icon)
            .small()
            .outline()
            .tooltip(tooltip)
            .disabled(!enabled)
            .on_click(move |e, window, cx| on(name, e, window, cx))
    };
    let key = crate::shortcuts::display;
    h_flex()
        .gap_1()
        .child(button(
            "add",
            Lucide::Plus,
            true,
            tr!("Add ({key})", key = key("insert")),
        ))
        .child(button(
            "remove",
            Lucide::Trash,
            can_edit,
            tr!("Remove ({key})", key = key("delete")),
        ))
        .child(button(
            "up",
            Lucide::ArrowUp,
            can_up,
            tr!("Move up ({key})", key = key("alt-up")),
        ))
        .child(button(
            "down",
            Lucide::ArrowDown,
            can_down,
            tr!("Move down ({key})", key = key("alt-down")),
        ))
        .child(button(
            "duplicate",
            Lucide::CopyPlus,
            can_edit,
            tr!("Duplicate ({key})", key = key("secondary-d")),
        ))
        .child(button(
            "copy",
            Lucide::Copy,
            can_edit,
            tr!("Copy ({key})", key = key("secondary-c")),
        ))
        .child(button(
            "paste",
            Lucide::ClipboardPaste,
            true,
            tr!("Paste ({key})", key = key("secondary-v")),
        ))
}

/// The list's button names as operations.
fn button_op(name: &str) -> Op {
    match name {
        "add" => Op::Add,
        "remove" => Op::Remove,
        "up" => Op::Up,
        "down" => Op::Down,
        "duplicate" => Op::Duplicate,
        "copy" => Op::Copy,
        _ => Op::Paste,
    }
}

/// `;`-separated patterns, trimmed, without blanks.
fn split_patterns(text: &str) -> Vec<String> {
    text.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

/// What an empty list shows instead of a blank box.
pub fn empty_hint(text: SharedString, cx: &App) -> gpui::Div {
    div()
        .debug_selector(|| "empty-hint".into())
        .p_2()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl HighlightersEditor {
    /// Makes `list` focusable, with the list keys (issue #38).
    fn list_keys(
        &self,
        list: List,
        el: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let focus = match list {
            List::Sets => &self.sets_focus,
            List::Highlighters => &self.highlighters_focus,
        };
        let ring = cx.theme().ring;
        macro_rules! on {
            ($el:expr, $action:ty, $op:expr) => {
                $el.on_action(cx.listener(move |this, _: &$action, window, cx| {
                    this.list_op(list, $op, window, cx)
                }))
            };
        }
        let el = el
            .track_focus(focus)
            .key_context(LIST_CONTEXT)
            .focus(|s| s.border_color(ring));
        let el = on!(el, ListAdd, Op::Add);
        let el = on!(el, ListRemove, Op::Remove);
        let el = on!(el, ListDuplicate, Op::Duplicate);
        let el = on!(el, ListMoveUp, Op::Up);
        let el = on!(el, ListMoveDown, Op::Down);
        let el = on!(el, ListCopy, Op::Copy);
        let el = on!(el, ListPaste, Op::Paste);
        let el = on!(el, ListPrevious, Op::Previous);
        let el = on!(el, ListNext, Op::Next);
        on!(el, ListToggle, Op::Toggle)
    }

    fn render_sets(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let rows: Vec<_> = self
            .sets
            .sets
            .iter()
            .enumerate()
            .map(|(i, set)| {
                let id = set.id.clone();
                // On for every file (#39); Space toggles the selected set.
                let active = Checkbox::new(("set-active", i))
                    .checked(self.sets.is_active(&set.id))
                    .tooltip(tr!("Colour every file (Space)"))
                    .on_click(cx.listener(move |this, _: &bool, _, cx| {
                        this.toggle_active(&id, cx);
                    }));
                h_flex().gap_1().child(active).child(
                    list_row(("set", i), set.name.clone(), self.set == Some(i), None, cx)
                        .flex_1()
                        .min_w_0()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            window.focus(&this.sets_focus, cx);
                            this.select_set(i, window, cx)
                        })),
                )
            })
            .collect();
        let n = self.sets.sets.len();
        let entity = cx.entity();
        v_flex()
            .w(px(200.))
            .gap_1()
            .child(div().text_sm().child(tr!("Highlighter sets")))
            .child(
                self.list_keys(List::Sets, v_flex().id("sets"), cx)
                    .h(px(360.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .p_1()
                    .when(n == 0, |list| {
                        list.child(empty_hint(tr!("No highlighter sets yet: click +"), cx))
                    })
                    .children(rows),
            )
            .child(list_buttons(
                "set",
                self.set.is_some(),
                self.set.is_some_and(|i| i > 0),
                self.set.is_some_and(|i| i + 1 < n),
                move |name, _, window, cx| {
                    entity.update(cx, |this, cx| {
                        this.list_op(List::Sets, button_op(name), window, cx)
                    })
                },
            ))
    }

    fn render_set(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, danger, muted) = (theme.border, theme.danger, theme.muted_foreground);
        let Some(set) = self.current_set() else {
            return v_flex().flex_1().child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child(tr!("No highlighter set")),
            );
        };
        let rows: Vec<_> = set
            .highlighters
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let label = if h.pattern.is_empty() {
                    tr!("(empty)").to_string()
                } else {
                    h.pattern.clone()
                };
                let swatch = (h.fore_color.map(hsla), h.back_color.map(hsla));
                list_row(
                    ("hl", i),
                    label,
                    self.highlighter == Some(i),
                    Some(swatch),
                    cx,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.focus(&this.highlighters_focus, cx);
                    this.select_highlighter(i, window, cx)
                }))
            })
            .collect();
        let n = set.highlighters.len();
        let entity = cx.entity();
        let h = self.current_highlighter().cloned();
        let check = |id: &'static str,
                     label: SharedString,
                     value: bool,
                     enabled: bool,
                     f: fn(&mut Highlighter, bool),
                     cx: &mut Context<Self>| {
            Checkbox::new(id)
                .label(label)
                .checked(value)
                .disabled(!enabled)
                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                    let checked = *checked;
                    this.edit_highlighter(|h| f(h, checked), cx)
                }))
        };
        let editor = h.map(|h| {
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().w(px(90.)).text_sm().child(tr!("Pattern")))
                        // Marked while the pattern doesn't compile.
                        .child(
                            div()
                                .flex_1()
                                .rounded_md()
                                .border_1()
                                .border_color(if self.pattern_error.is_some() {
                                    danger
                                } else {
                                    gpui::transparent_black()
                                })
                                .debug_selector(|| "pattern-field".into())
                                .child(Input::new(&self.pattern).small()),
                        ),
                )
                .children(self.pattern_error.clone().map(|e| {
                    div()
                        .text_xs()
                        .text_color(danger)
                        .child(e.lines().last().unwrap_or_default().to_owned())
                }))
                .child(
                    h_flex()
                        .gap_4()
                        .child(check(
                            "ignore-case",
                            tr!("Ignore case"),
                            h.ignore_case,
                            true,
                            |h, v| h.ignore_case = v,
                            cx,
                        ))
                        .child(check(
                            "use-regex",
                            tr!("Regular expression"),
                            h.use_regex,
                            true,
                            |h, v| h.use_regex = v,
                            cx,
                        ))
                        .child(check(
                            "match-only",
                            tr!("Highlight only match"),
                            h.match_only,
                            true,
                            |h, v| h.match_only = v,
                            cx,
                        )),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(check(
                            "variate",
                            tr!("Variate colors"),
                            h.variate_colors,
                            h.match_only,
                            |h, v| h.variate_colors = v,
                            cx,
                        ))
                        .child(div().text_sm().text_color(muted).child(tr!("by ±")))
                        .child(div().w(px(56.)).child(Input::new(&self.variance).xsmall()))
                        .child(div().text_sm().text_color(muted).child("%"))
                        .child(div().w(px(8.)))
                        .child(check(
                            "capture-groups",
                            tr!("Capture groups only"),
                            h.capture_groups,
                            h.match_only && h.use_regex,
                            |h, v| h.capture_groups = v,
                            cx,
                        )),
                )
                .child(
                    h_flex()
                        .gap_4()
                        .child(
                            h_flex()
                                .gap_2()
                                .child(div().text_sm().child(tr!("Foreground")))
                                .child(ColorPicker::new(&self.fore.state).small()),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .child(div().text_sm().child(tr!("Background")))
                                .child(ColorPicker::new(&self.back.state).small()),
                        ),
                )
        });
        v_flex()
            .flex_1()
            // Long hints wrap instead of widening the dialog.
            .min_w_0()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(90.)).text_sm().child(tr!("Name")))
                    .child(div().flex_1().child(Input::new(&self.set_name).small())),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(90.)).text_sm().child(tr!("Files")))
                    .child(div().flex_1().child(Input::new(&self.files).small())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(tr!(
                        "Files whose full path matches a pattern get this set even when it is off. Separate patterns with ;. * stays within a folder, ** crosses folders."
                    )),
            )
            .child(
                div()
                    .text_sm()
                    .child(tr!("Highlighters (the first match wins)")),
            )
            .child(
                self.list_keys(List::Highlighters, v_flex().id("highlighters"), cx)
                    .h(px(140.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .p_1()
                    .when(n == 0, |list| {
                        list.child(empty_hint(tr!("No highlighters yet: click +"), cx))
                    })
                    .children(rows),
            )
            .child(list_buttons(
                "hl",
                self.highlighter.is_some(),
                self.highlighter.is_some_and(|i| i > 0),
                self.highlighter.is_some_and(|i| i + 1 < n),
                move |name, _, window, cx| {
                    entity.update(cx, |this, cx| {
                        this.list_op(List::Highlighters, button_op(name), window, cx)
                    })
                },
            ))
            .children(editor)
    }

    fn render_labels(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let header = h_flex()
            .gap_3()
            .text_sm()
            .text_color(muted)
            .child(div().w(px(260.)).child(tr!("Name")))
            .child(div().w(px(120.)).child(tr!("Sample")))
            .child(div().w(px(90.)).child(tr!("Foreground")))
            .child(div().w(px(90.)).child(tr!("Background")))
            .child(div().w(px(90.)).child(
                match crate::shortcuts::keys_text(&["logview.add_next_color_label"], cx) {
                    Some(keys) => tr!("{keys} cycle", keys = keys),
                    None => tr!("Cycle"),
                },
            ))
            .child(div().child(tr!("Whole words")));
        let rows = (0..COLOR_LABELS).map(|i| {
            let (fore, back) = &self.label_colors[i];
            let cycle = self.sets.color_labels[i].cycle;
            let whole_words = self.sets.color_labels[i].whole_words;
            let name = self.label_names[i].read(cx).value().to_string();
            let (sample_fg, sample_bg) = (fore.state.read(cx).value(), back.state.read(cx).value());
            h_flex()
                .gap_3()
                .child(
                    div()
                        .w(px(260.))
                        .child(Input::new(&self.label_names[i]).small()),
                )
                // How a labelled line looks (issue #109).
                .child(
                    div()
                        .w(px(120.))
                        .debug_selector(move || format!("label-sample-{i}"))
                        .child(label_sample(name, sample_fg, sample_bg, cx)),
                )
                .child(
                    div()
                        .w(px(90.))
                        .child(ColorPicker::new(&fore.state).small()),
                )
                .child(
                    div()
                        .w(px(90.))
                        .child(ColorPicker::new(&back.state).small()),
                )
                .child(
                    div()
                        .w(px(90.))
                        .child(
                            Checkbox::new(("cycle", i))
                                .checked(cycle)
                                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                    this.sets.color_labels[i].cycle = *checked;
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    Checkbox::new(("whole-words", i))
                        .checked(whole_words)
                        .tooltip(tr!("Don't colour the text inside longer words"))
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            this.sets.color_labels[i].whole_words = *checked;
                            cx.notify();
                        })),
                )
        });
        v_flex().gap_2().child(header).children(rows)
    }

    /// The Color Lines styles (#42): like the color labels, without whole
    /// words.
    fn render_lines(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let header = h_flex()
            .gap_3()
            .text_sm()
            .text_color(muted)
            .child(div().w(px(260.)).child(tr!("Name")))
            .child(div().w(px(120.)).child(tr!("Sample")))
            .child(div().w(px(90.)).child(tr!("Foreground")))
            .child(div().w(px(90.)).child(tr!("Background")))
            .child(div().child(
                match crate::shortcuts::keys_text(&["logview.color_lines_next"], cx) {
                    Some(keys) => tr!("{keys} cycle", keys = keys),
                    None => tr!("Cycle"),
                },
            ));
        let rows = (0..COLOR_LINES).map(|i| {
            let (fore, back) = &self.line_colors[i];
            let cycle = self.sets.color_lines[i].cycle;
            let name = self.line_names[i].read(cx).value().to_string();
            let (sample_fg, sample_bg) = (fore.state.read(cx).value(), back.state.read(cx).value());
            h_flex()
                .gap_3()
                .child(
                    div()
                        .w(px(260.))
                        .child(Input::new(&self.line_names[i]).small()),
                )
                .child(
                    div()
                        .w(px(120.))
                        .child(label_sample(name, sample_fg, sample_bg, cx)),
                )
                .child(
                    div()
                        .w(px(90.))
                        .child(ColorPicker::new(&fore.state).small()),
                )
                .child(
                    div()
                        .w(px(90.))
                        .child(ColorPicker::new(&back.state).small()),
                )
                .child(
                    Checkbox::new(("line-cycle", i))
                        .checked(cycle)
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            this.sets.color_lines[i].cycle = *checked;
                            cx.notify();
                        })),
                )
        });
        v_flex().gap_2().child(header).children(rows)
    }
}

impl Render for HighlightersEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let body = if self.tab == 0 {
            h_flex()
                .items_start()
                .gap_4()
                .child(self.render_sets(cx))
                .child(self.render_set(cx))
                .into_any_element()
        } else if self.tab == 1 {
            self.render_labels(cx).into_any_element()
        } else {
            self.render_lines(cx).into_any_element()
        };
        v_flex()
            .id("highlighters-editor")
            .gap_3()
            .child(
                TabBar::new("highlighters-tabs")
                    .underline()
                    .small()
                    .selected_index(self.tab)
                    .child(Tab::new().label(tr!("Highlighter sets")))
                    .child(Tab::new().label(tr!("Color labels")))
                    .child(Tab::new().label(tr!("Color lines")))
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        this.tab = *index;
                        cx.notify();
                    })),
            )
            .child(div().min_h(px(440.)).child(body))
            .children(self.url.clone().map(|url| {
                h_flex()
                    .gap_2()
                    .child(div().text_sm().child(tr!("URL")))
                    .child(div().flex_1().child(Input::new(&url).small()))
                    .child(
                        Button::new("download")
                            .label(tr!("Import"))
                            .small()
                            .primary()
                            .disabled(self.downloading)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let text = url.read(cx).value().to_string();
                                this.import_url(text, window, cx)
                            })),
                    )
                    .child(
                        Button::new("url-cancel")
                            .label(tr!("Cancel"))
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.url = None;
                                cx.notify();
                            })),
                    )
            }))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("import")
                            .label(tr!("Import…"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.import(window, cx))),
                    )
                    .child(
                        Button::new("export")
                            .label(tr!("Export…"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.export(window, cx))),
                    )
                    .child(
                        Button::new("import-url")
                            .label(tr!("Import from URL…"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.ask_url(window, cx))),
                    )
                    .child({
                        let entity = cx.entity();
                        Button::new("builtin")
                            .label(tr!("Add built-in set"))
                            .small()
                            .dropdown_caret(true)
                            .dropdown_menu(move |mut menu, _, _| {
                                for (i, set) in builtin_sets().into_iter().enumerate() {
                                    let entity = entity.clone();
                                    menu = menu.item(
                                        gpui_component::menu::PopupMenuItem::new(set.name)
                                            .on_click(move |_, window, cx| {
                                                entity.update(cx, |this, cx| {
                                                    this.add_builtin(i, window, cx)
                                                })
                                            }),
                                    );
                                }
                                menu
                            })
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .text_color(muted)
                            .children(self.message.clone()),
                    )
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
                                .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                        ),
                        (
                            Role::Ok,
                            Button::new("ok")
                                .label(tr!("OK"))
                                .small()
                                .primary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ok(cx);
                                })),
                        ),
                    ])),
            )
    }
}

/// Opens the dialog (klogg: Tools > Highlighters…).
pub fn open(window: &mut Window, cx: &mut App) {
    let editor = cx.new(|cx| HighlightersEditor::new(window, cx));
    window
        .subscribe(&editor, cx, |_, _: &Close, window, cx| {
            window.close_dialog(cx)
        })
        .detach();
    crate::dialogs::open_editor(
        tr!("Highlighters"),
        900.,
        editor,
        |e, window, cx| {
            // Enter in the Import from URL field imports (its own PressEnter).
            let importing =
                e.read(cx).url.as_ref().is_some_and(|u| {
                    gpui::Focusable::focus_handle(u.read(cx), cx).is_focused(window)
                });
            !importing && e.update(cx, |e, cx| e.ok(cx))
        },
        window,
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    fn editor(cx: &mut TestAppContext) -> (Entity<HighlightersEditor>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            Highlighters::init(None, cx);
        });
        cx.add_window_view(HighlightersEditor::new)
    }

    /// Empty lists say how to fill them; the labels tab shows a sample of
    /// each label (issues #108, #109).
    #[gpui::test]
    fn empty_lists_and_label_samples(cx: &mut TestAppContext) {
        let (editor, cx) = editor(cx);
        editor.update_in(cx, |e, window, cx| {
            while !e.sets.sets.is_empty() {
                e.set = Some(0);
                e.remove_set(window, cx);
            }
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("empty-hint").is_some());
        editor.update_in(cx, |e, window, cx| e.add_set(window, cx));
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("empty-hint").is_some(),
            "the new set has no highlighters"
        );
        editor.update(cx, |e, cx| {
            e.tab = 1;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("label-sample-0").is_some());
        assert!(cx.debug_bounds("label-sample-8").is_some());
    }

    fn patterns(e: &HighlightersEditor) -> Vec<String> {
        e.current_set()
            .map(|s| s.highlighters.iter().map(|h| h.pattern.clone()).collect())
            .unwrap_or_default()
    }

    fn names(e: &HighlightersEditor) -> Vec<String> {
        e.sets.sets.iter().map(|s| s.name.clone()).collect()
    }

    /// Duplicate, copy and paste (issue #38).
    #[gpui::test]
    fn duplicate_copy_and_paste(cx: &mut TestAppContext) {
        let (editor, cx) = editor(cx);
        editor.update_in(cx, |e, window, cx| {
            e.add_set(window, cx);
            e.add_highlighter(window, cx);
            e.edit_highlighter(|h| h.pattern = "ERROR".into(), cx);
            e.duplicate(List::Highlighters, window, cx);
            e.edit_highlighter(|h| h.pattern = "WARN".into(), cx);
            assert_eq!(patterns(e), ["ERROR", "WARN"]);
            assert_eq!(e.highlighter, Some(1));

            // Copy WARN, paste it into a second set.
            let copied = e.copied(List::Highlighters).unwrap();
            e.duplicate(List::Sets, window, cx);
            assert_eq!(names(e).len(), 2);
            assert!(names(e)[1].ends_with("(copy)"), "{:?}", names(e));
            assert_ne!(e.sets.sets[0].id, e.sets.sets[1].id);
            e.select_highlighter(0, window, cx);
            e.paste(List::Highlighters, &copied, window, cx);
            assert_eq!(patterns(e), ["ERROR", "WARN", "WARN"]);
            assert_eq!(e.highlighter, Some(1));

            // A copied set pastes as a new set after the selected one, and
            // its highlighters paste into a set.
            e.select_set(0, window, cx);
            let set = e.copied(List::Sets).unwrap();
            e.paste(List::Sets, &set, window, cx);
            assert_eq!(names(e).len(), 3);
            assert_eq!(e.set, Some(1));
            assert_eq!(patterns(e), ["ERROR", "WARN"]);
            let ids: std::collections::HashSet<_> = e.sets.sets.iter().map(|s| &s.id).collect();
            assert_eq!(ids.len(), 3, "pasted sets get new ids");
            e.select_highlighter(1, window, cx);
            e.paste(List::Highlighters, &set, window, cx);
            assert_eq!(patterns(e), ["ERROR", "WARN", "ERROR", "WARN"]);

            // Other text pastes nothing and says so.
            e.paste(List::Highlighters, "ERROR", window, cx);
            e.paste(List::Sets, &copied, window, cx);
            assert_eq!(names(e).len(), 3);
            assert!(e.message.as_deref().unwrap().contains("no highlighter set"));
        });
    }

    /// The list keys work when a list has the focus, also against the
    /// window's shortcuts (issue #38).
    #[gpui::test]
    fn list_keys(cx: &mut TestAppContext) {
        let (editor, cx) = editor(cx);
        cx.update(|_, cx| {
            cx.bind_keys(crate::workspace::key_bindings());
            cx.bind_keys(key_bindings());
        });
        editor.update_in(cx, |e, window, cx| {
            e.add_set(window, cx);
            e.add_highlighter(window, cx);
            e.edit_highlighter(|h| h.pattern = "a".into(), cx);
            window.focus(&e.highlighters_focus, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-d");
        editor.update(cx, |e, cx| {
            e.edit_highlighter(|h| h.pattern = "b".into(), cx)
        });
        cx.simulate_keystrokes("alt-up");
        assert_eq!(editor.read_with(cx, |e, _| patterns(e)), ["b", "a"]);
        cx.simulate_keystrokes("down");
        assert_eq!(editor.read_with(cx, |e, _| e.highlighter), Some(1));
        cx.simulate_keystrokes("secondary-c secondary-v");
        assert_eq!(editor.read_with(cx, |e, _| patterns(e)), ["b", "a", "a"]);
        cx.simulate_keystrokes("delete");
        assert_eq!(editor.read_with(cx, |e, _| patterns(e)), ["b", "a"]);
        // In the sets list.
        editor.update_in(cx, |e, window, cx| window.focus(&e.sets_focus, cx));
        cx.simulate_keystrokes("secondary-d");
        assert_eq!(editor.read_with(cx, |e, _| e.sets.sets.len()), 2);
        cx.simulate_keystrokes("up");
        assert_eq!(editor.read_with(cx, |e, _| e.set), Some(0));
        cx.simulate_keystrokes("delete");
        assert_eq!(editor.read_with(cx, |e, _| e.sets.sets.len()), 1);
        // Space turns the selected set on for every file, and off (#39).
        let active = |cx: &mut VisualTestContext| {
            editor.read_with(cx, |e, _| {
                let id = &e.current_set().unwrap().id;
                e.sets.is_active(id)
            })
        };
        assert!(!active(cx));
        cx.simulate_keystrokes("space");
        assert!(active(cx));
        cx.simulate_keystrokes("space");
        assert!(!active(cx));
    }

    /// The Color lines tab edits the line styles (#42).
    #[gpui::test]
    fn color_lines_tab(cx: &mut TestAppContext) {
        let (editor, cx) = editor(cx);
        editor.update(cx, |e, cx| {
            e.tab = 2;
            e.set_color(Target::LineBack(3), Color::parse("#123456"), cx);
            e.sets.color_lines[3].cycle = false;
        });
        cx.run_until_parked();
        let lines = editor.read_with(cx, |e, _| e.sets.color_lines[3].clone());
        assert_eq!(lines.back_color, Color::parse("#123456"));
        assert!(!lines.cycle);
    }

    /// Built-in sets and file patterns (issues #32, #33).
    #[gpui::test]
    fn builtin_sets_and_file_patterns(cx: &mut TestAppContext) {
        let (editor, cx) = editor(cx);
        editor.update_in(cx, |e, window, cx| {
            e.add_builtin(2, window, cx);
            let set = e.current_set().unwrap().clone();
            assert_eq!(set.name, "HTTP access log");
            assert!(!set.file_patterns.is_empty());
            assert_eq!(
                e.files.read(cx).value().to_string(),
                set.file_patterns.join("; ")
            );
            e.files.update(cx, |s, cx| {
                s.set_value("**/nginx/*.log ; ; /srv/*.log", window, cx)
            });
        });
        cx.run_until_parked();
        // The field is only read on typing (Change); set it as typed.
        editor.update(cx, |e, cx| {
            let text = e.files.read(cx).value().to_string();
            if let Some(set) = e.current_set_mut() {
                set.file_patterns = split_patterns(&text);
            }
        });
        editor.update(cx, |e, cx| e.apply(cx));
        let sets = global(cx);
        assert_eq!(sets.sets[0].file_patterns, ["**/nginx/*.log", "/srv/*.log"]);
        assert!(sets.active.is_empty());
        // The set colours matching files although it is off.
        let (nginx, other) = cx.update(|_, cx| {
            (
                Highlighters::for_path(std::path::Path::new("/var/log/nginx/a.log"), cx),
                Highlighters::for_path(std::path::Path::new("/var/log/a.log"), cx),
            )
        });
        assert!(!nginx.is_empty());
        assert!(other.is_empty());
    }

    fn global(cx: &mut VisualTestContext) -> HighlighterSets {
        cx.update(|_, cx| cx.global::<Highlighters>().sets.clone())
    }

    #[gpui::test]
    fn edit_apply_and_cancel(cx: &mut TestAppContext) {
        let (editor, cx) = editor(cx);
        editor.update_in(cx, |e, window, cx| {
            e.add_set(window, cx);
            e.add_highlighter(window, cx);
            e.add_highlighter(window, cx);
            e.edit_highlighter(|h| h.pattern = "(".into(), cx);
            assert!(e.pattern_error.is_some(), "invalid regex is reported");
            e.edit_highlighter(|h| h.pattern = "ERROR".into(), cx);
            assert!(e.pattern_error.is_none());
            e.edit_highlighter(|h| h.capture_groups = false, cx);
            e.move_highlighter(true, cx);
            e.set_color(Target::LabelBack(0), Color::parse("#123456"), cx);
        });
        // Nothing changes until Apply.
        assert!(global(cx).sets.is_empty());
        editor.update(cx, |e, cx| e.apply(cx));
        let sets = global(cx);
        assert_eq!(sets.sets[0].name, NEW_SET_NAME);
        let patterns: Vec<_> = sets.sets[0]
            .highlighters
            .iter()
            .map(|h| h.pattern.as_str())
            .collect();
        assert_eq!(patterns, ["ERROR", ""]);
        assert_eq!(sets.sets[0].highlighters[1], new_highlighter());
        assert_eq!(
            sets.sets[0].highlighters[1].back_color,
            Color::parse(NEW_BACKGROUND)
        );
        assert!(!sets.sets[0].highlighters[0].capture_groups);
        assert!(sets.sets[0].highlighters[1].capture_groups);
        assert_eq!(sets.color_labels[0].back_color, Color::parse("#123456"));

        // Removing an active set deactivates it.
        let id = sets.sets[0].id.clone();
        cx.update(|_, cx| Highlighters::update(cx, |s| s.activate(&id)));
        let editor = cx.update(|window, cx| cx.new(|cx| HighlightersEditor::new(window, cx)));
        editor.update_in(cx, |e, window, cx| {
            assert_eq!(e.sets().active, std::slice::from_ref(&id));
            e.remove_set(window, cx);
            assert!(e.sets().sets.is_empty() && e.sets().active.is_empty());
        });
    }

    #[gpui::test]
    fn export_then_import(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("kloggr-hl-dialog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (editor, cx) = editor(cx);
        editor.update_in(cx, |e, window, cx| {
            e.add_set(window, cx);
            e.add_highlighter(window, cx);
            e.export_to(dir.join("mine"), cx);
            assert!(e.message.as_ref().unwrap().starts_with("Exported"));
            // The same set again is skipped (same id and name).
            e.import_files(&[dir.join("mine.conf")], window, cx);
            assert_eq!(e.sets().sets.len(), 1);
            e.remove_set(window, cx);
            e.import_files(
                &[dir.join("mine.conf"), dir.join("missing.conf")],
                window,
                cx,
            );
            assert_eq!(e.sets().sets.len(), 1);
            assert_eq!(e.sets().sets[0].highlighters[0].pattern, "");
            assert!(e.message.as_ref().unwrap().contains("missing.conf"));
            assert_eq!(e.set, Some(0));
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
