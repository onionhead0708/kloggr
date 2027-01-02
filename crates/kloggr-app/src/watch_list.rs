//! The watch list (#30 part 2): Tools > Watch List…, patterns checked
//! against the lines added to the open files, with their actions. Not in
//! klogg. The list is global (`watch.toml`); each tab can pause it with
//! "Watch this file". Only new lines are checked: never a file as it is
//! opened or reloaded, but a rotated file once from its start.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::background;
use crate::crawler::{Crawler, CrawlerEvent, NewMatches, WatchNotice};
use crate::dialogs::Role;
use crate::icons::Lucide;
use crate::tr;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, Global, InteractiveElement,
    IntoElement, ParentElement, PathPromptOptions, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputState};
use gpui_component::{ActiveTheme, Disableable, Sizable, WindowExt, h_flex, v_flex};
use kloggr_core::watch_list::{self, MAX_MARKS, Watch, WatchHit, WatchList};

/// The watch list of the app, saved in the configuration folder.
pub struct WatchLists {
    pub list: WatchList,
    config_dir: Option<PathBuf>,
}

impl Global for WatchLists {}

impl WatchLists {
    pub fn init(config_dir: Option<PathBuf>, cx: &mut App) {
        let list = config_dir
            .as_deref()
            .map(WatchList::load)
            .unwrap_or_default();
        cx.set_global(Self { list, config_dir });
    }

    /// The list; empty if the global isn't installed (tests).
    pub fn get(cx: &App) -> WatchList {
        cx.try_global::<Self>()
            .map(|s| s.list.clone())
            .unwrap_or_default()
    }

    /// Replaces the list and saves it.
    pub fn set(list: WatchList, cx: &mut App) {
        if !cx.has_global::<Self>() {
            Self::init(None, cx);
        }
        let this = cx.global_mut::<Self>();
        this.list = list;
        if let Some(dir) = &this.config_dir
            && let Err(e) = this.list.save(dir)
        {
            tracing::warn!("cannot save the watch list: {e}");
        }
    }
}

impl Crawler {
    /// Checks the complete lines from `watched_to` on with the watch list,
    /// on a worker; the actions run when it is done.
    pub(crate) fn check_watches(&mut self, cx: &mut Context<Self>) {
        let Some(log) = self.log.clone() else { return };
        let complete = crate::follow::complete_lines(&log);
        let from = std::mem::replace(&mut self.watched_to, complete).min(complete);
        if from >= complete || !self.watch_this_file {
            return;
        }
        let list = WatchLists::get(cx);
        let matchers = list.matchers_for(log.path());
        if matchers.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let checked = log.clone();
            let hits = background::run_blocking("kloggr-watch", &executor, move || {
                watch_list::check(&checked, &matchers, from..complete, &AtomicBool::new(false))
            })
            .await;
            if let Some(Ok(hits)) = hits {
                this.update(cx, |c, cx| c.watch_matched(&log, &list, hits, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Runs the actions of the watches that matched.
    fn watch_matched(
        &mut self,
        checked: &Arc<kloggr_core::LogFile>,
        list: &WatchList,
        hits: Vec<WatchHit>,
        cx: &mut Context<Self>,
    ) {
        // Lines of an older snapshot of another file (replaced since).
        let Some(log) = self.log.clone() else { return };
        if log.path() != checked.path() || log.line_count() < checked.line_count() {
            return;
        }
        let count = log.line_count();
        let mut first_stop = None;
        for hit in hits {
            let Some(w) = list.watches.get(hit.watch) else {
                continue;
            };
            let (Some(&first), Some(&last)) = (hit.lines.first(), hit.lines.last()) else {
                continue;
            };
            if w.mark_line && self.watch_marks < MAX_MARKS {
                let room = MAX_MARKS - self.watch_marks;
                self.filter.update(cx, |f, cx| {
                    let new: Vec<usize> = hit
                        .lines
                        .iter()
                        .copied()
                        .filter(|&l| !f.marks().contains(l))
                        .take(room)
                        .collect();
                    self.watch_marks += new.len();
                    f.toggle_marks(new, count);
                    cx.notify();
                });
            }
            if w.stop_follow && first_stop.is_none() {
                first_stop = Some(first);
            }
            if w.mark_tab {
                let new = self
                    .new_matches
                    .get_or_insert(NewMatches { first, count: 0 });
                new.count += hit.count;
                cx.emit(CrawlerEvent::NewMatches);
            }
            if w.notify {
                let text = log
                    .line_text(last)
                    .map(|t| t.trim_end().chars().take(200).collect())
                    .unwrap_or_default();
                cx.emit(CrawlerEvent::WatchNotify(WatchNotice {
                    watch: hit.watch,
                    line: last,
                    text,
                    count: hit.count,
                }));
            }
            self.watch_message = Some((
                tr!(
                    "Watch \"{pattern}\" matched line {line}",
                    pattern = w.pattern,
                    line = first + 1
                )
                .to_string(),
                first,
            ));
        }
        if let Some(line) = first_stop {
            if self.following {
                self.set_follow(false, cx);
            }
            self.current_line = line;
            self.main.update(cx, |v, cx| v.show_line(line, cx));
        }
        cx.emit(CrawlerEvent::Status);
        cx.notify();
    }

    /// Shows the line of the watch list's last match (a click on its
    /// message in the status bar), and forgets the message.
    pub(crate) fn show_watch_match(&mut self, cx: &mut Context<Self>) {
        let Some((_, line)) = self.watch_message.take() else {
            return;
        };
        self.show_line_in_views(line, cx);
    }

    /// Shows file line `line` in both views.
    pub(crate) fn show_line_in_views(&mut self, line: usize, cx: &mut Context<Self>) {
        self.current_line = line;
        self.filtered.update(cx, |v, cx| v.show_line(line, cx));
        self.main.update(cx, |v, cx| v.show_line(line, cx));
        cx.notify();
    }
}

/// Emitted by the dialog when it should close.
pub struct Close;

/// One row of the dialog.
struct WatchRow {
    pattern: Entity<InputState>,
    files: Entity<InputState>,
    watch: Watch,
}

/// Tools > Watch List…: a table of watches with their actions; add,
/// remove, move, import and export.
pub struct WatchListEditor {
    rows: Vec<WatchRow>,
    message: Option<String>,
}

impl EventEmitter<Close> for WatchListEditor {}

const PATTERN_WIDTH: f32 = 230.;
const FILES_WIDTH: f32 = 150.;
const CHECK_WIDTH: f32 = 46.;
const ACTION_WIDTH: f32 = 74.;

impl WatchListEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            rows: Vec::new(),
            message: None,
        };
        for w in WatchLists::get(cx).watches {
            this.push(w, window, cx);
        }
        this
    }

    fn push(&mut self, watch: Watch, window: &mut Window, cx: &mut Context<Self>) {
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
        self.rows.push(WatchRow {
            pattern: input(watch.pattern.clone(), tr!("Pattern"), window, cx),
            files: input(watch.files.clone(), tr!("All files"), window, cx),
            watch,
        });
    }

    /// The list as edited; rows without a pattern are dropped.
    pub fn list(&self, cx: &App) -> WatchList {
        WatchList {
            watches: self
                .rows
                .iter()
                .map(|r| Watch {
                    pattern: r.pattern.read(cx).value().to_string(),
                    files: r.files.read(cx).value().trim().to_owned(),
                    ..r.watch.clone()
                })
                .filter(|w| !w.pattern.is_empty())
                .collect(),
        }
    }

    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.push(Watch::default(), window, cx);
        if let Some(row) = self.rows.last() {
            row.pattern.focus_handle(cx).focus(window, cx);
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
            this.update_in(cx, |this, window, cx| this.import_file(&path, window, cx))
                .ok();
        })
        .detach();
    }

    /// Adds the watches of a file written by Export that aren't in the
    /// list yet (same pattern, regex and case). OK keeps the result.
    pub fn import_file(
        &mut self,
        path: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let list = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|text| WatchList::from_toml(&text).map_err(|e| e.message().to_owned()));
        self.message = Some(match list {
            Ok(list) => {
                let key = |w: &Watch| (w.pattern.clone(), w.regex, w.match_case);
                let mut present: Vec<_> = self.list(cx).watches.iter().map(key).collect();
                let (mut added, mut skipped) = (0, 0);
                for w in list.watches.into_iter().filter(|w| !w.pattern.is_empty()) {
                    if present.contains(&key(&w)) {
                        skipped += 1;
                    } else {
                        present.push(key(&w));
                        self.push(w, window, cx);
                        added += 1;
                    }
                }
                tr!(
                    "Added {count} watch(es) from {file}; {skipped} already in the list",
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

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&dir, Some("watch.toml"));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            this.update(cx, |this, cx| this.export_to(path, cx)).ok();
        })
        .detach();
    }

    /// Writes the rows as TOML, the format of `watch.toml`.
    pub fn export_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let text = self.list(cx).to_toml();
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
        let list = self.list(cx);
        WatchLists::set(list, cx);
    }

    /// A check box of row `i`, without a label (the column has one).
    fn check(
        &self,
        i: usize,
        what: &str,
        on: bool,
        set: fn(&mut Watch, bool),
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .w(px(width))
            .flex_none()
            .flex()
            .justify_center()
            .child(
                Checkbox::new(SharedString::from(format!("watch-{what}-{i}")))
                    .checked(on)
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        set(&mut this.rows[i].watch, *on);
                        cx.notify();
                    })),
            )
    }
}

impl Render for WatchListEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let n = self.rows.len();
        let rows: Vec<_> = (0..n)
            .map(|i| {
                let id = |what: &str| SharedString::from(format!("watch-{what}-{i}"));
                let row = &self.rows[i];
                let w = row.watch.clone();
                h_flex()
                    .gap_1()
                    .py_0p5()
                    .child(self.check(i, "on", w.on, |w, v| w.on = v, CHECK_WIDTH, cx))
                    .child(
                        div()
                            .w(px(PATTERN_WIDTH))
                            .flex_none()
                            .child(Input::new(&row.pattern).small()),
                    )
                    .child(self.check(i, "regex", w.regex, |w, v| w.regex = v, CHECK_WIDTH, cx))
                    .child(self.check(
                        i,
                        "case",
                        w.match_case,
                        |w, v| w.match_case = v,
                        CHECK_WIDTH,
                        cx,
                    ))
                    .child(
                        div()
                            .w(px(FILES_WIDTH))
                            .flex_none()
                            .child(Input::new(&row.files).small()),
                    )
                    .child(self.check(
                        i,
                        "stop",
                        w.stop_follow,
                        |w, v| w.stop_follow = v,
                        ACTION_WIDTH,
                        cx,
                    ))
                    .child(self.check(
                        i,
                        "mark",
                        w.mark_line,
                        |w, v| w.mark_line = v,
                        ACTION_WIDTH,
                        cx,
                    ))
                    .child(self.check(
                        i,
                        "tab",
                        w.mark_tab,
                        |w, v| w.mark_tab = v,
                        ACTION_WIDTH,
                        cx,
                    ))
                    .child(self.check(i, "notify", w.notify, |w, v| w.notify = v, ACTION_WIDTH, cx))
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
            })
            .collect();
        let header = |text: SharedString, width: f32| {
            div()
                .w(px(width))
                .flex_none()
                .flex()
                .justify_center()
                .child(text)
        };
        v_flex()
            .gap_2()
            .child(div().text_sm().text_color(muted).child(tr!(
                "Lines added to the open files are checked; a match runs the actions ticked."
            )))
            .child(
                v_flex()
                    .h(px(330.))
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .p_2()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_1()
                            .text_sm()
                            .text_color(muted)
                            .child(header(tr!("On"), CHECK_WIDTH))
                            .child(div().w(px(PATTERN_WIDTH)).flex_none().child(tr!("Pattern")))
                            .child(header(tr!("Regex"), CHECK_WIDTH))
                            .child(header("Aa".into(), CHECK_WIDTH))
                            .child(div().w(px(FILES_WIDTH)).flex_none().child(tr!("Files")))
                            .child(header(tr!("Stop follow"), ACTION_WIDTH))
                            .child(header(tr!("Mark line"), ACTION_WIDTH))
                            .child(header(tr!("Mark tab"), ACTION_WIDTH))
                            .child(header(tr!("Notify"), ACTION_WIDTH)),
                    )
                    .child(
                        v_flex()
                            .id("watch-rows")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .when(n == 0, |list| {
                                list.child(crate::highlighters_dialog::empty_hint(
                                    tr!("No watches yet: click Add"),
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
                        Button::new("watch-add")
                            .label(tr!("Add"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    )
                    .child(
                        Button::new("watch-import")
                            .label(tr!("Import…"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.import(window, cx))),
                    )
                    .child(
                        Button::new("watch-export")
                            .label(tr!("Export…"))
                            .small()
                            .on_click(cx.listener(|this, _, window, cx| this.export(window, cx))),
                    )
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
                            Button::new("watch-cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Close))),
                        ),
                        (
                            Role::Ok,
                            Button::new("watch-ok")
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

/// Opens Tools > Watch List….
pub fn edit_watch_list(window: &mut Window, cx: &mut App) {
    let editor = cx.new(|cx| WatchListEditor::new(window, cx));
    window
        .subscribe(&editor, cx, |_, _: &Close, window, cx| {
            window.close_dialog(cx)
        })
        .detach();
    crate::dialogs::open_editor(
        tr!("Watch list"),
        1080.,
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

    #[gpui::test]
    fn watch_list_dialog(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            WatchLists::set(
                WatchList {
                    watches: vec![Watch {
                        pattern: "OutOfMemory".into(),
                        files: "*payments*.log".into(),
                        notify: false,
                        ..Watch::default()
                    }],
                },
                cx,
            );
        });
        let (editor, cx): (Entity<WatchListEditor>, &mut VisualTestContext) =
            cx.add_window_view(WatchListEditor::new);
        let dir = std::env::temp_dir().join(format!("kloggr-watch-dialog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exported = dir.join("watch.toml");
        editor.update(cx, |e, cx| e.export_to(exported.clone(), cx));

        // A new row; an empty one is dropped.
        editor.update_in(cx, |e, window, cx| {
            e.add(window, cx);
            e.add(window, cx);
            e.rows[1]
                .pattern
                .update(cx, |s, cx| s.set_value("deadlock", window, cx));
            e.rows[1].watch.stop_follow = true;
        });
        let list = editor.read_with(cx, |e, cx| e.list(cx));
        assert_eq!(list.watches.len(), 2);
        assert_eq!(list.watches[0].files, "*payments*.log");
        assert!(!list.watches[0].notify);
        assert!(list.watches[1].stop_follow && list.watches[1].notify);

        // Import adds what isn't in the list.
        editor.update_in(cx, |e, window, cx| e.import_file(&exported, window, cx));
        assert_eq!(editor.read_with(cx, |e, cx| e.list(cx)).watches.len(), 2);
        let message = editor.read_with(cx, |e, _| e.message.clone().unwrap());
        assert!(message.starts_with("Added 0 watch(es)"), "{message}");
        let bad = dir.join("bad.toml");
        std::fs::write(&bad, "watch = 3").unwrap();
        editor.update_in(cx, |e, window, cx| e.import_file(&bad, window, cx));
        assert!(
            editor
                .read_with(cx, |e, _| e.message.clone().unwrap())
                .contains("bad.toml")
        );

        // OK keeps it.
        editor.update(cx, |e, cx| e.apply(cx));
        assert_eq!(cx.update(|_, cx| WatchLists::get(cx)), list);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
