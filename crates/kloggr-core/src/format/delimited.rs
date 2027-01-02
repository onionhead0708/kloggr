//! Rows written as CSV or TSV (#53), for `kloggr-grep --csv` and the
//! table's Export result.
//!
//! - **CSV** follows RFC 4180: fields are separated by `,`, a field holding
//!   `,`, `"`, CR or LF is quoted with `"` and its quotes doubled, and
//!   records end with CRLF. A UTF-8 byte order mark can start the file, so
//!   that Excel reads it as UTF-8.
//! - **TSV** has no quoting: tabs, line feeds, carriage returns and
//!   backslashes in a field are written `\t`, `\n`, `\r` and `\\` (as
//!   PostgreSQL's `COPY` and "linear TSV" do), so each record is one line.
//!
//! Log text is untrusted: a cell starting with `=`, `+`, `-` or `@` can run
//! as a formula when a spreadsheet opens the file ("CSV injection"). The
//! formula guard writes `'` before such a cell, unless it is a number.

use std::io::{self, Write};

use super::time::is_number;

/// CSV or TSV.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delimited {
    Csv,
    Tsv,
}

/// The UTF-8 byte order mark.
pub const BOM: &[u8] = "\u{feff}".as_bytes();

/// Writes rows to `out`.
pub struct RowWriter<W: Write> {
    out: W,
    kind: Delimited,
    formula_guard: bool,
}

impl<W: Write> RowWriter<W> {
    /// Starts the output, with the byte order mark first when `bom`.
    pub fn new(mut out: W, kind: Delimited, bom: bool, formula_guard: bool) -> io::Result<Self> {
        if bom {
            out.write_all(BOM)?;
        }
        Ok(Self {
            out,
            kind,
            formula_guard,
        })
    }

    /// Writes one record.
    pub fn write_row<'a>(&mut self, fields: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
        let mut buf = String::new();
        for (k, field) in fields.into_iter().enumerate() {
            if k > 0 {
                buf.push(match self.kind {
                    Delimited::Csv => ',',
                    Delimited::Tsv => '\t',
                });
            }
            self.push_field(&mut buf, field);
        }
        buf.push_str(match self.kind {
            Delimited::Csv => "\r\n",
            Delimited::Tsv => "\n",
        });
        self.out.write_all(buf.as_bytes())
    }

    fn push_field(&self, buf: &mut String, field: &str) {
        let guarded = self.formula_guard && needs_guard(field);
        match self.kind {
            Delimited::Csv => {
                let quote = field.contains([',', '"', '\r', '\n']);
                if quote {
                    buf.push('"');
                }
                if guarded {
                    buf.push('\'');
                }
                if quote {
                    buf.push_str(&field.replace('"', "\"\""));
                    buf.push('"');
                } else {
                    buf.push_str(field);
                }
            }
            Delimited::Tsv => {
                if guarded {
                    buf.push('\'');
                }
                for c in field.chars() {
                    match c {
                        '\\' => buf.push_str("\\\\"),
                        '\t' => buf.push_str("\\t"),
                        '\n' => buf.push_str("\\n"),
                        '\r' => buf.push_str("\\r"),
                        c => buf.push(c),
                    }
                }
            }
        }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    pub fn into_inner(self) -> W {
        self.out
    }
}

/// Whether a spreadsheet could read `field` as a formula: it starts with
/// `=`, `+`, `-`, `@`, a tab or a carriage return, and isn't a number. A
/// lone `-` or `+` (an access log's empty field) is no formula.
pub fn needs_guard(field: &str) -> bool {
    field.starts_with(['=', '+', '-', '@', '\t', '\r'])
        && !matches!(field, "-" | "+")
        && !is_number(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(kind: Delimited, bom: bool, guard: bool, rows: &[&[&str]]) -> String {
        let mut w = RowWriter::new(Vec::new(), kind, bom, guard).unwrap();
        for r in rows {
            w.write_row(r.iter().copied()).unwrap();
        }
        String::from_utf8(w.into_inner()).unwrap()
    }

    #[test]
    fn csv_quotes_as_rfc_4180() {
        let out = write(
            Delimited::Csv,
            false,
            false,
            &[
                &["time", "message"],
                &["10:00", "plain"],
                &["10:01", "a, b"],
                &["10:02", "say \"hi\""],
                &["10:03", "two\nlines"],
                &["", ""],
            ],
        );
        assert_eq!(
            out,
            "time,message\r\n10:00,plain\r\n10:01,\"a, b\"\r\n10:02,\"say \"\"hi\"\"\"\r\n10:03,\"two\nlines\"\r\n,\r\n"
        );
    }

    #[test]
    fn bom_only_when_asked() {
        assert!(write(Delimited::Csv, true, false, &[&["a"]]).starts_with('\u{feff}'));
        assert_eq!(write(Delimited::Csv, false, false, &[&["a"]]), "a\r\n");
    }

    #[test]
    fn tsv_escapes() {
        let out = write(
            Delimited::Tsv,
            false,
            false,
            &[&["a\tb", "c\\d", "e\nf\r"], &["x", "", "y"]],
        );
        assert_eq!(out, "a\\tb\tc\\\\d\te\\nf\\r\nx\t\ty\n");
    }

    #[test]
    fn formula_guard() {
        for f in ["=1+1", "+cmd", "-x", "@SUM(A1)", "\tx"] {
            assert!(needs_guard(f), "{f}");
        }
        for f in ["-5", "+3.25", "plain", "", "a=b", "-", "+"] {
            assert!(!needs_guard(f), "{f}");
        }
        let out = write(
            Delimited::Csv,
            false,
            true,
            &[&["=HYPERLINK(\"x\")", "-5", "=a,b"]],
        );
        assert_eq!(out, "\"'=HYPERLINK(\"\"x\"\")\",-5,\"'=a,b\"\r\n");
        assert_eq!(
            write(Delimited::Tsv, false, true, &[&["@x", "ok"]]),
            "'@x\tok\n"
        );
        assert_eq!(write(Delimited::Csv, false, false, &[&["=1"]]), "=1\r\n");
    }
}
