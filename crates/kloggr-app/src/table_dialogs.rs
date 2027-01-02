//! Table mode's dialogs (#53):
//! - **Table Columns**: the current tab's columns: shown, order, widths,
//!   and Reset to the format's own.
//! - **Table Formats** (Tools > Table Formats…, Format ▾ > Manage
//!   Formats…, the header's Edit Format…): the formats, the user's first,
//!   then the built-in ones (read-only, but they can be duplicated), with
//!   an editor, a live preview on the open file's lines, and Import and
//!   Export as TOML. Changes apply on OK (owner, 2027-01-02).

use std::path::PathBuf;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::radio::{Radio, RadioGroup};
use gpui_component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use kloggr_core::format::time::TimeLayout;
use kloggr_core::format::{
    self, ColumnSpec, Continuation, Format, Formats, Kind, MAX_COLUMNS, Parser,
};

use crate::crawler::Crawler;
use crate::dialogs::Role;
use crate::icons::Lucide;
use crate::table::TableFormats;
use crate::tr;

/// Emitted by the dialogs here when they should close.
pub struct Close;

// ---------------------------------------------------------------------------
// Table Columns

struct ColumnRow {
    field: usize,
    name: String,
    shown: bool,
    /// Empty: fitted to the values.
    width: Entity<InputState>,
}

/// The Table Columns dialog's content.
pub struct ColumnsEditor {
    crawler: Entity<Crawler>,
    format: String,
    rows: Vec<ColumnRow>,
    /// The table has the format's own columns: nothing to reset.
    default_layout: bool,
}

impl EventEmitter<Close> for ColumnsEditor {}

impl ColumnsEditor {
    fn new(crawler: Entity<Crawler>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut rows = Vec::new();
        let mut format = String::new();
        let mut default_layout = true;
        let main = crawler.read(cx).main_view().clone();
        if let Some(t) = main.read(cx).table() {
            format = t.format().name.clone();
            default_layout = t.is_default_layout();
            let names: Vec<String> = t.names().iter().map(|n| (*n).to_owned()).collect();
            let items: Vec<(usize, bool, Option<usize>, usize)> = t
                .order()
                .iter()
                .map(|&(k, hidden)| (k, hidden, t.manual_width(k), t.width(k)))
                .collect();
            for (k, hidden, manual, fitted) in items {
                let width = cx.new(|cx| {
                    let mut s = InputState::new(window, cx)
                        .placeholder(tr!("fit ({width})", width = fitted));
                    if let Some(w) = manual {
                        s.set_value(w.to_string(), window, cx);
                    }
                    s
                });
                rows.push(ColumnRow {
                    field: k,
                    name: names[k].clone(),
                    shown: !hidden,
                    width,
                });
            }
        }
        Self {
            crawler,
            format,
            rows,
            default_layout,
        }
    }

    /// Whether row `i`'s width is neither empty (fitted) nor a number of
    /// characters.
    fn bad_width(&self, i: usize, cx: &App) -> bool {
        let text = self.rows[i].width.read(cx).value().trim().to_owned();
        !text.is_empty() && text.parse::<usize>().ok().is_none_or(|w| w == 0)
    }

    /// The last shown row: it runs to the end of the line, so it has no
    /// width.
    fn last_shown(&self) -> Option<usize> {
        self.rows.iter().rposition(|r| r.shown)
    }

    /// OK: the order, the shown columns and the widths, kept for the format.
    /// Refused while a width isn't a number.
    pub fn ok(&mut self, cx: &mut Context<Self>) -> bool {
        if (0..self.rows.len()).any(|i| self.bad_width(i, cx)) {
            return false;
        }
        let order: Vec<(usize, bool)> = self.rows.iter().map(|r| (r.field, !r.shown)).collect();
        let widths: Vec<(usize, Option<usize>)> = self
            .rows
            .iter()
            .map(|r| {
                let text = r.width.read(cx).value().trim().to_owned();
                (r.field, text.parse::<usize>().ok().filter(|w| *w > 0))
            })
            .collect();
        let crawler = self.crawler.clone();
        let log = crawler.read(cx).log.clone();
        let main = crawler.read(cx).main_view().clone();
        main.update(cx, |v, cx| {
            v.update_table(
                |t| {
                    t.set_order(order);
                    for (field, width) in widths {
                        match width {
                            Some(w) => t.set_width(field, w),
                            None if t.manual_width(field).is_some() => {
                                if let Some(log) = &log {
                                    t.fit(field, log);
                                }
                            }
                            None => {}
                        }
                    }
                },
                cx,
            )
        });
        crawler.update(cx, |c, cx| c.save_table_layout(cx));
        cx.emit(Close);
        false
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.crawler.update(cx, |c, cx| c.reset_table_layout(cx));
        cx.emit(Close);
    }
}

impl Render for ColumnsEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted, danger) = (
            cx.theme().border,
            cx.theme().muted_foreground,
            cx.theme().danger,
        );
        let n = self.rows.len();
        let shown = self.rows.iter().filter(|r| r.shown).count();
        let last_shown = self.last_shown();
        let bad: Vec<bool> = (0..n).map(|i| self.bad_width(i, cx)).collect();
        let any_bad = bad.contains(&true);
        let rows = self.rows.iter().enumerate().map(|(i, row)| {
            let id = |what: &str| SharedString::from(format!("column-{what}-{i}"));
            h_flex()
                .gap_2()
                .py_0p5()
                .child(
                    Checkbox::new(id("shown"))
                        .checked(row.shown)
                        // The last shown column stays.
                        .disabled(row.shown && shown <= 1)
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            this.rows[i].shown = *on;
                            cx.notify();
                        })),
                )
                .child(div().flex_1().text_sm().truncate().child(row.name.clone()))
                .child(div().w(px(110.)).map(|d| {
                    if Some(i) == last_shown {
                        // The last column runs to the end of the line.
                        d.text_sm().text_color(muted).child(tr!("rest of the line"))
                    } else {
                        let input = Input::new(&row.width).small();
                        d.child(if bad[i] {
                            input.focus_bordered(false).border_color(danger)
                        } else {
                            input
                        })
                    }
                }))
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
        });
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child(tr!("Format: {name}", name = self.format.clone())),
            )
            .child(
                v_flex()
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
                            .child(div().w(px(16.)).child(""))
                            .child(div().flex_1().child(tr!("Column")))
                            .child(div().w(px(110.)).child(tr!("Width")))
                            .child(div().w(px(56.))),
                    )
                    .child(
                        v_flex()
                            .id("column-rows")
                            .max_h(px(360.))
                            .overflow_y_scroll()
                            .children(rows),
                    ),
            )
            .when(any_bad, |d| {
                d.child(
                    div()
                        .text_sm()
                        .text_color(danger)
                        .child(tr!("A width is a number of characters, or empty to fit.")),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("columns-reset")
                            .label(tr!("Reset to the Format's Columns"))
                            .small()
                            .disabled(self.default_layout)
                            .on_click(cx.listener(|this, _, _, cx| this.reset(cx))),
                    )
                    .child(div().flex_1())
                    .children(crate::dialogs::ordered(vec![
                        (
                            Role::Cancel,
                            Button::new("columns-cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
                        ),
                        (
                            Role::Ok,
                            Button::new("columns-ok")
                                .label(tr!("OK"))
                                .small()
                                .primary()
                                .disabled(any_bad)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ok(cx);
                                })),
                        ),
                    ])),
            )
    }
}

/// Tools > Table Columns…: the columns of the tab's table.
pub fn open_columns(crawler: Entity<Crawler>, window: &mut Window, cx: &mut App) {
    if crawler.read(cx).main_view().read(cx).table().is_none() {
        return;
    }
    let editor = cx.new(|cx| ColumnsEditor::new(crawler, window, cx));
    window
        .subscribe(&editor, cx, |_, _: &Close, window, cx| {
            window.close_dialog(cx)
        })
        .detach();
    crate::dialogs::open_editor(
        tr!("Table columns"),
        520.,
        editor,
        |e, _, cx| e.update(cx, |e, cx| e.ok(cx)),
        window,
        cx,
    );
}

// ---------------------------------------------------------------------------
// Table Formats

/// How a format splits its lines, in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Splitter {
    Regex,
    Separator,
    Spaces,
}

impl Splitter {
    fn of(f: &Format) -> Self {
        if f.separator.is_some() {
            Self::Separator
        } else if f.whitespace {
            Self::Spaces
        } else {
            Self::Regex
        }
    }
}

/// A column of the selected format, in the editor: its name (typed for a
/// separator or spaces; a regex's group otherwise) and time layout.
struct ColumnEdit {
    name: Entity<InputState>,
    layout: Entity<InputState>,
}

/// How many of the preview's lines split.
const PREVIEW_ROWS: usize = 12;

/// The Table Formats dialog's content.
pub struct FormatsEditor {
    /// The user's formats as edited; built-in ones from [`format::builtin`].
    formats: Formats,
    builtin: Vec<Format>,
    /// The id of the format shown in the editor.
    selected: String,
    name: Entity<InputState>,
    files: Entity<InputState>,
    pattern: Entity<InputState>,
    separator: Entity<InputState>,
    max_columns: Entity<InputState>,
    columns: Vec<ColumnEdit>,
    /// The open file's lines (decoded), for the preview.
    lines: Vec<String>,
    /// The result of the last import or export.
    message: Option<String>,
    _subscriptions: Vec<Subscription>,
    /// Inputs are being filled from the format: their Change events
    /// mustn't write back.
    loading: bool,
    /// The errors and the preview, worked out again only when the formats
    /// or the selection change, not on every redraw.
    computed: Option<Computed>,
    /// How many times [`Self::compute`] computed, for tests.
    #[cfg(test)]
    computes: usize,
}

struct Computed {
    formats: Formats,
    selected: String,
    errors: Vec<(String, String)>,
    preview: Option<Result<Preview, String>>,
}

impl EventEmitter<Close> for FormatsEditor {}

impl FormatsEditor {
    pub fn new(
        id: Option<String>,
        lines: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let formats = TableFormats::formats(cx);
        let builtin = format::builtin();
        let input = |placeholder: SharedString, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let name = input(tr!("Name"), window, cx);
        // Examples, not translated.
        let files = input("**/app*.log, **/logs/*.txt".into(), window, cx);
        let pattern = input(
            r"(?P<time>\S+ \S+) (?P<level>\w+) (?P<message>.*)".into(),
            window,
            cx,
        );
        let separator = input(tr!("| or ; or \\t"), window, cx);
        let max_columns = input(tr!("columns"), window, cx);
        let mut subs = Vec::new();
        for i in [&name, &files, &pattern, &separator, &max_columns] {
            subs.push(
                cx.subscribe_in(i, window, |this, _, e: &InputEvent, window, cx| {
                    if let InputEvent::Change = e {
                        this.edited(window, cx);
                    }
                }),
            );
        }
        let selected = id
            .filter(|id| formats.by_id(id).is_some())
            .or_else(|| formats.formats.first().map(|f| f.id.clone()))
            .or_else(|| builtin.first().map(|f| f.id.clone()))
            .unwrap_or_default();
        let mut this = Self {
            formats,
            builtin,
            selected: String::new(),
            name,
            files,
            pattern,
            separator,
            max_columns,
            columns: Vec::new(),
            lines,
            message: None,
            _subscriptions: subs,
            loading: false,
            computed: None,
            #[cfg(test)]
            computes: 0,
        };
        this.select(selected, window, cx);
        this
    }

    /// The format with id `id`, the user's or built-in.
    fn format(&self, id: &str) -> Option<&Format> {
        self.formats
            .formats
            .iter()
            .chain(&self.builtin)
            .find(|f| f.id == id)
    }

    fn current(&self) -> Option<&Format> {
        self.format(&self.selected)
    }

    fn is_user(&self, id: &str) -> bool {
        self.formats.formats.iter().any(|f| f.id == id)
    }

    fn select(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = id;
        self.load(window, cx);
        cx.notify();
    }

    /// Fills the inputs from the selected format.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.current().cloned() else {
            return;
        };
        self.loading = true;
        let set = |input: &Entity<InputState>,
                   text: String,
                   window: &mut Window,
                   cx: &mut Context<Self>| {
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        };
        set(&self.name, f.name.clone(), window, cx);
        set(&self.files, f.file_patterns.join(", "), window, cx);
        set(
            &self.pattern,
            f.pattern.clone().unwrap_or_default(),
            window,
            cx,
        );
        set(
            &self.separator,
            f.separator.clone().unwrap_or_default().replace('\t', "\\t"),
            window,
            cx,
        );
        set(
            &self.max_columns,
            f.max_columns.map(|n| n.to_string()).unwrap_or_default(),
            window,
            cx,
        );
        self.loading = false;
        self.load_columns(window, cx);
    }

    /// The columns' inputs, from the selected format's parser (or its
    /// saved columns when it doesn't build).
    fn load_columns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.current().cloned() else {
            return;
        };
        let names: Vec<String> = match Parser::new(f.clone()) {
            Ok(p) => p.columns().iter().map(|c| c.name.clone()).collect(),
            // While a user format doesn't build (a layout being typed),
            // its rows stay, or the box being typed in would go.
            Err(_) if !self.columns.is_empty() && self.is_user(&f.id) => return,
            Err(_) => f.columns.iter().map(|c| c.name.clone()).collect(),
        };
        let same = names.len() == self.columns.len()
            && names
                .iter()
                .zip(&self.columns)
                .all(|(n, c)| c.name.read(cx).value().as_ref() == n.as_str());
        if same {
            return;
        }
        self.loading = true;
        let mut columns = Vec::new();
        for (k, name) in names.iter().enumerate() {
            let spec = spec_of(&f, k, name);
            let (name_input, layout) = (
                cx.new(|cx| InputState::new(window, cx)),
                cx.new(|cx| InputState::new(window, cx).placeholder(tr!("any usual layout"))),
            );
            name_input.update(cx, |s, cx| s.set_value(name.clone(), window, cx));
            layout.update(cx, |s, cx| {
                s.set_value(
                    spec.and_then(|s| s.layout.clone()).unwrap_or_default(),
                    window,
                    cx,
                )
            });
            for i in [&name_input, &layout] {
                self._subscriptions.push(cx.subscribe_in(
                    i,
                    window,
                    |this, _, e: &InputEvent, window, cx| {
                        if let InputEvent::Change = e {
                            this.edited(window, cx);
                        }
                    },
                ));
            }
            columns.push(ColumnEdit {
                name: name_input,
                layout,
            });
        }
        self.columns = columns;
        self.loading = false;
    }

    /// An input changed: the selected user format takes its text.
    fn edited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || !self.is_user(&self.selected) {
            return;
        }
        let Some(mut f) = self.current().cloned() else {
            return;
        };
        let text = |i: &Entity<InputState>, cx: &Context<Self>| i.read(cx).value().to_string();
        f.name = text(&self.name, cx);
        f.file_patterns = text(&self.files, cx)
            .split(',')
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty())
            .collect();
        match Splitter::of(&f) {
            Splitter::Regex => f.pattern = Some(text(&self.pattern, cx)),
            Splitter::Separator => {
                f.separator = Some(text(&self.separator, cx).replace("\\t", "\t"));
            }
            Splitter::Spaces => {}
        }
        f.max_columns = text(&self.max_columns, cx).trim().parse().ok();
        // The columns' names (separator, spaces) and time layouts.
        let regex = Splitter::of(&f) == Splitter::Regex;
        let mut specs: Vec<ColumnSpec> = Vec::new();
        for (k, c) in self.columns.iter().enumerate() {
            let name = c.name.read(cx).value().trim().to_owned();
            let old = spec_of(&f, k, &name).cloned().unwrap_or_default();
            let layout = c.layout.read(cx).value().trim().to_owned();
            specs.push(ColumnSpec {
                name: if name.is_empty() {
                    format!("column {}", k + 1)
                } else {
                    name
                },
                layout: (!layout.is_empty()).then_some(layout),
                ..old
            });
        }
        if regex {
            // Only the groups with settings are saved: the others are text
            // columns anyway.
            specs.retain(|s| s.kind != Kind::Text || s.layout.is_some() || s.hidden);
        }
        f.columns = specs;
        if let Some(slot) = self.formats.formats.iter_mut().find(|x| x.id == f.id) {
            *slot = f;
        }
        self.load_columns(window, cx);
        cx.notify();
    }

    /// Changes the selected user format with `change`.
    fn change(
        &mut self,
        change: impl FnOnce(&mut Format),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.selected.clone();
        if let Some(f) = self.formats.formats.iter_mut().find(|f| f.id == id) {
            change(f);
            self.load(window, cx);
            cx.notify();
        }
    }

    fn set_splitter(&mut self, s: Splitter, window: &mut Window, cx: &mut Context<Self>) {
        self.change(
            |f| {
                let (pattern, sep) = (f.pattern.take(), f.separator.take());
                f.whitespace = false;
                match s {
                    Splitter::Regex => {
                        f.pattern = Some(pattern.unwrap_or_default());
                    }
                    Splitter::Separator => f.separator = Some(sep.unwrap_or_else(|| "|".into())),
                    Splitter::Spaces => f.whitespace = true,
                }
                if s != Splitter::Regex && f.columns.is_empty() && f.max_columns.is_none() {
                    f.max_columns = Some(3);
                }
            },
            window,
            cx,
        );
    }

    /// Sets column `k`'s type, or whether it is hidden by default.
    fn set_column(
        &mut self,
        k: usize,
        kind: Option<Kind>,
        hidden: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self
            .columns
            .get(k)
            .map(|c| c.name.read(cx).value().to_string())
        else {
            return;
        };
        self.change(
            |f| {
                let regex = Splitter::of(f) == Splitter::Regex;
                let i = if regex {
                    f.columns.iter().position(|c| c.name == name)
                } else {
                    (k < f.columns.len()).then_some(k)
                };
                let i = match i {
                    Some(i) => i,
                    None => {
                        if !regex {
                            while f.columns.len() < k {
                                let n = f.columns.len() + 1;
                                f.columns.push(ColumnSpec {
                                    name: format!("column {n}"),
                                    ..Default::default()
                                });
                            }
                        }
                        f.columns.push(ColumnSpec {
                            name: name.clone(),
                            ..Default::default()
                        });
                        f.columns.len() - 1
                    }
                };
                if let Some(kind) = kind {
                    f.columns[i].kind = kind;
                }
                if let Some(hidden) = hidden {
                    f.columns[i].hidden = hidden;
                }
            },
            window,
            cx,
        );
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.formats.add(Format {
            name: tr!("New format").to_string(),
            pattern: Some(r"^(?P<time>\S+ \S+) (?P<level>\w+) (?P<message>.*)$".into()),
            ..Format::default()
        });
        self.select(id, window, cx);
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.current().cloned() else {
            return;
        };
        let names: Vec<String> = self
            .formats
            .formats
            .iter()
            .chain(&self.builtin)
            .map(|f| f.name.clone())
            .collect();
        let taken: Vec<&str> = names.iter().map(String::as_str).collect();
        let id = self.formats.add(f.duplicate(&taken));
        self.select(id, window, cx);
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.selected.clone();
        let i = self.formats.formats.iter().position(|f| f.id == id);
        if self.formats.remove(&id) {
            let next = i
                .and_then(|i| {
                    self.formats
                        .formats
                        .get(i.min(self.formats.formats.len().saturating_sub(1)))
                })
                .map(|f| f.id.clone())
                .or_else(|| self.builtin.first().map(|f| f.id.clone()))
                .unwrap_or_default();
            self.select(next, window, cx);
        }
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
            this.update_in(cx, |this, window, cx| this.import_file(&path, window, cx))
                .ok();
        })
        .detach();
    }

    /// Adds the formats of a TOML file as the user's.
    pub fn import_file(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let read = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| format::import_text(&t).map_err(|e| e.to_string()));
        self.message = Some(match read {
            Ok(list) if list.is_empty() => {
                tr!("{file} holds no formats", file = path.display()).to_string()
            }
            Ok(list) => {
                let n = list.len();
                let mut last = None;
                for f in list {
                    last = Some(self.formats.add(Format {
                        id: String::new(),
                        ..f
                    }));
                }
                if let Some(id) = last {
                    self.select(id, window, cx);
                }
                tr!("Imported {count} format(s)", count = n).to_string()
            }
            Err(e) => format!("{}: {e}", path.display()),
        });
        cx.notify();
    }

    fn export(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let dir = dirs_home();
        let name = if all {
            "formats.toml".to_owned()
        } else {
            format!(
                "{}.toml",
                file_stem(&self.current().map(|f| f.name.clone()).unwrap_or_default())
            )
        };
        let path = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            this.update(cx, |this, cx| this.export_to(path, all, cx))
                .ok();
        })
        .detach();
    }

    /// Writes the selected format, or all of the user's, as TOML.
    pub fn export_to(&mut self, mut path: PathBuf, all: bool, cx: &mut Context<Self>) {
        if path.extension().is_none() {
            path.as_mut_os_string().push(".toml");
        }
        let list: Vec<Format> = if all {
            self.formats.formats.clone()
        } else {
            self.current().cloned().into_iter().collect()
        };
        let text = format::export_text(&list);
        self.message = Some(match std::fs::write(&path, text) {
            Ok(()) => tr!("Exported to {file}", file = path.display()).to_string(),
            Err(e) => format!("{}: {e}", path.display()),
        });
        cx.notify();
    }

    /// The errors of the user's formats, the selected one's first.
    /// Fills [`Self::computed`] for the current formats and selection.
    fn compute(&mut self) -> &Computed {
        let fresh = self
            .computed
            .as_ref()
            .is_some_and(|c| c.formats == self.formats && c.selected == self.selected);
        if !fresh {
            #[cfg(test)]
            {
                self.computes += 1;
            }
            self.computed = Some(Computed {
                formats: self.formats.clone(),
                selected: self.selected.clone(),
                errors: self.errors(),
                preview: self.current().map(|f| preview(f, &self.lines)),
            });
        }
        self.computed.as_ref().expect("just filled")
    }

    fn errors(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .formats
            .formats
            .iter()
            .filter_map(|f| {
                Parser::new(f.clone())
                    .err()
                    .map(|e| (f.id.clone(), e.to_string()))
            })
            .collect();
        out.sort_by_key(|(id, _)| *id != self.selected);
        out
    }

    /// OK: the formats as edited are saved; greyed while one can't be used.
    pub fn ok(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.errors().is_empty() {
            return false;
        }
        let mut formats = self.formats.clone();
        // Names stay unique (a format typed with a taken name gets " (2)").
        for f in formats.formats.clone() {
            formats.update(f);
        }
        // Only the formats: a column layout changed in a tab while the
        // dialog was open stays. Layouts of deleted formats go.
        TableFormats::update(cx, move |f| {
            f.formats = formats.formats;
            f.sanitize();
        });
        cx.emit(Close);
        false
    }
}

/// The saved settings of column `k` named `name` of `f`: by name for a
/// regex's groups, else by position.
fn spec_of<'f>(f: &'f Format, k: usize, name: &str) -> Option<&'f ColumnSpec> {
    if Splitter::of(f) == Splitter::Regex {
        f.columns.iter().find(|c| c.name == name)
    } else {
        f.columns.get(k)
    }
}

fn dirs_home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// A format's name as a file name.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim_matches(['.', ' ']);
    if stem.is_empty() {
        "format".into()
    } else {
        stem.into()
    }
}

/// The preview of `f` on `lines`: the rows (each column's text, or the
/// whole line when it doesn't split), the count of lines that split, and
/// the first time value each time column can't read.
struct Preview {
    names: Vec<String>,
    /// Each line, with its cells if it splits.
    rows: Vec<(String, Option<Vec<String>>)>,
    split: usize,
    total: usize,
    bad_times: Vec<(String, String)>,
}

/// The preview shows this much of a line or a cell: enough for its columns,
/// and a huge line isn't shaped whole.
const PREVIEW_CHARS: usize = 300;

fn shown(text: &str) -> String {
    match text.char_indices().nth(PREVIEW_CHARS) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_owned(),
    }
}

fn preview(f: &Format, lines: &[String]) -> Result<Preview, String> {
    let parser = Parser::new(f.clone()).map_err(|e| e.to_string())?;
    let names: Vec<String> = parser.columns().iter().map(|c| c.name.clone()).collect();
    let (mut scratch, mut fields) = (parser.scratch(), Vec::new());
    let mut rows = Vec::new();
    let mut split = 0;
    let mut total = 0;
    let mut bad_times: Vec<(String, String)> = Vec::new();
    for line in lines.iter().filter(|l| !l.trim().is_empty()) {
        total += 1;
        let ok = parser.fields_with(line.as_bytes(), &mut scratch, &mut fields);
        if ok {
            split += 1;
            for (k, c) in parser.columns().iter().enumerate() {
                if c.kind == Kind::Time
                    && let Some(Some(r)) = fields.get(k)
                    && c.time_key(&line.as_bytes()[r.clone()]).is_none()
                    && !bad_times.iter().any(|(n, _)| *n == c.name)
                {
                    bad_times.push((c.name.clone(), shown(&line[r.clone()])));
                }
            }
        }
        if rows.len() < PREVIEW_ROWS {
            let cells = ok.then(|| {
                fields
                    .iter()
                    .map(|r| r.clone().map_or(String::new(), |r| shown(&line[r])))
                    .collect()
            });
            rows.push((shown(line), cells));
        }
    }
    Ok(Preview {
        names,
        rows,
        split,
        total,
        bad_times,
    })
}

impl Render for FormatsEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, danger, warning, selection) = (
            theme.border,
            theme.muted_foreground,
            theme.danger,
            theme.warning,
            theme.list_active,
        );
        let editable = self.is_user(&self.selected);
        let current = self.current().cloned();
        let errors = self.compute().errors.clone();
        // The list: the user's formats, then the built-in ones.
        let item = |f: &Format, builtin: bool, cx: &mut Context<Self>| {
            let id = f.id.clone();
            let selected = id == self.selected;
            let broken = errors.iter().any(|(e, _)| *e == id);
            h_flex()
                .id(SharedString::from(format!("format-{id}")))
                .px_2()
                .py_0p5()
                .gap_1()
                .rounded_sm()
                .when(selected, |d| d.bg(selection))
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .truncate()
                        .when(broken, |d| d.text_color(danger))
                        .child(f.name.clone()),
                )
                .when(builtin, |d| {
                    d.child(
                        gpui_component::Icon::new(Lucide::Lock)
                            .small()
                            .text_color(muted),
                    )
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.select(id.clone(), window, cx)),
                )
        };
        let user: Vec<_> = self
            .formats
            .formats
            .clone()
            .iter()
            .map(|f| item(f, false, cx).into_any_element())
            .collect();
        let builtin: Vec<_> = self
            .builtin
            .clone()
            .iter()
            .map(|f| item(f, true, cx).into_any_element())
            .collect();
        let heading =
            |text: SharedString| div().px_2().pt_1().text_xs().text_color(muted).child(text);
        let no_user = user.is_empty();
        let list = v_flex()
            .w(px(220.))
            .flex_none()
            .gap_1()
            .child(
                v_flex()
                    .id("format-list")
                    .h(px(440.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .p_1()
                    .child(heading(tr!("Yours")))
                    .when(no_user, |d| {
                        d.child(
                            div()
                                .px_2()
                                .text_sm()
                                .text_color(muted)
                                .child(tr!("None yet: Add or Duplicate")),
                        )
                    })
                    .children(user)
                    .child(heading(tr!("Built-in (read-only)")))
                    .children(builtin),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .child(
                        Button::new("format-add")
                            .label(tr!("Add"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    )
                    .child(
                        Button::new("format-duplicate")
                            .label(tr!("Duplicate"))
                            .small()
                            .disabled(current.is_none())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.duplicate(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("format-delete")
                            .label(tr!("Delete"))
                            .small()
                            .disabled(!editable)
                            .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("format-import")
                            .label(tr!("Import…"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.import(window, cx))),
                    )
                    .child({
                        let this = cx.entity().downgrade();
                        let none = self.formats.formats.is_empty();
                        Button::new("format-export")
                            .label(tr!("Export…"))
                            .small()
                            .dropdown_caret(true)
                            .dropdown_menu(move |menu, _, _| {
                                let (a, b) = (this.clone(), this.clone());
                                menu.item(PopupMenuItem::new(tr!("This Format…")).on_click(
                                    move |_, window, cx| {
                                        if let Some(e) = a.upgrade() {
                                            e.update(cx, |e, cx| e.export(false, window, cx));
                                        }
                                    },
                                ))
                                .item(
                                    PopupMenuItem::new(tr!("All of Yours…"))
                                        .disabled(none)
                                        .on_click(move |_, window, cx| {
                                            if let Some(e) = b.upgrade() {
                                                e.update(cx, |e, cx| e.export(true, window, cx));
                                            }
                                        }),
                                )
                            })
                    }),
            );

        let editor = match &current {
            None => v_flex().flex_1().into_any_element(),
            Some(f) => self
                .render_editor(f, editable, &errors, warning, cx)
                .into_any_element(),
        };
        v_flex()
            .gap_2()
            .child(h_flex().gap_3().items_start().child(list).child(editor))
            .child(
                h_flex()
                    .gap_2()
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
                            Button::new("formats-cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
                        ),
                        (
                            Role::Ok,
                            Button::new("formats-ok")
                                .label(tr!("OK"))
                                .small()
                                .primary()
                                .disabled(!errors.is_empty())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ok(cx);
                                })),
                        ),
                    ])),
            )
    }
}

impl FormatsEditor {
    fn render_editor(
        &self,
        f: &Format,
        editable: bool,
        errors: &[(String, String)],
        warning: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (border, muted, danger) = (theme.border, theme.muted_foreground, theme.danger);
        let splitter = Splitter::of(f);
        let label = |text: SharedString| {
            div()
                .w(px(120.))
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(text)
        };
        let field = |input: &Entity<InputState>| {
            div()
                .flex_1()
                .child(Input::new(input).small().disabled(!editable))
        };
        let computed = self.computed.as_ref().and_then(|c| c.preview.as_ref());
        let owned;
        let preview = match computed {
            Some(p) => p,
            None => {
                owned = preview(f, &self.lines);
                &owned
            }
        };
        let error = errors
            .iter()
            .find(|(id, _)| *id == f.id)
            .map(|(_, e)| e.clone())
            .or_else(|| preview.as_ref().err().cloned());
        let kinds = [
            (Kind::Text, tr!("Text")),
            (Kind::Number, tr!("Number")),
            (Kind::Time, tr!("Time")),
        ];
        let this = cx.entity().downgrade();
        let columns = self.columns.iter().enumerate().map(|(k, c)| {
            let name = c.name.read(cx).value().to_string();
            let spec = spec_of(f, k, &name).cloned().unwrap_or_default();
            let bad = preview.as_ref().ok().and_then(|p| {
                p.bad_times
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| v.clone())
            });
            let layout_error = spec
                .layout
                .as_deref()
                .and_then(|l| TimeLayout::new(l).err())
                .map(|e| e.to_string());
            let kind_label = kinds
                .iter()
                .find(|(kind, _)| *kind == spec.kind)
                .map_or_else(|| tr!("Text"), |(_, l)| l.clone());
            let kinds = kinds.clone();
            let this = this.clone();
            let id = |what: &str| SharedString::from(format!("format-col-{what}-{k}"));
            v_flex()
                .child(
                    h_flex()
                        .gap_2()
                        .py_0p5()
                        .child(
                            div().w(px(150.)).child(
                                Input::new(&c.name)
                                    .small()
                                    // A regex's column is its group: renamed in the pattern.
                                    .disabled(!editable || splitter == Splitter::Regex),
                            ),
                        )
                        .child(
                            Button::new(id("kind"))
                                .label(kind_label)
                                .small()
                                .outline()
                                .w(px(96.))
                                .dropdown_caret(true)
                                .disabled(!editable)
                                .dropdown_menu(move |mut menu, _, _| {
                                    for (kind, label) in &kinds {
                                        let (kind, this) = (*kind, this.clone());
                                        menu = menu.item(
                                            PopupMenuItem::new(label.clone())
                                                .checked(kind == spec.kind)
                                                .on_click(move |_, window, cx| {
                                                    if let Some(e) = this.upgrade() {
                                                        e.update(cx, |e, cx| {
                                                            e.set_column(
                                                                k,
                                                                Some(kind),
                                                                None,
                                                                window,
                                                                cx,
                                                            )
                                                        });
                                                    }
                                                }),
                                        );
                                    }
                                    menu
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .when(spec.kind != Kind::Time, |d| d.invisible())
                                .child(Input::new(&c.layout).small().disabled(!editable).when(
                                    layout_error.is_some() || bad.is_some(),
                                    |i| {
                                        i.border_color(if layout_error.is_some() {
                                            danger
                                        } else {
                                            warning
                                        })
                                        .focus_bordered(false)
                                    },
                                )),
                        )
                        .child(
                            Checkbox::new(id("hidden"))
                                .label(tr!("Hidden"))
                                .checked(spec.hidden)
                                .disabled(!editable)
                                .on_click(cx.listener(move |this, on: &bool, window, cx| {
                                    this.set_column(k, None, Some(*on), window, cx)
                                })),
                        ),
                )
                .when(spec.kind == Kind::Time, |d| {
                    d.children(
                        layout_error
                            .clone()
                            .map(|e| div().text_xs().text_color(danger).child(e)),
                    )
                    .children(bad.filter(|_| layout_error.is_none()).map(|v| {
                        div().text_xs().text_color(warning).child(tr!(
                            "Can't read \"{value}\" as a time: such values sort last",
                            value = v
                        ))
                    }))
                })
        });
        let preview_el = match preview {
            Ok(p) => {
                // Each column as wide as its values (at most 32
                // characters), the last one taking the rest.
                let widths: Vec<usize> = (0..p.names.len())
                    .map(|k| {
                        p.rows
                            .iter()
                            .filter_map(|(_, c)| c.as_ref()?.get(k))
                            .chain(p.names.get(k))
                            .map(|t| kloggr_core::text::columns(t))
                            .max()
                            .unwrap_or(0)
                            .clamp(4, 32)
                    })
                    .collect();
                let n = widths.len();
                let cell = move |k: usize, t: String| {
                    let d = div().truncate().child(t);
                    if k + 1 == n {
                        d.flex_1().min_w_0()
                    } else {
                        // About 7 px a character at the preview's size.
                        d.w(px(widths[k] as f32 * 7.2 + 4.)).flex_none()
                    }
                };
                let header = h_flex()
                    .gap_3()
                    .text_color(muted)
                    .children(p.names.iter().enumerate().map(|(k, n)| cell(k, n.clone())));
                let rows = p.rows.iter().map(|(line, cells)| match cells {
                    Some(cells) => h_flex()
                        .gap_3()
                        .children(cells.iter().enumerate().map(|(k, c)| cell(k, c.clone())))
                        .into_any_element(),
                    // A line that doesn't split, as it is.
                    None => div()
                        .text_color(muted)
                        .truncate()
                        .child(line.clone())
                        .into_any_element(),
                });
                let count = if p.total == 0 {
                    tr!("No file is open: the preview needs a tab's lines.")
                } else {
                    let rest = p.total - p.split;
                    match f.continuation {
                        Continuation::RowAbove => tr!(
                            "{split} of {total} lines split; {rest} belong to the row above",
                            split = p.split,
                            total = p.total,
                            rest = rest
                        ),
                        Continuation::OwnRow => tr!(
                            "{split} of {total} lines split; {rest} are rows of their own",
                            split = p.split,
                            total = p.total,
                            rest = rest
                        ),
                    }
                };
                v_flex()
                    .gap_1()
                    .child(div().text_sm().text_color(muted).child(count))
                    .child(
                        v_flex()
                            .id("format-preview")
                            .h(px(150.))
                            .overflow_y_scroll()
                            .border_1()
                            .border_color(border)
                            .rounded_md()
                            .p_1()
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_xs()
                            .child(header)
                            .children(rows),
                    )
                    .into_any_element()
            }
            Err(_) => div().into_any_element(),
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_1p5()
            .when(!editable, |d| {
                d.child(div().text_sm().text_color(muted).child(tr!(
                    "Built-in formats can't be changed: Duplicate it to make your own."
                )))
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(label(tr!("Name")))
                    .child(field(&self.name)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(label(tr!("Files")))
                    .child(field(&self.files)),
            )
            .child(
                h_flex().gap_2().child(label(tr!("Columns from"))).child(
                    RadioGroup::horizontal("format-splitter")
                        .children([
                            Radio::new("regex").label(tr!("Regular expression")),
                            Radio::new("separator").label(tr!("Separator")),
                            Radio::new("spaces").label(tr!("Runs of spaces")),
                        ])
                        .selected_index(Some(match splitter {
                            Splitter::Regex => 0,
                            Splitter::Separator => 1,
                            Splitter::Spaces => 2,
                        }))
                        .disabled(!editable)
                        .on_click(cx.listener(|this, i: &usize, window, cx| {
                            let s = [Splitter::Regex, Splitter::Separator, Splitter::Spaces][*i];
                            this.set_splitter(s, window, cx)
                        })),
                ),
            )
            .child(match splitter {
                Splitter::Regex => h_flex()
                    .gap_2()
                    .child(label(tr!("Pattern")))
                    .child(field(&self.pattern)),
                Splitter::Separator => h_flex()
                    .gap_2()
                    .child(label(tr!("Separator")))
                    .child(
                        div()
                            .w(px(120.))
                            .child(Input::new(&self.separator).small().disabled(!editable)),
                    )
                    .child(div().text_sm().text_color(muted).child(tr!("Columns")))
                    .child(
                        div()
                            .w(px(70.))
                            .child(Input::new(&self.max_columns).small().disabled(!editable)),
                    ),
                Splitter::Spaces => h_flex()
                    .gap_2()
                    .child(label(tr!("Columns")))
                    .child(
                        div()
                            .w(px(70.))
                            .child(Input::new(&self.max_columns).small().disabled(!editable)),
                    )
                    .child(div().text_sm().text_color(muted).child(tr!(
                        "at most {max}; the last keeps the rest of the line",
                        max = MAX_COLUMNS
                    ))),
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(label(tr!("Lines that don't split")))
                    .child(
                        RadioGroup::horizontal("format-continuation")
                            .children([
                                Radio::new("above").label(tr!("Belong to the row above")),
                                Radio::new("own").label(tr!("Rows of their own")),
                            ])
                            .selected_index(Some(match f.continuation {
                                Continuation::RowAbove => 0,
                                Continuation::OwnRow => 1,
                            }))
                            .disabled(!editable)
                            .on_click(cx.listener(|this, i: &usize, window, cx| {
                                let c = [Continuation::RowAbove, Continuation::OwnRow][*i];
                                this.change(|f| f.continuation = c, window, cx)
                            })),
                    ),
            )
            .child(
                v_flex()
                    .id("format-columns")
                    .max_h(px(170.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .p_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .text_xs()
                            .text_color(muted)
                            .child(div().w(px(150.)).child(tr!("Column")))
                            .child(div().w(px(96.)).child(tr!("Type")))
                            .child(div().flex_1().child(tr!("Time layout"))),
                    )
                    .children(columns),
            )
            .children(error.map(|e| {
                div()
                    .debug_selector(|| "format-error".into())
                    .text_sm()
                    .text_color(danger)
                    .child(e)
            }))
            .child(preview_el)
    }
}

/// Tools > Table Formats…, on format `id` if given. The preview uses the
/// lines of `crawler`'s file.
pub fn open_formats(
    id: Option<String>,
    crawler: Option<Entity<Crawler>>,
    window: &mut Window,
    cx: &mut App,
) {
    let lines = crawler
        .and_then(|c| c.read(cx).log.clone())
        .map(|log| crate::table::preview_lines(&log))
        .unwrap_or_default();
    let editor = cx.new(|cx| FormatsEditor::new(id, lines, window, cx));
    window
        .subscribe(&editor, cx, |_, _: &Close, window, cx| {
            window.close_dialog(cx)
        })
        .detach();
    crate::dialogs::open_editor(
        tr!("Table formats"),
        980.,
        editor,
        |e, _, cx| e.update(cx, |e, cx| e.ok(cx)),
        window,
        cx,
    );
}

// ---------------------------------------------------------------------------
// Values…

/// Lines Values… reads from the start, and the values it lists at most.
const VALUES_LINES: usize = 1_000_000;
const VALUES_MAX: usize = 500;

/// The Values… dialog's content (#53): a column's values, ticked for the
/// filter `=a|=b`.
pub struct ValuesEditor {
    crawler: Entity<Crawler>,
    column: usize,
    name: String,
    /// `None` while counting.
    values: Option<format::rows::Values>,
    ticked: Vec<bool>,
    _count: Option<gpui::Task<()>>,
    /// Stops the count when the dialog closes first.
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl EventEmitter<Close> for ValuesEditor {}

impl Drop for ValuesEditor {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The values a filter text ticks: `=a|=b` (equals any of them).
fn ticked_values(filter: &str) -> Option<Vec<&str>> {
    filter
        .split('|')
        .map(|a| a.strip_prefix('='))
        .collect::<Option<Vec<_>>>()
        .filter(|v| !v.is_empty() && !filter.is_empty())
}

/// The filter for the values ticked: none when all or none are.
pub fn values_filter(values: &[(String, usize)], ticked: &[bool]) -> String {
    let on: Vec<&str> = values
        .iter()
        .zip(ticked)
        .filter(|(_, t)| **t)
        .map(|(v, _)| v.0.as_str())
        .collect();
    if on.is_empty() || on.len() == values.len() {
        return String::new();
    }
    on.iter()
        .map(|v| format!("={v}"))
        .collect::<Vec<_>>()
        .join("|")
}

impl ValuesEditor {
    fn new(crawler: Entity<Crawler>, column: usize, cx: &mut Context<Self>) -> Self {
        let c = crawler.read(cx);
        let name = c.column_name(column, cx);
        let log = c.log_arc();
        let parser = c
            .main_view()
            .read(cx)
            .table()
            .map(|t| std::sync::Arc::new(t.parser().clone()));
        let (tx, rx) = async_channel::bounded(1);
        let cancel = std::sync::Arc::<std::sync::atomic::AtomicBool>::default();
        if let (Some(log), Some(parser)) = (log, parser) {
            let cancel = cancel.clone();
            crate::background::spawn_blocking(
                "kloggr-values",
                move || {
                    if let Ok(v) = format::rows::column_values(
                        &log,
                        &parser,
                        column,
                        VALUES_LINES,
                        VALUES_MAX,
                        &cancel,
                    ) {
                        tx.send_blocking(v).ok();
                    }
                },
                cx,
            );
        }
        let count = cx.spawn(async move |this, cx| {
            if let Ok(values) = rx.recv().await {
                this.update(cx, |this, cx| {
                    let filter = this.crawler.read(cx).table_filter(this.column, cx);
                    let ticked = ticked_values(&filter);
                    this.ticked = values
                        .values
                        .iter()
                        .map(|(v, _)| ticked.as_ref().is_none_or(|t| t.contains(&v.as_str())))
                        .collect();
                    this.values = Some(values);
                    cx.notify();
                })
                .ok();
            }
        });
        Self {
            crawler,
            column,
            name,
            values: None,
            ticked: Vec::new(),
            _count: Some(count),
            cancel,
        }
    }

    pub fn ok(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(values) = &self.values else {
            return false;
        };
        let text = values_filter(&values.values, &self.ticked);
        let column = self.column;
        self.crawler.update(cx, |c, cx| {
            c.set_table_filter(column, &text, cx);
            c.push_filter_texts(cx);
        });
        cx.emit(Close);
        true
    }
}

impl Render for ValuesEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let body = match &self.values {
            None => div()
                .text_sm()
                .text_color(muted)
                .child(tr!("Counting the values…"))
                .into_any_element(),
            Some(values) => {
                let rows = values.values.iter().enumerate().map(|(i, (v, n))| {
                    h_flex()
                        .gap_2()
                        .py_0p5()
                        .child(
                            Checkbox::new(SharedString::from(format!("value-{i}")))
                                .checked(self.ticked.get(i).copied().unwrap_or(false))
                                // A value with a | can't be in the filter.
                                .disabled(v.contains('|'))
                                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                    if let Some(t) = this.ticked.get_mut(i) {
                                        *t = *on;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(div().flex_1().text_sm().truncate().child(if v.is_empty() {
                            tr!("(empty)").to_string()
                        } else {
                            v.clone()
                        }))
                        .child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child(crate::table_rows::group(*n)),
                        )
                });
                v_flex()
                    .gap_1()
                    .child(
                        v_flex()
                            .id("values-rows")
                            .border_1()
                            .border_color(border)
                            .rounded_md()
                            .p_2()
                            .max_h(px(360.))
                            .overflow_y_scroll()
                            .children(rows),
                    )
                    .when(!values.complete, |d| {
                        d.child(div().text_sm().text_color(muted).child(tr!(
                            "The {count} most common values in the first {lines} lines.",
                            count = values.values.len(),
                            lines = crate::table_rows::group(values.lines)
                        )))
                    })
                    .into_any_element()
            }
        };
        let any = self.ticked.iter().any(|t| *t);
        v_flex()
            .gap_2()
            .child(div().text_sm().text_color(muted).child(tr!(
                "Rows whose {column} is one of:",
                column = self.name.clone()
            )))
            .child(body)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("values-all")
                            .label(if any { tr!("None") } else { tr!("All") })
                            .small()
                            .disabled(self.values.is_none())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.ticked.iter_mut().for_each(|t| *t = !any);
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .children(crate::dialogs::ordered(vec![
                        (
                            Role::Cancel,
                            Button::new("values-cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
                        ),
                        (
                            Role::Ok,
                            Button::new("values-ok")
                                .label(tr!("OK"))
                                .small()
                                .primary()
                                .disabled(self.values.is_none())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ok(cx);
                                })),
                        ),
                    ])),
            )
    }
}

/// The header's Values…: tick the values to keep.
pub fn open_values(crawler: Entity<Crawler>, column: usize, window: &mut Window, cx: &mut App) {
    if crawler.read(cx).main_view().read(cx).table().is_none() {
        return;
    }
    let editor = cx.new(|cx| ValuesEditor::new(crawler, column, cx));
    window
        .subscribe(&editor, cx, |_, _: &Close, window, cx| {
            window.close_dialog(cx)
        })
        .detach();
    let title = editor.read(cx).name.clone();
    crate::dialogs::open_editor(
        tr!("Values of {column}", column = title),
        420.,
        editor,
        |e, _, cx| e.update(cx, |e, cx| e.ok(cx)),
        window,
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    const LOGBACK: &str = "2027-01-02 09:58:00.158 [main] INFO  c.e.Api - started\n";

    fn lines() -> Vec<String> {
        vec![
            "2027-01-02 09:58:00.158 [main] INFO  c.e.Api - started".into(),
            "java.lang.IllegalStateException: boom".into(),
            "2027-01-02 09:58:01.000 [main] WARN  c.e.Api - slow".into(),
        ]
    }

    fn open(
        id: Option<String>,
        cx: &mut TestAppContext,
    ) -> (Entity<FormatsEditor>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            TableFormats::init(None, cx);
        });
        cx.add_window_view(|window, cx| FormatsEditor::new(id, lines(), window, cx))
    }

    /// A huge line's cells and text are cut for the preview.
    #[test]
    fn preview_cuts_huge_lines() {
        let f = format::builtin()
            .into_iter()
            .find(|f| f.id == "builtin:logback-log4j")
            .unwrap();
        let long = format!(
            "2027-01-02 09:58:00.158 [main] INFO  c.e.Api - {}",
            "x".repeat(60_000)
        );
        let p = preview(&f, &[long.clone(), "y".repeat(60_000)]).unwrap();
        let (line, cells) = &p.rows[0];
        let message = cells.as_ref().unwrap().last().unwrap();
        assert_eq!(message.chars().count(), PREVIEW_CHARS + 1, "cut, with …");
        assert!(line.chars().count() <= PREVIEW_CHARS + 1);
        assert!(p.rows[1].0.chars().count() <= PREVIEW_CHARS + 1);
    }

    /// The preview splits the lines and counts those that don't.
    #[test]
    fn preview_counts_the_lines() {
        let f = format::builtin()
            .into_iter()
            .find(|f| f.id == "builtin:logback-log4j")
            .unwrap();
        let p = preview(&f, &lines()).unwrap();
        assert_eq!((p.split, p.total), (2, 3));
        assert!(p.rows[1].1.is_none());
        assert_eq!(p.rows[1].0, "java.lang.IllegalStateException: boom");
        assert_eq!(p.rows[0].1.as_ref().unwrap()[0], "2027-01-02 09:58:00.158");
        assert!(p.bad_times.is_empty());
        // A layout that doesn't read the values: a warning with the value.
        let mut f = f;
        f.columns
            .iter_mut()
            .find(|c| c.name == "time")
            .unwrap()
            .layout = Some("dd/MM HH:mm".into());
        let p = preview(&f, &lines()).unwrap();
        assert_eq!(
            p.bad_times,
            vec![("time".to_owned(), "2027-01-02 09:58:00.158".to_owned())]
        );
        assert!(LOGBACK.starts_with(&p.rows[0].1.as_ref().unwrap()[0]));
    }

    /// A built-in format can't be edited; Duplicate makes an editable copy,
    /// and OK saves it.
    #[gpui::test]
    fn duplicate_a_builtin_format(cx: &mut TestAppContext) {
        let (editor, cx) = open(Some("builtin:logback-log4j".into()), cx);
        cx.update(|window, cx| {
            editor.update(cx, |e, cx| {
                assert!(!e.is_user(&e.selected));
                e.name
                    .update(cx, |s, cx| s.set_value("renamed", window, cx));
                e.edited(window, cx);
                assert_eq!(e.current().unwrap().name, "logback / log4j");
                e.duplicate(window, cx);
                assert!(e.is_user(&e.selected));
                assert_eq!(e.current().unwrap().name, "logback / log4j (copy)");
                e.name.update(cx, |s, cx| s.set_value("Mine", window, cx));
                e.edited(window, cx);
                assert!(!e.ok(cx));
            })
        });
        let saved = cx.update(|_, cx| TableFormats::formats(cx));
        assert_eq!(saved.formats.len(), 1);
        assert_eq!(saved.formats[0].name, "Mine");
        assert!(!saved.formats[0].is_builtin());
        let original = format::builtin()
            .into_iter()
            .find(|f| f.id == "builtin:logback-log4j")
            .unwrap();
        assert_eq!(saved.formats[0].pattern, original.pattern);
    }

    /// The errors and the preview are computed again after an edit, not at
    /// each render.
    #[gpui::test]
    fn renders_without_edits_compute_once(cx: &mut TestAppContext) {
        let (editor, cx) = open(Some("builtin:logback-log4j".into()), cx);
        let computes = |cx: &mut VisualTestContext| editor.read_with(cx, |e, _| e.computes);
        cx.run_until_parked();
        let first = computes(cx);
        assert!(first >= 1);
        for _ in 0..3 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        assert_eq!(computes(cx), first, "redraws reuse it");
        cx.update(|window, cx| {
            editor.update(cx, |e, cx| {
                e.duplicate(window, cx);
                e.name.update(cx, |s, cx| s.set_value("Mine", window, cx));
                e.edited(window, cx);
            })
        });
        cx.run_until_parked();
        assert!(computes(cx) > first, "an edit computes again");
    }

    /// OK saves the formats only: a column layout changed in a tab while
    /// the dialog was open stays.
    #[gpui::test]
    fn ok_keeps_layouts_changed_meanwhile(cx: &mut TestAppContext) {
        let (editor, cx) = open(Some("builtin:logback-log4j".into()), cx);
        cx.update(|window, cx| editor.update(cx, |e, cx| e.duplicate(window, cx)));
        let layout = format::Layout {
            format: "builtin:logback-log4j".into(),
            columns: vec![format::LayoutColumn {
                name: "level".into(),
                width: Some(11),
                ..Default::default()
            }],
        };
        cx.update(|_, cx| TableFormats::update(cx, |f| f.set_layout(layout.clone())));
        cx.update(|_, cx| editor.update(cx, |e, cx| e.ok(cx)));
        let saved = cx.update(|_, cx| TableFormats::formats(cx));
        assert_eq!(saved.formats.len(), 1, "the copy is saved");
        assert_eq!(saved.layout("builtin:logback-log4j"), Some(&layout));
    }

    /// OK does nothing while a format has an error, such as a regex
    /// without named groups or too many columns.
    #[gpui::test]
    fn errors_block_ok(cx: &mut TestAppContext) {
        let (editor, cx) = open(None, cx);
        cx.update(|window, cx| {
            editor.update(cx, |e, cx| {
                e.add(window, cx);
                e.pattern
                    .update(cx, |s, cx| s.set_value("no groups", window, cx));
                e.edited(window, cx);
                assert_eq!(e.errors().len(), 1);
                assert!(!e.ok(cx));
                // Runs of spaces, with too many columns.
                e.set_splitter(Splitter::Spaces, window, cx);
                assert!(e.current().unwrap().whitespace);
                assert!(e.errors().is_empty(), "{:?}", e.errors());
                let many = (MAX_COLUMNS + 1).to_string();
                e.max_columns
                    .update(cx, |s, cx| s.set_value(many, window, cx));
                e.edited(window, cx);
                assert!(e.errors()[0].1.contains("at most 64"), "{:?}", e.errors());
                assert!(!e.ok(cx));
            })
        });
        assert!(
            cx.update(|_, cx| TableFormats::formats(cx))
                .formats
                .is_empty()
        );
    }

    /// A separator format: columns named in the editor, a time column with
    /// its layout; Delete removes a user format.
    #[gpui::test]
    fn separator_columns_and_delete(cx: &mut TestAppContext) {
        let (editor, cx) = open(None, cx);
        cx.update(|window, cx| {
            editor.update(cx, |e, cx| {
                e.add(window, cx);
                e.set_splitter(Splitter::Separator, window, cx);
                assert_eq!(e.columns.len(), 3);
                e.separator
                    .update(cx, |s, cx| s.set_value("\\t", window, cx));
                e.columns[0]
                    .name
                    .update(cx, |s, cx| s.set_value("when", window, cx));
                e.edited(window, cx);
                e.set_column(0, Some(Kind::Time), None, window, cx);
                e.columns[0]
                    .layout
                    .update(cx, |s, cx| s.set_value("epoch-ms", window, cx));
                e.edited(window, cx);
                let f = e.current().unwrap().clone();
                assert_eq!(f.separator.as_deref(), Some("\t"));
                assert_eq!(f.columns[0].name, "when");
                assert_eq!(f.columns[0].kind, Kind::Time);
                assert_eq!(f.columns[0].layout.as_deref(), Some("epoch-ms"));
                assert!(e.errors().is_empty(), "{:?}", e.errors());
                e.delete(window, cx);
                assert!(e.formats.formats.is_empty());
                assert!(e.current().unwrap().is_builtin());
            })
        });
    }

    /// Export writes TOML that Import reads back as new formats.
    #[gpui::test]
    fn export_and_import(cx: &mut TestAppContext) {
        let (editor, cx) = open(None, cx);
        let path = std::env::temp_dir().join(format!("kloggr-formats-{}.toml", std::process::id()));
        cx.update(|window, cx| {
            editor.update(cx, |e, cx| {
                e.add(window, cx);
                e.export_to(path.clone(), true, cx);
                e.import_file(&path, window, cx);
                let names: Vec<_> = e.formats.formats.iter().map(|f| f.name.clone()).collect();
                assert_eq!(names, ["New format", "New format (2)"]);
                assert_ne!(e.formats.formats[0].id, e.formats.formats[1].id);
            })
        });
        std::fs::remove_file(&path).ok();
    }
}
