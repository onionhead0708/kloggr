//! The Help menu (klogg: `MainWindow::documentation`, `about`, and
//! `IssueReporter::reportIssue`).
//!
//! Documentation shows `docs/user-guide.md`, built into the binary, in its
//! own window as klogg shows its built-in `documentation.html`. Report Issue
//! opens a new GitHub issue with klogg's bug template, the version and the
//! system filled in.

use std::ops::Range;
use std::sync::LazyLock;

use base64::Engine as _;

use crate::tr;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Global, InteractiveElement, IntoElement,
    KeyDownEvent, ListOffset, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, WindowBounds, WindowHandle, WindowOptions, actions, div, px,
    size,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::text::{RangeHighlight, TextView, TextViewState};
use gpui_component::{ActiveTheme, IconName, Root, Sizable, WindowExt, h_flex, v_flex};
use kloggr_core::crash;

actions!(help, [ShowDocumentation, ReportIssue, About]);

/// The user guide shown by Help > Documentation.
pub const GUIDE: &str = include_str!("../../../docs/user-guide.md");

/// The guide's screenshots, built in like the guide: each one's path as the
/// guide writes it (relative to `docs/`) and its PNG bytes (see
/// [`shown_guide`]). Taken with
/// `scripts/screenshots.sh`.
pub const SCREENSHOTS: [(&str, &[u8]); 6] = [
    (
        "screenshots/main-window.png",
        include_bytes!("../../../docs/screenshots/main-window.png"),
    ),
    (
        "screenshots/quick-find.png",
        include_bytes!("../../../docs/screenshots/quick-find.png"),
    ),
    (
        "screenshots/highlighters.png",
        include_bytes!("../../../docs/screenshots/highlighters.png"),
    ),
    (
        "screenshots/table-mode.png",
        include_bytes!("../../../docs/screenshots/table-mode.png"),
    ),
    (
        "screenshots/table-formats.png",
        include_bytes!("../../../docs/screenshots/table-formats.png"),
    ),
    (
        "screenshots/dark-style.png",
        include_bytes!("../../../docs/screenshots/dark-style.png"),
    ),
];

/// The guide as Help > Documentation shows it: [`GUIDE`] with each
/// screenshot's path replaced by its bytes as a `data:` URL, which the text
/// view decodes once. The files themselves aren't installed with kloggr.
pub fn shown_guide() -> &'static str {
    static SHOWN: LazyLock<String> = LazyLock::new(|| {
        let mut text = GUIDE.to_owned();
        for (path, png) in SCREENSHOTS {
            let url = format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(png)
            );
            text = text.replace(&format!("]({path})"), &format!("]({url})"));
        }
        text
    });
    &SHOWN
}

/// The documentation window's title.
fn documentation_title() -> SharedString {
    tr!("kloggr documentation")
}

/// A heading of the guide, for the contents list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// 2 for `##`, 3 for `###`.
    pub level: usize,
    pub title: String,
    /// The title's byte range in the guide's Markdown.
    pub source: Range<usize>,
}

/// The `##` and `###` headings of `markdown`, outside code blocks.
pub fn headings(markdown: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut fenced = false;
    let mut offset = 0;
    for line in markdown.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let text = line.trim_end();
        if text.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        for (marker, level) in [("### ", 3), ("## ", 2)] {
            if let Some(title) = text.strip_prefix(marker) {
                let at = start + marker.len();
                out.push(Heading {
                    level,
                    title: title.trim().to_owned(),
                    source: at..at + title.trim_end().len(),
                });
                break;
            }
        }
    }
    out
}

/// The byte ranges of `query` in `text`, case ignored (ASCII and simple
/// Unicode lower case), not overlapping.
pub fn find_all(text: &str, query: &str) -> Vec<Range<usize>> {
    let query = query.to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    // Lower-casing can change byte lengths: map each char of the lowered
    // text back to its start in `text`.
    let mut lowered = String::with_capacity(text.len());
    let mut starts = Vec::with_capacity(text.len());
    for (at, ch) in text.char_indices() {
        for low in ch.to_lowercase() {
            starts.extend(std::iter::repeat_n(at, low.len_utf8()));
            lowered.push(low);
        }
    }
    starts.push(text.len());
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = lowered[from..].find(&query) {
        let (a, b) = (from + i, from + i + query.len());
        let end = starts[b..]
            .iter()
            .copied()
            .find(|&e| e > starts[a])
            .unwrap_or(text.len());
        out.push(starts[a]..end);
        from = b;
    }
    out
}

/// The documentation window's content: the contents on the left, the guide
/// on the right, and a find bar (Ctrl+F) above it (issue #113).
pub struct Documentation {
    text: Entity<TextViewState>,
    headings: Vec<Heading>,
    find: Entity<InputState>,
    finding: bool,
    /// The matches of the find text, as ranges of the rendered text.
    matches: Vec<Range<usize>>,
    current: usize,
    /// The text `matches` were found for (Enter also reports a change).
    query: String,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Documentation {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| {
            TextViewState::markdown(shown_guide(), cx)
                .selectable(true)
                .scrollable(true)
        });
        let find = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Find in the guide")));
        let subscriptions =
            vec![
                cx.subscribe_in(&find, window, |this, _, e: &InputEvent, _, cx| match e {
                    InputEvent::Change => {
                        if *this.find.read(cx).value() != *this.query {
                            this.search(cx)
                        }
                    }
                    InputEvent::PressEnter { shift, .. } => this.step(!*shift, cx),
                    _ => {}
                }),
            ];
        Self {
            text,
            headings: headings(shown_guide()),
            find,
            finding: false,
            matches: Vec::new(),
            current: 0,
            query: String::new(),
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Shows the find bar and puts the cursor in it.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = true;
        self.find.update(cx, |s, cx| s.focus(window, cx));
        self.search(cx);
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = false;
        self.matches.clear();
        self.text.update(cx, |t, cx| t.clear_range_highlights(cx));
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Highlights every match of the find text and shows the first.
    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.find.read(cx).value().to_string();
        self.query = query.clone();
        let rendered = self.text.read(cx).rendered_text();
        self.matches = find_all(rendered.as_str(), &query);
        self.current = 0;
        self.show_matches(cx);
    }

    /// The next (or previous) match, wrapping around.
    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let n = self.matches.len();
        if n == 0 {
            return;
        }
        self.current = if forward {
            (self.current + 1) % n
        } else {
            (self.current + n - 1) % n
        };
        self.show_matches(cx);
    }

    fn show_matches(&mut self, cx: &mut Context<Self>) {
        let theme = cx.theme();
        let (all, current) = (theme.yellow.opacity(0.35), theme.yellow.opacity(0.8));
        let highlights: Vec<_> = self
            .matches
            .iter()
            .enumerate()
            .map(|(i, r)| {
                RangeHighlight::new(r.clone(), if i == self.current { current } else { all })
            })
            .collect();
        let shown = self.matches.get(self.current).cloned();
        self.text.update(cx, |t, cx| {
            t.set_range_highlights(highlights, cx).ok();
            if let Some(range) = shown {
                t.reveal_range(range, cx).ok();
            }
        });
        cx.notify();
    }

    /// Scrolls the guide so that heading `i` of the contents is at the top
    /// (#117), or as near as the end of the guide allows.
    ///
    /// A reveal scrolls as little as it can: it would leave a heading below
    /// the page at its bottom. Scrolled to the end first, the guide reveals
    /// every heading from below, which puts its block at the top.
    fn go_to(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(heading) = self.headings.get(i) else {
            return;
        };
        let source = heading.source.clone();
        self.text.update(cx, |t, cx| {
            if let Some(range) = t.rendered_text().range_for_source(source) {
                let list = t.list_state();
                list.scroll_to(ListOffset {
                    item_ix: list.item_count(),
                    offset_in_item: px(0.),
                });
                t.reveal_range(range.start..range.start, cx).ok();
            }
        });
    }

    /// "3 of 12", or "Not found".
    fn find_status(&self, cx: &App) -> String {
        if self.find.read(cx).value().is_empty() {
            String::new()
        } else if self.matches.is_empty() {
            tr!("Not found").to_string()
        } else {
            tr!(
                "{n} of {total}",
                n = self.current + 1,
                total = self.matches.len()
            )
            .to_string()
        }
    }

    fn render_contents(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let theme = cx.theme();
        let (border, hover, muted) = (theme.border, theme.muted, theme.muted_foreground);
        let rows = self.headings.iter().enumerate().map(|(i, h)| {
            div()
                .id(("contents", i))
                .px_2()
                .py_0p5()
                .when(h.level == 3, |d| d.pl_5().text_color(muted))
                .when(h.level == 2, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                .rounded_sm()
                .cursor_pointer()
                .hover(|d| d.bg(hover))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(h.title.clone())
                .on_click(cx.listener(move |this, _, _, cx| this.go_to(i, cx)))
        });
        v_flex()
            .id("contents")
            .w(px(230.))
            .flex_none()
            .h_full()
            .py_3()
            .px_1()
            .text_sm()
            .border_r_1()
            .border_color(border)
            .overflow_y_scroll()
            .debug_selector(|| "doc-contents".into())
            .children(rows)
    }

    fn render_find(&self, cx: &mut Context<Self>) -> gpui::Div {
        let theme = cx.theme();
        let (border, muted, danger) = (theme.border, theme.muted_foreground, theme.danger);
        let not_found = !self.find.read(cx).value().is_empty() && self.matches.is_empty();
        h_flex()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(border)
            .child(div().w(px(280.)).child(Input::new(&self.find).small()))
            .child(
                Button::new("doc-find-prev")
                    .icon(IconName::ChevronUp)
                    .small()
                    .ghost()
                    .tooltip(tr!("Previous (Shift+Enter)"))
                    .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
            )
            .child(
                Button::new("doc-find-next")
                    .icon(IconName::ChevronDown)
                    .small()
                    .ghost()
                    .tooltip(tr!("Next (Enter)"))
                    .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
            )
            .child(
                div()
                    .px_2()
                    .text_sm()
                    .text_color(if not_found { danger } else { muted })
                    .child(self.find_status(cx)),
            )
            .child(div().flex_1())
            .child(
                Button::new("doc-find-close")
                    .icon(IconName::Close)
                    .small()
                    .ghost()
                    .tooltip(tr!("Close (Esc)"))
                    .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
            )
    }
}

impl Render for Documentation {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let titlebar = crate::OWN_TITLE_BAR.then(|| crate::title_bar(documentation_title()));
        let find = if self.finding {
            Some(self.render_find(cx))
        } else {
            None
        };
        let contents = self.render_contents(cx);
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .bg(cx.theme().background)
            // Before the guide and the input: Ctrl+F, F3, Esc.
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let k = &e.keystroke;
                let secondary = k.modifiers.secondary();
                if secondary && k.key == "f" {
                    this.open_find(window, cx);
                    cx.stop_propagation();
                } else if k.key == "f3" {
                    this.step(!k.modifiers.shift, cx);
                    cx.stop_propagation();
                } else if k.key == "escape" && this.finding {
                    this.close_find(window, cx);
                    cx.stop_propagation();
                }
            }))
            .children(titlebar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(contents)
                    .child(
                        v_flex().flex_1().min_w_0().h_full().children(find).child(
                            div().flex_1().min_h_0().px_6().py_4().child(
                                TextView::new(&self.text)
                                    .selectable(true)
                                    .scrollable(true)
                                    .size_full(),
                            ),
                        ),
                    ),
            )
    }
}

/// The open documentation window, if any.
struct DocumentationWindow(Option<WindowHandle<Root>>);

impl Global for DocumentationWindow {}

/// Whether `window` is the documentation's (it doesn't keep the app open).
pub fn is_documentation_window(window: gpui::AnyWindowHandle, cx: &App) -> bool {
    cx.try_global::<DocumentationWindow>()
        .and_then(|d| d.0)
        .is_some_and(|handle| window == handle.into())
}

/// Help > Documentation: shows the user guide, opening its window if needed.
pub fn show_documentation(cx: &mut App) {
    // Not from inside another window's update.
    cx.defer(|cx| {
        let open = cx
            .try_global::<DocumentationWindow>()
            .and_then(|d| d.0)
            .filter(|handle| handle.update(cx, |_, w, _| w.activate_window()).is_ok());
        if open.is_some() {
            return;
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1060.), px(860.)),
                cx,
            ))),
            app_id: Some(crate::APP_ID.into()),
            ..crate::window_base_options(documentation_title())
        };
        let handle = cx
            .open_window(options, |window, cx| {
                let docs = cx.new(|cx| Documentation::new(window, cx));
                cx.new(|cx| Root::new(docs, window, cx))
            })
            .ok();
        cx.set_global(DocumentationWindow(handle));
    });
}

/// Help > Report Issue (klogg: `IssueReporter::reportIssue` with
/// `IssueTemplate::Bug`).
pub fn report_issue(cx: &mut App) {
    cx.open_url(&crash::bug_report_url());
}

/// Help > About (klogg: `MainWindow::about`).
pub fn about(window: &mut Window, cx: &mut App) {
    let text = tr!(
        "**kloggr {version}**\n\n\
         A fast log viewer for very large files.\n\n\
         [{repo}]({repo})\n\n\
         kloggr is a Rust rewrite of [klogg](https://github.com/variar/klogg) \
         by Anton Filimonov and contributors, itself a fork of \
         [glogg](https://glogg.bonnefon.org) by Nicolas Bonnefon.\n\n\
         You may modify and redistribute the program under the terms of the \
         GPL (version 3 or later).",
        version = env!("CARGO_PKG_VERSION"),
        repo = kloggr_core::REPOSITORY,
    );
    let text: SharedString = format!(
        "{text}\n\n{}",
        tr!(
            "The libraries it is built with keep their own licences: they are \
             listed, with their texts, in THIRD-PARTY-LICENSES \
             (THIRD-PARTY-LICENSES.txt on Windows and macOS), installed next to \
             kloggr's LICENSE."
        )
    )
    .into();
    let text = match crate::LOG_FILE.get() {
        Some(path) => tr!(
            "{text}\n\nLog file: `{path}`",
            text = text,
            path = path.display()
        ),
        None => text,
    };
    // After the menu that chose About has closed: it gives the focus back to
    // where it was, which would take it from the dialog and Escape with it.
    window.defer(cx, move |window, cx| {
        window.open_alert_dialog(cx, move |alert, _, _| {
            alert
                .title(tr!("About kloggr"))
                .description(TextView::markdown("about", text.clone()).selectable(true))
                .ok_text(tr!("Close"))
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    /// The image paths of `markdown` (`![alt](path)`), in order.
    fn image_paths(markdown: &str) -> Vec<&str> {
        markdown
            .match_indices("![")
            .filter_map(|(at, _)| {
                let rest = &markdown[at..];
                let open = rest.find("](")? + 2;
                let close = rest[open..].find(')')?;
                Some(&rest[open..open + close])
            })
            .collect()
    }

    #[test]
    fn image_paths_of_markdown() {
        let md = "text ![a](one.png) and ![b c](dir/two.png)\n![broken](x";
        assert_eq!(image_paths(md), vec!["one.png", "dir/two.png"]);
    }

    /// Each image of the guide is built in, and each built-in screenshot is
    /// in the guide, a PNG, and the file of the same name in `docs/`.
    #[test]
    fn the_guide_shows_the_built_in_screenshots() {
        let used = image_paths(GUIDE);
        assert!(!used.is_empty());
        for path in &used {
            assert!(
                SCREENSHOTS.iter().any(|(p, _)| p == path),
                "{path} is in the guide but not in SCREENSHOTS"
            );
        }
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        for (path, png) in SCREENSHOTS {
            assert!(used.contains(&path), "{path} isn't in the guide");
            assert!(png.starts_with(b"\x89PNG"), "{path} isn't a PNG");
            assert_eq!(std::fs::read(docs.join(path)).unwrap(), png);
        }
        // Every screenshot in docs/screenshots is built in.
        for entry in std::fs::read_dir(docs.join("screenshots")).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            let path = format!("screenshots/{name}");
            assert!(
                SCREENSHOTS.iter().any(|(p, _)| *p == path),
                "{path} isn't in SCREENSHOTS"
            );
        }
    }

    /// The shown guide has the same headings, and every image is a data URL.
    #[test]
    fn the_shown_guide_embeds_the_screenshots() {
        let shown = shown_guide();
        let titles = |md| {
            headings(md)
                .into_iter()
                .map(|h| h.title)
                .collect::<Vec<_>>()
        };
        assert_eq!(titles(shown), titles(GUIDE));
        let images = image_paths(shown);
        assert_eq!(images.len(), image_paths(GUIDE).len());
        for url in images {
            assert!(
                url.starts_with("data:image/png;base64,"),
                "{}",
                &url[..40.min(url.len())]
            );
        }
    }

    /// The README's images are the guide's screenshots.
    #[test]
    fn readme_images_exist() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
        let used = image_paths(&readme);
        assert!(!used.is_empty());
        for path in used {
            let built_in = path.strip_prefix("docs/").unwrap_or(path);
            assert!(
                SCREENSHOTS.iter().any(|(p, _)| *p == built_in),
                "README image {path} isn't a screenshot of the guide"
            );
        }
    }

    #[test]
    fn headings_of_the_guide() {
        let list = headings("# Title\n## One\ntext\n```\n## not a heading\n```\n### Two  \n");
        assert_eq!(
            list,
            [
                Heading {
                    level: 2,
                    title: "One".into(),
                    source: 11..14
                },
                Heading {
                    level: 3,
                    title: "Two".into(),
                    source: 49..52
                },
            ]
        );
        let guide = headings(GUIDE);
        assert!(guide.iter().any(|h| h.level == 2 && h.title == "Searching"));
        for h in &guide {
            assert_eq!(&GUIDE[h.source.clone()], h.title);
        }
    }

    #[test]
    fn find_ignores_case() {
        assert_eq!(find_all("Tab tab TAB", "tab"), [0..3, 4..7, 8..11]);
        assert_eq!(find_all("aaaa", "aa"), [0..2, 2..4]);
        assert!(find_all("abc", "").is_empty());
        // Byte ranges of the original text, whose lower case differs in length.
        assert_eq!(find_all("İx ix", "x"), [2..3, 5..6]);
        assert_eq!(find_all("Ärger", "är"), vec![0..3]);
    }

    /// Ctrl+F finds in the guide; Esc closes the bar (#113).
    #[gpui::test]
    fn find_in_the_guide(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (docs, cx) = cx.add_window_view(Documentation::new);
        cx.run_until_parked();
        assert!(cx.debug_bounds("doc-contents").is_some());
        let focus = docs.read_with(cx, |d, _| d.focus.clone());
        cx.update(|window, cx| window.focus(&focus, cx));
        cx.simulate_keystrokes("secondary-f");
        assert!(docs.read_with(cx, |d, _| d.finding));
        cx.simulate_input("scratchpad");
        cx.run_until_parked();
        let (n, status) = docs.read_with(cx, |d, cx| (d.matches.len(), d.find_status(cx)));
        assert!(n > 2, "{n}");
        assert_eq!(status, format!("1 of {n}"));
        cx.simulate_keystrokes("enter");
        assert_eq!(
            docs.read_with(cx, |d, cx| d.find_status(cx)),
            format!("2 of {n}")
        );
        cx.simulate_keystrokes("shift-enter shift-enter");
        assert_eq!(
            docs.read_with(cx, |d, cx| d.find_status(cx)),
            format!("{n} of {n}")
        );
        cx.simulate_input("zzzz");
        assert_eq!(docs.read_with(cx, |d, cx| d.find_status(cx)), "Not found");
        cx.simulate_keystrokes("escape");
        assert!(!docs.read_with(cx, |d, _| d.finding));
        // The contents scroll to a heading without error.
        docs.update(cx, |d, cx| d.go_to(3, cx));
        let _: &mut VisualTestContext = cx;
    }

    /// A clicked heading of the contents goes to the top of the guide,
    /// whether it was below or above (#117): the scroll position is the
    /// same both ways, at the start of a block.
    #[gpui::test]
    fn heading_at_the_top(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (docs, cx) = cx.add_window_view(Documentation::new);
        cx.run_until_parked();
        let go_to = |i: usize, cx: &mut VisualTestContext| {
            docs.update(cx, |d, cx| d.go_to(i, cx));
            for _ in 0..5 {
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
            }
            docs.read_with(cx, |d, cx| {
                d.text.read(cx).list_state().logical_scroll_top()
            })
        };
        let down = go_to(5, cx);
        assert!(down.item_ix > 0, "{down:?}");
        assert_eq!(down.offset_in_item, px(0.));
        let next = go_to(6, cx);
        assert!(next.item_ix > down.item_ix, "{next:?} after {down:?}");
        let up = go_to(5, cx);
        assert_eq!(up.item_ix, down.item_ix);
        assert_eq!(up.offset_in_item, px(0.));
    }
}
