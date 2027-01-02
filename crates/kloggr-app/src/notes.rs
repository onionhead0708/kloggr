//! Notes (#56): View > Notes shows a panel on the right of a tab's views
//! with the file's notes. In notes mode, selecting text with the mouse
//! makes a note, focused for typing; a note left empty is dropped. The
//! noted text has a yellow background in both views; outside notes mode,
//! hovering it shows the note.
//!
//! Notes are anchored by byte offset (`kloggr_core::notes`), and saved in
//! the configuration folder a moment after each change, except on
//! temporary tabs (clipboard, URL, Open selection in new tab), whose notes
//! stay in memory: each one shows "Not saved" ("Export to keep them").
//! Files extracted from an archive keep their notes under the archive's
//! path and the member's (#136).
//!
//! Every tab showing a file, in any window, sees a note added, changed or
//! deleted in another at once ([`NotesHub`], #136).

use gpui::PromptButton;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, Global, InteractiveElement, IntoElement,
    ParentElement, PromptLevel, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Task, WeakEntity, Window, actions, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Disableable as _, Sizable, h_flex, v_flex};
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

/// Every tab's notes, so that a change in one shows in the others showing
/// the same file, in any window (#136): all windows are in one process.
#[derive(Default)]
struct NotesHub(Vec<WeakEntity<Notes>>);

impl Global for NotesHub {}

/// The notes of one tab's file.
pub struct Notes {
    /// The file the notes are kept under: the file's path, or for a file
    /// extracted from an archive, `archive!/member` (#136).
    path: Option<PathBuf>,
    /// Kept in memory only (clipboard, URL or opened-selection tabs).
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
    /// Whether the focus of `focus_next` is already asked for.
    focusing: bool,
    /// The list of notes, scrolled to show a new note (#167).
    scroll: ScrollHandle,
    message: Option<SharedString>,
    /// Notes kept in memory that a tab moved from another window brought
    /// (#66), taken when the file is first set.
    adopted: Vec<Note>,
    _save: Option<Task<()>>,
}

impl EventEmitter<NotesEvent> for Notes {}

impl Notes {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let me = cx.entity().downgrade();
        let hub = cx.default_global::<NotesHub>();
        hub.0.retain(|n| n.upgrade().is_some());
        hub.0.push(me);
        Self {
            path: None,
            temporary: false,
            store: Preferences::config_dir(cx).map(|d| NotesStore::new(&d)),
            log: None,
            items: Vec::new(),
            deleted: Vec::new(),
            selected: None,
            focus_next: None,
            focusing: false,
            scroll: ScrollHandle::new(),
            message: None,
            adopted: Vec::new(),
            _save: None,
        }
    }

    /// A new snapshot of the file: loads its notes the first time, then
    /// places each note in it. `saved_as` is the name the notes are kept
    /// under (the file's path, or an archive member's key); `None` keeps
    /// them in memory only.
    pub fn set_log(
        &mut self,
        log: Option<Arc<LogFile>>,
        saved_as: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let temporary = log.is_some() && saved_as.is_none();
        let path = saved_as.or_else(|| log.as_ref().map(|l| l.path().to_path_buf()));
        if path != self.path || temporary != self.temporary {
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
            // A moved tab's notes: those not saved (a temporary tab's, or
            // the store failed) come with it.
            self.merge_adopted();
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

    /// Selects note `id` and gives its editor the focus once drawn, scrolled
    /// into view (#167).
    pub fn edit(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter().find(|i| i.note.id == id) else {
            return;
        };
        let id: SharedString = item.note.id.clone().into();
        self.selected = Some(id.clone());
        self.focus_next = Some(id);
        cx.emit(NotesEvent::Changed);
        cx.notify();
    }

    /// For moving the tab to another window (#66): saves the notes now, and
    /// returns them all for the new tab to [`adopt`](Self::adopt): those of
    /// a temporary tab are kept only in memory, and a failed save loses
    /// nothing.
    pub fn for_move(&mut self, cx: &mut Context<Self>) -> Vec<Note> {
        self.save_now(cx);
        self.kept()
            .into_iter()
            .filter(|n| !n.deleted && !n.text.trim().is_empty())
            .collect()
    }

    /// Takes the notes a moved tab brought (see [`for_move`](Self::for_move)):
    /// merged by id when its file is set, or at once if it is (the moved
    /// file was already open in this window).
    pub fn adopt(&mut self, notes: Vec<Note>, cx: &mut Context<Self>) {
        self.adopted = notes;
        if self.log.is_some() {
            self.merge_adopted();
            self.resolve();
            cx.emit(NotesEvent::Changed);
            cx.notify();
        }
    }

    fn merge_adopted(&mut self) {
        for note in std::mem::take(&mut self.adopted) {
            if !self.items.iter().any(|i| i.note.id == note.id)
                && !self.deleted.iter().any(|n| n.id == note.id)
            {
                self.items.push(Item::new(note));
            }
        }
    }

    /// The name the notes are kept under; `None` in memory only.
    #[cfg(test)]
    pub(crate) fn saved_as(&self) -> Option<&std::path::Path> {
        self.path.as_deref().filter(|_| !self.temporary)
    }

    #[cfg(test)]
    pub(crate) fn selected_id(&self) -> Option<String> {
        self.selected.as_ref().map(|s| s.to_string())
    }

    /// Whether note `id`'s editor has the focus.
    #[cfg(test)]
    pub(crate) fn is_editing(&self, id: &str, window: &Window, cx: &App) -> bool {
        self.items
            .iter()
            .find(|i| i.note.id == id)
            .and_then(|i| i.editor.as_ref())
            .is_some_and(|e| gpui::Focusable::focus_handle(e.read(cx), cx).is_focused(window))
    }

    #[cfg(test)]
    pub(crate) fn texts(&self) -> Vec<String> {
        self.items.iter().map(|i| i.note.text.clone()).collect()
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
                self.share(cx);
            }
            cx.emit(NotesEvent::Changed);
            cx.notify();
        }
    }

    /// Deletes every note of the file (#167), as if each was deleted:
    /// those with text are kept as deleted, so that a merge with notes
    /// another kloggr saved doesn't bring them back.
    #[cfg(test)]
    pub(crate) fn clear_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.items.iter().map(|i| i.note.id.clone()).collect();
        self.clear(&ids, cx);
    }

    /// Deletes the notes `ids`, as [`clear_all`](Self::clear_all) does: those
    /// counted when Clear all asked, not notes that came since (from another
    /// tab or another kloggr).
    fn clear(&mut self, ids: &[String], cx: &mut Context<Self>) {
        if self.items.is_empty() || ids.is_empty() {
            return;
        }
        let now = notes::now_ms();
        let (gone, kept): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|i| ids.contains(&i.note.id));
        self.items = kept;
        for item in gone {
            let mut note = item.note;
            if !note.text.trim().is_empty() {
                note.deleted = true;
                note.modified = now;
                self.deleted.push(note);
            }
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|s| !self.items.iter().any(|i| i.note.id == s.as_ref()))
        {
            self.selected = None;
        }
        if self
            .focus_next
            .as_ref()
            .is_some_and(|s| !self.items.iter().any(|i| i.note.id == s.as_ref()))
        {
            self.focus_next = None;
        }
        self.schedule_save(cx);
        self.share(cx);
        cx.emit(NotesEvent::Changed);
        cx.notify();
    }

    /// Asks first, then deletes every note of the file (#167).
    fn confirm_clear_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The notes counted are the ones deleted, whatever comes meanwhile.
        let ids: Vec<String> = self.items.iter().map(|i| i.note.id.clone()).collect();
        let count = ids.len();
        if count == 0 {
            return;
        }
        let question = if count == 1 {
            tr!("Delete the note of this file?")
        } else {
            tr!("Delete all {count} notes of this file?", count = count)
        };
        // Cancel is the default (Enter): deleting every note can't be undone.
        let answer = window.prompt(
            PromptLevel::Warning,
            &question,
            Some(&tr!("This can't be undone.")),
            &[
                PromptButton::cancel(tr!("Cancel")),
                PromptButton::new(tr!("Delete")),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(1) {
                this.update(cx, |this, cx| this.clear(&ids, cx)).ok();
            }
        })
        .detach();
    }

    pub(crate) fn edited(&mut self, id: &str, text: String, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|i| i.note.id == id)
            && item.note.text != text
        {
            item.note.text = text;
            item.note.modified = notes::now_ms();
            self.schedule_save(cx);
            self.share(cx);
            cx.emit(NotesEvent::Changed);
        }
    }

    /// The notes worth keeping or sharing: those with text, and the
    /// deleted ones.
    fn kept(&self) -> Vec<Note> {
        self.items
            .iter()
            .map(|i| i.note.clone())
            .filter(|n| !n.text.trim().is_empty())
            .chain(self.deleted.iter().cloned())
            .collect()
    }

    /// Gives the other tabs showing the same file this tab's notes.
    fn share(&self, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let me = cx.entity_id();
        let others: Vec<Entity<Notes>> = cx
            .try_global::<NotesHub>()
            .map(|hub| hub.0.iter().filter_map(WeakEntity::upgrade).collect())
            .unwrap_or_default();
        let notes = self.kept();
        for other in others.into_iter().filter(|o| o.entity_id() != me) {
            other.update(cx, |o, cx| {
                if o.path.as_ref() == Some(&path) && o.temporary == self.temporary {
                    o.receive(&notes, cx);
                }
            });
        }
    }

    /// Notes from another tab showing the same file: of two versions of a
    /// note, the later change wins, as when saving.
    fn receive(&mut self, theirs: &[Note], cx: &mut Context<Self>) {
        let mut changed = false;
        for note in theirs {
            let ours = self.items.iter().position(|i| i.note.id == note.id);
            let deleted_here = self
                .deleted
                .iter()
                .any(|d| d.id == note.id && d.modified >= note.modified);
            if note.deleted {
                if let Some(i) = ours
                    && self.items[i].note.modified <= note.modified
                {
                    self.items.remove(i);
                    self.deleted.push(note.clone());
                    changed = true;
                }
                continue;
            }
            match ours {
                // Of two changes in the same millisecond, theirs.
                Some(i)
                    if self.items[i].note.modified <= note.modified
                        && self.items[i].note != *note =>
                {
                    let item = &mut self.items[i];
                    item.note = note.clone();
                    // Made again with the new text when drawn.
                    item.editor = None;
                    item._subscription = None;
                    changed = true;
                }
                Some(_) => {}
                None if !deleted_here => {
                    self.items.push(Item::new(note.clone()));
                    changed = true;
                }
                None => {}
            }
        }
        if changed {
            self.resolve();
            cx.emit(NotesEvent::Changed);
            cx.notify();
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
        let notes = self.kept();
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
        // An archive member's key: next to the archive.
        let shown = path.to_string_lossy();
        let dir = match shown.split_once("!/") {
            Some((archive, _)) => std::path::Path::new(archive).parent().map(PathBuf::from),
            None => path.parent().map(PathBuf::from),
        }
        .unwrap_or_default();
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

/// The start of the noted line, on one line.
fn head(item: &Item, color: gpui::Hsla) -> gpui::Div {
    div()
        .min_w_0()
        .text_xs()
        .text_color(color)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(item.note.head.clone())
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
        // A new note (#167): shown in the list, and its editor focused once
        // drawn, after a menu that made it has given the focus back.
        if let Some(id) = self.focus_next.clone()
            && !self.focusing
        {
            if let Some(i) = self.items.iter().position(|i| i.note.id == id.as_str()) {
                self.scroll.scroll_to_item(i);
                self.focusing = true;
                cx.defer_in(window, move |this, window, cx| {
                    this.focusing = false;
                    if this.focus_next.as_ref() != Some(&id) {
                        return;
                    }
                    this.focus_next = None;
                    if let Some(editor) = this
                        .items
                        .iter()
                        .find(|i| i.note.id == id.as_str())
                        .and_then(|i| i.editor.clone())
                    {
                        editor.update(cx, |e, cx| e.focus(window, cx));
                    }
                });
            } else {
                self.focus_next = None;
            }
        }
        let theme = cx.theme();
        let (muted, border, accent) = (theme.muted_foreground, theme.border, theme.primary);
        let (warning, warning_text, danger) =
            (theme.warning, theme.warning_foreground, theme.danger);
        let memory_only = self.temporary;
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
                        // Notes assume the log only grows at its end (owner's
                        // decision on #136): nothing looks for the line.
                        Anchor::Orphan => (tr!("Log changed: this note's line can't be found"), true),
                    };
                    let orphan = matches!(item.anchor, Anchor::Orphan);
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
                        // An orphan says so in words, readable (#136).
                        .when(lost && !orphan, |d| d.opacity(0.6))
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
                                        .when(orphan, |d| d.flex_1().min_w_0().text_color(danger))
                                        .child(place),
                                )
                                .when(memory_only, |d| {
                                    d.child(
                                        div()
                                            .id(("note-memory", index))
                                            .debug_selector(move || format!("note-memory-{index}"))
                                            .flex_shrink_0()
                                            .px_1()
                                            .rounded_sm()
                                            .bg(warning)
                                            .text_xs()
                                            .text_color(warning_text)
                                            .child(tr!("Not saved"))
                                            .tooltip(|window, cx| {
                                                Tooltip::new(tr!(
                                                    "Kept in memory only: this note won't be here when the file is opened again. Export to keep it."
                                                ))
                                                .build(window, cx)
                                            }),
                                    )
                                })
                                .when(!orphan, |d| d.child(head(item, muted).flex_1()))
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
                        // The line it was on, under the message.
                        .when(orphan, |d| d.child(head(item, muted)))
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
                        div().debug_selector(|| "clear-notes".into()).child(
                            Button::new("clear-notes")
                                .ghost()
                                .xsmall()
                                .label(tr!("Clear all…"))
                                .tooltip(tr!("Delete all the notes of this file"))
                                .disabled(self.items.is_empty())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.confirm_clear_all(window, cx)
                                })),
                        ),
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
            // The list scrolls, with a scroll bar (#167).
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("notes-list")
                            .debug_selector(|| "notes-list".into())
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .p_2()
                            .gap_2()
                            .children(notes)
                            .when(self.items.is_empty(), |d| {
                                d.child(
                                    div().text_sm().text_color(muted).child(tr!(
                                        "Select text with the mouse to make a note on it."
                                    )),
                                )
                            }),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
    }
}

impl crate::crawler::Crawler {
    /// Gives the notes the snapshot shown.
    pub(crate) fn update_notes(&mut self, cx: &mut Context<Self>) {
        let log = self.log.clone();
        let saved_as = log.as_ref().and_then(|l| {
            let path = l.path();
            crate::archives::ArchiveMembers::key(path, cx).or_else(|| {
                (!crate::workspace::Workspace::is_temporary(path)).then(|| path.to_path_buf())
            })
        });
        self.notes.update(cx, |n, cx| n.set_log(log, saved_as, cx));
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

    /// Opens notes mode and the note `id` for typing: selected, shown in the
    /// panel and focused (a double-click on its text, #167).
    pub(crate) fn edit_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !mode(cx) {
            set_mode(true, window, cx);
        }
        self.notes.update(cx, |n, cx| n.edit(id, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    fn log(name: &str) -> (PathBuf, Arc<LogFile>) {
        let path = std::env::temp_dir().join(format!("kloggr-notes-{}-{name}", std::process::id()));
        std::fs::write(&path, "a\nb ERROR\nc\n").unwrap();
        let log = Arc::new(LogFile::open(&path).unwrap());
        (path, log)
    }

    /// Two tabs (or windows) on the same file: a note made, changed or
    /// deleted in one shows in the other at once (#136); another file's
    /// tab is left alone.
    #[gpui::test]
    fn notes_are_shared_between_tabs(cx: &mut TestAppContext) {
        let (path, file) = log("shared");
        let (_, other_file) = log("other");
        cx.update(gpui_component::init);
        let (a, cx) = cx.add_window_view(|_, cx| Notes::new(cx));
        let b = cx.new(Notes::new);
        let c = cx.new(Notes::new);
        a.update(cx, |n, cx| {
            n.set_log(Some(file.clone()), Some(path.clone()), cx)
        });
        b.update(cx, |n, cx| {
            n.set_log(Some(file.clone()), Some(path.clone()), cx)
        });
        c.update(cx, |n, cx| n.set_log(Some(other_file), None, cx));

        a.update(cx, |n, cx| n.add(1, 1, None, cx));
        assert!(
            b.read_with(cx, |n, _| n.ids().is_empty()),
            "empty: not shared"
        );
        let id = a.read_with(cx, |n, _| n.ids()[0].clone());
        a.update(cx, |n, cx| n.edited(&id, "why?".into(), cx));
        assert_eq!(b.read_with(cx, |n, _| n.texts()), ["why?"]);
        assert_eq!(
            b.read_with(cx, |n, _| n.spans().len()),
            1,
            "drawn there too"
        );
        assert!(c.read_with(cx, |n, _| n.ids().is_empty()));

        // A change in the second tab comes back to the first.
        b.update(cx, |n, cx| n.edited(&id, "because".into(), cx));
        assert_eq!(a.read_with(cx, |n, _| n.texts()), ["because"]);
        cx.run_until_parked();
        assert_eq!(
            a.read_with(cx, |n, _| n.texts()),
            ["because"],
            "redrawn editor"
        );

        a.update(cx, |n, cx| n.delete(&id, cx));
        assert!(b.read_with(cx, |n, _| n.ids().is_empty()));
        std::fs::remove_file(&path).ok();
    }

    /// Notes kept in memory only are marked "Not saved" (#136); a file's
    /// notes kept under a name aren't.
    #[gpui::test]
    fn memory_only_notes_are_marked(cx: &mut TestAppContext) {
        let (path, file) = log("memory");
        cx.update(gpui_component::init);
        let (notes, cx) = cx.add_window_view(|_, cx| Notes::new(cx));
        let marked = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            cx.debug_bounds("note-memory-0").is_some()
        };
        notes.update(cx, |n, cx| {
            n.set_log(Some(file.clone()), None, cx);
            n.add(0, 1, None, cx);
        });
        assert!(notes.read_with(cx, |n, _| n.saved_as().is_none()));
        assert!(marked(cx));
        notes.update(cx, |n, cx| {
            n.set_log(Some(file.clone()), Some(path.clone()), cx)
        });
        notes.update(cx, |n, cx| n.add(0, 1, None, cx));
        assert!(!marked(cx));
        std::fs::remove_file(&path).ok();
    }

    fn long_log(name: &str) -> (PathBuf, Arc<LogFile>) {
        let path = std::env::temp_dir().join(format!("kloggr-notes-{}-{name}", std::process::id()));
        let text: String = (1..=100).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&path, text).unwrap();
        let log = Arc::new(LogFile::open(&path).unwrap());
        (path, log)
    }

    /// A new note (#167) gets the focus, after a draw, and is scrolled into
    /// the list's view when the list is longer than the panel.
    #[gpui::test]
    fn a_new_note_is_focused_and_shown(cx: &mut TestAppContext) {
        let (path, file) = long_log("focus");
        cx.update(gpui_component::init);
        let (notes, cx) = cx.add_window_view(|_, cx| Notes::new(cx));
        notes.update(cx, |n, cx| n.set_log(Some(file.clone()), None, cx));
        for line in 0..30 {
            notes.update(cx, |n, cx| n.add(line, 1, None, cx));
            let id = notes.read_with(cx, |n, _| n.ids()[line].clone());
            notes.update(cx, |n, cx| n.edited(&id, format!("note {line}"), cx));
        }
        cx.run_until_parked();
        notes.update(cx, |n, cx| n.add(80, 1, None, cx));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();

        let focused = cx.update(|window, cx| {
            let editor = notes.read(cx).items[30].editor.clone().unwrap();
            gpui::Focusable::focus_handle(editor.read(cx), cx).is_focused(window)
        });
        assert!(focused, "the new note's editor has the focus");
        let list = cx.debug_bounds("notes-list").unwrap();
        let note = cx.debug_bounds("note-30").unwrap();
        assert!(
            list.size.height < px(30. * 80.),
            "the list is longer than the panel"
        );
        assert!(
            note.top() >= list.top() && note.bottom() <= list.bottom(),
            "the new note is in view: {note:?} in {list:?}"
        );
        std::fs::remove_file(&path).ok();
    }

    /// Clear all (#167) asks first: Cancel keeps the notes, Delete removes
    /// them all, here the in-memory notes of a temporary tab; another file's
    /// notes are left alone.
    #[gpui::test]
    fn clear_all_asks_first(cx: &mut TestAppContext) {
        let (_path, file) = log("clear");
        let (_, other_file) = log("clear-other");
        cx.update(gpui_component::init);
        let (notes, cx) = cx.add_window_view(|_, cx| Notes::new(cx));
        let other = cx.new(Notes::new);
        notes.update(cx, |n, cx| n.set_log(Some(file.clone()), None, cx));
        other.update(cx, |n, cx| n.set_log(Some(other_file), None, cx));
        for (line, text) in [(0, "one"), (1, "two")] {
            notes.update(cx, |n, cx| n.add(line, 1, None, cx));
            let id = notes.read_with(cx, |n, _| n.ids()[line].clone());
            notes.update(cx, |n, cx| n.edited(&id, text.into(), cx));
        }
        other.update(cx, |n, cx| n.add(0, 1, None, cx));
        let id = other.read_with(cx, |n, _| n.ids()[0].clone());
        other.update(cx, |n, cx| n.edited(&id, "kept".into(), cx));

        notes.update_in(cx, |n, window, cx| n.confirm_clear_all(window, cx));
        cx.run_until_parked();
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert_eq!(notes.read_with(cx, |n, _| n.texts()), ["one", "two"]);

        notes.update_in(cx, |n, window, cx| n.confirm_clear_all(window, cx));
        cx.run_until_parked();
        // A note made while it asks (as from another tab) isn't counted, so
        // it stays.
        notes.update(cx, |n, cx| n.add(2, 1, None, cx));
        let late = notes.read_with(cx, |n, _| n.ids()[2].clone());
        notes.update(cx, |n, cx| n.edited(&late, "late".into(), cx));
        cx.simulate_prompt_answer("Delete");
        cx.run_until_parked();
        assert_eq!(notes.read_with(cx, |n, _| n.texts()), ["late"]);
        notes.update(cx, |n, cx| n.clear_all(cx));
        assert!(notes.read_with(cx, |n, _| n.ids().is_empty()));
        assert!(notes.read_with(cx, |n, _| n.spans().is_empty()));
        assert_eq!(other.read_with(cx, |n, _| n.texts()), ["kept"]);

        // With no notes there is nothing to ask.
        notes.update_in(cx, |n, window, cx| n.confirm_clear_all(window, cx));
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
    }
}
