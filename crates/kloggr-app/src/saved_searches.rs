//! Search history and predefined filters in the app (klogg: `SavedSearches`,
//! `PredefinedFiltersCollection`, `PredefinedFiltersDialog`), shared by
//! every tab and saved in `searches.toml`.

use std::path::{Path, PathBuf};

use crate::dialogs::Role;
use crate::icons::Lucide;
use crate::tr;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, Global, InteractiveElement,
    IntoElement, ParentElement, PathPromptOptions, PromptLevel, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme, Disableable, Sizable, WindowExt, h_flex, v_flex};
use kloggr_core::searches::{PredefinedFilter, Searches};

pub struct SavedSearches {
    pub searches: Searches,
    config_dir: Option<PathBuf>,
}

impl Global for SavedSearches {}

impl SavedSearches {
    pub fn init(config_dir: Option<PathBuf>, cx: &mut App) {
        let searches = config_dir
            .as_deref()
            .map(Searches::load)
            .unwrap_or_default();
        cx.set_global(Self {
            searches,
            config_dir,
        });
    }

    /// The searches; empty if the global isn't installed (tests).
    pub fn get(cx: &App) -> Searches {
        cx.try_global::<Self>()
            .map(|s| s.searches.clone())
            .unwrap_or_default()
    }

    /// Changes the searches, saves them and redraws.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut Searches)) {
        if !cx.has_global::<Self>() {
            Self::init(None, cx);
        }
        let this = cx.global_mut::<Self>();
        f(&mut this.searches);
        if let Some(dir) = &this.config_dir
            && let Err(e) = this.searches.save(dir)
        {
            tracing::warn!("cannot save searches: {e}");
        }
        cx.refresh_windows();
    }
}

/// Emitted by the dialogs here when they should close.
pub struct Close;

/// klogg: "Edit search history" (`QInputDialog::getMultiLineText`), one
/// search per line, most recent first.
pub fn edit_history(window: &mut Window, cx: &mut App) {
    let text = SavedSearches::get(cx).history.join("\n");
    let state = cx.new(|cx| {
        let mut s = TextareaState::new(window, cx).rows(14);
        s.set_value(text, window, cx);
        s
    });
    window.open_dialog(cx, move |dialog, _, _| {
        let state = state.clone();
        dialog
            .title(tr!("Search history"))
            .w(px(560.))
            // Enter adds a line.
            .on_ok(|_, _, _| false)
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .child(tr!("One search per line, most recent first")),
                    )
                    .child(Textarea::new(&state).h(px(300.))),
            )
            .footer(ok_cancel("history", move |_, cx| {
                let lines = state.read(cx).value().to_string();
                SavedSearches::update(cx, |s| s.set_history(&lines));
            }))
    });
}

/// klogg: "Save as predefined filter" from the search box: asks for a
/// name and adds the search as a filter.
pub fn save_as_filter(pattern: String, regex: bool, window: &mut Window, cx: &mut App) {
    let name = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Name")));
    let first = std::cell::Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if first.replace(false) {
            name.focus_handle(cx).focus(window, cx);
        }
        let save = {
            let (name, pattern) = (name.clone(), pattern.clone());
            std::rc::Rc::new(move |cx: &mut App| -> bool {
                let name = name.read(cx).value().trim().to_owned();
                if name.is_empty() {
                    return false;
                }
                let filter = PredefinedFilter {
                    name,
                    pattern: pattern.clone(),
                    regex,
                    group: String::new(),
                };
                SavedSearches::update(cx, |s| s.filters.push(filter));
                true
            })
        };
        let on_enter = save.clone();
        let name = name.clone();
        dialog
            .title(tr!("Save as predefined filter"))
            .w(px(480.))
            // Enter saves, as OK does; without a name it does nothing.
            .on_ok(move |_, _, cx| on_enter(cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .child(tr!("Pattern: {pattern}", pattern = pattern)),
                    )
                    .child(Input::new(&name)),
            )
            .footer(ok_cancel("save-filter", move |_, cx| {
                save(cx);
            }))
    });
}

/// Cancel and OK buttons for a dialog; OK runs `ok` and closes it.
fn ok_cancel(id: &'static str, ok: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement {
    h_flex()
        .justify_end()
        .gap_2()
        .children(crate::dialogs::ordered(vec![
            (
                Role::Cancel,
                Button::new(SharedString::from(format!("{id}-cancel")))
                    .label(tr!("Cancel"))
                    .small()
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            ),
            (
                Role::Ok,
                Button::new(SharedString::from(format!("{id}-ok")))
                    .label(tr!("OK"))
                    .small()
                    .primary()
                    .on_click(move |_, window, cx| {
                        ok(window, cx);
                        window.close_dialog(cx);
                    }),
            ),
        ]))
}

/// One row of the predefined filters dialog.
struct FilterRow {
    name: Entity<InputState>,
    /// Its group in the Filters drop-down (#22), empty for none.
    group: Entity<InputState>,
    pattern: Entity<InputState>,
    regex: bool,
}

/// How [`FiltersEditor::import_file`] treats the rows already there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    /// Keep them and add the imported filters that aren't in the list.
    Add,
    /// Replace them, as klogg does.
    Replace,
}

/// klogg: `PredefinedFiltersDialog` (Tools > Predefined filters…): a table
/// of name, group (kloggr only, #22), pattern and "regex"; add, remove, move
/// up and down, sort by group, import and export klogg `.conf` files (all
/// the filters, or one group).
pub struct FiltersEditor {
    rows: Vec<FilterRow>,
    /// The result of the last import or export.
    message: Option<String>,
}

impl EventEmitter<Close> for FiltersEditor {}

impl FiltersEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filters = SavedSearches::get(cx).filters;
        let mut this = Self {
            rows: Vec::new(),
            message: None,
        };
        for f in filters {
            this.push(f, window, cx);
        }
        this
    }

    fn push(&mut self, f: PredefinedFilter, window: &mut Window, cx: &mut Context<Self>) {
        let input = |text: String,
                     placeholder: SharedString,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut s = InputState::new(window, cx).placeholder(placeholder);
                s.set_value(text, window, cx);
                s
            })
        };
        self.rows.push(FilterRow {
            name: input(f.name, tr!("Name"), window, cx),
            group: input(f.group, tr!("None"), window, cx),
            pattern: input(f.pattern, tr!("Pattern"), window, cx),
            regex: f.regex,
        });
    }

    /// The filters as edited; rows without a name or pattern are dropped.
    pub fn filters(&self, cx: &App) -> Vec<PredefinedFilter> {
        self.all_rows(cx)
            .into_iter()
            .filter(|f| !f.name.is_empty() && !f.pattern.is_empty())
            .collect()
    }

    /// Every row, empty or not.
    fn all_rows(&self, cx: &App) -> Vec<PredefinedFilter> {
        self.rows
            .iter()
            .map(|r| PredefinedFilter {
                name: r.name.read(cx).value().trim().to_owned(),
                pattern: r.pattern.read(cx).value().to_string(),
                regex: r.regex,
                group: r.group.read(cx).value().trim().to_owned(),
            })
            .collect()
    }

    /// The groups of the filters, in the order of the Filters drop-down.
    fn groups(&self, cx: &App) -> Vec<String> {
        let (_, groups) = kloggr_core::searches::filter_groups(&self.filters(cx));
        groups.into_iter().map(|(g, _)| g).collect()
    }

    /// Puts the rows in the order of the Filters drop-down: those without a
    /// group, then each group together (#22). The order within each stays.
    pub fn sort_by_group(&mut self, cx: &mut Context<Self>) {
        let (single, groups) = kloggr_core::searches::filter_groups(&self.all_rows(cx));
        let order = single
            .into_iter()
            .chain(groups.into_iter().flat_map(|(_, members)| members));
        let mut rows: Vec<Option<FilterRow>> = self.rows.drain(..).map(Some).collect();
        self.rows = order.filter_map(|i| rows[i].take()).collect();
        cx.notify();
    }

    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.push(
            PredefinedFilter {
                name: String::new(),
                pattern: String::new(),
                regex: true,
                group: String::new(),
            },
            window,
            cx,
        );
        // Ready to type the new filter's name.
        if let Some(row) = self.rows.last() {
            row.name.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr!("Import")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            // With filters in the list, ask whether to add to it or replace
            // it (klogg always replaces: klogg issue #539).
            let answer = this.update_in(cx, |this, window, cx| {
                (!this.filters(cx).is_empty()).then(|| {
                    window.prompt(
                        PromptLevel::Info,
                        &tr!("Import filters from {file}", file = path.display()),
                        Some(&tr!(
                            "Add the imported filters to the list, or replace the list with them?"
                        )),
                        &[
                            gpui::PromptButton::new(tr!("Add to the list")),
                            gpui::PromptButton::new(tr!("Replace the list")),
                            gpui::PromptButton::cancel(tr!("Cancel")),
                        ],
                        cx,
                    )
                })
            });
            let Ok(answer) = answer else {
                return;
            };
            let mode = match answer {
                None => ImportMode::Replace,
                Some(answer) => match answer.await {
                    Ok(0) => ImportMode::Add,
                    Ok(1) => ImportMode::Replace,
                    _ => return,
                },
            };
            this.update_in(cx, |this, window, cx| {
                this.import_file(&path, mode, window, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Reads the filters of a klogg `.conf` file into the rows: replacing
    /// them as klogg does (`importFilters`), or adding those whose pattern
    /// (and regex flag) isn't in the list yet. OK keeps the result.
    pub fn import_file(
        &mut self,
        path: &Path,
        mode: ImportMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filters = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|text| {
                kloggr_core::searches::import_klogg_filters(&text)
                    .ok_or_else(|| tr!("no predefined filters in it").to_string())
            });
        self.message = Some(match filters {
            Ok(filters) if mode == ImportMode::Replace => {
                let n = filters.len();
                self.rows.clear();
                for f in filters {
                    self.push(f, window, cx);
                }
                tr!(
                    "Imported {count} filter(s) from {file}",
                    count = n,
                    file = path.display()
                )
                .to_string()
            }
            Ok(filters) => {
                let mut present: Vec<(String, bool)> = self
                    .filters(cx)
                    .into_iter()
                    .map(|f| (f.pattern, f.regex))
                    .collect();
                let (mut added, mut skipped) = (0, 0);
                for f in filters {
                    let key = (f.pattern.clone(), f.regex);
                    if present.contains(&key) {
                        skipped += 1;
                    } else {
                        present.push(key);
                        self.push(f, window, cx);
                        added += 1;
                    }
                }
                tr!(
                    "Added {count} filter(s) from {file}; {skipped} already in the list",
                    count = added,
                    file = path.display(),
                    skipped = skipped
                )
                .to_string()
            }
            Err(e) => format!("{}: {e}", path.display()),
        });
        cx.notify();
    }

    /// Asks where to export the filters: all of them, or those of `group`.
    fn export(&mut self, group: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let dir = std::env::home_dir().unwrap_or_default();
        let name = match &group {
            Some(group) => format!("{}.conf", file_stem(group)),
            None => "filters.conf".to_owned(),
        };
        let path = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            this.update(cx, |this, cx| this.export_to(path, group.as_deref(), cx))
                .ok();
        })
        .detach();
    }

    /// Writes the rows, or only those of `group`, as a klogg `.conf` file
    /// (klogg adds the extension if missing).
    pub fn export_to(&mut self, mut path: PathBuf, group: Option<&str>, cx: &mut Context<Self>) {
        if path.extension().is_none_or(|e| e != "conf") {
            path.as_mut_os_string().push(".conf");
        }
        let mut filters = self.filters(cx);
        if let Some(group) = group {
            filters.retain(|f| f.group == group);
        }
        let text = kloggr_core::searches::export_klogg_filters(&filters);
        self.message = Some(match std::fs::write(&path, text) {
            Ok(()) => tr!("Exported to {file}", file = path.display()).to_string(),
            Err(e) => format!("{}: {e}", path.display()),
        });
        cx.notify();
    }

    /// OK, or Enter (#182).
    pub fn ok(&mut self, cx: &mut Context<Self>) -> bool {
        self.apply(cx);
        cx.emit(Close);
        false
    }

    pub fn apply(&mut self, cx: &mut Context<Self>) {
        let filters = self.filters(cx);
        SavedSearches::update(cx, |s| s.filters = filters);
    }
}

/// The widths of the Name and Group columns of the filters dialog.
const NAME_WIDTH: gpui::Pixels = px(170.);
const GROUP_WIDTH: gpui::Pixels = px(120.);

impl FiltersEditor {
    /// Export…: with groups, a drop-down to export all the filters or one
    /// group (#22).
    fn export_button(&self, groups: Vec<String>, cx: &mut Context<Self>) -> impl IntoElement {
        let button = Button::new("filter-export").label(tr!("Export…")).small();
        if groups.is_empty() {
            return button
                .on_click(cx.listener(|this, _, window, cx| this.export(None, window, cx)))
                .into_any_element();
        }
        let this = cx.entity().downgrade();
        button
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                let export = |group: Option<String>| {
                    let this = this.clone();
                    move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                        let group = group.clone();
                        this.update(cx, |this, cx| this.export(group, window, cx))
                            .ok();
                    }
                };
                menu = menu
                    .item(PopupMenuItem::new(tr!("All Filters…")).on_click(export(None)))
                    .separator();
                for group in &groups {
                    menu = menu.item(
                        PopupMenuItem::new(tr!("Group \"{group}\"…", group = group))
                            .on_click(export(Some(group.clone()))),
                    );
                }
                menu
            })
            .into_any_element()
    }
}

impl Render for FiltersEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let n = self.rows.len();
        let groups = self.groups(cx);
        let rows = self.rows.iter().enumerate().map(|(i, row)| {
            let id = |what: &str| SharedString::from(format!("filter-{what}-{i}"));
            h_flex()
                .gap_2()
                .py_0p5()
                .child(div().w(NAME_WIDTH).child(Input::new(&row.name).small()))
                .child(div().w(GROUP_WIDTH).child(Input::new(&row.group).small()))
                .child(div().flex_1().child(Input::new(&row.pattern).small()))
                .child(
                    Checkbox::new(id("regex"))
                        .label(tr!("Regex"))
                        .checked(row.regex)
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            this.rows[i].regex = *on;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new(id("up"))
                        .icon(Lucide::ArrowUp)
                        .small()
                        .outline()
                        .tooltip(tr!("Move up"))
                        .disabled(i == 0)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if i > 0 {
                                this.rows.swap(i, i - 1);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    Button::new(id("down"))
                        .icon(Lucide::ArrowDown)
                        .small()
                        .outline()
                        .tooltip(tr!("Move down"))
                        .disabled(i + 1 == n)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if i + 1 < n {
                                this.rows.swap(i, i + 1);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    Button::new(id("remove"))
                        .icon(Lucide::Trash)
                        .small()
                        .outline()
                        .tooltip(tr!("Remove"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.rows.remove(i);
                            cx.notify();
                        })),
                )
        });
        v_flex()
            .gap_2()
            .child(
                // The headers inside the list's border, above their fields.
                v_flex()
                    .h(px(330.))
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .p_2()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .text_sm()
                            .text_color(muted)
                            .child(div().w(NAME_WIDTH).child(tr!("Name")))
                            .child(div().w(GROUP_WIDTH).child(tr!("Group")))
                            .child(div().flex_1().child(tr!("Pattern"))),
                    )
                    .child(
                        v_flex()
                            .id("filter-rows")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .when(n == 0, |list| {
                                list.child(crate::highlighters_dialog::empty_hint(
                                    tr!("No filters yet: click Add"),
                                    cx,
                                ))
                            })
                            .children(rows),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("filter-add")
                            .label(tr!("Add"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    )
                    .child(
                        Button::new("filter-sort")
                            .label(tr!("Sort by group"))
                            .small()
                            .tooltip(tr!("Put the filters of each group together"))
                            .disabled(groups.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.sort_by_group(cx))),
                    )
                    .child(
                        Button::new("filter-import")
                            .label(tr!("Import…"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.import(window, cx))),
                    )
                    .child(self.export_button(groups, cx))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(muted)
                            .truncate()
                            .children(self.message.clone()),
                    )
                    .children(crate::dialogs::ordered(vec![
                        (
                            Role::Cancel,
                            Button::new("filters-cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
                        ),
                        (
                            Role::Ok,
                            Button::new("filters-ok")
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

/// Opens the predefined filters dialog.
pub fn edit_filters(window: &mut Window, cx: &mut App) {
    let editor = cx.new(|cx| FiltersEditor::new(window, cx));
    window
        .subscribe(&editor, cx, |_, _: &Close, window, cx| {
            window.close_dialog(cx)
        })
        .detach();
    crate::dialogs::open_editor(
        tr!("Predefined filters"),
        860.,
        editor,
        |e, _, cx| e.update(cx, |e, cx| e.ok(cx)),
        window,
        cx,
    );
}

/// A group's name as a file name: the characters Windows forbids in a file
/// name (and `/` elsewhere), and control characters, become `_`; trailing
/// dots and spaces go, which Windows drops.
fn file_stem(group: &str) -> String {
    let stem: String = group
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        "filters".to_owned()
    } else {
        stem.to_owned()
    }
}
#[cfg(test)]
mod tests {
    /// Export's default file name for a group.
    #[test]
    fn group_file_names() {
        assert_eq!(super::file_stem("Network"), "Network");
        assert_eq!(super::file_stem("a/b\\c: d*?\"<>|"), "a_b_c_ d______");
        assert_eq!(super::file_stem("dots. "), "dots");
        assert_eq!(super::file_stem("..."), "filters");
    }

    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    #[gpui::test]
    fn filters_import_and_export(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            SavedSearches::init(None, cx);
            SavedSearches::update(cx, |s| {
                s.filters = vec![
                    PredefinedFilter {
                        name: "Errors".into(),
                        pattern: "ERROR|FATAL".into(),
                        regex: true,
                        group: String::new(),
                    },
                    PredefinedFilter {
                        name: "Timeouts".into(),
                        pattern: "timed out".into(),
                        regex: false,
                        group: "Network".into(),
                    },
                ]
            });
        });
        let (editor, cx): (Entity<FiltersEditor>, &mut VisualTestContext) =
            cx.add_window_view(FiltersEditor::new);
        let dir = std::env::temp_dir().join(format!("kloggr-filters-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        // Export adds klogg's extension; the group goes in a key of its own.
        editor.update(cx, |e, cx| e.export_to(dir.join("mine"), None, cx));
        let exported = dir.join("mine.conf");
        let text = std::fs::read_to_string(&exported).unwrap();
        assert!(text.starts_with("[PredefinedFiltersCollection]"));
        assert!(text.contains("filters\\2\\group=Network"), "{text}");
        assert!(text.contains("filters\\size=2"), "{text}");

        // One group only (#22), and importing it keeps the group.
        let network = dir.join("network.conf");
        editor.update(cx, |e, cx| {
            e.export_to(network.clone(), Some("Network"), cx)
        });
        let text = std::fs::read_to_string(&network).unwrap();
        assert!(text.contains("filters\\size=1"), "{text}");
        let imported = kloggr_core::searches::import_klogg_filters(&text).unwrap();
        assert_eq!(imported[0].name, "Timeouts");
        assert_eq!(imported[0].group, "Network");

        // Replace replaces the rows (klogg does too); OK would keep them.
        let other = dir.join("other.conf");
        std::fs::write(
            &other,
            "[PredefinedFiltersCollection]\nversion=1\nfilters\\1\\name=Warn\n\
             filters\\1\\filter=WARN\nfilters\\1\\regex=false\nfilters\\size=1\n",
        )
        .unwrap();
        editor.update_in(cx, |e, window, cx| {
            e.import_file(&other, ImportMode::Replace, window, cx)
        });
        let filters = editor.read_with(cx, |e, cx| e.filters(cx));
        assert_eq!(
            filters,
            [PredefinedFilter {
                name: "Warn".into(),
                pattern: "WARN".into(),
                regex: false,
                group: String::new(),
            }]
        );
        assert!(cx.update(|_, cx| SavedSearches::get(cx).filters[0].name == "Errors"));

        // Add keeps the rows and adds the filters not already in the list
        // (same pattern and regex flag, whatever the name).
        editor.update_in(cx, |e, window, cx| {
            e.import_file(&exported, ImportMode::Add, window, cx);
            e.import_file(&other, ImportMode::Add, window, cx);
        });
        let filters = editor.read_with(cx, |e, cx| e.filters(cx));
        let names: Vec<&str> = filters.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Warn", "Errors", "Timeouts"]);
        let message = editor.read_with(cx, |e, _| e.message.clone().unwrap());
        assert!(message.starts_with("Added 0 filter(s)"), "{message}");
        assert!(message.ends_with("1 already in the list"), "{message}");
        editor.update_in(cx, |e, window, cx| {
            e.import_file(&other, ImportMode::Replace, window, cx)
        });

        // A file without filters leaves the rows and says why.
        editor.update_in(cx, |e, window, cx| {
            e.import_file(&exported.with_extension("txt"), ImportMode::Add, window, cx)
        });
        assert_eq!(editor.read_with(cx, |e, cx| e.filters(cx)).len(), 1);
        let message = editor.read_with(cx, |e, _| e.message.clone().unwrap());
        assert!(message.contains("mine.txt"), "{message}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Sort by group puts each group together, in the order of the Filters
    /// drop-down, keeping the order within each (#22).
    #[gpui::test]
    fn sort_by_group(cx: &mut TestAppContext) {
        let filter = |name: &str, group: &str| PredefinedFilter {
            name: name.into(),
            pattern: name.into(),
            regex: true,
            group: group.into(),
        };
        cx.update(|cx| {
            gpui_component::init(cx);
            SavedSearches::init(None, cx);
            SavedSearches::update(cx, |s| {
                s.filters = vec![
                    filter("DNS", "Network"),
                    filter("Errors", ""),
                    filter("Slow SQL", "Database"),
                    filter("Timeouts", "Network"),
                    filter("Warnings", ""),
                ]
            });
        });
        let (editor, cx): (Entity<FiltersEditor>, &mut VisualTestContext) =
            cx.add_window_view(FiltersEditor::new);
        editor.update(cx, |e, cx| {
            assert_eq!(e.groups(cx), ["Network", "Database"]);
            e.sort_by_group(cx);
            let names: Vec<String> = e.filters(cx).into_iter().map(|f| f.name).collect();
            assert_eq!(names, ["Errors", "Warnings", "DNS", "Timeouts", "Slow SQL"]);
            e.apply(cx);
        });
        let saved = cx.update(|_, cx| SavedSearches::get(cx).filters);
        assert_eq!(saved[2].group, "Network");
    }

    /// Add focuses the new row's name (issue #92).
    #[gpui::test]
    fn add_focuses_the_new_name(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            SavedSearches::init(None, cx);
        });
        let (editor, cx): (Entity<FiltersEditor>, &mut VisualTestContext) =
            cx.add_window_view(FiltersEditor::new);
        cx.run_until_parked();
        assert!(cx.debug_bounds("empty-hint").is_some(), "issue #108");
        editor.update_in(cx, |e, window, cx| e.add(window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("empty-hint").is_none());
        editor.update_in(cx, |e, window, cx| {
            assert_eq!(e.rows.len(), 1);
            assert!(e.rows[0].name.focus_handle(cx).is_focused(window));
        });
    }
}
