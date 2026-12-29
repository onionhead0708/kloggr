//! Notes (#56): View > Notes shows a panel on the right of a tab's views
//! with the file's notes. In notes mode, selecting text with the mouse
//! makes a note, focused for typing; a note left empty is dropped. The
//! noted text has a yellow background in both views; outside notes mode,
//! hovering it shows the note.
//!
//! Notes are anchored by byte offset (`kloggr_core::notes`), and saved in
//! the configuration folder a moment after each change, except on
//! temporary tabs, whose notes stay in memory ("Export to keep them").

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, actions, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use gpui_component::{ActiveTheme, Sizable, h_flex, v_flex};
use kloggr_core::LogFile;
use kloggr_core::notes::{self, Anchor, Exported, Note, NotesStore};

use crate::log_view::NoteSpan;
use crate::preferences::Preferences;
use crate::shortcuts::Shortcut;
use crate::{msg, tr};

actions!(
    notes,
    [
        /// View > Notes (#56).
        ToggleNotes
    ]
);

/// No default key (owner's decision, 2026-12-29).
pub fn shortcuts() -> Vec<Shortcut> {
    vec![Shortcut::new(
        "mainwindow.notes",
        msg!("Notes"),
        None,
        &[],
        ToggleNotes,
    )]
}

/// Whether notes mode is on (View > Notes).
pub fn mode(cx: &App) -> bool {
    Preferences::get(cx).view.notes
}

/// Turns notes mode on or off, for every window.
pub fn set_mode(on: bool, window: &mut Window, cx: &mut App) {
    let mut options = Preferences::get(cx).clone();
    if options.view.notes != on {
        options.view.notes = on;
        Preferences::set(options, Some(window), cx);
    }
}

pub enum NotesEvent {
    /// The notes or their positions changed: the views draw them again.
    Changed,
    /// Show this file line (a note was selected in the panel).
    Reveal(usize),
}

struct Item {
    note: Note,
    anchor: Anchor,
    /// Made when the panel is first drawn with the note.
    editor: Option<Entity<TextareaState>>,
    _subscription: Option<Subscription>,
}

/// The notes of one tab's file.
pub struct Notes {
    path: Option<PathBuf>,
    /// Kept in memory only (clipboard, URL, extracted or opened-selection
    /// tabs).
    temporary: bool,
    store: Option<NotesStore>,
    log: Option<Arc<LogFile>>,
    items: Vec<Item>,
    /// Deleted notes, saved as tombstones so that a merge doesn't bring
    /// them back.
    deleted: Vec<Note>,
    selected: Option<SharedString>,
    /// The note whose editor gets the focus once drawn.
    focus_next: Option<SharedString>,
    message: Option<SharedString>,
    _save: Option<Task<()>>,
}

impl EventEmitter<NotesEvent> for Notes {}

impl Notes {
    pub fn new(cx: &App) -> Self {
        Self {
            path: None,
            temporary: false,
            store: Preferences::config_dir(cx).map(|d| NotesStore::new(&d)),
            log: None,
            items: Vec::new(),
            deleted: Vec::new(),
            selected: None,
            focus_next: None,
            message: None,
            _save: None,
        }
    }

    /// A new snapshot of the file: loads its notes the first time, then
    /// places each note in it.
    pub fn set_log(&mut self, log: Option<Arc<LogFile>>, temporary: bool, cx: &mut Context<Self>) {
        let path = log.as_ref().map(|l| l.path().to_path_buf());
        if path != self.path {
            self.items.clear();
            self.deleted.clear();
            self.selected = None;
            self.path = path.clone();
            self.temporary = temporary;
            if let (Some(path), Some(store), false) = (&path, &self.store, temporary) {
                let (live, deleted): (Vec<Note>, Vec<Note>) =
                    store.load(path).into_iter().partition(|n| !n.deleted);
                self.deleted = deleted;
                self.items = live.into_iter().map(Item::new).collect();
            }
        }
        self.log = log;
        self.resolve();
        cx.emit(NotesEvent::Changed);
        cx.notify();
    }

    fn resolve(&mut self) {
        let Some(log) = &self.log else { return };
        for item in &mut self.items {
            item.anchor = item.note.resolve(log);
        }
        self.items.sort_by_key(|i| match i.anchor {
            Anchor::Lines { first, .. } => (0, first, i.note.modified),
            Anchor::Hidden => (1, i.note.offset as usize, i.note.modified),
            Anchor::Orphan => (2, i.note.offset as usize, i.note.modified),
        });
    }

    /// The notes to draw, for the views.
    pub fn spans(&self) -> Arc<[NoteSpan]> {
        self.items
            .iter()
            .filter_map(|i| match i.anchor {
                Anchor::Lines { first, count } => Some(NoteSpan {
                    id: i.note.id.clone().into(),
                    lines: first..first + count,
                    cols: i.note.cols.map(|[a, b]| a as usize..b as usize),
                    text: i.note.text.clone().into(),
                    selected: self.selected.as_deref() == Some(i.note.id.as_str()),
                }),
                _ => None,
            })
            .collect()
    }

    /// Makes a note on `count` lines from file line `first`, or on columns
    /// `cols` of it, selected and focused for typing. Empty notes are
    /// dropped first: a selection made only to copy leaves nothing.
    pub fn add(
        &mut self,
        first: usize,
        count: usize,
        cols: Option<std::ops::Range<usize>>,
        cx: &mut Context<Self>,
    ) {
        let Some(log) = self.log.clone() else { return };
        self.drop_empty();
        let Some(note) = Note::new(&log, first, count, cols, String::new()) else {
            return;
        };
        let id: SharedString = note.id.clone().into();
        let mut item = Item::new(note);
        item.anchor = item.note.resolve(&log);
        self.items.push(item);
        self.resolve();
        self.selected = Some(id.clone());
        self.focus_next = Some(id);
        cx.emit(NotesEvent::Changed);
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn ids(&self) -> Vec<String> {
        self.items.iter().map(|i| i.note.id.clone()).collect()
    }

    fn drop_empty(&mut self) {
        self.items.retain(|i| !i.note.text.trim().is_empty());
    }

    /// Selects a note (a click on its text in notes mode, or in the panel).
    pub fn select(&mut self, id: &str, reveal: bool, cx: &mut Context<Self>) {
        self.selected = Some(SharedString::from(id.to_owned()));
        if reveal
            && let Some(Anchor::Lines { first, .. }) = self
                .items
                .iter()
                .find(|i| i.note.id == id)
                .map(|i| i.anchor.clone())
        {
            cx.emit(NotesEvent::Reveal(first));
        }
        cx.emit(NotesEvent::Changed);
        cx.notify();
    }

    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(i) = self.items.iter().position(|i| i.note.id == id) {
            let mut note = self.items.remove(i).note;
            if !note.text.trim().is_empty() {
                note.deleted = true;
                note.modified = notes::now_ms();
                self.deleted.push(note);
                self.schedule_save(cx);
            }
            cx.emit(NotesEvent::Changed);
            cx.notify();
        }
    }

    pub(crate) fn edited(&mut self, id: &str, text: String, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|i| i.note.id == id)
            && item.note.text != text
        {
            item.note.text = text;
            item.note.modified = notes::now_ms();
            self.schedule_save(cx);
            cx.emit(NotesEvent::Changed);
        }
    }

    /// Saves a moment after the last change.
    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        if self.temporary {
            return;
        }
        self._save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            this.update(cx, |this, cx| this.save_now(cx)).ok();
        }));
    }

    /// Saves the notes, merged with those another kloggr saved.
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        let (Some(path), Some(store), false) = (&self.path, &self.store, self.temporary) else {
            return;
        };
        let notes: Vec<Note> = self
            .items
            .iter()
            .map(|i| i.note.clone())
            .filter(|n| !n.text.trim().is_empty())
            .chain(self.deleted.iter().cloned())
            .collect();
        match store.save(path, &notes) {
            Ok(merged) => {
                // Notes another kloggr added show too.
                let known = |id: &str| {
                    self.items.iter().any(|i| i.note.id == id)
                        || self.deleted.iter().any(|n| n.id == id)
                };
                let new: Vec<Note> = merged
                    .into_iter()
                    .filter(|n| !n.deleted && !known(&n.id))
                    .collect();
                if !new.is_empty() {
                    self.items.extend(new.into_iter().map(Item::new));
                    self.resolve();
                    cx.emit(NotesEvent::Changed);
                }
                self.message = None;
            }
            Err(e) => {
                self.message = Some(tr!("Cannot save the notes: {error}", error = e));
            }
        }
        cx.notify();
    }

    /// The panel's Export…: the notes as JSON, in a file chosen.
    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let dir = path.parent().map(PathBuf::from).unwrap_or_default();
        let name = format!(
            "{}.notes.json",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        let chosen = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(to))) = chosen.await else {
                return;
            };
            this.update(cx, |this, cx| this.export_to(&to, cx)).ok();
        })
        .detach();
    }

    pub fn export_to(&mut self, to: &std::path::Path, cx: &mut Context<Self>) {
        let (Some(path), Some(log)) = (&self.path, &self.log) else {
            return;
        };
        let exported: Vec<Exported> = self
            .items
            .iter()
            .filter(|i| !i.note.text.trim().is_empty())
            .map(|i| {
                let (line, text) = match i.anchor {
                    Anchor::Lines { first, count } => {
                        let lines: Vec<String> = log
                            .lines_text(first..first + count)
                            .map(|l| l.into_owned())
                            .collect();
                        let mut text = lines.join("\n");
                        if let Some([a, b]) = i.note.cols {
                            let expanded = kloggr_core::text::expand(&text);
                            text = expanded
                                .chars()
                                .skip(a as usize)
                                .take(b.saturating_sub(a) as usize)
                                .collect();
                        }
                        (Some(first as u64 + 1), text)
                    }
                    _ => (None, i.note.head.clone()),
                };
                Exported {
                    line,
                    lines: i.note.lines,
                    offset: i.note.offset,
                    columns: i.note.cols,
                    text,
                    note: i.note.text.clone(),
                }
            })
            .collect();
        self.message = Some(
            match std::fs::write(to, notes::export_json(path, &exported)) {
                Ok(()) => tr!("Exported to {file}", file = to.display()),
                Err(e) => format!("{}: {e}", to.display()).into(),
            },
        );
        cx.notify();
    }

    fn editor(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if let Some(editor) = &self.items[index].editor {
            return editor.clone();
        }
        let text = self.items[index].note.text.clone();
        let id = self.items[index].note.id.clone();
        let editor = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx)
                .rows(3)
                .placeholder(tr!("Type the note; an empty note is dropped"));
            s.set_value(text, window, cx);
            s
        });
        let sub = cx.subscribe(
            &editor,
            move |this, editor, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let text = editor.read(cx).value().to_string();
                    this.edited(&id, text, cx);
                }
                InputEvent::Focus => {
                    if this.selected.as_deref() != Some(id.as_str()) {
                        this.select(&id.clone(), true, cx);
                    }
                }
                InputEvent::Blur => {
                    let empty = this
                        .items
                        .iter()
                        .any(|i| i.note.id == id && i.note.text.trim().is_empty());
                    if empty && this.focus_next.is_none() {
                        this.delete(&id.clone(), cx);
                    } else if this._save.take().is_some() {
                        // Saved now rather than after the delay.
                        this.save_now(cx);
                    }
                }
                InputEvent::PressEnter { .. } => {}
            },
        );
        self.items[index].editor = Some(editor.clone());
        self.items[index]._subscription = Some(sub);
        editor
    }
}

impl Item {
    fn new(note: Note) -> Self {
        Self {
            note,
            anchor: Anchor::Orphan,
            editor: None,
            _subscription: None,
        }
    }
}

impl Render for Notes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editors: Vec<Entity<TextareaState>> = (0..self.items.len())
            .map(|i| self.editor(i, window, cx))
            .collect();
        if let Some(id) = self.focus_next.take()
            && let Some(i) = self.items.iter().position(|i| i.note.id == id.as_str())
        {
            let focus = editors[i].focus_handle(cx);
            window.focus(&focus, cx);
        }
        let theme = cx.theme();
        let (muted, border, accent) = (theme.muted_foreground, theme.border, theme.primary);
        let notes =
            self.items
                .iter()
                .zip(editors)
                .enumerate()
                .map(|(index, (item, editor))| {
                    let id = item.note.id.clone();
                    let selected = self.selected.as_deref() == Some(id.as_str());
                    let (place, lost) = match item.anchor {
                        Anchor::Lines { first, count: 1 } => {
                            (tr!("Line {line}", line = first + 1), false)
                        }
                        Anchor::Lines { first, count } => (
                            tr!(
                                "Lines {first}–{last}",
                                first = first + 1,
                                last = first + count
                            ),
                            false,
                        ),
                        Anchor::Hidden => (tr!("Before the part shown"), true),
                        Anchor::Orphan => (tr!("Line not found"), true),
                    };
                    let select_id = id.clone();
                    let delete_id = id.clone();
                    v_flex()
                        .id(("note", index))
                        .debug_selector(move || format!("note-{index}"))
                        .gap_1()
                        .p_2()
                        .border_1()
                        .rounded_md()
                        .border_color(if selected { accent } else { border })
                        .when(lost, |d| d.opacity(0.6))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select(&select_id.clone(), true, cx)
                        }))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(place),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .text_color(muted)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(item.note.head.clone()),
                                )
                                .child(
                                    Button::new(("delete-note", index))
                                        .ghost()
                                        .xsmall()
                                        .label("×")
                                        .tooltip(tr!("Delete the note"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.delete(&delete_id.clone(), cx)
                                        })),
                                ),
                        )
                        .child(Textarea::new(&editor).h(px(64.)))
                });
        v_flex()
            .id("notes-panel")
            .debug_selector(|| "notes-panel".into())
            .size_full()
            .border_l_1()
            .border_color(border)
            .bg(theme.background)
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .child(tr!("Notes ({count})", count = self.items.len())),
                    )
                    .child(
                        Button::new("add-note")
                            .ghost()
                            .xsmall()
                            .label("+")
                            .tooltip(tr!("Add a note on the selected lines"))
                            .on_click(cx.listener(|_, _, window, cx| {
                                window.dispatch_action(Box::new(crate::log_view::AddNote), cx)
                            })),
                    )
                    .child(
                        Button::new("export-notes")
                            .ghost()
                            .xsmall()
                            .label(tr!("Export…"))
                            .on_click(cx.listener(|this, _, window, cx| this.export(window, cx))),
                    )
                    .child(
                        Button::new("close-notes")
                            .ghost()
                            .xsmall()
                            .label("×")
                            .tooltip(tr!("Close the notes"))
                            .on_click(cx.listener(|_, _, window, cx| set_mode(false, window, cx))),
                    ),
            )
            .when(self.temporary, |d| {
                d.child(
                    div()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .text_color(theme.warning)
                        .child(tr!(
                            "This tab is temporary: its notes are not saved. Export to keep them."
                        )),
                )
            })
            .children(
                self.message
                    .clone()
                    .map(|m| div().px_2().py_1().text_xs().text_color(muted).child(m)),
            )
            .child(
                v_flex()
                    .id("notes-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_2()
                    .gap_2()
                    .children(notes)
                    .when(self.items.is_empty(), |d| {
                        d.child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child(tr!("Select text with the mouse to make a note on it.")),
                        )
                    }),
            )
    }
}

impl crate::crawler::Crawler {
    /// Gives the notes the snapshot shown.
    pub(crate) fn update_notes(&mut self, cx: &mut Context<Self>) {
        let log = self.log.clone();
        let temporary = log
            .as_ref()
            .is_some_and(|l| crate::workspace::Workspace::is_temporary(l.path()));
        self.notes.update(cx, |n, cx| n.set_log(log, temporary, cx));
    }

    /// Draws the notes in every view of the tab.
    pub(crate) fn show_notes(&mut self, cx: &mut Context<Self>) {
        let spans = self.notes.read(cx).spans();
        let on = mode(cx);
        let views = std::iter::once(self.main.clone())
            .chain(self.results.iter().map(|r| r.view.clone()))
            .chain(std::iter::once(self.filtered.clone()));
        for view in views {
            let spans = spans.clone();
            view.update(cx, |v, cx| v.set_notes(spans, on, cx));
        }
        cx.notify();
    }

    /// A note on the selection; shows the panel if it was hidden.
    pub(crate) fn add_note(
        &mut self,
        first: usize,
        count: usize,
        cols: Option<std::ops::Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !mode(cx) {
            set_mode(true, window, cx);
        }
        self.notes.update(cx, |n, cx| n.add(first, count, cols, cx));
    }

    pub(crate) fn select_note(&mut self, id: &str, cx: &mut Context<Self>) {
        self.notes.update(cx, |n, cx| n.select(id, false, cx));
    }
}
