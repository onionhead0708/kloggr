//! Highlighter sets and color labels in the app (klogg:
//! `HighlighterSetCollection` as a global, `HighlightersMenu`, the color
//! label shortcuts of `CrawlerWidget`).
//!
//! The sets and which ones are active are global, as in klogg: activating a
//! set (in the Highlighters dialog) colours every open file. A file is also
//! coloured by the sets whose file patterns match it, and the Highlighters
//! menus choose the sets of the current file (#39), saved with it in the
//! session; Default goes back to the active and matching sets. Color labels
//! belong to one tab (see [`Crawler`](crate::crawler::Crawler)) and are not
//! saved, as in klogg; Color Lines (#42) colour chosen lines of a tab and
//! are saved in the session.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui::{Action, App, Global, Hsla, Menu, MenuItem, Rgba, actions};
use kloggr_core::highlight::{
    COLOR_LABELS, COLOR_LINES, Color, ColorLineStyle, CompiledSet, HighlighterSets,
};

use crate::log_view;
use crate::shortcuts::Shortcut;
use crate::{msg, tr};

actions!(
    highlighters,
    [
        EditHighlighters,
        NoHighlighters,
        DefaultHighlighters,
        NextColorLine,
        ClearColorLines,
        ClearAllColorLines,
        NextColorLabel,
        ClearColorLabels,
        RemoveColorLabel
    ]
);

/// Turns a highlighter set on or off (Tools > Highlighters).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = highlighters, no_json)]
pub struct ToggleHighlighterSet {
    pub id: String,
}

/// Gives the selected text color label `label` (0-based), or removes it if
/// it already has that label (klogg: `addColorLabel`).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = highlighters, no_json)]
pub struct SetColorLabel {
    pub label: usize,
}

/// Gives the selected lines line colour `color` (0-based), or removes it if
/// they all have it (Color Lines, #42).
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = highlighters, no_json)]
pub struct SetColorLine {
    pub color: usize,
}

/// klogg's defaults: Ctrl+Shift+1…9, Ctrl+D, Ctrl+Shift+0.
/// On Linux the shifted symbols are bound too (see [`crate::shortcuts`]).
pub fn shortcuts() -> Vec<Shortcut> {
    let view = Some(log_view::CONTEXT);
    let keys = |digit: usize| vec![format!("ctrl-shift-{digit}")];
    const IDS: [&str; COLOR_LABELS] = [
        "logview.add_color_label_1",
        "logview.add_color_label_2",
        "logview.add_color_label_3",
        "logview.add_color_label_4",
        "logview.add_color_label_5",
        "logview.add_color_label_6",
        "logview.add_color_label_7",
        "logview.add_color_label_8",
        "logview.add_color_label_9",
    ];
    const LABELS: [&str; COLOR_LABELS] = [
        msg!("Highlight text with color 1"),
        msg!("Highlight text with color 2"),
        msg!("Highlight text with color 3"),
        msg!("Highlight text with color 4"),
        msg!("Highlight text with color 5"),
        msg!("Highlight text with color 6"),
        msg!("Highlight text with color 7"),
        msg!("Highlight text with color 8"),
        msg!("Highlight text with color 9"),
    ];
    let mut out: Vec<Shortcut> = (0..COLOR_LABELS)
        .map(|label| Shortcut {
            id: IDS[label],
            label: LABELS[label],
            context: view,
            keys: keys(label + 1),
            action: Box::new(SetColorLabel { label }),
            menu_first: false,
        })
        .collect();
    out.push(Shortcut::new(
        "logview.add_next_color_label",
        msg!("Highlight text with next color"),
        view,
        &["ctrl-d"],
        NextColorLabel,
    ));
    out.push(Shortcut {
        id: "logview.clear_color_labels",
        label: msg!("Clear all color labels"),
        context: view,
        keys: keys(0),
        action: Box::new(ClearColorLabels),
        menu_first: false,
    });
    // Color Lines (#42), beside the labels: Alt+Shift+1…9, Alt+Shift+D,
    // Alt+Shift+0 (Option on macOS).
    const LINE_IDS: [&str; COLOR_LINES] = [
        "logview.color_lines_1",
        "logview.color_lines_2",
        "logview.color_lines_3",
        "logview.color_lines_4",
        "logview.color_lines_5",
        "logview.color_lines_6",
        "logview.color_lines_7",
        "logview.color_lines_8",
        "logview.color_lines_9",
    ];
    const LINE_LABELS: [&str; COLOR_LINES] = [
        msg!("Color the selected lines with color 1"),
        msg!("Color the selected lines with color 2"),
        msg!("Color the selected lines with color 3"),
        msg!("Color the selected lines with color 4"),
        msg!("Color the selected lines with color 5"),
        msg!("Color the selected lines with color 6"),
        msg!("Color the selected lines with color 7"),
        msg!("Color the selected lines with color 8"),
        msg!("Color the selected lines with color 9"),
    ];
    out.extend((0..COLOR_LINES).map(|color| Shortcut {
        id: LINE_IDS[color],
        label: LINE_LABELS[color],
        context: view,
        keys: vec![format!("alt-shift-{}", color + 1)],
        action: Box::new(SetColorLine { color }),
        menu_first: false,
    }));
    out.push(Shortcut::new(
        "logview.color_lines_next",
        msg!("Color the selected lines with the next color"),
        view,
        &["alt-shift-d"],
        NextColorLine,
    ));
    out.push(Shortcut::new(
        "logview.color_lines_clear",
        msg!("Remove the color of the selected lines"),
        view,
        &["alt-shift-0"],
        ClearColorLines,
    ));
    out.push(Shortcut::new(
        "mainwindow.highlighters",
        msg!("Highlighters…"),
        None,
        &[],
        EditHighlighters,
    ));
    out
}

#[cfg(test)]
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    crate::shortcuts::default_bindings(shortcuts())
}

/// The global highlighter state.
pub struct Highlighters {
    pub sets: HighlighterSets,
    /// The active sets' highlighters, compiled.
    active: Arc<CompiledSet>,
    /// The highlighters of other combinations of sets (the active ones
    /// plus those chosen by file name), by set indexes; emptied when the
    /// sets change.
    by_file: Mutex<HashMap<Vec<usize>, Arc<CompiledSet>>>,
    config_dir: Option<PathBuf>,
}

impl Global for Highlighters {}

impl Highlighters {
    /// Loads the sets from `config_dir` and installs the global.
    pub fn init(config_dir: Option<PathBuf>, cx: &mut App) {
        let sets = config_dir
            .as_deref()
            .map(HighlighterSets::load)
            .unwrap_or_default();
        let mut this = Self {
            sets,
            active: Arc::default(),
            by_file: Mutex::default(),
            config_dir,
        };
        this.recompile();
        cx.set_global(this);
    }

    /// The active highlighters; empty if the global isn't installed.
    #[cfg(test)]
    pub fn active(cx: &App) -> Arc<CompiledSet> {
        cx.try_global::<Self>()
            .map(|h| h.active.clone())
            .unwrap_or_default()
    }

    /// The highlighters for the file at `path`: the active sets' and those
    /// of the sets whose file patterns match it (not in klogg). Files that
    /// no pattern matches share the active sets' highlighters.
    pub fn for_path(path: &Path, cx: &App) -> Arc<CompiledSet> {
        let Some(this) = cx.try_global::<Self>() else {
            return Arc::default();
        };
        if !this.sets.has_file_patterns() {
            return this.active.clone();
        }
        let indexes = this.sets.sets_for(Some(path));
        if indexes == this.sets.sets_for(None) {
            return this.active.clone();
        }
        let mut cache = this.by_file.lock().unwrap_or_else(|e| e.into_inner());
        cache
            .entry(indexes)
            .or_insert_with_key(|indexes| Arc::new(this.sets.compile_sets(indexes).0))
            .clone()
    }

    /// The highlighters for a file that has its own choice of sets
    /// (`chosen`, from the Highlighters menu), or else
    /// [`for_path`](Self::for_path).
    pub fn for_file(path: Option<&Path>, chosen: Option<&[String]>, cx: &App) -> Arc<CompiledSet> {
        let Some(this) = cx.try_global::<Self>() else {
            return Arc::default();
        };
        match (path, chosen) {
            (_, Some(_)) => {
                let indexes = this.sets.sets_for_file(path, chosen);
                let mut cache = this.by_file.lock().unwrap_or_else(|e| e.into_inner());
                cache
                    .entry(indexes)
                    .or_insert_with_key(|indexes| Arc::new(this.sets.compile_sets(indexes).0))
                    .clone()
            }
            (Some(path), None) => Self::for_path(path, cx),
            (None, None) => this.active.clone(),
        }
    }

    /// A copy of the sets; the defaults without the global (tests).
    pub fn sets(cx: &App) -> HighlighterSets {
        cx.try_global::<Self>()
            .map(|h| h.sets.clone())
            .unwrap_or_default()
    }

    /// Changes the sets, then recompiles, saves and redraws.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut HighlighterSets)) {
        if !cx.has_global::<Self>() {
            Self::init(None, cx);
        }
        let this = cx.global_mut::<Self>();
        f(&mut this.sets);
        this.recompile();
        if let Some(dir) = &this.config_dir
            && let Err(e) = this.sets.save(dir)
        {
            tracing::warn!("cannot save highlighters: {e}");
        }
        cx.refresh_windows();
    }

    fn recompile(&mut self) {
        let (set, errors) = self.sets.compile_active();
        for (pattern, e) in errors {
            tracing::warn!("highlighter {pattern:?} skipped: {e}");
        }
        self.active = Arc::new(set);
        self.by_file
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// The sets of the Highlighters menus, for the current file (`path`,
    /// and its own choice `chosen`): (id, name, checked). A set checked for
    /// a file colours it; without a file, the active sets are checked.
    pub fn menu_sets(
        path: Option<&Path>,
        chosen: Option<&[String]>,
        cx: &App,
    ) -> Vec<(String, String, bool)> {
        let Some(this) = cx.try_global::<Self>() else {
            return Vec::new();
        };
        let on = this.sets.sets_for_file(path, chosen);
        this.sets
            .sets
            .iter()
            .enumerate()
            .map(|(i, set)| {
                // A set chosen by file name is checked by default for
                // matching files.
                let name = if set.file_patterns.is_empty() {
                    set.name.clone()
                } else {
                    tr!("{name} (by file name)", name = set.name).to_string()
                };
                (set.id.clone(), name, on.contains(&i))
            })
            .collect()
    }

    /// The Tools > Highlighters menu (klogg: `HighlightersMenu`): Default
    /// (the active sets and those chosen by file name), None, then each set,
    /// checked when it colours the current file.
    pub fn menu(path: Option<&Path>, chosen: Option<&[String]>, cx: &App) -> Menu {
        let mut items = vec![
            MenuItem::action(tr!("Default"), DefaultHighlighters).checked(chosen.is_none()),
            MenuItem::action(tr!("None"), NoHighlighters),
        ];
        let sets = Self::menu_sets(path, chosen, cx);
        if !sets.is_empty() {
            items.push(MenuItem::separator());
        }
        items.extend(
            sets.into_iter().map(|(id, name, on)| {
                MenuItem::action(name, ToggleHighlighterSet { id }).checked(on)
            }),
        );
        Menu::new(tr!("Highlighter Sets")).items(items)
    }

    /// The styles of Color Lines.
    pub fn color_line_styles(cx: &App) -> Vec<ColorLineStyle> {
        cx.try_global::<Self>()
            .map_or_else(ColorLineStyle::defaults, |h| h.sets.color_lines.clone())
    }

    /// The styles of the color labels.
    pub fn color_label_styles(cx: &App) -> Vec<kloggr_core::highlight::ColorLabelStyle> {
        cx.try_global::<Self>()
            .map_or_else(kloggr_core::highlight::ColorLabelStyle::defaults, |h| {
                h.sets.color_labels.clone()
            })
    }
}

/// A highlight colour for GPUI.
pub fn hsla(c: Color) -> Hsla {
    Rgba {
        r: f32::from(c.r) / 255.,
        g: f32::from(c.g) / 255.,
        b: f32::from(c.b) / 255.,
        a: f32::from(c.a) / 255.,
    }
    .into()
}
