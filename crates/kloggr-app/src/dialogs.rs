//! What kloggr's dialogs and prompts share (#181, #182): the order of their
//! buttons on each platform, Enter and Escape, and on Linux a prompt drawn
//! in the app's theme instead of GPUI's unstyled fallback.
//!
//! Button order follows each platform: Windows puts OK first, then Cancel,
//! then Apply; macOS and Linux (GNOME, KDE's default) put the default
//! action last, at the right, with Cancel to its left. In a prompt the
//! first answer is the default, as in GPUI's native prompts: rightmost on
//! macOS and Linux, and the one Enter picks.
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, PromptButton,
    PromptHandle, PromptLevel, PromptResponse, Render, RenderablePromptHandle, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};

/// What a dialog button does, for [`ordered`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Ok,
    Apply,
    Cancel,
}

/// The order of a dialog's footer buttons, left to right.
pub fn footer_order() -> [Role; 3] {
    if cfg!(target_os = "windows") {
        [Role::Ok, Role::Cancel, Role::Apply]
    } else {
        [Role::Cancel, Role::Apply, Role::Ok]
    }
}

/// `buttons` in the platform's order ([`footer_order`]), for a footer
/// aligned to the right.
pub fn ordered(mut buttons: Vec<(Role, Button)>) -> Vec<Button> {
    let order = footer_order();
    buttons.sort_by_key(|(role, _)| order.iter().position(|r| r == role));
    buttons.into_iter().map(|(_, b)| b).collect()
}

/// An alert's OK and Cancel buttons in the platform's order: gpui-component
/// puts Cancel first, as macOS and Linux do; on Windows OK comes first.
pub trait AlertButtons {
    fn platform_buttons(self, ok: SharedString, cancel: Option<SharedString>) -> Self;
}

impl AlertButtons for gpui_component::dialog::AlertDialog {
    fn platform_buttons(self, ok: SharedString, cancel: Option<SharedString>) -> Self {
        alert_buttons(self, ok, cancel, footer_order()[0] == Role::Ok)
    }
}

fn alert_buttons(
    alert: gpui_component::dialog::AlertDialog,
    ok: SharedString,
    cancel: Option<SharedString>,
    ok_first: bool,
) -> gpui_component::dialog::AlertDialog {
    use gpui_component::dialog::{DialogAction, DialogClose, DialogFooter};
    match cancel {
        Some(cancel) if ok_first => alert.footer(
            DialogFooter::new()
                .child(DialogAction::new().child(Button::new("ok").label(ok).primary()))
                .child(DialogClose::new().trigger(|b| b.label(cancel))),
        ),
        Some(cancel) => alert.ok_text(ok).show_cancel(true).cancel_text(cancel),
        None => alert.ok_text(ok),
    }
}

/// Opens `editor` in a dialog whose Enter runs `ok` (closing the dialog
/// when it returns true) and whose Escape cancels, as its OK and Cancel
/// buttons do. The dialog takes the focus once shown, after the menu that
/// opened it gives the focus back.
pub fn open_editor<V: Render + 'static>(
    title: SharedString,
    width: f32,
    editor: Entity<V>,
    ok: impl Fn(&Entity<V>, &mut Window, &mut App) -> bool + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let focus = cx.focus_handle();
    let first = std::cell::Cell::new(true);
    let ok = std::rc::Rc::new(ok);
    window.open_dialog(cx, move |dialog, window, cx| {
        if first.replace(false) {
            let focus = focus.clone();
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        let (ok, on_ok_editor) = (ok.clone(), editor.clone());
        dialog
            .title(title.clone())
            .w(px(width))
            .on_ok(move |_, window, cx| ok(&on_ok_editor, window, cx))
            .child(
                div()
                    .track_focus(&focus)
                    .debug_selector(|| "dialog-body".into())
                    .child(editor.clone()),
            )
    });
}

/// The order a prompt's answers are shown in, left to right: the default
/// (the first) at the right, Cancel at the left, the others between in
/// reverse, as macOS's alerts place them.
pub fn prompt_order(answers: &[PromptButton]) -> Vec<usize> {
    let cancel = cancel_of(answers).filter(|&c| c != 0);
    let mut order: Vec<usize> = cancel.into_iter().collect();
    order.extend((0..answers.len()).rev().filter(|&i| Some(i) != cancel));
    order
}

/// The answer Escape picks: the Cancel button, else the last answer.
pub fn cancel_of(answers: &[PromptButton]) -> Option<usize> {
    answers
        .iter()
        .position(PromptButton::is_cancel)
        .or_else(|| answers.len().checked_sub(1))
}

/// Draws the prompts in the app's theme (Linux: GPUI has no native
/// prompts there). Installed by `main` with `cx.set_prompt_builder`.
pub fn build_prompt(
    level: PromptLevel,
    message: &str,
    detail: Option<&str>,
    answers: &[PromptButton],
    handle: PromptHandle,
    window: &mut Window,
    cx: &mut App,
) -> RenderablePromptHandle {
    let view = cx.new(|cx| ThemedPrompt {
        level,
        message: message.to_owned().into(),
        detail: detail.map(|d| d.to_owned().into()),
        answers: answers.to_vec(),
        focus: cx.focus_handle(),
        selected: 0,
    });
    // Opened from a menu, the prompt loses the focus when the menu closes
    // and gives it back: take it again after that (#191 review).
    let focus = view.read(cx).focus.clone();
    window.defer(cx, move |window, cx| window.focus(&focus, cx));
    handle.with_view(view, window, cx)
}

/// A prompt drawn by kloggr: the message, the detail, and the answers in a
/// row at the bottom right ([`prompt_order`]).
pub struct ThemedPrompt {
    level: PromptLevel,
    message: SharedString,
    detail: Option<SharedString>,
    answers: Vec<PromptButton>,
    focus: FocusHandle,
    /// The highlighted answer, which Enter picks: the default at first;
    /// Tab and Shift+Tab move it along the buttons as shown.
    selected: usize,
}

impl ThemedPrompt {
    fn answer(&mut self, index: usize, cx: &mut Context<Self>) {
        cx.emit(PromptResponse(index));
    }

    fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let m = &event.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let key = event.keystroke.key.as_str();
        if key == "tab" && !self.answers.is_empty() {
            let order = prompt_order(&self.answers);
            let at = order.iter().position(|&i| i == self.selected).unwrap_or(0);
            let n = order.len();
            let next = if m.shift {
                (at + n - 1) % n
            } else {
                (at + 1) % n
            };
            self.selected = order[next];
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if m.shift {
            return;
        }
        match key {
            "enter" if !self.answers.is_empty() => self.answer(self.selected, cx),
            "escape" => {
                if let Some(i) = cancel_of(&self.answers) {
                    self.answer(i, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl EventEmitter<PromptResponse> for ThemedPrompt {}

impl Focusable for ThemedPrompt {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ThemedPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (bg, border, muted, overlay) = (
            theme.popover,
            theme.border,
            theme.muted_foreground,
            theme.overlay,
        );
        let title_color = match self.level {
            PromptLevel::Critical => theme.danger,
            _ => theme.foreground,
        };
        let buttons: Vec<AnyElement> = prompt_order(&self.answers)
            .into_iter()
            .map(|i| {
                let button = Button::new(("prompt-answer", i))
                    .label(self.answers[i].label().clone())
                    .small()
                    .when(i == self.selected, |b| b.primary())
                    .on_click(cx.listener(move |this, _, _, cx| this.answer(i, cx)));
                div()
                    .debug_selector(move || format!("prompt-answer-{i}"))
                    .child(button)
                    .into_any_element()
            })
            .collect();
        div()
            .id("themed-prompt")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.key_down(e, cx)))
            .size_full()
            .absolute()
            .top_0()
            .left_0()
            .bg(overlay)
            .flex()
            .items_center()
            .justify_center()
            // Clicks, the wheel and hovers don't reach the window under the
            // prompt (a right click would open a menu and take the focus).
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                v_flex()
                    .debug_selector(|| "themed-prompt".into())
                    .w(px(440.))
                    .max_w_full()
                    .p_4()
                    .gap_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(border)
                    .bg(bg)
                    .shadow_lg()
                    .child(
                        div()
                            .text_color(title_color)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(self.message.clone()),
                    )
                    .children(
                        self.detail
                            .clone()
                            .map(|d| div().text_sm().text_color(muted).child(d)),
                    )
                    .child(h_flex().justify_end().gap_2().children(buttons)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    fn answers(labels: &[&str]) -> Vec<PromptButton> {
        labels.iter().map(|l| PromptButton::new(*l)).collect()
    }

    #[test]
    fn prompt_buttons_put_the_default_right_and_cancel_left() {
        let mut a = answers(&["Clear View Only", "Clear"]);
        a.push(PromptButton::cancel("Cancel"));
        assert_eq!(prompt_order(&a), [2, 1, 0]);
        assert_eq!(cancel_of(&a), Some(2));
        // Cancel first: it is the default, at the right.
        let a = vec![PromptButton::cancel("Cancel"), PromptButton::new("Delete")];
        assert_eq!(prompt_order(&a), [1, 0]);
        assert_eq!(cancel_of(&a), Some(0));
        // No Cancel button: Escape picks the last answer.
        let a = answers(&["Remove", "Keep"]);
        assert_eq!(prompt_order(&a), [1, 0]);
        assert_eq!(cancel_of(&a), Some(1));
        assert_eq!(prompt_order(&answers(&["OK"])), [0]);
    }

    #[test]
    fn footer_follows_the_platform() {
        let expected = if cfg!(target_os = "windows") {
            [Role::Ok, Role::Cancel, Role::Apply]
        } else {
            [Role::Cancel, Role::Apply, Role::Ok]
        };
        assert_eq!(footer_order(), expected);
    }

    #[gpui::test]
    fn themed_prompt_answers_enter_and_escape(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_prompt_builder(build_prompt);
        });
        let window = cx.add_window(|_, _| gpui::Empty);
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let ask = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.prompt(
                    PromptLevel::Warning,
                    "Clear?",
                    Some("This can't be undone."),
                    &[
                        PromptButton::new("Clear View Only"),
                        PromptButton::new("Clear"),
                        PromptButton::cancel("取消"),
                    ],
                    cx,
                )
            })
        };
        let mut answer = ask(cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("themed-prompt").is_some());
        // Left to right: Cancel, Clear, Clear View Only.
        let x = |cx: &mut VisualTestContext, i: usize| {
            cx.debug_bounds(Box::leak(format!("prompt-answer-{i}").into_boxed_str()))
                .unwrap()
                .left()
        };
        assert!(x(cx, 2) < x(cx, 1) && x(cx, 1) < x(cx, 0));
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(answer.try_recv(), Ok(Some(2)));
        assert!(!cx.update(|window, _| window.has_active_prompt()));
        let mut answer = ask(cx);
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(answer.try_recv(), Ok(Some(0)));
        // Tab moves along the buttons as shown, wrapping; Enter picks it.
        let mut answer = ask(cx);
        cx.run_until_parked();
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(answer.try_recv(), Ok(Some(1)), "Clear, left of the default");
        let mut answer = ask(cx);
        cx.run_until_parked();
        cx.simulate_keystrokes("tab");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            answer.try_recv(),
            Ok(Some(2)),
            "from the right end to Cancel"
        );
    }
}
