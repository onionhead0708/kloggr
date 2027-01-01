//! Lines written as an HTML page with the colours the log view shows (#43):
//! highlighters, ANSI colours, color labels and line colours. No line
//! numbers (owner's decision, 2027-01-01).

use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::file::LogFile;
use crate::highlight::{Color, ColorLines, Colors, CompiledSet, Spans, color_line};

/// Lines longer than this aren't coloured, as in the log view.
pub const MAX_COLORED_LINE: usize = 256 << 10;

/// How the lines are coloured: what the log view uses.
#[derive(Clone, Default)]
pub struct Coloring {
    pub highlighters: Arc<CompiledSet>,
    pub labels: Arc<CompiledSet>,
    /// ANSI colours shown (#44): `Some(dark)`, drawn for a dark or a
    /// light background.
    pub ansi: Option<bool>,
    /// Color Lines (#42) and their styles.
    pub color_lines: Arc<ColorLines>,
    pub line_styles: Vec<Colors>,
    /// The page's text and background colours (the view's theme).
    pub page: Colors,
}

impl Coloring {
    /// The colours of file line `line`, whose text is `text`: the whole
    /// line's, and the coloured spans in bytes of `text`.
    pub fn line(&self, log: &LogFile, line: usize, text: &str) -> (Option<Colors>, Spans) {
        if text.len() > MAX_COLORED_LINE {
            return (None, Spans::new());
        }
        // The ANSI spans are in the text without its sequences.
        let ansi = self.ansi.filter(|_| log.options().hide_ansi).map(|dark| {
            move || {
                log.ansi_spans(line)
                    .into_iter()
                    .map(|s| crate::ansi::colored_span(s, dark))
                    .collect()
            }
        });
        let found = color_line(text, &self.highlighters, &self.labels, ansi);
        // A line colour gives the background, and the text colour unless a
        // highlighter gives one.
        let colors = match self
            .color_lines
            .color_of(line)
            .and_then(|c| self.line_styles.get(c))
        {
            Some(style) => {
                let found = found.line.unwrap_or_default();
                Some(Colors {
                    fore: found.fore.or(style.fore),
                    back: style.back.or(found.back),
                })
            }
            None => found.line,
        };
        (colors, found.spans)
    }
}

/// A colour in CSS.
fn css(c: Color) -> String {
    if c.a == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    } else {
        format!("rgba({},{},{},{:.3})", c.r, c.g, c.b, f32::from(c.a) / 255.)
    }
}

fn style(c: Colors) -> String {
    let mut s = String::new();
    if let Some(f) = c.fore {
        let _ = write!(s, "color:{};", css(f));
    }
    if let Some(b) = c.back {
        let _ = write!(s, "background:{};", css(b));
    }
    s
}

fn escape(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Line ends are the divs'.
            '\r' | '\n' => {}
            c => out.push(c),
        }
    }
}

/// The page's start, titled `title` (the file's name).
pub fn header(title: &str, page: Colors) -> String {
    let mut t = String::new();
    escape(title, &mut t);
    let fore = page.fore.map_or_else(|| "#000000".into(), css);
    let back = page.back.map_or_else(|| "#ffffff".into(), css);
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"generator\" content=\"kloggr\">\n<title>{t}</title>\n<style>\n\
         body {{ margin: 0; color: {fore}; background: {back}; }}\n\
         .log {{ display: inline-block; min-width: 100%; box-sizing: border-box; padding: 4px; \
         font-family: ui-monospace, \"DejaVu Sans Mono\", Menlo, Consolas, monospace; }}\n\
         .log div {{ white-space: pre; tab-size: 8; min-height: 1.2em; }}\n\
         </style>\n</head>\n<body>\n<div class=\"log\">\n"
    )
}

pub const FOOTER: &str = "</div>\n</body>\n</html>\n";

/// One line as a `div`, its spans as `span`s.
pub fn line_html(text: &str, colors: Option<Colors>, spans: &Spans, out: &mut String) {
    match colors.map(style).filter(|s| !s.is_empty()) {
        Some(s) => {
            let _ = write!(out, "<div style=\"{s}\">");
        }
        None => out.push_str("<div>"),
    }
    let mut at = 0;
    for span in spans.as_slice() {
        let (from, to) = (
            span.range.start.min(text.len()),
            span.range.end.min(text.len()),
        );
        if from < at || !text.is_char_boundary(from) || !text.is_char_boundary(to) {
            continue;
        }
        escape(&text[at..from], out);
        match Some(style(span.colors)).filter(|s| !s.is_empty()) {
            Some(s) => {
                let _ = write!(out, "<span style=\"{s}\">");
                escape(&text[from..to], out);
                out.push_str("</span>");
            }
            None => escape(&text[from..to], out),
        }
        at = to;
    }
    escape(&text[at..], out);
    out.push_str("</div>\n");
}

/// Writes `lines` (`count` of them) of `log` to `path` as an HTML page
/// titled `title`. As [`LogFile::save_lines`]: the page goes to a
/// temporary file next to `path`, renamed once complete, so a cancelled
/// or failed export leaves `path` as it was; cancelling returns an
/// `Interrupted` error.
#[allow(clippy::too_many_arguments)]
pub fn write_html(
    log: &LogFile,
    path: &Path,
    lines: impl IntoIterator<Item = usize>,
    count: usize,
    coloring: &Coloring,
    title: &str,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u8),
) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let part = path.with_file_name(format!(".{name}.kloggr-part"));
    let result = (|| {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
        out.write_all(header(title, coloring.page).as_bytes())?;
        let mut buf = String::new();
        let mut last_percent = None;
        for (done, line) in lines.into_iter().enumerate() {
            let Some(text) = log.line_text(line) else {
                break;
            };
            let (colors, spans) = coloring.line(log, line, &text);
            buf.clear();
            line_html(&text, colors, &spans, &mut buf);
            out.write_all(buf.as_bytes())?;
            if done % 4096 == 0 {
                if cancel.load(Ordering::Relaxed) {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                let percent = (done * 100 / count.max(1)).min(100) as u8;
                if last_percent != Some(percent) {
                    last_percent = Some(percent);
                    on_progress(percent);
                }
            }
        }
        out.write_all(FOOTER.as_bytes())?;
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&part, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Whether `path` is saved as HTML: its extension is `.html` or `.htm`.
pub fn is_html(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::{ColorLabelStyle, ColorLabels, Highlighter, Span};

    fn temp(name: &str, text: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kloggr-html-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.log");
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn a_line_and_its_spans() {
        let red = Color::rgb(0xb0, 0, 0x20);
        let mut spans = Spans::new();
        spans.add(Span {
            range: 4..8,
            colors: Colors {
                fore: None,
                back: Some(Color { a: 0x80, ..red }),
            },
        });
        let mut out = String::new();
        let colors = Colors {
            fore: Some(Color::rgb(255, 255, 255)),
            back: Some(red),
        };
        line_html("a < user=ann & b\n", Some(colors), &spans, &mut out);
        assert_eq!(
            out,
            "<div style=\"color:#ffffff;background:#b00020;\">a &lt; \
             <span style=\"background:rgba(176,0,32,0.502);\">user</span>=ann &amp; b</div>\n"
        );
        out.clear();
        line_html("", None, &Spans::new(), &mut out);
        assert_eq!(out, "<div></div>\n");
    }

    #[test]
    fn writes_the_colours_the_view_shows() {
        let path = temp(
            "write",
            "ERROR failed user=ann\nINFO ok\n\x1b[31mred\x1b[0m text\n",
        );
        let log = LogFile::open_with(
            &path,
            crate::file::OpenOptions {
                hide_ansi: true,
                ..Default::default()
            },
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let (highlighters, _) = CompiledSet::compile(&[Highlighter {
            pattern: "ERROR".into(),
            fore_color: Some(Color::rgb(255, 255, 255)),
            back_color: Some(Color::rgb(0xb0, 0, 0x20)),
            ..Highlighter::default()
        }]);
        let mut labels = ColorLabels::new();
        labels.set(0, "ann");
        let labels = labels.compile(&ColorLabelStyle::defaults());
        let mut color_lines = ColorLines::default();
        color_lines.set([1], 0);
        let green = Color::rgb(0xd0, 0xf0, 0xd0);
        let coloring = Coloring {
            highlighters: Arc::new(highlighters),
            labels: Arc::new(labels),
            ansi: Some(false),
            color_lines: Arc::new(color_lines),
            line_styles: vec![Colors {
                fore: None,
                back: Some(green),
            }],
            page: Colors::default(),
        };
        let out = path.with_file_name("out.html");
        let cancel = AtomicBool::new(false);
        write_html(
            &log,
            &out,
            0..3,
            3,
            &coloring,
            "app.log <1>",
            &cancel,
            |_| {},
        )
        .unwrap();
        let html = std::fs::read_to_string(&out).unwrap();
        assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
        assert!(html.contains("<title>app.log &lt;1&gt;</title>"));
        assert!(html.ends_with(FOOTER));
        let body: Vec<&str> = html
            .lines()
            .filter(|l| l.starts_with("<div") && !l.contains("class"))
            .collect();
        assert_eq!(body.len(), 3, "{html}");
        // The whole-line highlighter, and the label over it.
        assert!(body[0].starts_with("<div style=\"color:#ffffff;background:#b00020;\">ERROR failed user=<span style=\"color:"), "{}", body[0]);
        assert!(body[0].ends_with(">ann</span></div>"));
        // The line colour.
        assert_eq!(body[1], "<div style=\"background:#d0f0d0;\">INFO ok</div>");
        // ANSI colours, without the sequences.
        assert!(
            body[2].starts_with("<div><span style=\"color:"),
            "{}",
            body[2]
        );
        assert!(body[2].ends_with(">red</span> text</div>"));
        // No line numbers.
        assert!(!html.contains(">1<"));

        // Cancelled: nothing written, the old file kept.
        cancel.store(true, Ordering::Relaxed);
        let err = write_html(&log, &out, 0..3, 3, &coloring, "t", &cancel, |_| {}).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::Interrupted);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), html);
        let left: Vec<_> = std::fs::read_dir(out.parent().unwrap()).unwrap().collect();
        assert_eq!(left.len(), 2, "no part file left");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn html_by_extension() {
        assert!(is_html(Path::new("/x/a.html")));
        assert!(is_html(Path::new("a.HTM")));
        assert!(!is_html(Path::new("a.log")));
        assert!(!is_html(Path::new("html")));
    }
}
