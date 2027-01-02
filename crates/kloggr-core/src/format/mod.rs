//! Log formats: how a line splits into columns (#53, table mode).
//!
//! A [`Format`] is what is saved (`formats.toml`, and the built-in presets
//! in `src/format/builtin/`): a name, file patterns, a splitter (a regular
//! expression with named groups, a separator, or runs of spaces), the
//! columns' types, and where lines that don't split go. A [`Parser`] is a
//! format made ready to split lines: [`Parser::fields`] gives each column's
//! byte range in a line. Lines are split on demand; nothing here keeps
//! state per line.
//!
//! [`detect`] picks the format of a file from a sample of its lines, and
//! [`Formats`] holds the user's formats next to the built-in ones.
//!
//! klogg has no log formats or table mode (klogg#510).

pub mod delimited;
pub mod export;
pub mod filter;
pub mod rows;
pub mod table;
pub mod time;

use std::ops::Range;
use std::path::Path;

use regex::bytes::{CaptureLocations, Regex};
use serde::{Deserialize, Serialize};

use crate::settings::{self, SettingsError};
use time::{TimeKey, TimeLayout};

/// A column's type: how it sorts and filters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Text,
    /// The column's leading number (`1204`, `-3.5`, `12ms`).
    Number,
    /// A time: read by [`time::parse_auto`], or by the column's `layout`.
    Time,
}

/// Where the lines that don't split go (stack traces, wrapped messages).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Continuation {
    /// They belong to the row of the last line that split.
    #[default]
    RowAbove,
    /// Each is a row of its own, its text in the last column.
    OwnRow,
}

/// A column as saved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnSpec {
    /// For a regular expression, the name of its group.
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub kind: Kind,
    /// The layout of a time column (`yyyy-MM-dd HH:mm:ss.SSS`, `epoch-ms`);
    /// none: the usual layouts are recognized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// Not shown by default.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// A log format as saved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    /// Kept when the format is renamed, so files and layouts still find it.
    /// The built-in formats' ids start with `builtin:`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    /// Glob patterns on a file's full path, as highlighter sets have
    /// (`**/logcat*`): the format is used for matching files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_patterns: Vec<String>,
    /// A regular expression whose named groups are the columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// Columns separated by this text (`|`, `;`, a tab). Quotes aren't
    /// special: a separator inside quotes still splits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
    /// Columns separated by runs of spaces and tabs.
    #[serde(default, skip_serializing_if = "is_default")]
    pub whitespace: bool,
    /// With a separator or spaces: at most this many columns, the last one
    /// keeping the rest of the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_columns: Option<usize>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub continuation: Continuation,
    /// The columns' types and names. With a regular expression, the
    /// groups not listed are text columns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<ColumnSpec>,
}

impl Format {
    /// Whether this is one of kloggr's formats: read-only, but it can be
    /// duplicated.
    pub fn is_builtin(&self) -> bool {
        self.id.starts_with(BUILTIN_ID)
    }

    /// A copy to edit: a new id, and a name not among `taken` ("logback /
    /// log4j (copy)", then "(copy 2)", …).
    pub fn duplicate(&self, taken: &[&str]) -> Format {
        let base = format!("{} (copy)", self.name);
        let mut name = base.clone();
        let mut n = 2;
        while taken.contains(&name.as_str()) {
            name = format!("{} (copy {n})", self.name);
            n += 1;
        }
        Format {
            id: crate::highlight::new_id(),
            name,
            ..self.clone()
        }
    }

    /// Whether `path` matches one of the format's file patterns.
    pub fn applies_to(&self, path: &Path) -> bool {
        let text = path.to_string_lossy();
        let text = if cfg!(windows) {
            text.replace('\\', "/")
        } else {
            text.into_owned()
        };
        self.file_patterns
            .iter()
            .any(|p| crate::highlight::glob_matches(p, &text))
    }
}

/// The most columns a format may have: log formats have 5 to 12 fields,
/// and a table is unreadable long before this.
pub const MAX_COLUMNS: usize = 64;

/// A format that can't be used.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FormatError {
    #[error("format {0:?}: give one of a pattern, a separator or whitespace")]
    NoSplitter(String),
    #[error("format {0:?}: give only one of a pattern, a separator or whitespace")]
    TwoSplitters(String),
    #[error("format {name:?}: {message}")]
    Pattern { name: String, message: String },
    #[error("format {0:?}: its pattern has no named groups")]
    NoGroups(String),
    #[error("format {0:?}: the separator is empty")]
    EmptySeparator(String),
    #[error("format {0:?}: give max_columns or the columns")]
    NoColumns(String),
    #[error("format {name:?}: it has {count} columns; a format has at most {MAX_COLUMNS}")]
    TooManyColumns { name: String, count: usize },
    #[error("format {name:?}: {source}")]
    Layout {
        name: String,
        source: time::LayoutError,
    },
}

/// A column of a [`Parser`].
#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    pub hidden: bool,
    layout: Option<TimeLayout>,
}

impl Column {
    /// A time column's value as a sort key.
    pub fn time_key(&self, text: &[u8]) -> Option<TimeKey> {
        match &self.layout {
            Some(l) => l.parse(text),
            None => time::parse_auto(text),
        }
    }

    /// A number column's value.
    pub fn number(&self, text: &[u8]) -> Option<f64> {
        time::parse_number(text)
    }
}

#[derive(Clone, Debug)]
enum Split {
    /// The capture group of each column.
    Regex {
        re: Regex,
        groups: Vec<usize>,
    },
    Separator(Vec<u8>),
    Whitespace,
}

/// Each column's byte range in a line; `None` for a group that didn't take
/// part in the match.
///
/// The line is **decoded UTF-8 text** ([`crate::file::LogFile::line_text`]:
/// UTF-16 and Latin-1 files are decoded first), and the ranges are offsets
/// into that text, not into the file's bytes.
pub type Fields = Vec<Option<Range<usize>>>;

/// The most of a line a regular expression reads (64 KiB): the fields of
/// a log line are at its start, and a 50 MB line would take seconds.
pub const MATCH_LIMIT: usize = 64 * 1024;

/// Where a regular expression stops reading `line`: [`MATCH_LIMIT`], moved
/// back to the start of a UTF-8 character so the text stays valid.
fn match_end(line: &[u8]) -> usize {
    if line.len() <= MATCH_LIMIT {
        return line.len();
    }
    let mut end = MATCH_LIMIT;
    while end > 0 && line[end] & 0xC0 == 0x80 {
        end -= 1;
    }
    end
}

/// The most lines looked at, each way, for a row's continuation lines
/// ([`Parser::record_of`]).
pub const RECORD_LIMIT: usize = 1000;

/// A format ready to split lines.
#[derive(Clone, Debug)]
pub struct Parser {
    format: Format,
    split: Split,
    columns: Vec<Column>,
}

/// Reusable state for [`Parser::fields_with`], to split many lines without
/// allocating.
pub struct Scratch(Option<CaptureLocations>);

impl Parser {
    pub fn new(format: Format) -> Result<Self, FormatError> {
        let name = format.name.clone();
        let splitters = usize::from(format.pattern.is_some())
            + usize::from(format.separator.is_some())
            + usize::from(format.whitespace);
        match splitters {
            0 => return Err(FormatError::NoSplitter(name)),
            1 => {}
            _ => return Err(FormatError::TwoSplitters(name)),
        }
        let spec = |n: &str| {
            format
                .columns
                .iter()
                .find(|c| c.name == n)
                .cloned()
                .unwrap_or_else(|| ColumnSpec {
                    name: n.to_owned(),
                    ..ColumnSpec::default()
                })
        };
        let (split, specs) = if let Some(p) = &format.pattern {
            let re = Regex::new(p).map_err(|e| FormatError::Pattern {
                name: name.clone(),
                message: e.to_string(),
            })?;
            let (groups, specs): (Vec<usize>, Vec<ColumnSpec>) = re
                .capture_names()
                .enumerate()
                .filter_map(|(g, n)| n.map(|n| (g, n)))
                .map(|(g, n)| (g, spec(n)))
                .unzip();
            if groups.len() > MAX_COLUMNS {
                return Err(FormatError::TooManyColumns {
                    name,
                    count: groups.len(),
                });
            }
            if groups.is_empty() {
                return Err(FormatError::NoGroups(name));
            }
            (Split::Regex { re, groups }, specs)
        } else {
            let count = format.max_columns.unwrap_or(0).max(format.columns.len());
            if count > MAX_COLUMNS {
                return Err(FormatError::TooManyColumns { name, count });
            }
            if count == 0 {
                return Err(FormatError::NoColumns(name));
            }
            let specs = (0..count)
                .map(|k| {
                    format
                        .columns
                        .get(k)
                        .cloned()
                        .unwrap_or_else(|| ColumnSpec {
                            name: format!("column {}", k + 1),
                            ..ColumnSpec::default()
                        })
                })
                .collect();
            match &format.separator {
                Some(s) if s.is_empty() => return Err(FormatError::EmptySeparator(name)),
                Some(s) => (Split::Separator(s.as_bytes().to_vec()), specs),
                None => (Split::Whitespace, specs),
            }
        };
        let columns = specs
            .into_iter()
            .map(|s| {
                let layout = match (&s.layout, s.kind) {
                    (Some(l), Kind::Time) => {
                        Some(TimeLayout::new(l).map_err(|source| FormatError::Layout {
                            name: name.clone(),
                            source,
                        })?)
                    }
                    _ => None,
                };
                Ok(Column {
                    name: s.name,
                    kind: s.kind,
                    hidden: s.hidden,
                    layout,
                })
            })
            .collect::<Result<_, FormatError>>()?;
        Ok(Self {
            format,
            split,
            columns,
        })
    }

    pub fn format(&self) -> &Format {
        &self.format
    }

    pub fn name(&self) -> &str {
        &self.format.name
    }

    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// Whether lines are split by a regular expression, which some lines
    /// may not match (separators and spaces split every line).
    pub fn is_regex(&self) -> bool {
        matches!(self.split, Split::Regex { .. })
    }

    pub fn scratch(&self) -> Scratch {
        Scratch(match &self.split {
            Split::Regex { re, .. } => Some(re.capture_locations()),
            _ => None,
        })
    }

    /// Splits `line` (decoded UTF-8, see [`Fields`]): each column's byte
    /// range, or `None` when the line doesn't match the format's regular
    /// expression.
    pub fn fields(&self, line: &[u8]) -> Option<Fields> {
        let mut out = Vec::new();
        self.fields_with(line, &mut self.scratch(), &mut out)
            .then_some(out)
    }

    /// [`fields`](Self::fields) into `out`, reusing `scratch` (from
    /// [`scratch`](Self::scratch)). Returns whether the line split.
    ///
    /// The input is decoded UTF-8 and the ranges are offsets into it (see
    /// [`Fields`]). A regular expression reads at most the first
    /// [`MATCH_LIMIT`] bytes of a longer line, so that a huge line costs no
    /// more than that; a column ending there runs to the end of the line.
    pub fn fields_with(&self, line: &[u8], scratch: &mut Scratch, out: &mut Fields) -> bool {
        out.clear();
        match &self.split {
            Split::Regex { re, groups } => {
                let locs = scratch.0.get_or_insert_with(|| re.capture_locations());
                let head = &line[..match_end(line)];
                if re.captures_read(locs, head).is_none() {
                    return false;
                }
                out.extend(groups.iter().map(|&g| {
                    locs.get(g).map(|(s, e)| {
                        if e == head.len() && head.len() < line.len() {
                            s..line.len()
                        } else {
                            s..e
                        }
                    })
                }));
            }
            Split::Separator(sep) => {
                let n = self.columns.len();
                let mut start = 0;
                for pos in memchr::memmem::find_iter(line, sep) {
                    if out.len() + 1 == n {
                        break;
                    }
                    if pos < start {
                        continue;
                    }
                    out.push(Some(start..pos));
                    start = pos + sep.len();
                }
                out.push(Some(start..line.len()));
                out.resize(n, None);
            }
            Split::Whitespace => {
                let n = self.columns.len();
                let blank = |c: &u8| *c == b' ' || *c == b'\t';
                let mut i = 0;
                while i < line.len() && out.len() < n {
                    while i < line.len() && blank(&line[i]) {
                        i += 1;
                    }
                    if i == line.len() {
                        break;
                    }
                    let start = i;
                    if out.len() + 1 == n {
                        let mut end = line.len();
                        while end > start && blank(&line[end - 1]) {
                            end -= 1;
                        }
                        out.push(Some(start..end));
                        break;
                    }
                    while i < line.len() && !blank(&line[i]) {
                        i += 1;
                    }
                    out.push(Some(start..i));
                }
                out.resize(n, None);
            }
        }
        true
    }

    /// Whether lines that don't split belong to the row above them (a
    /// regular expression's format with [`Continuation::RowAbove`]).
    pub fn joins_continuations(&self) -> bool {
        self.is_regex() && self.format.continuation == Continuation::RowAbove
    }

    /// The lines of the row that line `n` (of `count`) is in: the line that
    /// splits and the lines after it that don't (a stack trace), each way
    /// at most [`RECORD_LIMIT`] lines. `splits(k)` says whether line `k`
    /// splits ([`is_match`](Self::is_match) of its decoded text). A line
    /// with no row above it, or any line when continuations are rows of
    /// their own, is a row alone.
    pub fn record_of(
        &self,
        n: usize,
        count: usize,
        mut splits: impl FnMut(usize) -> bool,
    ) -> Range<usize> {
        if !self.joins_continuations() || n >= count {
            return n..n + 1;
        }
        let mut start = n;
        while !splits(start) {
            if start == 0 || n - start >= RECORD_LIMIT {
                return n..n + 1;
            }
            start -= 1;
        }
        let mut end = start + 1;
        while end < count && end - start <= RECORD_LIMIT && !splits(end) {
            end += 1;
        }
        start..end
    }

    /// Whether `line` splits (for a regular expression: matches it, within
    /// [`MATCH_LIMIT`]).
    pub fn is_match(&self, line: &[u8]) -> bool {
        match &self.split {
            Split::Regex { re, .. } => re.is_match(&line[..match_end(line)]),
            _ => true,
        }
    }
}

/// The share of the sample's lines a format must match to be detected.
pub const DETECT_SHARE: f64 = 0.5;
/// With its first line matching, a format needs only this share: logs with
/// many stack trace lines still have their format detected.
pub const DETECT_SHARE_FIRST: f64 = 0.2;
/// The lines to take from a file's start (and from its middle) to detect
/// its format.
pub const DETECT_LINES: usize = 200;

/// Picks the format of a sample of a file's lines (its first
/// [`DETECT_LINES`], and as many from its middle): the format with a
/// regular expression matching the most of the non-empty lines, if it
/// matches at least [`DETECT_SHARE`] of them, or [`DETECT_SHARE_FIRST`]
/// and the first one. On a tie, the first of `parsers` wins, so specific
/// formats go before general ones.
pub fn detect<'p, 'l>(
    parsers: &'p [Parser],
    lines: impl IntoIterator<Item = &'l [u8]>,
) -> Option<&'p Parser> {
    let lines: Vec<&[u8]> = lines
        .into_iter()
        .filter(|l| !l.trim_ascii().is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    let total = lines.len() as f64;
    let mut best: Option<(&Parser, usize)> = None;
    for p in parsers.iter().filter(|p| p.is_regex()) {
        let hits = lines.iter().filter(|l| p.is_match(l)).count();
        let share = hits as f64 / total;
        let ok = share >= DETECT_SHARE || (share >= DETECT_SHARE_FIRST && p.is_match(lines[0]));
        if ok && best.is_none_or(|(_, b)| hits > b) {
            best = Some((p, hits));
        }
    }
    best.map(|(p, _)| p)
}

/// The sample [`detect`] looks at: the first [`DETECT_LINES`] lines of a
/// file of `line_count` lines, and as many from its middle.
pub fn detect_sample(line_count: usize) -> impl Iterator<Item = usize> {
    let head = 0..line_count.min(DETECT_LINES);
    let mid_start = (line_count / 2).max(head.end);
    let mid = mid_start..line_count.min(mid_start + DETECT_LINES);
    head.chain(mid)
}

/// The files of `builtin/`, one format each, specific ones first.
const BUILTIN: &[&str] = &[
    include_str!("builtin/logback-log4j.toml"),
    include_str!("builtin/python-logging.toml"),
    include_str!("builtin/python-logging-basic.toml"),
    include_str!("builtin/logcat.toml"),
    include_str!("builtin/access-log.toml"),
    include_str!("builtin/syslog-journalctl.toml"),
    include_str!("builtin/iso-8601.toml"),
];

/// The formats that ship with kloggr.
pub fn builtin() -> Vec<Format> {
    BUILTIN
        .iter()
        .map(|t| toml::from_str(t).expect("built-in format"))
        .collect()
}

pub const FORMATS_FILE: &str = "formats.toml";
/// The start of the built-in formats' ids.
pub const BUILTIN_ID: &str = "builtin:";

/// How a format's columns are shown, when changed from the format's
/// defaults (#53): their order, which are hidden, and their widths. Kept
/// per format, so every file of a format looks alike; Reset removes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    /// The format's [`id`](Format::id).
    pub format: String,
    /// The columns in the order shown. Columns of the format not listed
    /// (added since) follow, with the format's defaults.
    #[serde(default)]
    pub columns: Vec<LayoutColumn>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutColumn {
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    /// In characters; none: fitted to the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u16>,
}

impl Layout {
    /// The columns of `parser` in this layout's order: each column's index
    /// in [`Parser::columns`], whether it is hidden, and its width. With
    /// no layout, the format's order and defaults.
    pub fn apply(layout: Option<&Layout>, parser: &Parser) -> Vec<(usize, bool, Option<u16>)> {
        let cols = parser.columns();
        let mut out: Vec<(usize, bool, Option<u16>)> = Vec::new();
        if let Some(l) = layout {
            for c in &l.columns {
                if let Some(k) = cols.iter().position(|x| x.name == c.name)
                    && !out.iter().any(|o| o.0 == k)
                {
                    out.push((k, c.hidden, c.width));
                }
            }
        }
        for (k, c) in cols.iter().enumerate() {
            if !out.iter().any(|o| o.0 == k) {
                out.push((k, c.hidden, None));
            }
        }
        // At least one column stays shown.
        if out.iter().all(|o| o.1)
            && let Some(first) = out.first_mut()
        {
            first.1 = false;
        }
        out
    }
}

/// The newest `formats.toml` layout written.
pub const FORMATS_VERSION: u32 = 1;

/// The user's formats and column layouts (`formats.toml`). The built-in
/// formats aren't saved: they are read-only, and a user format with a
/// built-in id is dropped on load. Keys this kloggr doesn't know (from a
/// newer one) are dropped when the file is saved again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Formats {
    #[serde(default = "formats_version")]
    pub version: u32,
    #[serde(default, rename = "format", skip_serializing_if = "Vec::is_empty")]
    pub formats: Vec<Format>,
    #[serde(default, rename = "layout", skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<Layout>,
}

fn formats_version() -> u32 {
    FORMATS_VERSION
}

impl Default for Formats {
    fn default() -> Self {
        Self {
            version: FORMATS_VERSION,
            formats: Vec::new(),
            layouts: Vec::new(),
        }
    }
}

impl Formats {
    /// Loads `formats.toml` from `dir`. A file that doesn't read whole (a
    /// bad value, a newer kloggr's) keeps the formats and layouts that do
    /// read, and is copied to `formats.toml.bad-<time>` first, with a
    /// warning, so that the next save doesn't lose the rest.
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FORMATS_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!("cannot read {}: {e}", path.display());
                }
                return Self::default();
            }
        };
        let (mut f, problems) = Self::parse_tolerant(&text);
        if !problems.is_empty() {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let backup = dir.join(format!("{FORMATS_FILE}.bad-{secs}"));
            match std::fs::copy(&path, &backup) {
                Ok(_) => tracing::warn!(
                    "{}: {}; kept what reads, the file is copied to {}",
                    path.display(),
                    problems.join("; "),
                    backup.display()
                ),
                Err(e) => tracing::warn!(
                    "{}: {}; cannot copy it to {}: {e}",
                    path.display(),
                    problems.join("; "),
                    backup.display()
                ),
            }
        }
        f.sanitize();
        f
    }

    /// The formats and layouts of `text` that read, and what didn't.
    fn parse_tolerant(text: &str) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        match toml::from_str::<Self>(text) {
            Ok(f) if f.version <= FORMATS_VERSION => return (f, problems),
            Ok(f) => problems.push(format!("made by a newer kloggr (version {})", f.version)),
            Err(e) => problems.push(e.message().to_owned()),
        }
        let table: toml::Table = match toml::from_str(text) {
            Ok(t) => t,
            Err(_) => return (Self::default(), problems),
        };
        let mut out = Self::default();
        let entries = |key: &str| -> Vec<toml::Value> {
            match table.get(key) {
                Some(toml::Value::Array(a)) => a.clone(),
                _ => Vec::new(),
            }
        };
        for (i, v) in entries("format").into_iter().enumerate() {
            match v.try_into::<Format>() {
                Ok(f) => out.formats.push(f),
                Err(e) => problems.push(format!("format {}: {}", i + 1, e.message())),
            }
        }
        for (i, v) in entries("layout").into_iter().enumerate() {
            match v.try_into::<Layout>() {
                Ok(l) => out.layouts.push(l),
                Err(e) => problems.push(format!("layout {}: {}", i + 1, e.message())),
            }
        }
        (out, problems)
    }

    pub fn save(&self, dir: &Path) -> Result<(), SettingsError> {
        settings::save_toml(self, dir, FORMATS_FILE)
    }

    /// Whether this kloggr reads formats of this version.
    pub fn known_version(&self) -> bool {
        self.version <= FORMATS_VERSION
    }

    /// Drops user formats posing as built-in ones, gives formats without
    /// an id one, and renames formats whose name is taken (by a built-in
    /// format or an earlier one) with " (2)", " (3)", …; keeps one layout
    /// per format. Done on load, and on formats from a settings bundle.
    pub fn sanitize(&mut self) {
        self.version = FORMATS_VERSION;
        self.formats.retain(|f| !f.is_builtin());
        let mut taken: Vec<String> = builtin().into_iter().map(|b| b.name).collect();
        let mut ids: Vec<String> = Vec::new();
        for f in &mut self.formats {
            if f.id.is_empty() || ids.contains(&f.id) {
                f.id = crate::highlight::new_id();
            }
            ids.push(f.id.clone());
            f.name = unique_name(&f.name, &taken);
            taken.push(f.name.clone());
        }
        // One layout per format (the last), and none for a format that is
        // gone.
        let builtin_ids: Vec<String> = builtin().into_iter().map(|b| b.id).collect();
        let mut seen = std::collections::HashSet::new();
        let mut layouts = std::mem::take(&mut self.layouts);
        layouts.reverse();
        layouts.retain(|l| {
            (ids.contains(&l.format) || builtin_ids.contains(&l.format))
                && seen.insert(l.format.clone())
        });
        layouts.reverse();
        self.layouts = layouts;
        // A regular expression's settings for a group it doesn't have.
        for f in &self.formats {
            if let Some(p) = &f.pattern
                && let Ok(re) = Regex::new(p)
            {
                for c in &f.columns {
                    if !re.capture_names().flatten().any(|n| n == c.name) {
                        tracing::warn!(
                            "format {:?}: column {:?} names no group of its pattern",
                            f.name,
                            c.name
                        );
                    }
                }
            }
        }
    }

    /// The user's formats, then the built-in ones: user formats are tried
    /// first, so a duplicate of a built-in format with its file patterns
    /// wins over the original.
    pub fn all(&self) -> Vec<Format> {
        let mut all = self.formats.clone();
        all.extend(builtin());
        all
    }

    /// Every format's name, built-in ones included.
    pub fn names(&self) -> Vec<String> {
        self.all().into_iter().map(|f| f.name).collect()
    }

    /// The format with this id, built-in or not.
    pub fn by_id(&self, id: &str) -> Option<Format> {
        self.all().into_iter().find(|f| f.id == id)
    }

    /// Adds a user format (a new one, a duplicate, an import), with an id
    /// and a free name. Returns its id.
    pub fn add(&mut self, mut format: Format) -> String {
        if format.id.is_empty() || format.is_builtin() || self.by_id(&format.id).is_some() {
            format.id = crate::highlight::new_id();
        }
        let names = self.names();
        format.name = unique_name(&format.name, &names);
        let id = format.id.clone();
        self.formats.push(format);
        id
    }

    /// Replaces the user format with `format`'s id. Built-in formats can't
    /// be changed: `false`.
    pub fn update(&mut self, format: Format) -> bool {
        let others: Vec<String> = self
            .all()
            .into_iter()
            .filter(|f| f.id != format.id)
            .map(|f| f.name)
            .collect();
        match self.formats.iter_mut().find(|f| f.id == format.id) {
            Some(f) => {
                *f = Format {
                    name: unique_name(&format.name, &others),
                    ..format
                };
                true
            }
            None => false,
        }
    }

    /// Adds `other`'s formats that aren't here (by id, or the same format
    /// under the same name), with their layouts; this side's layouts of the
    /// formats both have stay. Returns the count of formats added.
    pub fn merge(&mut self, other: &Formats) -> usize {
        let mut added = 0;
        for f in &other.formats {
            let known = self.formats.iter().any(|g| {
                g.id == f.id
                    || (g.name == f.name
                        && Format {
                            id: String::new(),
                            ..g.clone()
                        } == Format {
                            id: String::new(),
                            ..f.clone()
                        })
            });
            if known || f.is_builtin() {
                continue;
            }
            let id = self.add(f.clone());
            if let Some(l) = other.layout(&f.id) {
                self.set_layout(Layout {
                    format: id,
                    ..l.clone()
                });
            }
            added += 1;
        }
        for l in &other.layouts {
            if l.format.starts_with(BUILTIN_ID) && self.layout(&l.format).is_none() {
                self.set_layout(l.clone());
            }
        }
        added
    }

    /// Deletes a user format and its layout.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.formats.len();
        self.formats.retain(|f| f.id != id);
        self.layouts.retain(|l| l.format != id);
        self.formats.len() != before
    }

    /// The column layout of the format with this id, if changed.
    pub fn layout(&self, id: &str) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.format == id)
    }

    /// Keeps `layout` for its format (built-in formats too).
    pub fn set_layout(&mut self, layout: Layout) {
        self.layouts.retain(|l| l.format != layout.format);
        self.layouts.push(layout);
    }

    /// Reset: the format's columns as it defines them.
    pub fn reset_layout(&mut self, id: &str) {
        self.layouts.retain(|l| l.format != id);
    }

    /// [`all`](Self::all), made ready. A format that can't be used is
    /// skipped and its error returned beside the others.
    pub fn parsers(&self) -> (Vec<Parser>, Vec<FormatError>) {
        let mut ok = Vec::new();
        let mut errors = Vec::new();
        for f in self.all() {
            match Parser::new(f) {
                Ok(p) => ok.push(p),
                Err(e) => errors.push(e),
            }
        }
        (ok, errors)
    }
}

/// `name`, or `name (2)`, `name (3)`, … when `taken` has it.
fn unique_name(name: &str, taken: &[String]) -> String {
    let name = if name.trim().is_empty() {
        "Format"
    } else {
        name.trim()
    };
    if !taken.iter().any(|t| t == name) {
        return name.to_owned();
    }
    (2..)
        .map(|n| format!("{name} ({n})"))
        .find(|c| !taken.contains(c))
        .expect("a free name")
}

/// The text of `formats` to share (Export): TOML with a `[[format]]` table
/// each, without their ids.
pub fn export_text(formats: &[Format]) -> String {
    let shared = Formats {
        version: FORMATS_VERSION,
        formats: formats
            .iter()
            .map(|f| Format {
                id: String::new(),
                ..f.clone()
            })
            .collect(),
        layouts: Vec::new(),
    };
    toml::to_string_pretty(&shared).expect("formats as TOML")
}

/// Why [`import_text`] found no formats.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("not a formats file: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("made by a newer kloggr (formats version {0})")]
    NewerVersion(u32),
}

/// The formats in `text` (from [`export_text`], or a `formats.toml`), each
/// to be added with [`Formats::add`]. Text from a newer kloggr is refused.
pub fn import_text(text: &str) -> Result<Vec<Format>, ImportError> {
    let f: Formats = toml::from_str(text)?;
    if f.version > FORMATS_VERSION {
        return Err(ImportError::NewerVersion(f.version));
    }
    Ok(f.formats)
}

/// The format for the file at `path` with the given sample lines: the first
/// format whose file patterns match the path, else the detected one.
pub fn for_file<'p, 'l>(
    parsers: &'p [Parser],
    path: &Path,
    sample: impl IntoIterator<Item = &'l [u8]>,
) -> Option<&'p Parser> {
    parsers
        .iter()
        .find(|p| p.format().applies_to(path))
        .or_else(|| detect(parsers, sample))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builtin_parsers() -> Vec<Parser> {
        builtin()
            .into_iter()
            .map(|f| Parser::new(f).unwrap())
            .collect()
    }

    fn parser(name: &str) -> Parser {
        builtin_parsers()
            .into_iter()
            .find(|p| p.name() == name)
            .unwrap_or_else(|| panic!("no built-in format {name}"))
    }

    /// The named columns' text in `line`.
    fn split<'a>(p: &Parser, line: &'a str) -> Vec<(String, &'a str)> {
        let f = p
            .fields(line.as_bytes())
            .unwrap_or_else(|| panic!("{} doesn't split {line:?}", p.name()));
        p.columns()
            .iter()
            .zip(f)
            .map(|(c, r)| (c.name.clone(), r.map_or("", |r| &line[r])))
            .collect()
    }

    fn get<'a>(cols: &[(String, &'a str)], name: &str) -> &'a str {
        cols.iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| *v)
            .unwrap()
    }

    /// One real line for each built-in format, and the columns it gives.
    #[test]
    fn builtin_formats_split_their_sample_lines() {
        type Case<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);
        let cases: &[Case] = &[
            (
                "logback / log4j",
                "2026-12-31 10:00:01.120 [http-nio-8080-exec-3] INFO  c.e.api.OrderController - GET /orders/88 200 12ms",
                &[
                    ("time", "2026-12-31 10:00:01.120"),
                    ("thread", "http-nio-8080-exec-3"),
                    ("level", "INFO"),
                    ("logger", "c.e.api.OrderController"),
                    ("message", "GET /orders/88 200 12ms"),
                ],
            ),
            (
                "logback / log4j",
                "10:00:01.120 [main] ERROR com.example.App - failed",
                &[
                    ("time", "10:00:01.120"),
                    ("level", "ERROR"),
                    ("message", "failed"),
                ],
            ),
            (
                "Python logging",
                "2026-12-31 10:00:01,120 - app.db - WARNING - slow query",
                &[
                    ("time", "2026-12-31 10:00:01,120"),
                    ("logger", "app.db"),
                    ("level", "WARNING"),
                    ("message", "slow query"),
                ],
            ),
            (
                "Python logging",
                "2026-12-31 10:00:01,120 - my-app.db - INFO - ready",
                &[("logger", "my-app.db"), ("message", "ready")],
            ),
            (
                "HTTP access log",
                "198.51.100.4 - - [10/Oct/2026:13:55:36 +0000] \"-\" 400 0",
                &[
                    ("client", "198.51.100.4"),
                    ("method", ""),
                    ("path", ""),
                    ("status", "400"),
                ],
            ),
            (
                "Python logging (basicConfig)",
                "WARNING:root:disk almost full",
                &[
                    ("level", "WARNING"),
                    ("logger", "root"),
                    ("message", "disk almost full"),
                ],
            ),
            (
                "Android logcat",
                "12-31 10:00:01.120  412  413 I ActivityManager: Start proc 1234:com.example/u0a12",
                &[
                    ("time", "12-31 10:00:01.120"),
                    ("pid", "412"),
                    ("tid", "413"),
                    ("level", "I"),
                    ("tag", "ActivityManager"),
                    ("message", "Start proc 1234:com.example/u0a12"),
                ],
            ),
            (
                "HTTP access log",
                "203.0.113.7 - frank [10/Oct/2026:13:55:36 -0700] \"GET /index.html HTTP/1.1\" 200 2326 \"https://example.com/\" \"Mozilla/5.0\"",
                &[
                    ("client", "203.0.113.7"),
                    ("user", "frank"),
                    ("time", "10/Oct/2026:13:55:36 -0700"),
                    ("method", "GET"),
                    ("path", "/index.html"),
                    ("status", "200"),
                    ("bytes", "2326"),
                    ("agent", "Mozilla/5.0"),
                ],
            ),
            (
                "HTTP access log",
                "::1 - - [10/Oct/2026:13:55:36 +0000] \"POST /api HTTP/2.0\" 503 -",
                &[
                    ("client", "::1"),
                    ("status", "503"),
                    ("bytes", "-"),
                    ("agent", ""),
                ],
            ),
            (
                "syslog / journalctl",
                "Dec 31 10:00:01 web1 systemd[1]: Started nginx.service.",
                &[
                    ("time", "Dec 31 10:00:01"),
                    ("host", "web1"),
                    ("program", "systemd"),
                    ("pid", "1"),
                    ("message", "Started nginx.service."),
                ],
            ),
            (
                "syslog / journalctl",
                "2026-12-31T10:00:01.123456+0100 web1 kernel: eth0 link up",
                &[
                    ("time", "2026-12-31T10:00:01.123456+0100"),
                    ("program", "kernel"),
                    ("pid", ""),
                    ("message", "eth0 link up"),
                ],
            ),
            (
                "ISO 8601",
                "2026-12-31T10:00:01Z [WARN] cache miss",
                &[
                    ("time", "2026-12-31T10:00:01Z"),
                    ("level", "WARN"),
                    ("message", "cache miss"),
                ],
            ),
        ];
        for (name, line, want) in cases {
            let cols = split(&parser(name), line);
            for (col, value) in *want {
                assert_eq!(get(&cols, col), *value, "{name}: {col} of {line:?}");
            }
        }
    }

    #[test]
    fn builtin_time_columns_read_their_times() {
        // Each format's time, as its lines write it.
        let samples = [
            ("logback / log4j", "2026-12-31 10:00:01.120"),
            ("Python logging", "2026-12-31 10:00:01,120"),
            ("Android logcat", "12-31 10:00:01.120"),
            ("HTTP access log", "10/Oct/2026:13:55:36 -0700"),
            ("syslog / journalctl", "Dec 31 10:00:01"),
            ("ISO 8601", "2026-12-31T10:00:01Z"),
        ];
        for p in builtin_parsers() {
            for c in p.columns().iter().filter(|c| c.kind == Kind::Time) {
                let (_, text) = samples
                    .iter()
                    .find(|(n, _)| *n == p.name())
                    .unwrap_or_else(|| panic!("no sample time for {}", p.name()));
                assert!(
                    c.time_key(text.as_bytes()).is_some(),
                    "{}: {text}",
                    p.name()
                );
            }
        }
    }

    #[test]
    fn builtin_hidden_columns() {
        let hidden = |name: &str| -> Vec<String> {
            parser(name)
                .columns()
                .iter()
                .filter(|c| c.hidden)
                .map(|c| c.name.clone())
                .collect()
        };
        assert_eq!(hidden("logback / log4j"), ["thread"]);
        assert_eq!(hidden("Android logcat"), ["pid", "tid"]);
        assert!(hidden("syslog / journalctl").is_empty());
    }

    #[test]
    fn detection() {
        let parsers = builtin_parsers();
        let logback = [
            "2027-01-02 10:00:02.007 [exec-5] ERROR c.e.Api - Order 91 failed",
            "java.lang.IllegalStateException: order not placed",
            "\tat com.example.OrderService.place(OrderService.java:88)",
            "\tat com.example.OrderController.create(OrderController.java:41)",
            "2027-01-02 10:00:02.107 [exec-6] INFO  c.e.Api - ok",
        ];
        let got = detect(&parsers, logback.iter().map(|l| l.as_bytes()));
        assert_eq!(got.map(Parser::name), Some("logback / log4j"));
        // Mostly stack trace, but the first line matches.
        let mut traces = vec!["2027-01-02 10:00:02.007 [exec-5] ERROR c.e.Api - failed"];
        traces.extend(["\tat x.y(Z.java:1)"; 3]);
        let got = detect(&parsers, traces.iter().map(|l| l.as_bytes()));
        assert_eq!(got.map(Parser::name), Some("logback / log4j"));
        let logcat = [
            "12-31 10:00:01.120  412  413 I Tag: a",
            "12-31 10:00:01.121  412  413 W Tag: b",
        ];
        let got = detect(&parsers, logcat.iter().map(|l| l.as_bytes()));
        assert_eq!(got.map(Parser::name), Some("Android logcat"));
        // A plain text file: nothing.
        let text = ["hello", "world", "", "lorem ipsum"];
        assert!(detect(&parsers, text.iter().map(|l| l.as_bytes())).is_none());
        assert!(detect(&parsers, std::iter::empty()).is_none());
    }

    #[test]
    fn detect_sample_lines() {
        assert_eq!(detect_sample(5).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
        let s: Vec<_> = detect_sample(1000).collect();
        assert_eq!(s.len(), 400);
        assert_eq!((s[0], s[199], s[200], s[399]), (0, 199, 500, 699));
        assert_eq!(detect_sample(300).count(), 300, "no line twice");
    }

    #[test]
    fn file_patterns_come_before_detection() {
        let parsers = builtin_parsers();
        let line = ["2027-01-02 10:00:02.007 [main] INFO  c.e.Api - ok".as_bytes()];
        let p = for_file(&parsers, Path::new("/tmp/device/logcat-2027.txt"), line).unwrap();
        assert_eq!(p.name(), "Android logcat");
        let p = for_file(&parsers, Path::new("/tmp/app.log"), line).unwrap();
        assert_eq!(p.name(), "logback / log4j");
    }

    #[test]
    fn separator_and_whitespace() {
        let f = Format {
            name: "pipes".into(),
            separator: Some(" | ".into()),
            max_columns: Some(3),
            columns: vec![
                ColumnSpec {
                    name: "time".into(),
                    kind: Kind::Time,
                    ..ColumnSpec::default()
                },
                ColumnSpec {
                    name: "level".into(),
                    ..ColumnSpec::default()
                },
            ],
            ..Format::default()
        };
        let p = Parser::new(f).unwrap();
        let names: Vec<_> = p.columns().iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["time", "level", "column 3"]);
        let line = "10:00:01 | INFO | a | b";
        let cols = split(&p, line);
        assert_eq!(
            get(&cols, "column 3"),
            "a | b",
            "the last column keeps the rest"
        );
        let cols = split(&p, "10:00:01 | INFO");
        assert_eq!(get(&cols, "column 3"), "");

        let f = Format {
            name: "cut".into(),
            whitespace: true,
            max_columns: Some(3),
            ..Format::default()
        };
        let p = Parser::new(f).unwrap();
        let cols = split(&p, "  a \t b   c d  ");
        assert_eq!(
            cols.iter().map(|c| c.1).collect::<Vec<_>>(),
            ["a", "b", "c d"]
        );
        let cols = split(&p, "one");
        assert_eq!(
            cols.iter().map(|c| c.1).collect::<Vec<_>>(),
            ["one", "", ""]
        );
    }

    #[test]
    fn regex_columns_follow_the_groups() {
        let f = Format {
            name: "x".into(),
            pattern: Some(r"^(?P<a>\w+) (\w+) (?P<b>\d+)(?: (?P<c>\S+))?".into()),
            columns: vec![ColumnSpec {
                name: "b".into(),
                kind: Kind::Number,
                hidden: true,
                ..ColumnSpec::default()
            }],
            ..Format::default()
        };
        let p = Parser::new(f).unwrap();
        let cols: Vec<_> = p
            .columns()
            .iter()
            .map(|c| (c.name.as_str(), c.kind, c.hidden))
            .collect();
        assert_eq!(
            cols,
            [
                ("a", Kind::Text, false),
                ("b", Kind::Number, true),
                ("c", Kind::Text, false)
            ]
        );
        assert_eq!(
            p.fields(b"x y 12"),
            Some(vec![Some(0..1), Some(4..6), None])
        );
        assert_eq!(p.fields(b"nope"), None);
        assert_eq!(p.columns()[1].number(b"12ms"), Some(12.));
        // Reused scratch.
        let mut s = p.scratch();
        let mut out = Vec::new();
        assert!(p.fields_with(b"q r 7 z", &mut s, &mut out));
        assert_eq!(out, [Some(0..1), Some(4..5), Some(6..7)]);
        assert!(!p.fields_with(b"", &mut s, &mut out));
    }

    #[test]
    fn bad_formats() {
        let named = |f: Format| {
            Parser::new(Format {
                name: "f".into(),
                ..f
            })
            .unwrap_err()
        };
        assert_eq!(
            named(Format::default()),
            FormatError::NoSplitter("f".into())
        );
        assert_eq!(
            named(Format {
                pattern: Some("(?P<a>x)".into()),
                whitespace: true,
                ..Format::default()
            }),
            FormatError::TwoSplitters("f".into())
        );
        assert!(matches!(
            named(Format {
                pattern: Some("(".into()),
                ..Format::default()
            }),
            FormatError::Pattern { .. }
        ));
        assert_eq!(
            named(Format {
                pattern: Some("(x)".into()),
                ..Format::default()
            }),
            FormatError::NoGroups("f".into())
        );
        assert_eq!(
            named(Format {
                separator: Some(String::new()),
                max_columns: Some(2),
                ..Format::default()
            }),
            FormatError::EmptySeparator("f".into())
        );
        assert_eq!(
            named(Format {
                whitespace: true,
                ..Format::default()
            }),
            FormatError::NoColumns("f".into())
        );
        let groups = |n: usize| -> String { (0..n).map(|k| format!("(?P<c{k}>\\S+) ")).collect() };
        assert!(
            Parser::new(Format {
                name: "f".into(),
                pattern: Some(groups(MAX_COLUMNS)),
                ..Format::default()
            })
            .is_ok()
        );
        assert_eq!(
            named(Format {
                pattern: Some(groups(MAX_COLUMNS + 1)),
                ..Format::default()
            }),
            FormatError::TooManyColumns {
                name: "f".into(),
                count: MAX_COLUMNS + 1
            }
        );
        assert!(
            Parser::new(Format {
                name: "f".into(),
                whitespace: true,
                max_columns: Some(MAX_COLUMNS),
                ..Format::default()
            })
            .is_ok()
        );
        assert_eq!(
            named(Format {
                separator: Some("|".into()),
                max_columns: Some(1000),
                ..Format::default()
            }),
            FormatError::TooManyColumns {
                name: "f".into(),
                count: 1000
            }
        );
        assert!(
            matches!(
                named(Format {
                    pattern: Some("(?P<a>x)(?P<a>y)".into()),
                    ..Format::default()
                }),
                FormatError::Pattern { .. }
            ),
            "duplicate names"
        );
        let bad_layout = Format {
            pattern: Some("(?P<t>.*)".into()),
            columns: vec![ColumnSpec {
                name: "t".into(),
                kind: Kind::Time,
                layout: Some("QQ".into()),
                ..ColumnSpec::default()
            }],
            ..Format::default()
        };
        assert!(matches!(named(bad_layout), FormatError::Layout { .. }));
    }

    #[test]
    fn user_formats_save_and_load() {
        let dir = std::env::temp_dir().join(format!("kloggr-formats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Formats::load(&dir), Formats::default());
        let mut formats = Formats::default();
        let logback = formats.by_id("builtin:logback-log4j").unwrap();
        assert!(logback.is_builtin());
        let copy = logback.duplicate(&[]);
        assert_eq!(copy.name, "logback / log4j (copy)");
        assert!(!copy.is_builtin() && !copy.id.is_empty());
        let copy_id = formats.add(copy);
        let extra = Format {
            name: "mine".into(),
            separator: Some(";".into()),
            max_columns: Some(2),
            file_patterns: vec!["**/*.csvlog".into()],
            ..Format::default()
        };
        let extra_id = formats.add(extra.clone());
        formats.set_layout(Layout {
            format: "builtin:logback-log4j".into(),
            columns: vec![LayoutColumn {
                name: "level".into(),
                width: Some(7),
                ..LayoutColumn::default()
            }],
        });
        formats.save(&dir).unwrap();
        let text = std::fs::read_to_string(dir.join(FORMATS_FILE)).unwrap();
        assert!(
            text.contains("[[format]]") && text.contains("[[layout]]"),
            "{text}"
        );
        let back = Formats::load(&dir);
        assert_eq!(back, formats);
        // User formats come first, then the built-in ones.
        let all = back.all();
        assert_eq!(all.len(), builtin().len() + 2);
        assert_eq!(
            (all[0].id.as_str(), all[1].id.as_str()),
            (copy_id.as_str(), extra_id.as_str())
        );
        let (parsers, errors) = back.parsers();
        assert!(errors.is_empty());
        assert_eq!(parsers.len(), all.len());
        assert!(extra.applies_to(Path::new("/var/log/db/x.csvlog")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that doesn't read whole keeps what does, and is backed up
    /// first; layouts are one per format, and none for a format that's gone.
    #[test]
    fn a_bad_formats_file_keeps_what_reads() {
        let dir = std::env::temp_dir().join(format!("kloggr-formats-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"
version = 2
future = "ignored"

[[format]]
id = "good"
name = "Good"
separator = "|"
max_columns = 2

[[format]]
id = "future"
name = "Future"
whitespace = true
max_columns = 2
[[format.columns]]
name = "took"
kind = "duration"

[[layout]]
format = "good"
[[layout.columns]]
name = "column 1"
width = 5

[[layout]]
format = "good"
[[layout.columns]]
name = "column 1"
width = 9

[[layout]]
format = "gone"

[[layout]]
format = "builtin:logback-log4j"
"#;
        std::fs::write(dir.join(FORMATS_FILE), text).unwrap();
        let f = Formats::load(&dir);
        let names: Vec<_> = f.formats.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Good"]);
        let layouts: Vec<_> = f.layouts.iter().map(|l| l.format.as_str()).collect();
        assert_eq!(layouts, ["good", "builtin:logback-log4j"]);
        assert_eq!(
            f.layout("good").unwrap().columns[0].width,
            Some(9),
            "the last"
        );
        assert_eq!(f.version, FORMATS_VERSION);
        let backups: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.starts_with("formats.toml.bad-"))
            .collect();
        assert_eq!(backups.len(), 1, "{backups:?}");
        let copy = std::fs::read_to_string(dir.join(&backups[0])).unwrap();
        assert_eq!(copy, text);
        // Not TOML at all: the defaults, backed up too.
        std::fs::write(dir.join(FORMATS_FILE), "not = [toml").unwrap();
        assert_eq!(Formats::load(&dir), Formats::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A huge line: the regular expression reads its first 64 KiB, and the
    /// last column runs to the end; a cut inside a character backs off.
    #[test]
    fn long_lines_are_matched_on_their_start() {
        let p = builtin_parsers()
            .into_iter()
            .find(|p| p.format().id == "builtin:logback-log4j")
            .unwrap();
        let head = "2027-01-02 09:58:00.158 [main] INFO  c.e.Api - ";
        let mut line = head.to_owned();
        while line.len() < 50 * 1024 * 1024 {
            line.push_str("é payload ");
        }
        let start = std::time::Instant::now();
        let f = p.fields(line.as_bytes()).expect("splits");
        assert!(start.elapsed() < std::time::Duration::from_millis(500));
        let message = p
            .columns()
            .iter()
            .position(|c| c.name == "message")
            .unwrap();
        assert_eq!(f[message], Some(head.len()..line.len()));
        assert_eq!(&line[f[0].clone().unwrap()], "2027-01-02 09:58:00.158");
        assert!(p.is_match(line.as_bytes()));
        // A row start beyond the limit doesn't match.
        let late = format!("{}{head}x", "-".repeat(MATCH_LIMIT));
        assert!(p.fields(late.as_bytes()).is_none());
        // The cut backs off to a character boundary.
        let cut = format!("{}é", "a".repeat(MATCH_LIMIT - 1));
        assert_eq!(match_end(cut.as_bytes()), MATCH_LIMIT - 1);
    }

    /// A row with its stack trace, from any of its lines.
    #[test]
    fn records() {
        let p = builtin_parsers()
            .into_iter()
            .find(|p| p.format().id == "builtin:logback-log4j")
            .unwrap();
        let lines = [
            "java.lang.Error: before any row",
            "2027-01-02 09:58:00.158 [main] INFO  c.e.Api - started",
            "2027-01-02 09:58:00.392 [w-1] ERROR c.e.Orders - failed",
            "java.lang.IllegalStateException: boom",
            "\tat c.e.Orders.place(Orders.java:88)",
            "2027-01-02 09:58:01.000 [main] WARN  c.e.Api - slow",
        ];
        let splits = |k: usize| p.is_match(lines[k].as_bytes());
        let of = |n| p.record_of(n, lines.len(), splits);
        assert_eq!(of(0), 0..1, "no row above");
        assert_eq!(of(1), 1..2);
        assert_eq!(of(2), 2..5);
        assert_eq!(of(3), 2..5);
        assert_eq!(of(4), 2..5);
        assert_eq!(of(5), 5..6);
        // Rows of their own: each line alone.
        let mut own = p.format().clone();
        own.continuation = Continuation::OwnRow;
        let own = Parser::new(own).unwrap();
        assert_eq!(own.record_of(3, lines.len(), splits), 3..4);
    }

    #[test]
    fn builtin_formats_are_read_only() {
        let builtins = builtin();
        assert!(builtins.iter().all(Format::is_builtin));
        let mut ids: Vec<_> = builtins.iter().map(|f| f.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), builtins.len(), "unique ids");
        let mut formats = Formats::default();
        let mut logback = formats.by_id("builtin:logback-log4j").unwrap();
        logback.whitespace = true;
        assert!(
            !formats.update(logback.clone()),
            "built-in formats can't change"
        );
        assert!(!formats.remove("builtin:logback-log4j"));
        // Adding it makes a user copy with its own id and name.
        let id = formats.add(logback);
        let added = formats.by_id(&id).unwrap();
        assert!(!added.is_builtin());
        assert_eq!(added.name, "logback / log4j (2)");
        // A saved file can't bring back a built-in id or a taken name.
        let text = "[[format]]\nid = \"builtin:logback-log4j\"\nname = \"x\"\nwhitespace = true\nmax_columns = 2\n\n[[format]]\nname = \"Android logcat\"\nwhitespace = true\nmax_columns = 2\n\n[[format]]\nname = \"Android logcat\"\nwhitespace = true\nmax_columns = 3\n";
        let mut f: Formats = toml::from_str(text).unwrap();
        f.sanitize();
        let names: Vec<_> = f.formats.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Android logcat (2)", "Android logcat (3)"]);
        assert!(
            f.formats
                .iter()
                .all(|f| !f.id.is_empty() && !f.is_builtin())
        );
        assert_ne!(f.formats[0].id, f.formats[1].id);
    }

    #[test]
    fn edit_duplicate_and_delete() {
        let mut formats = Formats::default();
        let id = formats.add(Format {
            name: "pipes".into(),
            separator: Some("|".into()),
            max_columns: Some(3),
            ..Format::default()
        });
        let mut f = formats.by_id(&id).unwrap();
        f.name = "logback / log4j".into();
        f.max_columns = Some(4);
        assert!(formats.update(f));
        let f = formats.by_id(&id).unwrap();
        assert_eq!(
            (f.name.as_str(), f.max_columns),
            ("logback / log4j (2)", Some(4)),
            "names stay unique"
        );
        let names = formats.names();
        let taken: Vec<&str> = names.iter().map(String::as_str).collect();
        let dup = f.duplicate(&taken);
        assert_eq!(dup.name, "logback / log4j (2) (copy)");
        let dup_id = formats.add(dup);
        assert_ne!(dup_id, id);
        formats.set_layout(Layout {
            format: id.clone(),
            columns: Vec::new(),
        });
        assert!(formats.remove(&id));
        assert!(formats.layout(&id).is_none(), "its layout goes with it");
        assert!(!formats.remove(&id));
        assert!(formats.by_id(&dup_id).is_some());
    }

    #[test]
    fn layouts_order_hide_and_reset() {
        let mut formats = Formats::default();
        let id = "builtin:logback-log4j";
        let p = Parser::new(formats.by_id(id).unwrap()).unwrap();
        let names = |cols: &[(usize, bool, Option<u16>)]| -> Vec<String> {
            cols.iter()
                .map(|&(k, hidden, _)| {
                    let n = p.columns()[k].name.clone();
                    if hidden { format!("({n})") } else { n }
                })
                .collect()
        };
        // The format's defaults: thread hidden.
        assert_eq!(
            names(&Layout::apply(formats.layout(id), &p)),
            ["time", "(thread)", "level", "logger", "message"]
        );
        formats.set_layout(Layout {
            format: id.into(),
            columns: vec![
                LayoutColumn {
                    name: "level".into(),
                    width: Some(7),
                    ..LayoutColumn::default()
                },
                LayoutColumn {
                    name: "thread".into(),
                    ..LayoutColumn::default()
                },
                LayoutColumn {
                    name: "logger".into(),
                    hidden: true,
                    ..LayoutColumn::default()
                },
                LayoutColumn {
                    name: "gone".into(),
                    ..LayoutColumn::default()
                },
            ],
        });
        let cols = Layout::apply(formats.layout(id), &p);
        assert_eq!(
            names(&cols),
            ["level", "thread", "(logger)", "time", "message"]
        );
        assert_eq!(cols[0].2, Some(7));
        formats.reset_layout(id);
        assert!(formats.layout(id).is_none());
        // Never all hidden.
        let all_hidden = Layout {
            format: id.into(),
            columns: p
                .columns()
                .iter()
                .map(|c| LayoutColumn {
                    name: c.name.clone(),
                    hidden: true,
                    width: None,
                })
                .collect(),
        };
        let cols = Layout::apply(Some(&all_hidden), &p);
        assert_eq!(cols.iter().filter(|c| !c.1).count(), 1);
    }

    #[test]
    fn export_and_import() {
        let formats = Formats::default();
        let logback = formats.by_id("builtin:logback-log4j").unwrap();
        let text = export_text(std::slice::from_ref(&logback));
        assert!(!text.contains("builtin:"), "{text}");
        let back = import_text(&text).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(
            back[0],
            Format {
                id: String::new(),
                ..logback
            }
        );
        let mut formats = formats;
        let id = formats.add(back.into_iter().next().unwrap());
        assert_eq!(formats.by_id(&id).unwrap().name, "logback / log4j (2)");
        assert!(import_text("not toml [").is_err());
        let newer = format!(
            "version = {}\n{}",
            FORMATS_VERSION + 1,
            text.replace("version = 1\n", "")
        );
        assert!(
            matches!(import_text(&newer), Err(ImportError::NewerVersion(_))),
            "{newer}"
        );
    }
}
