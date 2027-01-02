//! The Whole records toggle in the search bar and its popup (#16, the
//! owner's decision of 2027-01-01): clicked while off, the popup asks for
//! the record start and the longest record; clicked while on, it turns
//! off; right-click opens the popup to change the values.

use gpui::{
    AppContext as _, Context, Entity, Focusable as _, Global, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, ParentElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use kloggr_core::search::records::{DEFAULT_RECORD_START, RECORD_LINES, Records};

use crate::crawler::Crawler;
use crate::tr;

use crate::icons::{self, KloggrIcon, Pressed};
use crate::preferences::Preferences;

/// A record start and longest record chosen in the popup, with the Options
/// defaults of that moment: once those defaults change, in Options >
/// General, the choice gives way to them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Chosen {
    start: String,
    lines: usize,
    defaults: (String, usize),
}

impl Chosen {
    fn new(start: String, lines: usize, cx: &gpui::App) -> Self {
        Self {
            start,
            lines,
            defaults: defaults(cx),
        }
    }

    /// Still in use: the Options defaults haven't changed since.
    fn current(&self, cx: &gpui::App) -> Option<(String, usize)> {
        (self.defaults == defaults(cx)).then(|| (self.start.clone(), self.lines))
    }
}

/// Options > General > Record start and Longest record.
fn defaults(cx: &gpui::App) -> (String, usize) {
    let search = &Preferences::get(cx).search;
    (search.record_start.clone(), search.record_lines)
}

/// The values last shown in this run, in any tab: the popup starts from
/// them (not saved, as with #14's context lines).
struct LastRecords(Chosen);

impl Global for LastRecords {}

/// The open popup.
pub(crate) struct RecordsPopup {
    start: Entity<InputState>,
    lines: Entity<InputState>,
    use_default: bool,
    /// Checked when a field changes, not at each repaint.
    error: Option<PopupError>,
    _subscriptions: Vec<Subscription>,
}

impl Crawler {
    /// The record start and longest record this tab uses: the values shown
    /// last here, else last in this run, else the Options defaults. A change
    /// of the defaults in Options wins over the values chosen before it.
    pub(crate) fn record_values(&self, cx: &gpui::App) -> (String, usize) {
        self.record_values
            .as_ref()
            .and_then(|c| c.current(cx))
            .or_else(|| {
                cx.try_global::<LastRecords>()
                    .and_then(|LastRecords(c)| c.current(cx))
            })
            .unwrap_or_else(|| defaults(cx))
    }

    /// How records are found, with Whole records on; the default record
    /// start if the one in use isn't a valid regular expression.
    pub(crate) fn record_finder(&self, cx: &gpui::App) -> Option<Records> {
        if !self.whole_records {
            return None;
        }
        let (start, lines) = self.record_values(cx);
        Records::new(&start, lines)
            .or_else(|_| Records::new(DEFAULT_RECORD_START, lines))
            .ok()
    }

    /// A click on the toggle: on opens the popup, off turns it off; while
    /// the popup is open, it closes it (the press closed it already).
    pub(crate) fn click_records_toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.records_press_closes) {
            self.close_records_popup(cx);
            return;
        }
        if self.whole_records {
            self.records_popup = None;
            self.set_whole_records(false, cx);
        } else {
            self.open_records_popup(window, cx);
        }
    }

    /// Opens the popup, its fields from [`Self::record_values`].
    pub(crate) fn open_records_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (start, lines) = self.record_values(cx);
        let input = |value: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).default_value(value))
        };
        let start = input(start, window, cx);
        let lines = input(lines.to_string(), window, cx);
        let mut subscriptions = Vec::new();
        for field in [&start, &lines] {
            subscriptions.push(cx.subscribe_in(
                field,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.show_records(window, cx),
                    InputEvent::Change => this.check_records_popup(cx),
                    _ => {}
                },
            ));
        }
        let focus = start.focus_handle(cx);
        cx.defer_in(window, move |_, window, cx| window.focus(&focus, cx));
        self.records_popup = Some(RecordsPopup {
            start,
            lines,
            use_default: false,
            error: None,
            _subscriptions: subscriptions,
        });
        self.check_records_popup(cx);
    }

    /// Checks the popup's fields again (a field changed).
    fn check_records_popup(&mut self, cx: &mut Context<Self>) {
        let error = self.popup_values(cx).err();
        if let Some(popup) = &mut self.records_popup {
            popup.error = error;
        }
        cx.notify();
    }

    /// Cancel, Escape or a click outside: nothing changes.
    pub(crate) fn close_records_popup(&mut self, cx: &mut Context<Self>) {
        if self.records_popup.take().is_some() {
            cx.notify();
        }
    }

    /// A press outside the open popup closes it; remembered so that, if the
    /// press is on the toggle, its click doesn't open the popup again.
    fn press_outside_records_popup(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.records_closed_at = Some(position);
        self.close_records_popup(cx);
    }

    /// A press on the toggle while the popup is open (or has just closed
    /// with the same press): its click only closes the popup.
    pub(crate) fn press_records_toggle(&mut self, position: gpui::Point<gpui::Pixels>) {
        self.records_press_closes =
            self.records_popup.is_some() || self.records_closed_at == Some(position);
        self.records_closed_at = None;
    }

    /// Fills the popup's fields and Use as default.
    #[cfg(test)]
    pub(crate) fn fill_records_popup(
        &mut self,
        start: &str,
        lines: &str,
        use_default: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let popup = self.records_popup.as_mut().expect("the popup is open");
        popup.use_default = use_default;
        for (field, value) in [(&popup.start, start), (&popup.lines, lines)] {
            field.update(cx, |f, cx| f.set_value(value.to_owned(), window, cx));
        }
    }

    /// The popup's values, or which field is wrong.
    pub(crate) fn popup_values(&self, cx: &gpui::App) -> Result<(String, usize), PopupError> {
        let Some(popup) = &self.records_popup else {
            return Err(PopupError::Start);
        };
        let start = popup.start.read(cx).value().trim().to_owned();
        let start = if start.is_empty() {
            DEFAULT_RECORD_START.to_owned()
        } else {
            start
        };
        if Records::new(&start, 1).is_err() {
            return Err(PopupError::Start);
        }
        match popup.lines.read(cx).value().trim().parse::<usize>() {
            Ok(n) if RECORD_LINES.contains(&n) => Ok((start, n)),
            _ => Err(PopupError::Lines),
        }
    }

    /// Show records: keeps the values for this tab and this run (and as the
    /// default, if asked), turns Whole records on and searches again.
    pub(crate) fn show_records(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok((start, lines)) = self.popup_values(cx) else {
            return;
        };
        let use_default = self.records_popup.take().is_some_and(|p| p.use_default);
        if use_default {
            let mut options = Preferences::get(cx).clone();
            options.search.record_start = start.clone();
            options.search.record_lines = lines;
            Preferences::set(options, Some(window), cx);
        }
        let changed = self.record_values(cx) != (start.clone(), lines);
        let chosen = Chosen::new(start, lines, cx);
        cx.set_global(LastRecords(chosen.clone()));
        self.record_values = Some(chosen);
        if self.whole_records && changed {
            // The records are found again with the new values.
            self.whole_records = false;
            self.apply_context(cx);
        }
        self.set_whole_records(true, cx);
        if changed && let Some(pattern) = self.last_pattern.clone() {
            self.run(pattern, cx);
        }
        self.main.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// The toggle, with the popup under it when open.
    pub(crate) fn records_toggle(
        &self,
        pressed: Pressed,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tip = if self.whole_records {
            let (start, lines) = self.record_values(cx);
            tr!(
                "Whole records: {start} (up to {lines} lines). Click to turn off, right-click to change",
                start = start,
                lines = lines,
            )
        } else {
            tr!(
                "Whole records: show each match's whole record, from the line that starts it (a date, by default) to the next one, as with a stack trace"
            )
        };
        div()
            .relative()
            .flex_none()
            .debug_selector(|| "whole-records".into())
            .child(
                div()
                    .id("whole-records-area")
                    // In the capture phase: before the toggle handles it.
                    .capture_any_mouse_down(cx.listener(|this, e: &gpui::MouseDownEvent, _, _| {
                        if e.button == MouseButton::Left {
                            this.press_records_toggle(e.position)
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.open_records_popup(window, cx)
                        }),
                    )
                    .child(
                        icons::option_toggle(
                            "whole-records",
                            KloggrIcon::WholeRecords,
                            tip,
                            self.whole_records,
                            pressed,
                        )
                        .on_click(cx.listener(
                            |this, _: &bool, window, cx| this.click_records_toggle(window, cx),
                        )),
                    ),
            )
            .children(self.render_records_popup(cx))
    }

    fn render_records_popup(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let popup = self.records_popup.as_ref()?;
        let error = popup.error;
        let theme = cx.theme();
        let (bg, border, danger, muted) = (
            theme.popover,
            theme.border,
            theme.danger,
            theme.muted_foreground,
        );
        let field =
            |label: gpui::SharedString, input: &Entity<InputState>, wrong: bool, width: f32| {
                v_flex().gap_1().child(div().text_sm().child(label)).child(
                    div()
                        .w(px(width))
                        .rounded_md()
                        .border_1()
                        .border_color(if wrong {
                            danger
                        } else {
                            gpui::transparent_black()
                        })
                        .child(Input::new(input).small()),
                )
            };
        let use_default = popup.use_default;
        // Under the toggle, its right edge at the toggle's; anchored, so it
        // is as high as its fields and buttons (it reached down over the
        // status bar, #187) and stays in the window.
        Some(
            div().absolute().top_full().right_0().child(
                gpui::deferred(
                    gpui::anchored().anchor(gpui::Anchor::TopRight).child(
                        v_flex()
                            .id("records-popup")
                            .debug_selector(|| "records-popup".into())
                            .mt_1()
                            .p_3()
                            .gap_2()
                            .bg(bg)
                            .border_1()
                            .border_color(border)
                            .rounded_md()
                            .shadow_md()
                            .occlude()
                            .on_mouse_down_out(cx.listener(
                                |this, e: &gpui::MouseDownEvent, _, cx| {
                                    this.press_outside_records_popup(e.position, cx)
                                },
                            ))
                            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                                if e.keystroke.key == "escape" {
                                    cx.stop_propagation();
                                    this.close_records_popup(cx);
                                }
                            }))
                            .child(field(
                                tr!("Record start (regex)"),
                                &popup.start,
                                error == Some(PopupError::Start),
                                320.,
                            ))
                            .child(field(
                                tr!("Longest record (lines)"),
                                &popup.lines,
                                error == Some(PopupError::Lines),
                                120.,
                            ))
                            .when_some(error, |d, error| {
                                d.child(div().text_xs().text_color(muted).child(match error {
                                    PopupError::Start => tr!("Not a valid regular expression"),
                                    PopupError::Lines => tr!(
                                        "A number from {min} to {max}",
                                        min = RECORD_LINES.start(),
                                        max = RECORD_LINES.end(),
                                    ),
                                }))
                            })
                            .child(
                                Checkbox::new("records-default")
                                    .label(tr!("Use as default"))
                                    .checked(use_default)
                                    .small()
                                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                                        if let Some(p) = &mut this.records_popup {
                                            p.use_default = *on;
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                h_flex()
                                    .debug_selector(|| "records-buttons".into())
                                    .justify_end()
                                    .gap_2()
                                    .children(crate::dialogs::ordered(vec![
                                        (
                                            crate::dialogs::Role::Cancel,
                                            Button::new("records-cancel")
                                                .label(tr!("Cancel"))
                                                .small()
                                                .outline()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.close_records_popup(cx)
                                                })),
                                        ),
                                        (
                                            crate::dialogs::Role::Ok,
                                            Button::new("records-show")
                                                .label(tr!("Show records"))
                                                .small()
                                                .primary()
                                                .disabled(error.is_some())
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.show_records(window, cx)
                                                })),
                                        ),
                                    ])),
                            ),
                    ),
                )
                .with_priority(1),
            ),
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PopupError {
    Start,
    Lines,
}
