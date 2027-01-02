//! `kloggr-grep`: searches log files with kloggr's engine and prints the
//! matching lines (klogg: `klogg_grep`).
//!
//! It indexes each file and searches it exactly as the app does: the same
//! encoding detection, line splitting and patterns (regular expressions,
//! plain text, klogg's boolean combinations). It is also how the benchmarks
//! time a search against `klogg_grep`.
//!
//! With `--csv`, `--tsv` or `--format`, the matching lines are split into
//! columns by a log format (#53) and printed as a table.

use std::ffi::OsString;
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use kloggr_core::encoding::Encoding;
use kloggr_core::file::{LogFile, OpenOptions};
use kloggr_core::format::delimited::{Delimited, RowWriter};
use kloggr_core::format::{self, Formats, Layout, Parser};
use kloggr_core::search::{self, Matcher, Pattern};

const USAGE: &str = "\
Usage: kloggr-grep [OPTIONS] PATTERN FILE...
       kloggr-grep [OPTIONS] -e PATTERN FILE...
       kloggr-grep --list-formats

Prints the lines of FILE that match PATTERN, a regular expression unless
-F is given. Files are indexed and searched as kloggr does: the encoding is
detected (UTF-8, UTF-16, legacy encodings) and lines are printed in UTF-8.

Options:
  -e, --pattern PATTERN  the pattern (needed when it starts with '-')
  -F, --fixed-strings    PATTERN is plain text, not a regular expression
  -i, --ignore-case      ignore case
  -v, --invert-match     print the lines that don't match
  -b, --boolean          klogg's logical combining: \"a\" and not \"b\"
  -n, --line-number      print each line's number (from 1) before it
  -c, --count            print only the number of matching lines
  -H, --with-filename    print the file name before each line
  -h, --no-filename      never print file names (the default for one file)
      --encoding NAME    read the files as NAME (e.g. utf-16le, latin1)
                         instead of detecting the encoding
      --hide-ansi        remove ANSI color sequences before matching
      --time             print indexing and search times on stderr
      --help             show this help
  -V, --version          show the version

Columns (kloggr's log formats, as in its table mode):
      --csv              print the matching lines split into columns, as CSV
      --tsv              the same as TSV (tabs and line feeds escaped)
      --format NAME      the log format splitting the lines (default: the
                         one whose file patterns match the file, else the
                         one detected from its lines); alone, prints TSV
      --columns A,B,...  the columns to print, in this order (default: the
                         columns kloggr's table shows for the format)
      --bom              start CSV with a UTF-8 byte order mark (for Excel)
      --no-formula-guard don't put ' before cells starting with = + - @
      --list-formats     list the log formats and their columns
  With -H and -n, the file and line number come first as columns. Lines
  that don't split (a stack trace) join their row's last column, one per
  line, and a match in them prints that row; a line with no row above it
  goes whole in the last column. Separators inside quotes aren't
  recognized, and numbers are read with a '.' whatever the locale.

Exit status: 0 if a line was printed or counted, 1 if none, 2 on an error.";

#[derive(Debug, Default, PartialEq)]
struct Args {
    pattern: String,
    files: Vec<PathBuf>,
    fixed: bool,
    ignore_case: bool,
    invert: bool,
    boolean: bool,
    line_numbers: bool,
    count: bool,
    /// `None`: only with several files.
    with_filename: Option<bool>,
    encoding: Option<Encoding>,
    hide_ansi: bool,
    time: bool,
    /// Print columns as CSV or TSV.
    table: Option<Delimited>,
    /// `None`: found per file.
    format: Option<String>,
    columns: Option<Vec<String>>,
    bom: bool,
    no_formula_guard: bool,
}

#[derive(Debug, PartialEq)]
enum Parsed {
    Run(Args),
    ListFormats,
    Help,
    Version,
}

impl Args {
    fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Parsed, String> {
        let mut out = Args::default();
        let mut pattern = None;
        let mut positional = Vec::new();
        let mut args = args.into_iter();
        let mut only_positional = false;
        while let Some(arg) = args.next() {
            let text = arg.to_string_lossy().into_owned();
            if only_positional || text == "-" || !text.starts_with('-') {
                positional.push(arg);
                continue;
            }
            if text == "--" {
                only_positional = true;
                continue;
            }
            let mut value = |name: &str| {
                args.next()
                    .map(|v| v.to_string_lossy().into_owned())
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            // Long options with "=value".
            if let Some((name, v)) = text.split_once('=')
                && name.starts_with("--")
            {
                match name {
                    "--pattern" => pattern = Some(v.to_owned()),
                    "--encoding" => out.encoding = Some(encoding(v)?),
                    "--format" => out.format = Some(v.to_owned()),
                    "--columns" => out.columns = Some(column_list(v)),
                    _ => return Err(format!("unknown option {name}")),
                }
                continue;
            }
            match text.as_str() {
                "--help" => return Ok(Parsed::Help),
                "-V" | "--version" => return Ok(Parsed::Version),
                "-e" | "--pattern" => pattern = Some(value(&text)?),
                "--encoding" => out.encoding = Some(encoding(&value(&text)?)?),
                "--format" => out.format = Some(value(&text)?),
                "--columns" => out.columns = Some(column_list(&value(&text)?)),
                "--csv" => out.table = Some(Delimited::Csv),
                "--tsv" => out.table = Some(Delimited::Tsv),
                "--bom" => out.bom = true,
                "--no-formula-guard" => out.no_formula_guard = true,
                "--list-formats" => return Ok(Parsed::ListFormats),
                "--fixed-strings" => out.fixed = true,
                "--ignore-case" => out.ignore_case = true,
                "--invert-match" => out.invert = true,
                "--boolean" => out.boolean = true,
                "--line-number" => out.line_numbers = true,
                "--count" => out.count = true,
                "--with-filename" => out.with_filename = Some(true),
                "--no-filename" => out.with_filename = Some(false),
                "--hide-ansi" => out.hide_ansi = true,
                "--time" => out.time = true,
                long if long.starts_with("--") => return Err(format!("unknown option {long}")),
                // Short flags, combined as in "-in"; "-e" may end them
                // ("-ie PATTERN").
                short => {
                    let flags: Vec<char> = short[1..].chars().collect();
                    for (k, flag) in flags.iter().enumerate() {
                        match flag {
                            'F' => out.fixed = true,
                            'i' => out.ignore_case = true,
                            'v' => out.invert = true,
                            'b' => out.boolean = true,
                            'n' => out.line_numbers = true,
                            'c' => out.count = true,
                            'H' => out.with_filename = Some(true),
                            'h' => out.with_filename = Some(false),
                            'V' => return Ok(Parsed::Version),
                            'e' => {
                                let rest: String = flags[k + 1..].iter().collect();
                                pattern = Some(if rest.is_empty() { value("-e")? } else { rest });
                                break;
                            }
                            _ => return Err(format!("unknown option -{flag}")),
                        }
                    }
                }
            }
        }
        let mut positional = positional.into_iter();
        out.pattern = match pattern {
            Some(p) => p,
            None => positional
                .next()
                .map(|p| p.to_string_lossy().into_owned())
                .ok_or("no pattern given")?,
        };
        out.files = positional.map(PathBuf::from).collect();
        if out.files.is_empty() {
            return Err("no file given".into());
        }
        if out.table.is_none() && (out.format.is_some() || out.columns.is_some()) {
            out.table = Some(Delimited::Tsv);
        }
        if out
            .format
            .as_deref()
            .is_some_and(|f| f.eq_ignore_ascii_case("auto"))
        {
            out.format = None;
        }
        Ok(Parsed::Run(out))
    }

    fn pattern(&self) -> Pattern {
        let mut p = if self.fixed {
            Pattern::plain(&self.pattern)
        } else {
            Pattern::regex(&self.pattern)
        };
        if self.ignore_case {
            p = p.case_insensitive();
        }
        if self.invert {
            p = p.excluding();
        }
        if self.boolean {
            p = p.boolean();
        }
        p
    }
}

fn column_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty())
        .collect()
}

/// The user's formats (`formats.toml` in kloggr's settings) and the
/// built-in ones, with the saved column layouts; formats that can't be used
/// are reported on stderr.
fn parsers() -> (Vec<Parser>, Vec<Layout>) {
    let formats = kloggr_core::settings::config_dir()
        .map(|d| Formats::load(&d))
        .unwrap_or_default();
    let (parsers, errors) = formats.parsers();
    for e in errors {
        eprintln!("kloggr-grep: warning: {e}");
    }
    (parsers, formats.layouts)
}

fn list_formats(parsers: &[Parser], out: &mut impl Write) -> io::Result<()> {
    for p in parsers {
        let columns: Vec<String> = p
            .columns()
            .iter()
            .map(|c| {
                if c.hidden {
                    format!("({})", c.name)
                } else {
                    c.name.clone()
                }
            })
            .collect();
        writeln!(out, "{}: {}", p.name(), columns.join(", "))?;
    }
    writeln!(out, "(hidden columns in parentheses)")
}

fn encoding(label: &str) -> Result<Encoding, String> {
    Encoding::for_label(label).ok_or_else(|| format!("unknown encoding {label:?}"))
}

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(Parsed::Run(args)) => args,
        Ok(Parsed::ListFormats) => {
            let _ = list_formats(&parsers().0, &mut io::stdout().lock());
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Parsed::Version) => {
            println!("kloggr-grep {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("kloggr-grep: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let matcher = match Matcher::new(&args.pattern()) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("kloggr-grep: {e}");
            return ExitCode::from(2);
        }
    };
    let mut table = match args.table {
        Some(kind) if !args.count => match Table::new(&args, kind, parsers()) {
            Ok(t) => Some(t),
            Err(e) => {
                eprintln!("kloggr-grep: {e}");
                return ExitCode::from(2);
            }
        },
        _ => None,
    };
    let mut out = BufWriter::with_capacity(1 << 16, io::stdout().lock());
    let mut found = false;
    let mut failed = false;
    for path in &args.files {
        match grep(&args, &matcher, path, table.as_mut(), &mut out) {
            Ok(n) => found |= n > 0,
            // The reader went away (`| head`): stop quietly, as grep does.
            Err(Error::Io(e)) if e.kind() == ErrorKind::BrokenPipe => return ExitCode::SUCCESS,
            Err(e) => {
                let _ = out.flush();
                match e {
                    // "cannot open <path>: …" names the file already.
                    Error::Open(e) => eprintln!("kloggr-grep: {e}"),
                    Error::Io(e) => eprintln!("kloggr-grep: {}: {e}", path.display()),
                    Error::Format(e) => eprintln!("kloggr-grep: {}: {e}", path.display()),
                }
                failed = true;
            }
        }
    }
    match out.flush() {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            eprintln!("kloggr-grep: {e}");
            return ExitCode::from(2);
        }
        _ => {}
    }
    if failed {
        ExitCode::from(2)
    } else if found {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

#[derive(Debug)]
enum Error {
    Open(kloggr_core::file::OpenError),
    Io(io::Error),
    /// No format for the file, or not the first file's columns.
    Format(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Open(e) => e.fmt(f),
            Error::Io(e) => e.fmt(f),
            Error::Format(e) => e.fmt(f),
        }
    }
}

/// Searches one file, writing its matching lines (or their count) to
/// `out`. Returns the number of matching lines.
fn grep(
    args: &Args,
    matcher: &Matcher,
    path: &PathBuf,
    mut table: Option<&mut Table>,
    out: &mut impl Write,
) -> Result<usize, Error> {
    let start = Instant::now();
    let options = OpenOptions {
        encoding: args.encoding,
        hide_ansi: args.hide_ansi,
        ..OpenOptions::default()
    };
    let log =
        LogFile::open_with(path, options, &AtomicBool::new(false), |_| {}).map_err(Error::Open)?;
    let indexed = start.elapsed();
    let with_filename = args.with_filename.unwrap_or(args.files.len() > 1);
    let prefix = with_filename.then(|| path.display().to_string());
    let encoding = log.encoding();
    if let Some(t) = table.as_deref_mut() {
        t.start_file(&log, path, out)?;
    }

    let cancel = AtomicBool::new(false);
    let mut write_error = None;
    let mut matches = 0;
    let searching = Instant::now();
    let result = search::search(
        &log,
        matcher,
        0..log.line_count(),
        &cancel,
        |progress, lines| {
            matches = progress.matches;
            if args.count || write_error.is_some() {
                return;
            }
            let written = match table.as_deref_mut() {
                Some(t) => t.write_rows(&log, lines, prefix.as_deref(), out),
                None => write_lines(
                    &log,
                    encoding,
                    lines,
                    prefix.as_deref(),
                    args.line_numbers,
                    out,
                ),
            };
            if let Err(e) = written {
                write_error = Some(e);
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    if let Some(e) = write_error {
        return Err(Error::Io(e));
    }
    // Only this function sets `cancel`, after a write error.
    debug_assert!(result.is_ok());
    let searched = searching.elapsed();
    if args.count {
        match &prefix {
            Some(p) => writeln!(out, "{p}:{matches}"),
            None => writeln!(out, "{matches}"),
        }
        .map_err(Error::Io)?;
    }
    if args.time {
        out.flush().map_err(Error::Io)?;
        eprintln!(
            "{}: {} lines, {} bytes, {encoding}: indexed in {:.1} ms, searched in {:.1} ms, {matches} matches",
            path.display(),
            log.line_count(),
            log.byte_len(),
            indexed.as_secs_f64() * 1000.,
            searched.as_secs_f64() * 1000.,
        );
    }
    Ok(matches)
}

/// The table output of `--csv`, `--tsv` and `--format`.
struct Table {
    kind: Delimited,
    bom: bool,
    formula_guard: bool,
    with_filename: bool,
    line_numbers: bool,
    /// The format asked for, else `None`: found per file.
    format: Option<String>,
    columns: Option<Vec<String>>,
    parsers: Vec<Parser>,
    /// The column layouts saved in kloggr, which give the default columns.
    layouts: Vec<Layout>,
    /// The current file's parser, and the index of each printed column.
    current: Option<(usize, Vec<usize>)>,
    /// The end of the last row printed: a later match in the same row (a
    /// stack trace line) isn't printed again.
    printed: usize,
    /// The printed columns' names, from the first file.
    header: Option<Vec<String>>,
}

impl Table {
    fn new(
        args: &Args,
        kind: Delimited,
        (parsers, layouts): (Vec<Parser>, Vec<Layout>),
    ) -> Result<Self, String> {
        if let Some(name) = &args.format
            && !parsers.iter().any(|p| p.name().eq_ignore_ascii_case(name))
        {
            return Err(format!("unknown format {name:?} (see --list-formats)"));
        }
        Ok(Self {
            kind,
            bom: args.bom && kind == Delimited::Csv,
            formula_guard: !args.no_formula_guard,
            with_filename: args.with_filename.unwrap_or(args.files.len() > 1),
            line_numbers: args.line_numbers,
            format: args.format.clone(),
            columns: args.columns.clone(),
            parsers,
            layouts,
            current: None,
            printed: 0,
            header: None,
        })
    }

    /// Picks the format of `log`, and writes the header before the first
    /// file's rows.
    fn start_file(
        &mut self,
        log: &LogFile,
        path: &std::path::Path,
        out: &mut impl Write,
    ) -> Result<(), Error> {
        let index = match &self.format {
            Some(name) => self
                .parsers
                .iter()
                .position(|p| p.name().eq_ignore_ascii_case(name)),
            None => {
                let sample: Vec<Vec<u8>> = format::detect_sample(log.line_count())
                    .filter_map(|n| log.text_line(n).map(|l| decoded(log, &l).into_owned()))
                    .collect();
                format::for_file(&self.parsers, path, sample.iter().map(Vec::as_slice))
                    .and_then(|p| self.parsers.iter().position(|q| std::ptr::eq(p, q)))
            }
        }
        .ok_or_else(|| {
            Error::Format("cannot detect its log format: give --format (see --list-formats)".into())
        })?;
        let parser = &self.parsers[index];
        let picked: Vec<usize> = match &self.columns {
            Some(names) => names
                .iter()
                .map(|n| {
                    parser
                        .columns()
                        .iter()
                        .position(|c| c.name == *n)
                        .ok_or_else(|| {
                            Error::Format(format!("format {:?} has no column {n:?}", parser.name()))
                        })
                })
                .collect::<Result<_, _>>()?,
            // The columns shown in kloggr's table for this format.
            None => {
                let layout = self.layouts.iter().find(|l| l.format == parser.format().id);
                Layout::apply(layout, parser)
                    .into_iter()
                    .filter(|c| !c.1)
                    .map(|c| c.0)
                    .collect()
            }
        };
        let names: Vec<String> = picked
            .iter()
            .map(|&k| parser.columns()[k].name.clone())
            .collect();
        match &self.header {
            Some(h) if *h != names => {
                return Err(Error::Format(format!(
                    "its format {:?} doesn't have the first file's columns: give --format",
                    parser.name()
                )));
            }
            Some(_) => {}
            None => {
                let mut w =
                    RowWriter::new(&mut *out, self.kind, self.bom, false).map_err(Error::Io)?;
                let mut head: Vec<&str> = Vec::new();
                if self.with_filename {
                    head.push("file");
                }
                if self.line_numbers {
                    head.push("line");
                }
                head.extend(names.iter().map(String::as_str));
                w.write_row(head).map_err(Error::Io)?;
                self.header = Some(names);
            }
        }
        self.current = Some((index, picked));
        self.printed = 0;
        Ok(())
    }

    fn write_rows(
        &mut self,
        log: &LogFile,
        lines: &[usize],
        prefix: Option<&str>,
        out: &mut impl Write,
    ) -> io::Result<()> {
        let Some((index, picked)) = &self.current else {
            return Ok(());
        };
        let parser = &self.parsers[*index];
        let mut w = RowWriter::new(out, self.kind, false, self.formula_guard)?;
        let mut scratch = parser.scratch();
        let mut fields = Vec::new();
        let text_of = |k: usize| {
            log.text_line(k)
                .map(|raw| String::from_utf8_lossy(&decoded(log, &raw)).into_owned())
        };
        for &n in lines {
            if n < self.printed {
                continue;
            }
            // The whole row: the line that splits, and its stack trace.
            let record = parser.record_of(n, log.line_count(), |k| {
                text_of(k).is_some_and(|t| parser.is_match(t.as_bytes()))
            });
            self.printed = record.end;
            let n = record.start;
            let Some(first) = text_of(n) else {
                continue;
            };
            let mut text = first;
            let head_len = text.len();
            for k in record.start + 1..record.end {
                text.push('\n');
                text.push_str(&text_of(k).unwrap_or_default());
            }
            let split = parser.fields_with(&text.as_bytes()[..head_len], &mut scratch, &mut fields);
            let number = (n + 1).to_string();
            let joined: String;
            let mut row: Vec<&str> = Vec::new();
            if self.with_filename {
                row.push(prefix.unwrap_or(""));
            }
            if self.line_numbers {
                row.push(&number);
            }
            let first = row.len();
            if split {
                row.extend(
                    picked
                        .iter()
                        .map(|&k| fields[k].clone().map_or("", |r| &text[r])),
                );
                // The continuation lines join the last column.
                if head_len < text.len()
                    && let Some(cell) = row.last_mut()
                {
                    joined = format!("{cell}{}", &text[head_len..]);
                    *cell = &joined;
                }
            } else {
                // A line that doesn't split: whole, in the last column.
                row.extend(picked.iter().map(|_| ""));
                if let Some(last) = row.get_mut(first..).and_then(|r| r.last_mut()) {
                    *last = &text;
                }
            }
            w.write_row(row)?;
        }
        Ok(())
    }
}

/// A line of `log` in UTF-8 (borrowed when the file is UTF-8).
fn decoded<'a>(log: &LogFile, line: &'a [u8]) -> std::borrow::Cow<'a, [u8]> {
    let encoding = log.encoding();
    if encoding == Encoding::UTF_8 {
        std::borrow::Cow::Borrowed(line)
    } else {
        std::borrow::Cow::Owned(encoding.decode(line).into_owned().into_bytes())
    }
}

fn write_lines(
    log: &LogFile,
    encoding: Encoding,
    lines: &[usize],
    prefix: Option<&str>,
    line_numbers: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    for &n in lines {
        let Some(line) = log.text_line(n) else {
            continue;
        };
        if let Some(p) = prefix {
            write!(out, "{p}:")?;
        }
        if line_numbers {
            write!(out, "{}:", n + 1)?;
        }
        // UTF-8 as it is, invalid bytes included (like grep); other
        // encodings converted to UTF-8.
        if encoding == Encoding::UTF_8 {
            out.write_all(&line)?;
        } else {
            out.write_all(encoding.decode(&line).as_bytes())?;
        }
        out.write_all(b"\n")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Parsed, String> {
        Args::parse(args.iter().map(OsString::from))
    }

    fn run(args: &[&str]) -> Args {
        match parse(args) {
            Ok(Parsed::Run(a)) => a,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn pattern_then_files() {
        let a = run(&["error", "a.log", "b.log"]);
        assert_eq!(a.pattern, "error");
        assert_eq!(a.files, [PathBuf::from("a.log"), PathBuf::from("b.log")]);
        assert_eq!(a.with_filename, None);
    }

    #[test]
    fn flags_combined_and_dash_e() {
        let a = run(&["-inv", "-e", "-x-", "a.log"]);
        assert!(a.ignore_case && a.line_numbers && a.invert && !a.fixed);
        assert_eq!(a.pattern, "-x-");
        assert_eq!(run(&["-ie", "foo", "a.log"]).pattern, "foo");
        assert_eq!(run(&["-efoo", "a.log"]).pattern, "foo");
        assert_eq!(run(&["--pattern=a=b", "a.log"]).pattern, "a=b");
        // klogg_grep's form.
        let a = run(&["-e", "foo", "a.log"]);
        assert_eq!((a.pattern.as_str(), a.files.len()), ("foo", 1));
    }

    #[test]
    fn long_options() {
        let a = run(&[
            "--fixed-strings",
            "--boolean",
            "--count",
            "--no-filename",
            "--encoding",
            "utf-16le",
            "--hide-ansi",
            "--time",
            "x",
            "a.log",
        ]);
        assert!(a.fixed && a.boolean && a.count && a.hide_ansi && a.time);
        assert_eq!(a.with_filename, Some(false));
        assert_eq!(a.encoding, Some(Encoding::UTF_16LE));
        assert_eq!(
            run(&["--encoding=latin1", "x", "a"]).encoding,
            Encoding::for_label("latin1")
        );
    }

    #[test]
    fn double_dash_ends_options() {
        let a = run(&["--", "-v", "-n.log"]);
        assert_eq!(a.pattern, "-v");
        assert!(!a.invert);
        assert_eq!(a.files, [PathBuf::from("-n.log")]);
    }

    #[test]
    fn errors_help_and_version() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["foo"]).is_err(), "no file");
        assert!(parse(&["-e"]).is_err());
        assert!(parse(&["-q", "x", "a"]).is_err());
        assert!(parse(&["--nope", "x", "a"]).is_err());
        assert!(parse(&["--encoding", "klingon", "x", "a"]).is_err());
        assert_eq!(parse(&["--help"]), Ok(Parsed::Help));
        assert_eq!(parse(&["-V"]), Ok(Parsed::Version));
    }

    #[test]
    fn pattern_options() {
        let line = |a: &Args, text: &str| {
            Matcher::new(&a.pattern())
                .unwrap()
                .is_match(text.as_bytes())
        };
        let a = run(&["a.c", "f"]);
        assert!(line(&a, "abc") && !line(&a, "ABC"));
        let a = run(&["-Fi", "a.c", "f"]);
        assert!(line(&a, "A.C") && !line(&a, "abc"));
        let a = run(&["-v", "abc", "f"]);
        assert!(!line(&a, "abc") && line(&a, "xyz"));
        let a = run(&["-b", "\"a\" and not \"b\"", "f"]);
        assert!(line(&a, "a") && !line(&a, "ab"));
    }

    #[test]
    fn greps_a_utf16_file() {
        let dir = std::env::temp_dir().join(format!("kloggr-grep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("u16.log");
        let text = "one ok\ntwo error\nthree ok\nfour error été\n";
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(&path, bytes).unwrap();

        let args = run(&["-n", "error", path.to_str().unwrap()]);
        let matcher = Matcher::new(&args.pattern()).unwrap();
        let mut out = Vec::new();
        assert_eq!(grep(&args, &matcher, &path, None, &mut out).unwrap(), 2);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "2:two error\n4:four error été\n"
        );

        let args = run(&["-cH", "ok", path.to_str().unwrap()]);
        let mut out = Vec::new();
        grep(
            &args,
            &Matcher::new(&args.pattern()).unwrap(),
            &path,
            None,
            &mut out,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("{}:2\n", path.display())
        );

        let missing = dir.join("missing.log");
        assert!(matches!(
            grep(&args, &matcher, &missing, None, &mut Vec::new()),
            Err(Error::Open(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn table_of(args: &Args, path: &PathBuf) -> Result<String, Error> {
        let matcher = Matcher::new(&args.pattern()).unwrap();
        let mut table =
            Table::new(args, args.table.unwrap(), (builtin_parsers(), Vec::new())).unwrap();
        let mut out = Vec::new();
        grep(args, &matcher, path, Some(&mut table), &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }

    fn builtin_parsers() -> Vec<Parser> {
        format::builtin()
            .into_iter()
            .map(|f| Parser::new(f).unwrap())
            .collect()
    }

    #[test]
    fn table_options() {
        let a = run(&["--csv", "x", "a.log"]);
        assert_eq!((a.table, a.format.as_deref()), (Some(Delimited::Csv), None));
        let a = run(&["--format", "auto", "x", "a.log"]);
        assert_eq!((a.table, a.format.as_deref()), (Some(Delimited::Tsv), None));
        let a = run(&[
            "--format=Android logcat",
            "--columns",
            "time, tag,message",
            "--bom",
            "--no-formula-guard",
            "x",
            "a",
        ]);
        assert_eq!(a.format.as_deref(), Some("Android logcat"));
        assert_eq!(
            a.columns.as_deref(),
            Some(&["time".to_owned(), "tag".into(), "message".into()][..])
        );
        assert!(a.bom && a.no_formula_guard);
        assert_eq!(parse(&["--list-formats"]), Ok(Parsed::ListFormats));
        let mut text = Vec::new();
        list_formats(&builtin_parsers(), &mut text).unwrap();
        let text = String::from_utf8(text).unwrap();
        assert!(
            text.contains("logback / log4j: time, (thread), level, logger, message"),
            "{text}"
        );
    }

    #[test]
    fn greps_into_columns() {
        let dir = std::env::temp_dir().join(format!("kloggr-grep-table-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.log");
        std::fs::write(
            &path,
            "2027-01-02 10:00:01.120 [main] INFO  c.e.App - started, ok\n\
             2027-01-02 10:00:02.007 [exec-5] ERROR c.e.Api - Order \"91\" failed\n\
             java.lang.IllegalStateException: failed here\n\
             2027-01-02 10:00:03.000 [exec-6] WARN  c.e.Api - =cmd failed\n",
        )
        .unwrap();
        let p = path.to_str().unwrap();

        let csv = table_of(&run(&["--csv", "-n", "failed|ok", p]), &path).unwrap();
        assert_eq!(
            csv,
            "line,time,level,logger,message\r\n\
             1,2027-01-02 10:00:01.120,INFO,c.e.App,\"started, ok\"\r\n\
             2,2027-01-02 10:00:02.007,ERROR,c.e.Api,\"Order \"\"91\"\" failed\n\
             java.lang.IllegalStateException: failed here\"\r\n\
             4,2027-01-02 10:00:03.000,WARN,c.e.Api,'=cmd failed\r\n"
        );

        let tsv = table_of(&run(&["--columns", "level,thread", "failed", p]), &path).unwrap();
        assert_eq!(
            tsv,
            "level\tthread\nERROR\texec-5\\njava.lang.IllegalStateException: failed here\nWARN\texec-6\n"
        );
        // A match in a stack trace prints its row, once.
        let trace = table_of(&run(&["--tsv", "-n", "Order|IllegalState", p]), &path).unwrap();
        assert_eq!(
            trace,
            "line\ttime\tlevel\tlogger\tmessage\n\
             2\t2027-01-02 10:00:02.007\tERROR\tc.e.Api\tOrder \"91\" failed\\n\
             java.lang.IllegalStateException: failed here\n"
        );

        let bom = table_of(
            &run(&["--csv", "--bom", "--no-formula-guard", "cmd", p]),
            &path,
        )
        .unwrap();
        assert!(
            bom.starts_with('\u{feff}') && bom.contains(",=cmd failed"),
            "{bom}"
        );

        // The default columns follow the layout saved in kloggr.
        let layout = Layout {
            format: "builtin:logback-log4j".into(),
            columns: vec![
                format::LayoutColumn {
                    name: "thread".into(),
                    ..Default::default()
                },
                format::LayoutColumn {
                    name: "logger".into(),
                    hidden: true,
                    ..Default::default()
                },
            ],
        };
        let args = run(&["--tsv", "started", p]);
        let matcher = Matcher::new(&args.pattern()).unwrap();
        let mut table =
            Table::new(&args, Delimited::Tsv, (builtin_parsers(), vec![layout])).unwrap();
        let mut out = Vec::new();
        grep(&args, &matcher, &path, Some(&mut table), &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "thread\ttime\tlevel\tmessage\nmain\t2027-01-02 10:00:01.120\tINFO\tstarted, ok\n"
        );

        let err = table_of(&run(&["--columns", "nope", "x", p]), &path).unwrap_err();
        assert!(matches!(err, Error::Format(_)), "{err}");
        let text = dir.join("notes.txt");
        std::fs::write(&text, "hello\nworld\n").unwrap();
        let err = table_of(&run(&["--csv", "o", text.to_str().unwrap()]), &text).unwrap_err();
        assert!(err.to_string().contains("--format"), "{err}");
        assert!(
            Table::new(
                &run(&["--format", "klingon", "x", p]),
                Delimited::Tsv,
                (builtin_parsers(), Vec::new())
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
