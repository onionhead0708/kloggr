//! Choosing a file from a list: Switch to File (Ctrl+Shift+O, klogg:
//! `MainWindow::selectOpenedFile`, the open files' paths with a wildcard
//! filter) and Remove from Favorites (klogg: a `QInputDialog` list).
//!
//! Typing filters the list (`*` and `?` are wildcards, case is ignored, the
//! text may match anywhere in the path); Up and Down move the selection,
//! Enter or a click shows the file's tab, Esc closes.

use std::path::PathBuf;

use crate::tr;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled,
    Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme, Disableable, Sizable, WindowExt, h_flex, v_flex};

/// The tab chosen, by index.
pub struct Chosen(pub usize);

/// A file in the list: the name it is shown under (its tab's) and its path.
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
}

impl Entry {
    /// A file shown under its own name.
    pub fn file(path: PathBuf) -> Self {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        Self { name, path }
    }

    /// The folder shown after the name, dimmed.
    fn folder(&self) -> String {
        self.path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    }
}

pub struct FileSwitcher {
    files: Vec<Entry>,
    ok: gpui::SharedString,
    input: Entity<InputState>,
    /// Indexes in `files` that match the filter.
    pub(crate) shown: Vec<usize>,
    /// Index in `shown`.
    pub(crate) selected: usize,
    _subscription: Subscription,
}

impl EventEmitter<Chosen> for FileSwitcher {}

impl Focusable for FileSwitcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl FileSwitcher {
    pub fn new(
        files: Vec<Entry>,
        selected: usize,
        ok: gpui::SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Filter")));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.filter(cx);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.choose(window, cx),
                _ => {}
            },
        );
        let shown = (0..files.len()).collect();
        Self {
            selected: selected.min(files.len().saturating_sub(1)),
            files,
            ok,
            input,
            shown,
            _subscription: subscription,
        }
    }

    fn filter(&mut self, cx: &App) {
        let pattern = self.input.read(cx).value().to_lowercase();
        self.shown = (0..self.files.len())
            .filter(|&i| {
                let entry = &self.files[i];
                // The name (a tab may be renamed) or the path.
                let path = entry.path.display().to_string().to_lowercase();
                wildcard_match(&pattern, &entry.name.to_lowercase())
                    || wildcard_match(&pattern, &path)
            })
            .collect();
        // klogg selects the first match after each edit.
        self.selected = 0;
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(&index) = self.shown.get(self.selected) {
            cx.emit(Chosen(index));
            window.close_dialog(cx);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let last = self.shown.len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "up" => self.selected = self.selected.saturating_sub(1),
            "down" => self.selected = (self.selected + 1).min(last),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for FileSwitcher {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, selected_bg, muted) =
            (theme.border, theme.list_active, theme.muted_foreground);
        let rows = self.shown.iter().enumerate().map(|(row, &index)| {
            div()
                .id(("open-file", index))
                .px_2()
                .py_0p5()
                .rounded_sm()
                .text_sm()
                .when(row == self.selected, |d| d.bg(selected_bg))
                .flex()
                .gap_2()
                .overflow_hidden()
                .whitespace_nowrap()
                // The name first, in bold, then its folder, dimmed (issue #110).
                .child(
                    div()
                        .flex_none()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(self.files[index].name.clone()),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_ellipsis()
                        .overflow_hidden()
                        .text_color(muted)
                        .child(self.files[index].folder()),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.selected = row;
                    this.choose(window, cx);
                }))
        });
        let empty = self.shown.is_empty();
        v_flex()
            .gap_2()
            .capture_key_down(cx.listener(|this, event, _, cx| this.on_key_down(event, cx)))
            .child(Input::new(&self.input).small())
            .child(
                v_flex()
                    .id("open-files")
                    .h(px(360.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .p_1()
                    .children(rows)
                    .when(empty, |d| {
                        d.child(
                            div()
                                .p_2()
                                .text_sm()
                                .text_color(muted)
                                .child(tr!("No open file matches")),
                        )
                    }),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .children(crate::dialogs::ordered(vec![
                        (
                            crate::dialogs::Role::Cancel,
                            Button::new("switch-cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                        (
                            crate::dialogs::Role::Ok,
                            Button::new("switch-ok")
                                .label(self.ok.clone())
                                .small()
                                .primary()
                                .disabled(empty)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.choose(window, cx)),
                                ),
                        ),
                    ])),
            )
    }
}

/// Whether `text` contains a match of `pattern`, where `*` stands for any
/// run of characters and `?` for one (Qt's unanchored wildcard filter).
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    // Unanchored: as if the pattern were `*pattern*`.
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = Some((0, 0));
    loop {
        if pi == p.len() {
            return true;
        }
        if ti < t.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if p[pi] == '*' {
            pi += 1;
            star = Some((pi, ti));
        } else if let Some((sp, st)) = star
            && st < t.len()
        {
            pi = sp;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
}

/// What the dialog shows.
pub struct Labels {
    pub title: gpui::SharedString,
    /// The button that chooses.
    pub ok: gpui::SharedString,
}

/// Shows the list with `selected` selected; `chosen` gets the index of the
/// file chosen. Keep the returned entity until then (see
/// `key_capture::open`).
pub fn open(
    labels: Labels,
    files: Vec<Entry>,
    selected: usize,
    window: &mut Window,
    cx: &mut App,
    chosen: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Entity<FileSwitcher> {
    let switcher = cx.new(|cx| FileSwitcher::new(files, selected, labels.ok, window, cx));
    window
        .subscribe(&switcher, cx, move |_, Chosen(index), window, cx| {
            chosen(*index, window, cx)
        })
        .detach();
    let dialog_switcher = switcher.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(labels.title.clone())
            .w(px(800.))
            .child(dialog_switcher.clone())
    });
    let focus = switcher.focus_handle(cx);
    window.focus(&focus, cx);
    switcher
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    /// Filtering looks at the shown name and the path (issue #110).
    #[gpui::test]
    fn filters_on_name_and_path(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let files = vec![
            Entry {
                name: "server".into(),
                path: "/var/log/app/a.log".into(),
            },
            Entry::file("/var/log/other/b.log".into()),
        ];
        assert_eq!(files[1].name, "b.log");
        assert_eq!(files[1].folder(), "/var/log/other");
        let (switcher, cx): (Entity<FileSwitcher>, &mut VisualTestContext) =
            cx.add_window_view(|window, cx| FileSwitcher::new(files, 0, "OK".into(), window, cx));
        let shown = |text: &str, cx: &mut VisualTestContext| {
            switcher.update_in(cx, |s, window, cx| {
                s.input.update(cx, |i, cx| i.set_value(text, window, cx));
                s.filter(cx);
                s.shown.clone()
            })
        };
        assert_eq!(shown("serv", cx), [0], "the tab's name");
        assert_eq!(shown("app/a", cx), [0], "the path");
        assert_eq!(shown("b.log", cx), [1]);
        assert_eq!(shown("log", cx), [0, 1]);
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("", "/var/log/a.log"));
        assert!(wildcard_match("log/a", "/var/log/a.log"));
        assert!(wildcard_match("var*a.log", "/var/log/a.log"));
        assert!(wildcard_match("a.?og", "/var/log/a.log"));
        assert!(wildcard_match("*", ""));
        assert!(!wildcard_match("b.log", "/var/log/a.log"));
        assert!(!wildcard_match("a.log?", "/var/log/a.log"));
        assert!(
            wildcard_match("aab", "xaaab"),
            "backtracks after a partial match"
        );
    }
}
