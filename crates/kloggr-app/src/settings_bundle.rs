//! Tools > Export Settings… and Import Settings… (issue #76): kloggr's
//! options with the shortcuts, highlighters, predefined filters and table
//! formats (and, if asked, the search history) in one TOML file
//! ([`kloggr_core::bundle`]).
//!
//! Tools > Import from klogg… (#133) shows the same import for klogg's own
//! settings files ([`kloggr_core::klogg_import`]): its highlighters,
//! predefined filters and search history, never its options.

use std::path::{Path, PathBuf};

use crate::dialogs::Role;
use crate::highlighters::Highlighters;
use crate::preferences::Preferences;
use crate::saved_searches::{Close, SavedSearches};
use crate::table::TableFormats;
use crate::tr;
use gpui::{
    App, AppContext, Context, EventEmitter, IntoElement, ParentElement, PathPromptOptions, Render,
    SharedString, Styled, Window, div,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::notification::Notification;
use gpui_component::radio::{Radio, RadioGroup};
use gpui_component::{ActiveTheme, Disableable, Sizable, WindowExt, h_flex, v_flex};
use kloggr_core::bundle::{Imported, Merge, Parts, SettingsBundle};

/// The file name Export proposes.
const FILE_NAME: &str = "kloggr-settings.toml";

enum Mode {
    Export,
    Import {
        bundle: Box<SettingsBundle>,
        path: PathBuf,
        /// From klogg's settings: the files read (#133).
        klogg: Option<Vec<PathBuf>>,
    },
}

/// The dialog's content: which parts, and for an import, add or replace.
pub struct BundleDialog {
    mode: Mode,
    pub(crate) parts: Parts,
    pub(crate) merge: Merge,
    message: Option<SharedString>,
    /// Something to export or import is ticked (set at render): OK works.
    can_ok: bool,
}

impl EventEmitter<Close> for BundleDialog {}

impl BundleDialog {
    fn export() -> Self {
        Self {
            mode: Mode::Export,
            parts: Parts::default(),
            merge: Merge::Add,
            message: None,
            can_ok: false,
        }
    }

    pub(crate) fn import(bundle: SettingsBundle, path: PathBuf) -> Self {
        Self {
            // The history, personal, only if checked (owner's decision).
            parts: Parts {
                history: false,
                ..bundle.parts()
            },
            mode: Mode::Import {
                bundle: Box::new(bundle),
                path,
                klogg: None,
            },
            merge: Merge::Add,
            message: None,
            can_ok: false,
        }
    }

    /// The import of klogg's settings, read from `files` (#133).
    pub(crate) fn import_klogg(bundle: SettingsBundle, files: Vec<PathBuf>) -> Self {
        let path = files.first().cloned().unwrap_or_default();
        let mut dialog = Self::import(bundle, path);
        if let Mode::Import { klogg, .. } = &mut dialog.mode {
            *klogg = Some(files);
        }
        dialog
    }

    fn is_from_klogg(&self) -> bool {
        matches!(&self.mode, Mode::Import { klogg: Some(_), .. })
    }

    /// Writes the chosen parts of the current settings to `path`.
    pub(crate) fn export_to(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let searches = SavedSearches::get(cx);
        let formats = TableFormats::formats(cx);
        let bundle = SettingsBundle::export(
            self.parts,
            Preferences::get(cx),
            &Highlighters::sets(cx),
            &searches,
            &formats,
        );
        let written = bundle
            .to_toml()
            .map_err(|e| e.to_string())
            .and_then(|text| std::fs::write(path, text).map_err(|e| e.to_string()));
        if let Err(e) = written {
            self.message = Some(format!("{}: {e}", path.display()).into());
            cx.notify();
            return false;
        }
        true
    }

    /// Applies the chosen parts of the bundle, saving each settings file
    /// and updating the windows. Returns what changed.
    pub(crate) fn apply(&self, window: Option<&mut Window>, cx: &mut App) -> Option<Imported> {
        let Mode::Import { bundle, .. } = &self.mode else {
            return None;
        };
        let mut options = Preferences::get(cx).clone();
        let mut sets = Highlighters::sets(cx);
        let mut searches = SavedSearches::get(cx);
        let mut formats = TableFormats::formats(cx);
        let done = bundle.apply(
            self.parts,
            self.merge,
            &mut options,
            &mut sets,
            &mut searches,
            &mut formats,
        );
        if done.options {
            Preferences::set(options, window, cx);
        }
        if done.highlighter_sets.is_some() {
            Highlighters::update(cx, |s| *s = sets);
        }
        if done.filters.is_some() || done.history.is_some() {
            SavedSearches::update(cx, |s| *s = searches);
        }
        if done.formats.is_some() {
            TableFormats::update(cx, |f| *f = formats);
        }
        Some(done)
    }

    fn check(
        &self,
        id: &'static str,
        label: SharedString,
        available: bool,
        value: bool,
        f: fn(&mut Parts, bool),
        cx: &mut Context<Self>,
    ) -> Checkbox {
        Checkbox::new(id)
            .label(label)
            .checked(available && value)
            .disabled(!available)
            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                f(&mut this.parts, *checked);
                cx.notify();
            }))
    }
}

/// What an import did, for its notification.
fn summary(done: Imported) -> SharedString {
    let mut parts: Vec<SharedString> = Vec::new();
    if done.options {
        parts.push(tr!("the options and shortcuts"));
    }
    if let Some(n) = done.highlighter_sets {
        parts.push(tr!("{count} highlighter set(s)", count = n));
    }
    if let Some(n) = done.filters {
        parts.push(tr!("{count} predefined filter(s)", count = n));
    }
    if let Some(n) = done.history {
        parts.push(tr!("{count} search(es) of the history", count = n));
    }
    if let Some(n) = done.formats {
        parts.push(tr!("{count} table format(s)", count = n));
    }
    let list = parts
        .iter()
        .map(|p| p.as_ref())
        .collect::<Vec<_>>()
        .join(", ");
    tr!("Imported {parts}", parts = list)
}

impl Render for BundleDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let (available, ok, intro) = match &self.mode {
            Mode::Export => (
                Parts {
                    options: true,
                    highlighters: true,
                    filters: true,
                    history: true,
                    formats: true,
                },
                tr!("Export…"),
                tr!("Save these settings in one file, to import them on another computer."),
            ),
            Mode::Import {
                bundle,
                klogg: Some(_),
                ..
            } => (
                bundle.parts(),
                tr!("Import"),
                tr!("klogg's settings, from:"),
            ),
            Mode::Import { bundle, path, .. } => (
                bundle.parts(),
                tr!("Import"),
                tr!(
                    "Settings from {file} (kloggr {version}):",
                    file = path.display(),
                    version = if bundle.kloggr_version.is_empty() {
                        "?"
                    } else {
                        &bundle.kloggr_version
                    },
                ),
            ),
        };
        let importing = matches!(self.mode, Mode::Import { .. });
        // klogg's options are not imported (#133): no row for them.
        let klogg = self.is_from_klogg();
        let p = self.parts;
        let counts = match &self.mode {
            Mode::Export => {
                let searches = SavedSearches::get(cx);
                (
                    Highlighters::sets(cx).sets.len(),
                    searches.filters.len(),
                    searches.history.len(),
                    TableFormats::formats(cx).formats.len(),
                )
            }
            Mode::Import { bundle, .. } => (
                bundle.highlighters.as_ref().map_or(0, |h| h.sets.len()),
                bundle.filters.as_ref().map_or(0, Vec::len),
                bundle.history.as_ref().map_or(0, Vec::len),
                bundle.formats.as_ref().map_or(0, |f| f.formats.len()),
            ),
        };
        let chosen = p.options && available.options
            || p.highlighters && available.highlighters
            || p.filters && available.filters
            || p.history && available.history
            || p.formats && available.formats;
        self.can_ok = chosen;
        v_flex()
            .gap_3()
            .child(div().text_sm().child(intro))
            .children(match &self.mode {
                Mode::Import {
                    klogg: Some(files), ..
                } => Some(
                    v_flex()
                        .pl_3()
                        .text_xs()
                        .text_color(muted)
                        .children(files.iter().map(|f| div().child(f.display().to_string()))),
                ),
                _ => None,
            })
            .child(
                v_flex()
                    .gap_2()
                    .children((!klogg).then(|| {
                        self.check(
                            "bundle-options",
                            tr!("Options and shortcuts"),
                            available.options,
                            p.options,
                            |p, v| p.options = v,
                            cx,
                        )
                    }))
                    .child(self.check(
                        "bundle-highlighters",
                        tr!(
                            "Highlighter sets and color labels ({count})",
                            count = counts.0
                        ),
                        available.highlighters,
                        p.highlighters,
                        |p, v| p.highlighters = v,
                        cx,
                    ))
                    .child(self.check(
                        "bundle-filters",
                        tr!("Predefined filters ({count})", count = counts.1),
                        available.filters,
                        p.filters,
                        |p, v| p.filters = v,
                        cx,
                    ))
                    .child(self.check(
                        "bundle-history",
                        tr!("Search history ({count})", count = counts.2),
                        available.history,
                        p.history,
                        |p, v| p.history = v,
                        cx,
                    ))
                    .child(self.check(
                        "bundle-formats",
                        tr!(
                            "Table formats and column layouts ({count})",
                            count = counts.3
                        ),
                        available.formats,
                        p.formats,
                        |p, v| p.formats = v,
                        cx,
                    )),
            )
            .children(importing.then(|| {
                v_flex()
                    .gap_1()
                    .child(div().text_sm().child(tr!(
                        "Highlighters, filters, history and formats already here:"
                    )))
                    .child(
                        RadioGroup::horizontal("bundle-merge")
                            .child(Radio::new("bundle-add").label(tr!("Add the new ones")))
                            .child(Radio::new("bundle-replace").label(tr!("Replace them")))
                            .selected_index(Some(match self.merge {
                                Merge::Add => 0,
                                Merge::Replace => 1,
                            }))
                            .on_click(cx.listener(|this, index: &usize, _, cx| {
                                this.merge = if *index == 0 {
                                    Merge::Add
                                } else {
                                    Merge::Replace
                                };
                                cx.notify();
                            })),
                    )
                    .child(div().text_xs().text_color(muted).child(if klogg {
                        tr!("klogg's options and shortcuts are not imported.")
                    } else {
                        tr!("The options and shortcuts are always replaced.")
                    }))
            }))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(cx.theme().danger)
                            .truncate()
                            .children(self.message.clone()),
                    )
                    .children(crate::dialogs::ordered(vec![
                        (
                            Role::Cancel,
                            Button::new("bundle-cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
                        ),
                        (
                            Role::Ok,
                            Button::new("bundle-ok")
                                .label(ok)
                                .small()
                                .primary()
                                .disabled(!chosen)
                                .on_click(cx.listener(|this, _, window, cx| this.ok(window, cx))),
                        ),
                    ])),
            )
    }
}

impl BundleDialog {
    /// OK, or Enter (#182): exports or imports what is ticked.
    fn ok(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_ok {
            return;
        }
        match self.mode {
            Mode::Export => self.choose_export_path(window, cx),
            Mode::Import { .. } => {
                if let Some(done) = self.apply(Some(window), cx) {
                    window.push_notification(Notification::success(summary(done)), cx);
                }
                cx.emit(Close);
            }
        }
    }

    fn choose_export_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&dir, Some(FILE_NAME));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                if this.export_to(&path, cx) {
                    window.push_notification(
                        Notification::success(tr!(
                            "Settings saved to {file}",
                            file = path.display()
                        )),
                        cx,
                    );
                    cx.emit(Close);
                }
            })
            .ok();
        })
        .detach();
    }
}

fn show(dialog: BundleDialog, title: SharedString, window: &mut Window, cx: &mut App) {
    let dialog = cx.new(|_| dialog);
    window
        .subscribe(&dialog, cx, |_, _: &Close, window, cx| {
            window.close_dialog(cx)
        })
        .detach();
    crate::dialogs::open_editor(
        title,
        560.,
        dialog,
        |d, window, cx| {
            d.update(cx, |d, cx| d.ok(window, cx));
            false
        },
        window,
        cx,
    );
}

/// Tools > Export Settings…
pub fn export(window: &mut Window, cx: &mut App) {
    show(BundleDialog::export(), tr!("Export settings"), window, cx);
}

/// Tools > Import Settings…: picks the file, then shows what it holds.
pub fn import(window: &mut Window, cx: &mut App) {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(tr!("Import")),
    });
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            cx.update(|window, cx| import_file(path, window, cx)).ok();
        })
        .detach();
}

/// Tools > Import from klogg… (#133): klogg's settings file where klogg
/// keeps it, or one picked (a portable klogg keeps it next to `klogg.exe`).
pub fn import_klogg(window: &mut Window, cx: &mut App) {
    if let Some(path) = kloggr_core::klogg_import::default_path() {
        import_klogg_file(path, window, cx);
        return;
    }
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(tr!("Import from klogg")),
    });
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            cx.update(|window, cx| import_klogg_file(path, window, cx))
                .ok();
        })
        .detach();
}

/// Reads klogg's settings from `path` (and its session file) and shows the
/// import dialog, or what is wrong.
pub fn import_klogg_file(path: PathBuf, window: &mut Window, cx: &mut App) {
    match kloggr_core::klogg_import::read_files(&path) {
        Ok(read) => show(
            BundleDialog::import_klogg(read.bundle, read.files),
            tr!("Import from klogg"),
            window,
            cx,
        ),
        Err(e) => window.push_notification(
            Notification::error(tr!(
                "Cannot import {file}: {error}",
                file = path.display(),
                error = e
            )),
            cx,
        ),
    }
}

/// Reads `path` and shows the import dialog, or what is wrong with it.
pub fn import_file(path: PathBuf, window: &mut Window, cx: &mut App) {
    let read = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|text| SettingsBundle::parse(&text).map_err(|e| e.to_string()));
    match read {
        Ok(bundle) => show(
            BundleDialog::import(bundle, path),
            tr!("Import settings"),
            window,
            cx,
        ),
        Err(e) => window.push_notification(
            Notification::error(tr!(
                "Cannot import {file}: {error}",
                file = path.display(),
                error = e
            )),
            cx,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use kloggr_core::highlight::HighlighterSet;
    use kloggr_core::searches::PredefinedFilter;

    /// Export writes the chosen parts; importing them on a "new computer"
    /// brings them back, and the options take effect at once.
    #[gpui::test]
    fn export_then_import(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("kloggr-bundle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE_NAME);
        cx.update(|cx| {
            gpui_component::init(cx);
            Preferences::init(None, cx);
            Highlighters::init(None, cx);
            SavedSearches::init(None, cx);
            let mut options = Preferences::get(cx).clone();
            options.view.font_size = Some(17.0);
            options
                .shortcuts
                .insert("mainwindow.open".into(), vec!["ctrl-shift-o".into()]);
            Preferences::set(options, None, cx);
            Highlighters::update(cx, |s| s.sets.push(HighlighterSet::new("Java")));
            SavedSearches::update(cx, |s| {
                s.filters.push(PredefinedFilter {
                    name: "Errors".into(),
                    pattern: "ERROR".into(),
                    regex: true,
                    group: String::new(),
                });
                s.add_recent("secret search");
            });
        });
        let dialog = cx.new(|_| BundleDialog::export());
        assert!(dialog.update(cx, |d, cx| d.export_to(&file, cx)));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("Java") && text.contains("ERROR"), "{text}");
        assert!(!text.contains("secret search"), "no history by default");

        // Another computer: the defaults, one filter of its own.
        cx.update(|cx| {
            Preferences::set(Default::default(), None, cx);
            Highlighters::update(cx, |s| s.sets.clear());
            SavedSearches::update(cx, |s| {
                s.filters = vec![PredefinedFilter {
                    name: "Mine".into(),
                    pattern: "mine".into(),
                    regex: true,
                    group: String::new(),
                }];
                s.history.clear();
            });
        });
        let bundle = SettingsBundle::parse(&text).unwrap();
        let dialog = BundleDialog::import(bundle, file.clone());
        assert!(!dialog.parts.history, "not in the file");
        let with_history = SettingsBundle::parse("version = 1\nhistory = [\"a\"]\n").unwrap();
        let unchecked = BundleDialog::import(with_history, file.clone());
        assert!(!unchecked.parts.history, "off unless checked");
        let done = cx.update(|cx| dialog.apply(None, cx)).unwrap();
        assert_eq!(done.highlighter_sets, Some(1));
        assert_eq!(done.filters, Some(1));
        cx.update(|cx| {
            assert_eq!(Preferences::get(cx).view.font_size, Some(17.0));
            assert_eq!(
                Preferences::get(cx).shortcuts.get("mainwindow.open"),
                Some(&vec!["ctrl-shift-o".to_owned()])
            );
            assert_eq!(Highlighters::sets(cx).sets[0].name, "Java");
            let names: Vec<_> = SavedSearches::get(cx)
                .filters
                .into_iter()
                .map(|f| f.name)
                .collect();
            assert_eq!(names, ["Mine", "Errors"]);
            assert_eq!(
                summary(done),
                "Imported the options and shortcuts, 1 highlighter set(s), \
                 1 predefined filter(s), 0 table format(s)"
            );
        });
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Import from klogg (#133): klogg's settings file and its session
    /// file are read together; no options, the history only if checked.
    #[gpui::test]
    fn import_from_klogg(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("kloggr-from-klogg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = dir.join("klogg.conf");
        std::fs::write(
            &app,
            "[General]\nmainFont.family=Mono\n\n[PredefinedFiltersCollection]\nversion=1\n\
             filters\\1\\name=Errors\nfilters\\1\\filter=ERROR\nfilters\\1\\regex=true\n\
             filters\\size=1\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("klogg_session.conf"),
            "[SavedSearches]\nversion=1\nsearchHistory\\1\\string=timeout\n\
             searchHistory\\size=1\n",
        )
        .unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            Preferences::init(None, cx);
            Highlighters::init(None, cx);
            SavedSearches::init(None, cx);
        });
        let read = kloggr_core::klogg_import::read_files(&app).unwrap();
        assert_eq!(read.files.len(), 2);
        let mut dialog = BundleDialog::import_klogg(read.bundle, read.files);
        assert!(dialog.is_from_klogg());
        assert!(!dialog.parts.options && dialog.parts.filters);
        assert!(!dialog.parts.history, "the history only if checked");
        dialog.parts.history = true;
        let font = cx.update(|cx| Preferences::get(cx).view.font_family.clone());
        let done = cx.update(|cx| dialog.apply(None, cx)).unwrap();
        assert!(!done.options);
        assert_eq!((done.filters, done.history), (Some(1), Some(1)));
        cx.update(|cx| {
            assert_eq!(
                Preferences::get(cx).view.font_family,
                font,
                "options untouched"
            );
            let searches = SavedSearches::get(cx);
            assert_eq!(searches.filters[0].pattern, "ERROR");
            assert_eq!(searches.history, ["timeout"]);
        });
        std::fs::remove_dir_all(&dir).ok();
    }
}
