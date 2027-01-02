//! THROWAWAY PROTOTYPE for #53 (table mode), for the design screenshots only.
//! Not for merging: it reads the first lines of the file into memory, parses
//! them with one fixed regex and draws cells with divs. The real design is in
//! the plan on #53 (a custom element on `kloggr-core::table`).
//!
//! Driven by `KLOGGR_PROTO` (comma-separated): `table`, `filter`, `sort`,
//! `dialog`, `fold`.

use std::collections::HashSet;
use std::ops::Range;

use gpui::{
    AppContext as _, Context, Entity, FontWeight, HighlightStyle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::radio::Radio;
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use regex::Regex;

pub fn mode(flag: &str) -> bool {
    std::env::var("KLOGGR_PROTO").is_ok_and(|v| v.split(',').any(|f| f == flag))
}

pub fn enabled() -> bool {
    std::env::var("KLOGGR_PROTO").is_ok_and(|v| !v.is_empty())
}

const PATTERN: &str = r"^(?P<time>\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d{3}) \[(?P<thread>[^\]]+)\] (?P<level>[A-Z]+) +(?P<logger>\S+) - (?P<message>.*?(?: (?P<ms>\d+) ?ms)?)$";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Time,
    Text,
    Number,
}

struct Col {
    name: &'static str,
    kind: Kind,
    width: f32,
    hidden: bool,
}

struct Rec {
    line: usize,
    text: String,
    fields: Vec<Option<Range<usize>>>,
    cont: Vec<String>,
}

pub struct TableProto {
    recs: Vec<Rec>,
    cols: Vec<Col>,
    filters: Vec<Entity<InputState>>,
    shown: Vec<usize>,
    sort: Option<(usize, bool)>,
    top: usize,
    selected: HashSet<usize>,
    marks: HashSet<usize>,
    fold: bool,
    search: Option<Regex>,
    _subs: Vec<gpui::Subscription>,
}

impl TableProto {
    pub fn new(lines: Vec<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let re = Regex::new(PATTERN).unwrap();
        let mut recs: Vec<Rec> = Vec::new();
        for (n, l) in lines.into_iter().enumerate() {
            if let Some(c) = re.captures(&l) {
                let fields = (1..=6).map(|g| c.get(g).map(|m| m.range())).collect();
                recs.push(Rec {
                    line: n + 1,
                    text: l,
                    fields,
                    cont: Vec::new(),
                });
            } else if let Some(r) = recs.last_mut() {
                r.cont.push(l);
            }
        }
        let cols = vec![
            Col {
                name: "time",
                kind: Kind::Time,
                width: 23.,
                hidden: false,
            },
            Col {
                name: "thread",
                kind: Kind::Text,
                width: 22.,
                hidden: true,
            },
            Col {
                name: "level",
                kind: Kind::Text,
                width: 14.,
                hidden: false,
            },
            Col {
                name: "logger",
                kind: Kind::Text,
                width: 33.,
                hidden: false,
            },
            Col {
                name: "message",
                kind: Kind::Text,
                width: 66.,
                hidden: false,
            },
            Col {
                name: "ms",
                kind: Kind::Number,
                width: 7.,
                hidden: false,
            },
        ];
        let preset = |i: usize| -> &'static str {
            if !mode("filter") {
                return "";
            }
            match i {
                2 => "ERROR|WARN",
                3 => "Order",
                _ => "",
            }
        };
        let mut filters = Vec::new();
        let mut subs = Vec::new();
        for (i, c) in cols.iter().enumerate() {
            let hint = match c.kind {
                Kind::Time => "≥ 10:05, a..b",
                Kind::Number => "> 500",
                Kind::Text => "Filter…",
            };
            let value = preset(i);
            let f = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .default_value(value)
            });
            subs.push(cx.subscribe(&f, |this: &mut Self, _, e: &InputEvent, cx| {
                if let InputEvent::Change = e {
                    this.apply(cx);
                }
            }));
            filters.push(f);
        }
        let mut this = Self {
            recs,
            cols,
            filters,
            shown: Vec::new(),
            sort: if mode("sort") { Some((5, false)) } else { None },
            top: 0,
            selected: HashSet::new(),
            marks: HashSet::new(),
            fold: mode("fold"),
            search: Some(Regex::new("(?i)failed|timeout").unwrap()),
            _subs: subs,
        };
        this.apply(cx);
        if this.sort.is_none() && !mode("filter") {
            let first = this
                .shown
                .iter()
                .position(|&r| !this.recs[r].cont.is_empty())
                .unwrap_or(0);
            this.top = first.saturating_sub(5);
        }
        let base = this.top;
        if let Some(&r) = this.shown.get(base + 3) {
            this.selected.insert(r);
        }
        if let Some(&r) = this.shown.get(base + 8) {
            this.marks.insert(r);
        }
        if let Some(&r) = this.shown.get(base + 1) {
            this.marks.insert(r);
        }
        this
    }

    fn field<'a>(&self, r: &'a Rec, c: usize) -> &'a str {
        r.fields[c].clone().map_or("", |f| &r.text[f])
    }

    fn passes(&self, r: &Rec, c: usize, filter: &str) -> bool {
        let filter = filter.trim();
        if filter.is_empty() {
            return true;
        }
        let v = self.field(r, c);
        match self.cols[c].kind {
            Kind::Number => {
                let n: f64 = v.parse().unwrap_or(f64::NAN);
                if let Some(x) = filter.strip_prefix('>') {
                    x.trim().parse::<f64>().is_ok_and(|x| n > x)
                } else if let Some(x) = filter.strip_prefix('<') {
                    x.trim().parse::<f64>().is_ok_and(|x| n < x)
                } else {
                    v == filter
                }
            }
            _ => filter.split('|').any(|alt| {
                let alt = alt.trim();
                if let Some(x) = alt.strip_prefix('=') {
                    v == x
                } else {
                    v.to_lowercase().contains(&alt.to_lowercase())
                }
            }),
        }
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let filters: Vec<String> = self
            .filters
            .iter()
            .map(|f| f.read(cx).value().to_string())
            .collect();
        let mut shown: Vec<usize> = (0..self.recs.len())
            .filter(|&i| {
                let r = &self.recs[i];
                filters
                    .iter()
                    .enumerate()
                    .all(|(c, f)| self.passes(r, c, f))
            })
            .collect();
        if let Some((c, asc)) = self.sort {
            let kind = self.cols[c].kind;
            shown.sort_by(|&a, &b| {
                let (x, y) = (self.field(&self.recs[a], c), self.field(&self.recs[b], c));
                let o = if kind == Kind::Number {
                    let (x, y) = (
                        x.parse::<f64>().unwrap_or(-1.),
                        y.parse::<f64>().unwrap_or(-1.),
                    );
                    x.total_cmp(&y)
                } else {
                    x.cmp(y)
                };
                if asc { o } else { o.reverse() }
            });
        }
        self.shown = shown;
        self.top = self.top.min(self.shown.len().saturating_sub(1));
        cx.notify();
    }

    fn toggle_sort(&mut self, c: usize, cx: &mut Context<Self>) {
        self.sort = match self.sort {
            Some((x, true)) if x == c => Some((c, false)),
            Some((x, false)) if x == c => None,
            _ => Some((c, true)),
        };
        self.apply(cx);
    }

    fn active_filters(&self, cx: &gpui::App) -> usize {
        self.filters
            .iter()
            .filter(|f| !f.read(cx).value().trim().is_empty())
            .count()
    }
}

impl Render for TableProto {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let font = theme.mono_font_family.clone();
        let size = theme.mono_font_size;
        let cw = {
            let ts = window.text_system();
            let id = ts.resolve_font(&gpui::font(font.clone()));
            ts.advance(id, size, 'm')
                .map(|s| s.width)
                .unwrap_or(size * 0.6)
        };
        let lh = (size * 1.4).round();
        let gutter = cw * 6. + px(18.);
        let border = theme.border;
        let muted = theme.muted_foreground;
        let visible: Vec<usize> = self
            .cols
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.hidden)
            .map(|(i, _)| i)
            .collect();
        let width = |c: &Col| cw * c.width + px(12.);

        // Strip above the table: format, columns, counts, filters, sort.
        let nf = self.active_filters(cx);
        let rows_text = if nf > 0 {
            format!(
                "{} of {} rows · {} filter{}",
                self.shown.len(),
                self.recs.len(),
                nf,
                if nf == 1 { "" } else { "s" }
            )
        } else {
            format!("{} rows", self.recs.len())
        };
        let sort_text = self.sort.map(|(c, asc)| {
            format!(
                "Sorted by {} {}",
                self.cols[c].name,
                if asc { "↑" } else { "↓" }
            )
        });
        let strip = h_flex()
            .h(px(30.))
            .px_2()
            .gap_2()
            .border_b_1()
            .border_color(border)
            .bg(theme.muted)
            .text_sm()
            .child(
                Button::new("proto-format")
                    .label("Format: logback / log4j")
                    .xsmall()
                    .outline()
                    .dropdown_caret(true),
            )
            .child(
                Button::new("proto-columns")
                    .label("Columns…")
                    .xsmall()
                    .ghost(),
            )
            .child(div().text_color(muted).child(rows_text))
            .when(nf > 0, |d| {
                d.child(
                    Button::new("proto-clear")
                        .label("Clear filters")
                        .xsmall()
                        .link(),
                )
            })
            .child(div().flex_1())
            .children(sort_text.map(|t| div().text_color(muted).child(t)))
            .when(self.sort.is_some(), |d| {
                d.child(
                    Button::new("proto-unsort")
                        .label("File order")
                        .xsmall()
                        .link(),
                )
            });

        // Header.
        let mut header = h_flex()
            .h(lh + px(6.))
            .border_b_1()
            .border_color(border)
            .bg(theme.secondary)
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                div()
                    .w(gutter)
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(border)
                    .px_1()
                    .text_color(muted)
                    .flex()
                    .items_center()
                    .justify_end()
                    .child("line"),
            );
        for &c in &visible {
            let col = &self.cols[c];
            let arrow = match self.sort {
                Some((x, true)) if x == c => " ▲",
                Some((x, false)) if x == c => " ▼",
                _ => "",
            };
            let filtered = !self.filters[c].read(cx).value().trim().is_empty();
            header = header.child(
                h_flex()
                    .id(SharedString::from(format!("th-{c}")))
                    .w(width(col))
                    .flex_none()
                    .h_full()
                    .px_1p5()
                    .border_r_1()
                    .border_color(border)
                    .cursor_pointer()
                    .child(div().flex_1().child(format!("{}{}", col.name, arrow)))
                    .when(filtered, |d| {
                        d.child(div().text_color(theme.primary).text_xs().child("⏷"))
                    })
                    .child(div().text_color(muted).text_xs().pl_1().child("▾"))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_sort(c, cx))),
            );
        }

        // Filter row.
        let mut filter_row = h_flex()
            .h(lh + px(10.))
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .w(gutter)
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(border)
                    .px_1()
                    .text_color(muted)
                    .text_xs()
                    .flex()
                    .items_center()
                    .justify_end()
                    .child("filter"),
            );
        for &c in &visible {
            filter_row = filter_row.child(
                div()
                    .w(width(&self.cols[c]))
                    .flex_none()
                    .px_0p5()
                    .py_0p5()
                    .border_r_1()
                    .border_color(border)
                    .child(Input::new(&self.filters[c]).xsmall()),
            );
        }

        // Body: visible rows only.
        let error_bg = gpui::hsla(0., 0.75, 0.55, 0.22);
        let warn_bg = gpui::hsla(38. / 360., 0.95, 0.55, 0.22);
        let sel_bg = theme.selection;
        let find_bg = gpui::hsla(55. / 360., 1., 0.5, 0.55);
        let mut body = v_flex()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .font_family(font.clone())
            .text_size(size);
        let mut used = 0usize;
        let max_rows = 60;
        let mut i = self.top;
        while used < max_rows && i < self.shown.len() {
            let ri = self.shown[i];
            let r = &self.recs[ri];
            let level = self.field(r, 2);
            let bg = if self.selected.contains(&ri) {
                Some(sel_bg)
            } else if level == "ERROR" {
                Some(error_bg)
            } else if level == "WARN" {
                Some(warn_bg)
            } else {
                None
            };
            let mark = self.marks.contains(&ri);
            let mut row = h_flex()
                .h(lh)
                .flex_none()
                .when_some(bg, |d, bg| d.bg(bg))
                .child(
                    h_flex()
                        .w(gutter)
                        .flex_none()
                        .h_full()
                        .bg(theme.muted)
                        .border_r_1()
                        .border_color(border)
                        .child(
                            div()
                                .w(px(12.))
                                .flex()
                                .justify_center()
                                .text_color(theme.primary)
                                .child(if mark { "●" } else { "" }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_right()
                                .pr_1()
                                .text_color(muted)
                                .child(r.line.to_string()),
                        ),
                );
            for &c in &visible {
                let text = self.field(r, c).to_string();
                let cell = match (&self.search, self.cols[c].name) {
                    (Some(re), "message") => {
                        let hl: Vec<(Range<usize>, HighlightStyle)> = re
                            .find_iter(&text)
                            .map(|m| {
                                (
                                    m.range(),
                                    HighlightStyle {
                                        background_color: Some(find_bg),
                                        ..Default::default()
                                    },
                                )
                            })
                            .collect();
                        StyledText::new(text).with_highlights(hl).into_any_element()
                    }
                    _ => text.into_any_element(),
                };
                let numeric = self.cols[c].kind == Kind::Number;
                row = row.child(
                    div()
                        .w(width(&self.cols[c]))
                        .flex_none()
                        .h_full()
                        .px_1p5()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .border_r_1()
                        .border_color(border.opacity(0.5))
                        .when(numeric, |d| d.flex().justify_end())
                        .when(c == 2 && level == "ERROR", |d| {
                            d.text_color(gpui::hsla(0., 0.8, 0.45, 1.))
                                .font_weight(FontWeight::BOLD)
                        })
                        .child(cell),
                );
            }
            if self.fold && !r.cont.is_empty() {
                row = row.child(
                    div()
                        .ml_1()
                        .px_1()
                        .rounded_sm()
                        .bg(theme.secondary)
                        .text_color(muted)
                        .text_xs()
                        .child(format!("+{} lines", r.cont.len())),
                );
            }
            body = body.child(row);
            used += 1;
            if !self.fold {
                let left: f32 = visible
                    .iter()
                    .take_while(|&&c| self.cols[c].name != "message")
                    .map(|&c| f32::from(width(&self.cols[c])))
                    .sum();
                for (k, l) in r.cont.iter().enumerate() {
                    if used >= max_rows {
                        break;
                    }
                    body = body.child(
                        h_flex()
                            .h(lh)
                            .flex_none()
                            .when_some(bg, |d, bg| d.bg(bg.opacity(0.6)))
                            .child(
                                div()
                                    .w(gutter)
                                    .flex_none()
                                    .h_full()
                                    .bg(theme.muted)
                                    .border_r_1()
                                    .border_color(border)
                                    .text_right()
                                    .pr_1()
                                    .text_color(muted)
                                    .child((r.line + k + 1).to_string()),
                            )
                            .child(div().w(px(left)).flex_none().h_full())
                            .child(
                                div()
                                    .px_1p5()
                                    .whitespace_nowrap()
                                    .text_color(muted)
                                    .child(l.replace('\t', "    ")),
                            ),
                    );
                    used += 1;
                }
            }
            i += 1;
        }

        v_flex()
            .id("table-proto")
            .size_full()
            .bg(theme.background)
            .child(strip)
            .child(
                div()
                    .font_family(font.clone())
                    .text_size(size)
                    .child(header),
            )
            .child(filter_row)
            .child(body)
            .on_scroll_wheel(cx.listener(move |this, e: &ScrollWheelEvent, _, cx| {
                let d = e.delta.pixel_delta(lh).y;
                let n = (f32::from(d) / f32::from(lh)).round() as isize;
                let max = this.shown.len().saturating_sub(1) as isize;
                this.top = (this.top as isize - n).clamp(0, max) as usize;
                cx.notify();
            }))
    }
}

/// The column setup dialog (mock).
pub struct ColumnsEditor {
    name: Entity<InputState>,
    files: Entity<InputState>,
    pattern: Entity<InputState>,
    sample: Entity<InputState>,
}

impl ColumnsEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            name: cx.new(|cx| InputState::new(window, cx).default_value("logback / log4j")),
            files: cx.new(|cx| {
                InputState::new(window, cx).default_value("**/*.log, **/orders-*.log*")
            }),
            pattern: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(PATTERN)
            }),
            sample: cx.new(|cx| {
                InputState::new(window, cx).default_value(
                    "2027-01-02 10:00:02.007 [http-nio-8080-exec-5] ERROR c.e.api.OrderController - GET /orders/91 500 1204ms",
                )
            }),
        }
    }
}

impl Render for ColumnsEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let border = theme.border;
        let label = |t: &'static str| div().w(px(150.)).flex_none().child(t);
        let sample = self.sample.read(cx).value().to_string();
        let re = Regex::new(PATTERN).unwrap();
        let caps = re.captures(&sample);
        let names = ["time", "thread", "level", "logger", "message", "ms"];
        let kinds = ["Time", "Text", "Text", "Text", "Text", "Number"];
        let shown = [true, false, true, true, true, true];
        let head = |t: &'static str, w: f32| {
            div()
                .w(px(w))
                .flex_none()
                .px_1()
                .font_weight(FontWeight::SEMIBOLD)
                .child(t)
        };
        let mut list = v_flex().border_1().border_color(border).rounded_md().child(
            h_flex()
                .bg(theme.secondary)
                .border_b_1()
                .border_color(border)
                .py_0p5()
                .child(head("Shown", 70.))
                .child(head("Column", 110.))
                .child(head("Type", 290.))
                .child(head("Sample value", 320.)),
        );
        for (i, n) in names.iter().enumerate() {
            let value = caps
                .as_ref()
                .and_then(|c| c.get(i + 1))
                .map_or(String::new(), |m| m.as_str().to_string());
            let kind = if kinds[i] == "Time" {
                "Time  yyyy-MM-dd HH:mm:ss.SSS".to_string()
            } else {
                kinds[i].to_string()
            };
            list = list.child(
                h_flex()
                    .py_0p5()
                    .when(i == 2, |d| d.bg(theme.selection))
                    .child(div().w(px(70.)).flex_none().px_1().child(
                        Checkbox::new(SharedString::from(format!("shown-{i}"))).checked(shown[i]),
                    ))
                    .child(div().w(px(110.)).flex_none().px_1().child(*n))
                    .child(
                        div()
                            .w(px(290.))
                            .flex_none()
                            .px_1()
                            .whitespace_nowrap()
                            .text_color(theme.muted_foreground)
                            .child(kind),
                    )
                    .child(
                        div()
                            .w(px(320.))
                            .flex_none()
                            .px_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .font_family(theme.mono_font_family.clone())
                            .child(value),
                    ),
            );
        }
        v_flex()
            .gap_2()
            .text_sm()
            .child(
                h_flex()
                    .gap_2()
                    .child(label("Preset"))
                    .child(
                        Button::new("cols-preset")
                            .label("logback / log4j")
                            .small()
                            .outline()
                            .dropdown_caret(true),
                    )
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child("detected: 98% of the first 200 lines match"),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(label("Name"))
                    .child(div().flex_1().child(Input::new(&self.name).small())),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(label("Files"))
                    .child(div().flex_1().child(Input::new(&self.files).small())),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(label("Columns from"))
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_4()
                                    .child(
                                        Radio::new("by-regex")
                                            .label("Regular expression (named groups)")
                                            .checked(true),
                                    )
                                    .child(Radio::new("by-sep").label("Separator").checked(false))
                                    .child(
                                        Radio::new("by-ws").label("Runs of spaces").checked(false),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(theme.mono_font_family.clone())
                                    .child(Input::new(&self.pattern).small()),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(label("Lines that don't match"))
                    .child(
                        Radio::new("cont-fold")
                            .label("Belong to the row above (stack traces)")
                            .checked(true),
                    )
                    .child(
                        Radio::new("cont-own")
                            .label("Rows of their own")
                            .checked(false),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(label("Test line"))
                    .child(div().flex_1().child(Input::new(&self.sample).small())),
            )
            .child(list)
    }
}

pub fn open_columns_dialog(window: &mut Window, cx: &mut gpui::App) {
    let editor = cx.new(|cx| ColumnsEditor::new(window, cx));
    crate::dialogs::open_editor(
        "Table Columns".into(),
        820.,
        editor,
        |_, _, _| true,
        window,
        cx,
    );
}

/// The Table Formats dialog (mock): the formats on the left, the chosen one
/// on the right, with a live preview on the open file's lines.
pub struct FormatsEditor {
    name: Entity<InputState>,
    files: Entity<InputState>,
    pattern: Entity<InputState>,
    layout: Entity<InputState>,
    lines: Vec<String>,
}

impl FormatsEditor {
    pub fn new(lines: Vec<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            name: cx.new(|cx| InputState::new(window, cx).default_value("orders-service")),
            files: cx
                .new(|cx| InputState::new(window, cx).default_value("**/orders-service*.log*")),
            pattern: cx.new(|cx| InputState::new(window, cx).default_value(PATTERN)),
            layout: cx
                .new(|cx| InputState::new(window, cx).default_value("yyyy-MM-dd HH:mm:ss,SSS")),
            lines,
        }
    }
}

impl Render for FormatsEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let border = theme.border;
        let muted = theme.muted_foreground;
        let mono = theme.mono_font_family.clone();
        let label = |t: &'static str| div().w(px(130.)).flex_none().child(t);
        let item = |t: &'static str, tag: Option<&'static str>, selected: bool| {
            h_flex()
                .px_2()
                .py_0p5()
                .gap_1()
                .rounded_sm()
                .when(selected, |d| d.bg(theme.selection))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(t),
                )
                .children(tag.map(|t| div().text_xs().text_color(muted).child(t)))
        };
        let group = |t: &'static str| {
            div()
                .px_2()
                .pt_1()
                .text_xs()
                .text_color(muted)
                .font_weight(FontWeight::SEMIBOLD)
                .child(t)
        };
        let list = v_flex()
            .w(px(260.))
            .flex_none()
            .gap_1()
            .child(
                v_flex()
                    .h(px(430.))
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .py_1()
                    .child(group("YOURS"))
                    .child(item("orders-service", Some("copy of logback"), true))
                    .child(item("nginx JSON", None, false))
                    .child(item("batch jobs (pipes)", None, false))
                    .child(group("BUILT-IN (read-only)"))
                    .child(item("logback / log4j", Some("🔒"), false))
                    .child(item("Python logging", Some("🔒"), false))
                    .child(item("Python logging (basicConfig)", Some("🔒"), false))
                    .child(item("Android logcat", Some("🔒"), false))
                    .child(item("HTTP access log", Some("🔒"), false))
                    .child(item("syslog / journalctl", Some("🔒"), false))
                    .child(item("ISO 8601", Some("🔒"), false)),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(Button::new("f-add").label("Add").small().outline())
                    .child(Button::new("f-dup").label("Duplicate").small().outline())
                    .child(Button::new("f-del").label("Delete").small().outline()),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(Button::new("f-imp").label("Import…").small().ghost())
                    .child(Button::new("f-exp").label("Export…").small().ghost()),
            );

        // Columns of the format.
        let head = |t: &'static str, w: f32| {
            div()
                .w(px(w))
                .flex_none()
                .px_1()
                .font_weight(FontWeight::SEMIBOLD)
                .child(t)
        };
        let cols = [
            ("time", "Time", "yyyy-MM-dd HH:mm:ss,SSS", false, true),
            ("thread", "Text", "", true, false),
            ("level", "Text", "", false, false),
            ("logger", "Text", "", false, false),
            ("message", "Text", "", false, false),
            ("ms", "Number", "", false, false),
        ];
        let mut col_list = v_flex().border_1().border_color(border).rounded_md().child(
            h_flex()
                .bg(theme.secondary)
                .border_b_1()
                .border_color(border)
                .py_0p5()
                .child(head("Column", 110.))
                .child(head("Type", 110.))
                .child(head("Time layout", 250.))
                .child(head("Hidden by default", 150.)),
        );
        for (i, (n, k, l, hidden, error)) in cols.iter().enumerate() {
            col_list = col_list.child(
                h_flex()
                    .py_0p5()
                    .when(i == 0, |d| d.bg(gpui::hsla(0., 0.8, 0.55, 0.10)))
                    .child(
                        div()
                            .w(px(110.))
                            .flex_none()
                            .px_1()
                            .font_family(mono.clone())
                            .child(*n),
                    )
                    .child(
                        div().w(px(110.)).flex_none().px_1().child(
                            Button::new(SharedString::from(format!("kind-{i}")))
                                .label(*k)
                                .xsmall()
                                .ghost()
                                .dropdown_caret(true),
                        ),
                    )
                    .child(
                        div()
                            .w(px(250.))
                            .flex_none()
                            .px_1()
                            .when(*error, |d| d.child(Input::new(&self.layout).xsmall()))
                            .when(!*error, |d| {
                                d.text_color(muted)
                                    .child(if *k == "Time" { *l } else { "—" })
                            }),
                    )
                    .child(div().w(px(150.)).flex_none().px_1().child(
                        Checkbox::new(SharedString::from(format!("hid-{i}"))).checked(*hidden),
                    )),
            );
        }

        // Live preview on the open file.
        let re = Regex::new(PATTERN).unwrap();
        let mut preview = v_flex()
            .border_1()
            .border_color(border)
            .rounded_md()
            .font_family(mono.clone())
            .text_xs();
        let pcols = ["time", "level", "logger", "message", "ms"];
        let pw = [190., 60., 200., 330., 50.];
        let mut h = h_flex()
            .bg(theme.secondary)
            .border_b_1()
            .border_color(border)
            .py_0p5();
        for (c, w) in pcols.iter().zip(pw) {
            h = h.child(
                div()
                    .w(px(w))
                    .flex_none()
                    .px_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(*c),
            );
        }
        preview = preview.child(h);
        let mut split = 0;
        let mut shown = 0;
        for l in self.lines.iter().skip(26).take(200) {
            let caps = re.captures(l);
            if caps.is_some() {
                split += 1;
            }
            if shown >= 6 {
                continue;
            }
            shown += 1;
            let mut row = h_flex().py_0p5();
            match &caps {
                Some(c) => {
                    for (k, (name, w)) in pcols.iter().zip(pw).enumerate() {
                        let v = c.name(name).map_or("", |m| m.as_str()).to_string();
                        row = row.child(
                            div()
                                .w(px(w))
                                .flex_none()
                                .px_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .when(k == 0, |d| d.text_color(gpui::hsla(0., 0.8, 0.45, 1.)))
                                .child(v),
                        );
                    }
                }
                None => {
                    row = row
                        .child(
                            div()
                                .w(px(450.))
                                .flex_none()
                                .px_1()
                                .text_color(muted)
                                .child("↳ belongs to the row above"),
                        )
                        .child(
                            div()
                                .px_1()
                                .text_color(muted)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(l.replace('\t', "  ")),
                        );
                }
            }
            preview = preview.child(row);
        }

        let editor = v_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(h_flex().gap_2().child(label("Name")).child(div().flex_1().child(Input::new(&self.name).small())))
            .child(h_flex().gap_2().child(label("Files")).child(div().flex_1().child(Input::new(&self.files).small())))
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(label("Columns from"))
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_4()
                                    .child(Radio::new("fr-re").label("Regular expression (named groups)").checked(true))
                                    .child(Radio::new("fr-sep").label("Separator").checked(false))
                                    .child(Radio::new("fr-ws").label("Runs of spaces").checked(false)),
                            )
                            .child(div().font_family(mono.clone()).child(Input::new(&self.pattern).small())),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(label("Lines that don't split"))
                    .child(Radio::new("fc-above").label("Belong to the row above").checked(true))
                    .child(Radio::new("fc-own").label("Rows of their own").checked(false)),
            )
            .child(col_list)
            .child(
                div()
                    .text_color(gpui::hsla(0., 0.8, 0.45, 1.))
                    .child("⚠ time: the layout doesn't read \"2027-01-02 09:58:03.073\" (',' expected before the fraction, found '.')"),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Preview"))
                    .child(div().text_color(muted).child(format!(
                        "orders-service.log, lines 27–226: {split} of 200 split, {} belong to the row above",
                        200 - split
                    ))),
            )
            .child(preview);

        h_flex()
            .gap_3()
            .items_start()
            .text_sm()
            .child(list)
            .child(editor)
    }
}

pub fn open_formats_dialog(lines: Vec<String>, window: &mut Window, cx: &mut gpui::App) {
    let editor = cx.new(|cx| FormatsEditor::new(lines, window, cx));
    crate::dialogs::open_editor(
        "Table Formats".into(),
        1240.,
        editor,
        |_, _, _| true,
        window,
        cx,
    );
}
