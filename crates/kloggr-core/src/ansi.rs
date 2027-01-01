//! ANSI colour sequences in log lines (#44): the colours of a line's SGR
//! codes (`ESC[31m`), for Options > View > ANSI colour sequences > Show
//! colours.
//!
//! klogg can only hide the sequences (`view.hideAnsiColorSequences`, its
//! `AnsiColorSequenceRegex`); it never draws their colours. Colours apply
//! within one line: a colour opened on a line and not closed ends with the
//! line (as in variar/klogg pull request #655), since carrying it over would
//! mean scanning the file from its start.

use std::ops::Range;

use crate::highlight::Color;

/// klogg's `AnsiColorSequenceRegex`: SGR (`m`) and erase-in-line (`K`)
/// sequences.
pub(crate) static SEQUENCE: std::sync::LazyLock<regex::bytes::Regex> =
    std::sync::LazyLock::new(|| {
        regex::bytes::Regex::new(r"\x1B\[([0-9]{1,4}((;|:)[0-9]{1,3})*)?[mK]").expect("valid")
    });

/// A colour named by a sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnsiColor {
    /// The 16 basic colours: 0–7 (30–37), and their bright forms 8–15
    /// (90–97, or bold).
    Basic(u8),
    /// The 256-colour palette (`38;5;n`).
    Indexed(u8),
    /// True colour (`38;2;r;g;b`).
    Rgb(u8, u8, u8),
}

/// A run of a line's text, without the sequences, and its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnsiStyle {
    pub fore: Option<AnsiColor>,
    pub back: Option<AnsiColor>,
    /// Reverse video (7): the colours swap, defaults included.
    pub reverse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnsiSpan {
    /// Bytes of the line without its sequences.
    pub range: Range<usize>,
    pub style: AnsiStyle,
}

#[derive(Debug, Clone, Copy, Default)]
struct State {
    fore: Option<AnsiColor>,
    back: Option<AnsiColor>,
    bold: bool,
    reverse: bool,
}

impl State {
    fn style(&self) -> Option<AnsiStyle> {
        // Bold shows as the bright colour, as most terminals do.
        let fore = match self.fore {
            Some(AnsiColor::Basic(n)) if self.bold && n < 8 => Some(AnsiColor::Basic(n + 8)),
            fore => fore,
        };
        (fore.is_some() || self.back.is_some() || self.reverse).then_some(AnsiStyle {
            fore,
            back: self.back,
            reverse: self.reverse,
        })
    }

    /// Applies one SGR sequence's parameters (`31;1`, `38:5:208`).
    fn apply(&mut self, params: &[u8]) {
        let mut values = params.split(|&b| b == b';' || b == b':').map(|p| {
            std::str::from_utf8(p)
                .ok()
                .and_then(|p| p.parse::<u32>().ok())
        });
        if params.is_empty() {
            *self = Self::default();
            return;
        }
        while let Some(value) = values.next() {
            // An empty or bad parameter is 0, a reset.
            let value = value.unwrap_or(0);
            match value {
                0 => *self = Self::default(),
                1 => self.bold = true,
                22 => self.bold = false,
                7 => self.reverse = true,
                27 => self.reverse = false,
                30..=37 => self.fore = Some(AnsiColor::Basic((value - 30) as u8)),
                90..=97 => self.fore = Some(AnsiColor::Basic((value - 90 + 8) as u8)),
                39 => self.fore = None,
                40..=47 => self.back = Some(AnsiColor::Basic((value - 40) as u8)),
                100..=107 => self.back = Some(AnsiColor::Basic((value - 100 + 8) as u8)),
                49 => self.back = None,
                38 | 48 => {
                    let color = match values.next().flatten() {
                        Some(5) => values
                            .next()
                            .flatten()
                            .and_then(|n| u8::try_from(n).ok())
                            .map(AnsiColor::Indexed),
                        Some(2) => {
                            let mut c =
                                || values.next().flatten().and_then(|n| u8::try_from(n).ok());
                            match (c(), c(), c()) {
                                (Some(r), Some(g), Some(b)) => Some(AnsiColor::Rgb(r, g, b)),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    if let Some(color) = color {
                        if value == 38 {
                            self.fore = Some(color);
                        } else {
                            self.back = Some(color);
                        }
                    }
                }
                // Italic, underline, blink…: not drawn.
                _ => {}
            }
        }
    }
}

/// The coloured runs of `line` (raw, with its sequences), as byte ranges of
/// the line without them. Empty without sequences.
pub fn spans(line: &[u8]) -> Vec<AnsiSpan> {
    let mut out: Vec<AnsiSpan> = Vec::new();
    if !line.contains(&0x1B) {
        return out;
    }
    let mut state = State::default();
    // Bytes of text so far, without the sequences.
    let mut stripped = 0usize;
    let mut push = |from: usize, len: usize, style: Option<AnsiStyle>| {
        let Some(style) = style.filter(|_| len > 0) else {
            return;
        };
        match out.last_mut() {
            Some(last) if last.range.end == from && last.style == style => last.range.end += len,
            _ => out.push(AnsiSpan {
                range: from..from + len,
                style,
            }),
        }
    };
    let mut at = 0usize;
    for m in SEQUENCE.captures_iter(line) {
        let whole = m.get(0).expect("match");
        let len = whole.start() - at;
        push(stripped, len, state.style());
        stripped += len;
        at = whole.end();
        if line[whole.end() - 1] == b'm' {
            state.apply(m.get(1).map_or(&[][..], |p| p.as_bytes()));
        }
    }
    push(stripped, line.len() - at, state.style());
    out
}

/// The basic colours for light backgrounds: darker, so that yellow and the
/// bright colours stay readable on white. White stays white: it is mostly
/// written on a coloured background.
const LIGHT: [(u8, u8, u8); 16] = [
    (0x00, 0x00, 0x00),
    (0xc0, 0x1c, 0x28),
    (0x26, 0xa2, 0x69),
    (0xa2, 0x73, 0x04),
    (0x12, 0x48, 0x8b),
    (0xa3, 0x47, 0xba),
    (0x2a, 0xa1, 0xb3),
    (0xc0, 0xbf, 0xbc),
    (0x5e, 0x5c, 0x64),
    (0xe0, 0x1b, 0x24),
    (0x2e, 0xc2, 0x7e),
    (0xc6, 0x8f, 0x00),
    (0x2a, 0x7b, 0xde),
    (0xc0, 0x61, 0xcb),
    (0x33, 0xc7, 0xde),
    (0xff, 0xff, 0xff),
];

/// The basic colours for dark backgrounds (close to GNOME Terminal's).
const DARK: [(u8, u8, u8); 16] = [
    (0x24, 0x1f, 0x31),
    (0xe0, 0x1b, 0x24),
    (0x33, 0xd1, 0x7a),
    (0xf6, 0xd3, 0x2d),
    (0x3b, 0x8e, 0xea),
    (0xc0, 0x61, 0xcb),
    (0x33, 0xc7, 0xde),
    (0xc0, 0xbf, 0xbc),
    (0x77, 0x76, 0x7b),
    (0xf6, 0x61, 0x51),
    (0x57, 0xe3, 0x89),
    (0xf9, 0xf0, 0x6b),
    (0x62, 0xa0, 0xea),
    (0xdc, 0x8a, 0xdd),
    (0x93, 0xdd, 0xe2),
    (0xff, 0xff, 0xff),
];

/// The colours `s` is drawn with, on a dark background or not (#44).
/// Reverse video swaps them, the defaults included.
pub fn colored_span(s: AnsiSpan, dark: bool) -> crate::highlight::Span {
    let style = s.style;
    let mut fore = style.fore.map(|c| to_color(c, dark));
    let mut back = style.back.map(|c| to_color(c, dark));
    if style.reverse {
        let (text, background) = if dark {
            (Color::rgb(0xe0, 0xe0, 0xe0), Color::rgb(0x1e, 0x1e, 0x1e))
        } else {
            (Color::rgb(0x20, 0x20, 0x20), Color::rgb(0xff, 0xff, 0xff))
        };
        (fore, back) = (Some(back.unwrap_or(background)), Some(fore.unwrap_or(text)));
    }
    crate::highlight::Span {
        range: s.range,
        colors: crate::highlight::Colors { fore, back },
    }
}

/// The colour drawn for `color`, on a dark or a light background.
pub fn to_color(color: AnsiColor, dark: bool) -> Color {
    let basic = |n: u8| {
        let (r, g, b) = if dark { DARK } else { LIGHT }[usize::from(n & 15)];
        Color::rgb(r, g, b)
    };
    match color {
        AnsiColor::Basic(n) => basic(n),
        AnsiColor::Indexed(n @ 0..=15) => basic(n),
        AnsiColor::Indexed(n @ 16..=231) => {
            const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let n = n - 16;
            Color::rgb(
                LEVELS[usize::from(n / 36)],
                LEVELS[usize::from(n / 6 % 6)],
                LEVELS[usize::from(n % 6)],
            )
        }
        AnsiColor::Indexed(n) => {
            let v = 8 + 10 * (n - 232);
            Color::rgb(v, v, v)
        }
        AnsiColor::Rgb(r, g, b) => Color::rgb(r, g, b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AnsiColor::{Basic, Indexed, Rgb};

    fn style(fore: Option<AnsiColor>, back: Option<AnsiColor>) -> AnsiStyle {
        AnsiStyle {
            fore,
            back,
            reverse: false,
        }
    }

    fn runs(line: &str) -> Vec<(Range<usize>, AnsiStyle)> {
        spans(line.as_bytes())
            .into_iter()
            .map(|s| (s.range, s.style))
            .collect()
    }

    #[test]
    fn basic_colours_and_reset() {
        // "10:00:01 INFO  request ok": green up to the reset.
        let line = "\x1b[32m10:00:01 INFO \x1b[0m request ok";
        assert_eq!(runs(line), [(0..14, style(Some(Basic(2)), None))]);
        assert!(runs("plain").is_empty());
        // A colour not closed ends with the line.
        assert_eq!(runs("a\x1b[44mbc"), [(1..3, style(None, Some(Basic(4))))]);
        // Bold is the bright colour; 22 ends it; 39 the default colour.
        let line = "\x1b[31;1mE\x1b[22mr\x1b[39mx";
        assert_eq!(
            runs(line),
            [
                (0..1, style(Some(Basic(9)), None)),
                (1..2, style(Some(Basic(1)), None)),
            ]
        );
        assert_eq!(
            runs("\x1b[91;102mx"),
            [(0..1, style(Some(Basic(9)), Some(Basic(10))))]
        );
        // ESC[m resets; K sequences are removed without colours.
        assert_eq!(
            runs("\x1b[31ma\x1b[mb\x1b[Kc"),
            [(0..1, style(Some(Basic(1)), None))]
        );
    }

    #[test]
    fn extended_colours_and_reverse() {
        assert_eq!(
            runs("\x1b[38;5;208mo\x1b[48:2:1:2:3mp"),
            [
                (0..1, style(Some(Indexed(208)), None)),
                (1..2, style(Some(Indexed(208)), Some(Rgb(1, 2, 3)))),
            ]
        );
        let reversed = AnsiStyle {
            fore: None,
            back: None,
            reverse: true,
        };
        assert_eq!(runs("\x1b[7mr\x1b[27ms"), [(0..1, reversed)]);
        // Incomplete extended colours are ignored.
        assert!(runs("\x1b[38;5mx\x1b[38;2;1;2mx").is_empty());
    }

    /// Offsets are in the text without the sequences, around UTF-8.
    #[test]
    fn offsets_skip_the_sequences() {
        let line = "é \x1b[33mñ\x1b[0m ok";
        assert_eq!(runs(line), [(3..5, style(Some(Basic(3)), None))]);
        assert_eq!(&"é ñ ok"[3..5], "ñ");
        // Not a colour sequence: kept as text.
        assert!(runs("\x1b]0;title\x07").is_empty());
    }

    #[test]
    fn palette() {
        assert_eq!(to_color(Basic(1), false), Color::rgb(0xc0, 0x1c, 0x28));
        assert_eq!(to_color(Indexed(9), true), to_color(Basic(9), true));
        assert_eq!(to_color(Indexed(16), true), Color::rgb(0, 0, 0));
        assert_eq!(to_color(Indexed(231), true), Color::rgb(255, 255, 255));
        assert_eq!(to_color(Indexed(232), true), Color::rgb(8, 8, 8));
        assert_eq!(to_color(Indexed(255), true), Color::rgb(238, 238, 238));
        assert_eq!(to_color(Rgb(1, 2, 3), true), Color::rgb(1, 2, 3));
    }
}
