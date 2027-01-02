//! Hide matching lines (#10): the main view leaves out the lines matching a
//! pattern, kept per file. The search skips them unless "Search hidden
//! lines" is ticked. Not in klogg.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, actions, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex};
use kloggr_core::search::{self, HiddenLines, LineSet, Matcher, Pattern};
use kloggr_core::settings::SavedHide;

use crate::background;
use crate::crawler::Crawler;
use crate::icons::{self, KloggrIcon, Lucide};
use crate::tr;

actions!(
    crawler,
    [
        /// View > Hide Matching Lines…: shows the bar.
        HideMatchingLines,
        /// Ctrl+H: hides the lines again, or shows them all.
        ToggleHiddenLines,
    ]
);

/// A tab's hidden lines.
#[derive(Default)]
pub(crate) struct Hide {
    pub(crate) saved: SavedHide,
    /// The bar is shown.
    pub(crate) bar: bool,
    pub(crate) input: Option<Entity<InputState>>,
    /// The hide pattern, while lines are hidden.
    pub(crate) matcher: Option<Arc<Matcher>>,
    /// The hidden lines found so far.
    pub(crate) lines: Option<Arc<HiddenLines>>,
    /// Lines checked: new lines from there are checked as the file grows.
    checked_to: usize,
    /// Lines whose check is done and in `lines` (below `checked_to` while
    /// a check of new lines runs): table mode reads rows only up to here
    /// (#53).
    pub(crate) applied_to: usize,
    /// Checks of new lines that ended before an earlier one.
    done: Vec<(usize, usize)>,
    /// Finding the hidden lines.
    pub(crate) busy: bool,
    pub(crate) error: Option<String>,
    cancel: Arc<AtomicBool>,
}

impl Hide {
    /// A check of lines `from..to` ended: whether `applied_to` moved on.
    fn note_done(&mut self, from: usize, to: usize) -> bool {
        self.done.push((from, to));
        let before = self.applied_to;
        while let Some(i) = self.done.iter().position(|&(f, _)| f == self.applied_to) {
            self.applied_to = self.done.swap_remove(i).1;
        }
        self.applied_to != before
    }

    /// The pattern the search leaves out, if it skips hidden lines.
    pub(crate) fn skipped(&self) -> Option<Arc<Matcher>> {
        (!self.saved.search_hidden)
            .then(|| self.matcher.clone())
            .flatten()
    }
}

fn pattern(saved: &SavedHide) -> Pattern {
    let p = if saved.regex {
        Pattern::regex(&saved.text)
    } else {
        Pattern::plain(&saved.text)
    };
    if saved.match_case {
        p
    } else {
        p.case_insensitive()
    }
}

impl Crawler {
    /// The bar's input, made on first use.
    fn hide_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(input) = &self.hide.input {
            return input.clone();
        }
        let text = self.hide.saved.text.clone();
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(tr!("Pattern"));
            s.set_value(text, window, cx);
            s
        });
        let sub = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let text = input.read(cx).value().to_string();
                this.hide.saved.text = text;
                this.hide.saved.on = true;
                this.apply_hide(cx);
            }
        });
        self._hide_subscription = Some(sub);
        self.hide.input = Some(input.clone());
        input
    }

    /// View > Hide Matching Lines…: shows the bar and focuses its pattern.
    pub(crate) fn show_hide_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hide.bar = true;
        let input = self.hide_input(window, cx);
        let focus = input.focus_handle(cx);
        // Once the bar is drawn (a menu gives the focus back as it closes).
        cx.defer_in(window, move |_, window, cx| window.focus(&focus, cx));
        cx.notify();
    }

    /// Ctrl+H: hides the lines again, or shows them all; the bar without a
    /// pattern yet.
    pub(crate) fn toggle_hidden_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hide.saved.text.is_empty() {
            self.show_hide_bar(window, cx);
            return;
        }
        self.set_hide_on(!self.hide.saved.on, cx);
    }

    pub(crate) fn set_hide_on(&mut self, on: bool, cx: &mut Context<Self>) {
        self.hide.saved.on = on;
        if on {
            self.hide.bar = true;
        }
        self.apply_hide(cx);
        cx.emit(crate::crawler::CrawlerEvent::SessionChanged);
    }

    /// The bar's ✕: shows every line and closes the bar; the pattern stays
    /// for Ctrl+H.
    pub(crate) fn close_hide_bar(&mut self, cx: &mut Context<Self>) {
        self.hide.bar = false;
        self.set_hide_on(false, cx);
    }

    /// The pattern's options and Search hidden lines.
    pub(crate) fn change_hide(&mut self, f: impl FnOnce(&mut SavedHide), cx: &mut Context<Self>) {
        let old = self.hide.saved.clone();
        f(&mut self.hide.saved);
        if (old.regex, old.match_case) != (self.hide.saved.regex, self.hide.saved.match_case) {
            self.apply_hide(cx);
        } else {
            self.hidden_changed(cx);
        }
        cx.emit(crate::crawler::CrawlerEvent::SessionChanged);
        cx.notify();
    }

    /// Restores the tab's hide pattern from the session.
    pub(crate) fn set_saved_hide(&mut self, saved: Option<SavedHide>, cx: &mut Context<Self>) {
        let saved = saved.unwrap_or_default();
        self.hide.bar = saved.on && !saved.text.is_empty();
        self.hide.saved = saved;
        self.hide.input = None;
        if self.log.is_some() {
            self.apply_hide(cx);
        }
    }

    pub(crate) fn saved_hide(&self) -> Option<SavedHide> {
        (!self.hide.saved.text.is_empty()).then(|| self.hide.saved.clone())
    }

    /// Finds the hidden lines again, on a worker: the pattern, the file or
    /// Hide changed. Lines are shown until they are found.
    pub(crate) fn apply_hide(&mut self, cx: &mut Context<Self>) {
        self.hide.cancel.store(true, Ordering::Relaxed);
        self.hide.cancel = Arc::default();
        self.hide.error = None;
        self.hide.busy = false;
        self.hide.lines = None;
        self.hide.matcher = None;
        self.hide.done.clear();
        let saved = self.hide.saved.clone();
        let log = match &self.log {
            Some(log) if saved.on && !saved.text.is_empty() => log.clone(),
            _ => {
                self.push_hidden(cx);
                self.hidden_changed(cx);
                return;
            }
        };
        let matcher = match Matcher::new(&pattern(&saved)) {
            Ok(m) => Arc::new(m),
            Err(e) => {
                self.hide.error = Some(crate::crawler::error_gist(&e.to_string()));
                self.push_hidden(cx);
                self.hidden_changed(cx);
                return;
            }
        };
        self.hide.matcher = Some(matcher.clone());
        self.hide.busy = true;
        let count = crate::follow::complete_lines(&log);
        let cancel = self.hide.cancel.clone();
        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let flag = cancel.clone();
            let found = background::run_blocking("kloggr-hide", &executor, move || {
                let mut set = LineSet::new();
                search::search(&log, &matcher, 0..count, &flag, |_, lines| {
                    set.append_sorted(lines)
                })
                .map(|()| set)
            })
            .await;
            if let Some(Ok(set)) = found
                && !cancel.load(Ordering::Relaxed)
            {
                this.update(cx, |c, cx| {
                    let lines = c.log.as_ref().map_or(count, |l| l.line_count());
                    c.hide.lines = Some(Arc::new(HiddenLines::new(set, lines)));
                    c.hide.checked_to = count;
                    c.hide.applied_to = count;
                    c.hide.done.clear();
                    c.hide.busy = false;
                    c.push_hidden(cx);
                    // Table mode (#53): rows starting on a hidden line go.
                    if c.is_table_mode() {
                        c.apply_rows(cx);
                    }
                    // Lines added meanwhile.
                    c.grow_hidden(cx);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        self.hidden_changed(cx);
        cx.notify();
    }

    /// The file grew: its new complete lines are checked.
    pub(crate) fn grow_hidden(&mut self, cx: &mut Context<Self>) {
        let (Some(log), Some(matcher)) = (self.log.clone(), self.hide.matcher.clone()) else {
            return;
        };
        let Some(lines) = &mut self.hide.lines else {
            return;
        };
        Arc::make_mut(lines).set_line_count(log.line_count());
        let from = self.hide.checked_to;
        let to = crate::follow::complete_lines(&log);
        // Only the lines from `from` on change: the results redo only the
        // context that reaches them (#196).
        self.push_hidden_from(Some(from), cx);
        if from >= to {
            return;
        }
        self.hide.checked_to = to;
        let cancel = self.hide.cancel.clone();
        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let flag = cancel.clone();
            let found = background::run_blocking("kloggr-hide", &executor, move || {
                let mut all = Vec::new();
                search::search(&log, &matcher, from..to, &flag, |_, lines| {
                    all.extend_from_slice(lines)
                })
                .map(|()| all)
            })
            .await;
            if let Some(Ok(found)) = found
                && !cancel.load(Ordering::Relaxed)
            {
                this.update(cx, |c, cx| {
                    if !found.is_empty()
                        && let Some(lines) = &mut c.hide.lines
                    {
                        Arc::make_mut(lines).add(&found);
                        c.push_hidden_from(Some(from), cx);
                    }
                    if c.hide.note_done(from, to) && c.is_table_mode() {
                        // The rows of the lines now checked.
                        c.grow_rows(cx);
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    /// Gives the main view its hidden lines.
    fn push_hidden(&mut self, cx: &mut Context<Self>) {
        self.push_hidden_from(None, cx);
    }

    /// [`push_hidden`](Self::push_hidden) when only the lines from `from`
    /// on changed (the file grew).
    fn push_hidden_from(&mut self, from: Option<usize>, cx: &mut Context<Self>) {
        // With table mode's rows left out and folded lines (#53).
        let lines = self.main_hidden(cx);
        self.main.update(cx, |v, cx| v.set_hidden(lines, cx));
        self.push_hidden_to_results_from(from, cx);
        cx.notify();
    }

    /// The results' context lines leave out the hidden lines, unless
    /// Search hidden lines (#194). Only the current results tab has them:
    /// the others get them when shown, and don't keep an old set alive.
    pub(crate) fn push_hidden_to_results(&mut self, cx: &mut Context<Self>) {
        self.push_hidden_to_results_from(None, cx);
    }

    fn push_hidden_to_results_from(&mut self, from: Option<usize>, cx: &mut Context<Self>) {
        let lines = self
            .hide
            .lines
            .clone()
            .filter(|_| !self.hide.saved.search_hidden);
        let changed = self.filter.update(cx, |f, _| {
            let before = f.shown_with_matches();
            match from {
                Some(from) => f.set_hidden_from(lines, from),
                None => f.set_hidden(lines),
            }
            f.shown_with_matches() != before
        });
        // "N found (M lines)" counts the context lines too.
        if changed && !self.searching && self.last_pattern.is_some() {
            self.info.text = self.count_text(cx);
        }
        self.filtered.update(cx, |_, cx| cx.notify());
    }

    /// What the search skips changed: it runs again.
    fn hidden_changed(&mut self, cx: &mut Context<Self>) {
        let skipped = self.hide.skipped();
        let same = match (&skipped, &self.searched_skipping) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if !same && let Some(pattern) = self.last_pattern.clone() {
            self.run(pattern, cx);
        }
        // After `run`, which cleared the matches: nothing to redo then.
        self.push_hidden_to_results(cx);
        cx.notify();
    }

    /// A result on a hidden line was opened: the line is shown in the main
    /// view (until the lines are hidden again).
    pub(crate) fn unhide_line(&mut self, line: usize, cx: &mut Context<Self>) {
        if let Some(lines) = &mut self.hide.lines
            && lines.is_hidden(line)
        {
            Arc::make_mut(lines).unhide(line);
            self.push_hidden(cx);
        }
    }

    /// "N lines hidden", or what is being done.
    pub(crate) fn hidden_text(&self, cx: &gpui::App) -> String {
        if let Some(e) = &self.hide.error {
            return tr!("Error in expression: {error}", error = e).to_string();
        }
        if !self.hide.saved.on {
            return match crate::shortcuts::keys_text(&["crawler.toggle_hidden_lines"], cx) {
                Some(keys) => tr!("every line shown ({keys} hides them)", keys = keys),
                None => tr!("every line shown"),
            }
            .to_string();
        }
        if self.hide.busy {
            return tr!("finding the lines to hide…").to_string();
        }
        match self.hide.lines.as_ref().map(|l| l.hidden_count()) {
            Some(1) => tr!("1 line hidden").to_string(),
            Some(n) => tr!("{count} lines hidden", count = crate::part::grouped(n)).to_string(),
            None => String::new(),
        }
    }

    /// The bar above the main view, while it is open.
    pub(crate) fn render_hide_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.hide.bar {
            return None;
        }
        let input = self.hide_input(window, cx);
        let saved = self.hide.saved.clone();
        let pressed = icons::Pressed::of(cx);
        let theme = cx.theme();
        let (muted, danger, border) = (theme.muted_foreground, theme.danger, theme.border);
        let error = self.hide.error.is_some();
        // Pressed while lines are hidden.
        let hiding = saved.on && !saved.text.is_empty();
        Some(
            h_flex()
                .id("hide-bar")
                .debug_selector(|| "hide-bar".into())
                .flex_none()
                .gap_1()
                .px_1()
                .py_0p5()
                .border_b_1()
                .border_color(border)
                .child(
                    div()
                        .flex_none()
                        .text_sm()
                        .child(tr!("Hide lines matching:")),
                )
                .child(
                    div()
                        .w(px(320.))
                        .flex_none()
                        .child(Input::new(&input).small().when(error, |i| {
                            i.border_color(danger).focus_bordered(false)
                        })),
                )
                .child(
                    icons::option_toggle(
                        "hide-match-case",
                        KloggrIcon::MatchCase,
                        tr!("Match case"),
                        saved.match_case,
                        pressed,
                    )
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        let on = *on;
                        this.change_hide(|s| s.match_case = on, cx)
                    })),
                )
                .child(
                    icons::option_toggle(
                        "hide-regex",
                        KloggrIcon::Regex,
                        tr!("Use regex"),
                        saved.regex,
                        pressed,
                    )
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        let on = *on;
                        this.change_hide(|s| s.regex = on, cx)
                    })),
                )
                .child(
                    div()
                        .id("hide-search-hidden")
                        .flex_none()
                        .tooltip(|window, cx| {
                            Tooltip::new(tr!(
                                "The search also finds matches on hidden lines; opening one shows its line"
                            ))
                            .build(window, cx)
                        })
                        .child(
                            Checkbox::new("search-hidden")
                                .label(tr!("Search hidden lines"))
                                .checked(saved.search_hidden)
                                .small()
                                .on_click(cx.listener(|this, on: &bool, _, cx| {
                                    let on = *on;
                                    this.change_hide(|s| s.search_hidden = on, cx)
                                })),
                        ),
                )
                .child(
                    Button::new("hide-toggle")
                        .label(tr!("Hide"))
                        .small()
                        .selected(hiding)
                        .when(hiding, |b| b.primary())
                        .when(!hiding, |b| b.outline())
                        .tooltip(crate::shortcuts::with_keys(tr!("Hide the matching lines"), "crawler.toggle_hidden_lines", cx))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let text = input.read(cx).value().to_string();
                            if text != this.hide.saved.text {
                                this.hide.saved.text = text;
                                this.set_hide_on(true, cx);
                            } else {
                                this.toggle_hidden_lines(window, cx);
                            }
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_sm()
                        .text_color(if error { danger } else { muted })
                        .child(self.hidden_text(cx)),
                )
                .child(
                    Button::new("hide-close")
                        .icon(Lucide::X)
                        .small()
                        .ghost()
                        .tooltip(tr!("Show every line and close"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_hide_bar(cx))),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #216 review: table mode reads rows only up to the lines whose check
    /// ended, in order, even when a later check ends first.
    #[test]
    fn applied_to_moves_on_in_order() {
        let mut hide = Hide {
            applied_to: 10,
            ..Hide::default()
        };
        assert!(!hide.note_done(20, 30), "10..20 is still being checked");
        assert_eq!(hide.applied_to, 10);
        assert!(hide.note_done(10, 20));
        assert_eq!(hide.applied_to, 30);
        assert!(hide.done.is_empty());
    }
}
