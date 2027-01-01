//! Search history and predefined filters (klogg: `SavedSearches`,
//! `PredefinedFiltersCollection`), saved in `searches.toml`, and the rules
//! klogg uses to build a search pattern from pieces (`CrawlerWidget::
//! escapeSearchPattern`, `combinePatterns`, `addToSearch`,
//! `excludeFromSearch`; GPLv3, Copyright (C) 2016 Anton Filimonov and other
//! contributors).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::settings::{self, SettingsError};

/// Searches remembered (klogg: `MaxNumberOfRecentSearches`).
pub const DEFAULT_HISTORY_SIZE: usize = 50;

const SEARCHES_FILE: &str = "searches.toml";
const SEARCHES_VERSION: u32 = 1;

/// A named pattern (klogg: `PredefinedFilter`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredefinedFilter {
    pub name: String,
    pub pattern: String,
    /// A regular expression, or plain text.
    #[serde(default = "yes")]
    pub regex: bool,
    /// The group it is listed in, in the Filters drop-down (#22); empty for
    /// none. kloggr only: klogg has no groups.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// The filters in the order of the Filters drop-down (#22): the indexes of
/// the filters without a group, then each group, in the order its first
/// filter comes in the list, with the indexes of its filters.
pub fn filter_groups(filters: &[PredefinedFilter]) -> (Vec<usize>, Vec<(String, Vec<usize>)>) {
    let mut single = Vec::new();
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, f) in filters.iter().enumerate() {
        let group = f.group.trim();
        if group.is_empty() {
            single.push(i);
        } else if let Some((_, members)) = groups.iter_mut().find(|(g, _)| g == group) {
            members.push(i);
        } else {
            groups.push((group.to_owned(), vec![i]));
        }
    }
    (single, groups)
}

fn yes() -> bool {
    true
}

/// klogg: `PredefinedFiltersCollection_VERSION`.
const KLOGG_FILTERS_VERSION: i64 = 1;

/// Reads the filters of a klogg export (`PredefinedFiltersDialog::
/// importFilters`, a `QSettings` INI file, usually `*.conf`). `None` if the
/// file has no filters collection klogg would read.
pub fn import_klogg_filters(text: &str) -> Option<Vec<PredefinedFilter>> {
    klogg_filters(&crate::qt_ini::Ini::parse(text))
}

/// [`import_klogg_filters`] from settings already read (#133).
pub(crate) fn klogg_filters(ini: &crate::qt_ini::Ini) -> Option<Vec<PredefinedFilter>> {
    let group = "PredefinedFiltersCollection";
    let version = ini.int(&format!("{group}/version"))?;
    if version > KLOGG_FILTERS_VERSION {
        return None;
    }
    Some(
        ini.array(&format!("{group}/filters"))
            .iter()
            .map(|prefix| PredefinedFilter {
                name: ini.string(&format!("{prefix}/name")).unwrap_or_default(),
                pattern: ini.string(&format!("{prefix}/filter")).unwrap_or_default(),
                regex: ini.bool(&format!("{prefix}/regex"), true),
                // kloggr's own key: klogg ignores it.
                group: ini.string(&format!("{prefix}/group")).unwrap_or_default(),
            })
            .collect(),
    )
}

/// Writes `filters` as klogg exports them (`exportFilters`), so klogg can
/// import the file. A filter's group goes in a `group` key of its own,
/// which klogg ignores and kloggr reads back.
pub fn export_klogg_filters(filters: &[PredefinedFilter]) -> String {
    use crate::qt_ini::escape;
    let mut out = String::from("[PredefinedFiltersCollection]\n");
    out += &format!("version={KLOGG_FILTERS_VERSION}\n");
    for (i, f) in filters.iter().enumerate() {
        let n = i + 1;
        out += &format!("filters\\{n}\\name={}\n", escape(&f.name));
        out += &format!("filters\\{n}\\filter={}\n", escape(&f.pattern));
        out += &format!("filters\\{n}\\regex={}\n", f.regex);
        if !f.group.is_empty() {
            out += &format!("filters\\{n}\\group={}\n", escape(&f.group));
        }
    }
    out += &format!("filters\\size={}\n", filters.len());
    out
}

/// Everything in `searches.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Searches {
    version: u32,
    /// How many searches to remember (klogg: `historySize`).
    pub history_size: usize,
    /// Recent searches, most recent first (klogg: `searchHistory`).
    pub history: Vec<String>,
    pub filters: Vec<PredefinedFilter>,
}

impl Default for Searches {
    fn default() -> Self {
        Self {
            version: SEARCHES_VERSION,
            history_size: DEFAULT_HISTORY_SIZE,
            history: Vec::new(),
            filters: Vec::new(),
        }
    }
}

impl Searches {
    /// Puts `text` first in the history (klogg: `addRecent`); blank
    /// searches are not kept.
    pub fn add_recent(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.history.retain(|t| t != text);
        self.history.insert(0, text.to_owned());
        self.trim();
    }

    /// Replaces the history with `lines`, most recent first, skipping blank
    /// lines (klogg: `editSearchHistory`).
    pub fn set_history(&mut self, lines: &str) {
        let items: Vec<&str> = lines.lines().filter(|l| !l.is_empty()).collect();
        self.history.clear();
        for item in items.iter().rev() {
            self.add_recent(item);
        }
    }

    /// Earlier searches that start with `typed` and are longer, most recent
    /// first, at most `max` (klogg: the search box's `QCompleter`, whose case
    /// sensitivity follows the search's). Nothing for an empty `typed`.
    pub fn completions(&self, typed: &str, case_sensitive: bool, max: usize) -> Vec<String> {
        if typed.is_empty() {
            return Vec::new();
        }
        let typed_lower = typed.to_lowercase();
        self.history
            .iter()
            .filter(|h| h.len() > typed.len())
            .filter(|h| {
                if case_sensitive {
                    h.starts_with(typed)
                } else {
                    h.to_lowercase().starts_with(&typed_lower)
                }
            })
            .take(max)
            .cloned()
            .collect()
    }

    pub fn set_history_size(&mut self, size: usize) {
        self.history_size = size;
        self.trim();
    }

    pub(crate) fn trim(&mut self) {
        self.history.truncate(self.history_size);
    }

    pub fn load(dir: &Path) -> Self {
        let mut searches = settings::load_toml::<Self>(dir, SEARCHES_FILE)
            .filter(|s| {
                let known = s.version == SEARCHES_VERSION;
                if !known {
                    tracing::warn!("ignoring {SEARCHES_FILE}: unknown version {}", s.version);
                }
                known
            })
            .unwrap_or_default();
        searches.trim();
        searches
    }

    pub fn save(&self, dir: &Path) -> Result<(), SettingsError> {
        settings::save_toml(self, dir, SEARCHES_FILE)
    }
}

/// How the search box reads its text: the state of its regex and boolean
/// toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub regex: bool,
    pub boolean: bool,
}

/// `text` as a piece of a search in `mode` (klogg: `escapeSearchPattern`):
/// plain text is escaped for a regex search, and in boolean mode the piece
/// is quoted (with its quotes escaped, which klogg forgets).
pub fn escape(text: &str, is_regex: bool, mode: Mode) -> String {
    let mut piece = if !is_regex && mode.regex {
        regex::escape(text)
    } else {
        text.to_owned()
    };
    if mode.boolean {
        piece = format!("\"{}\"", piece.replace('"', "\\\""));
    }
    piece
}

/// The separator between alternatives in `mode`: `or` in boolean mode, `|`
/// for a regex; plain text has none (klogg: `combinePatterns`).
fn separator(mode: Mode) -> &'static str {
    if mode.boolean {
        " or "
    } else if mode.regex {
        "|"
    } else {
        ""
    }
}

/// `current`, or `piece`, as one search (klogg: `combinePatterns`).
pub fn combine(current: &str, piece: &str, mode: Mode) -> String {
    if current.is_empty() {
        piece.to_owned()
    } else {
        format!("{current}{}{piece}", separator(mode))
    }
}

/// A search for the lines of `current` that don't contain `text` (klogg:
/// `excludeFromSearch`). It is a boolean search: the returned mode has
/// `boolean` set. An empty `current` gives just `not(...)`, where klogg
/// would write `"" and not(...)`.
pub fn exclude(current: &str, text: &str, mode: Mode) -> (String, Mode) {
    let current = if mode.boolean || current.is_empty() {
        current.to_owned()
    } else {
        format!("\"{}\"", current.replace('"', "\\\""))
    };
    let mode = Mode {
        boolean: true,
        ..mode
    };
    let piece = format!("not({})", escape(text, false, mode));
    let search = if current.is_empty() {
        piece
    } else {
        format!("{current} and {piece}")
    };
    (search, mode)
}

/// A predefined filter as a piece of a search in `mode`. In boolean mode a
/// filter that is already a boolean expression is kept as it is, in
/// parentheses so that it combines with `or` (klogg quotes it, which breaks
/// it: variar/klogg#847); any other filter is escaped as by [`escape`].
pub fn filter_piece(f: &PredefinedFilter, mode: Mode) -> String {
    if mode.boolean && crate::search::is_boolean_expression(&f.pattern) {
        format!("({})", f.pattern.trim())
    } else {
        escape(&f.pattern, f.regex, mode)
    }
}

/// The search for the checked predefined filters (klogg:
/// `setSearchPatternFromPredefinedFilters`).
pub fn from_filters<'a>(
    filters: impl IntoIterator<Item = &'a PredefinedFilter>,
    mode: Mode,
) -> String {
    filters.into_iter().fold(String::new(), |search, f| {
        combine(&search, &filter_piece(f, mode), mode)
    })
}

/// Which `filters` the search `current` is made of, to check them in the
/// dropdown (klogg: `PredefinedFiltersComboBox::showPopup`).
pub fn checked_filters(current: &str, filters: &[PredefinedFilter], mode: Mode) -> Vec<bool> {
    let pieces: Vec<String> = filters.iter().map(|f| filter_piece(f, mode)).collect();
    let sep = separator(mode);
    if mode.boolean {
        // A boolean filter can itself contain ` or `: find the filters that
        // make up the whole search, piece by piece.
        let mut checked = vec![false; filters.len()];
        if !current.is_empty() {
            split_pieces(current, 0, &pieces, sep, &mut checked, &mut Vec::new());
        }
        return checked;
    }
    // The whole search made of filters, even those with the separator in
    // them, such as `NXDOMAIN|SERVFAIL` (#22).
    if !sep.is_empty() && !current.is_empty() {
        let mut checked = vec![false; filters.len()];
        if split_pieces(current, 0, &pieces, sep, &mut checked, &mut Vec::new()) {
            return checked;
        }
    }
    let parts: Vec<&str> = if sep.is_empty() {
        vec![current]
    } else {
        current.split(sep).collect()
    };
    pieces
        .iter()
        .map(|piece| parts.contains(&piece.as_str()))
        .collect()
}

/// Whether `search[at..]` is a sequence of `pieces` joined by `sep`,
/// marking the pieces used in `checked` when it is. `failed` remembers the
/// positions already tried in vain, so that overlapping filters (`a`, `b`,
/// `a|b`) don't try every split of a long search again and again.
fn split_pieces(
    search: &str,
    at: usize,
    pieces: &[String],
    sep: &str,
    checked: &mut [bool],
    failed: &mut Vec<bool>,
) -> bool {
    if failed.get(at).copied().unwrap_or(false) {
        return false;
    }
    let rest = &search[at..];
    for (i, piece) in pieces.iter().enumerate() {
        let Some(after) = rest.strip_prefix(piece.as_str()) else {
            continue;
        };
        let found = if after.is_empty() {
            true
        } else if after.starts_with(sep) && !sep.is_empty() {
            let next = search.len() - after.len() + sep.len();
            split_pieces(search, next, pieces, sep, checked, failed)
        } else {
            false
        };
        if found {
            checked[i] = true;
            return true;
        }
    }
    if failed.len() <= at {
        failed.resize(at + 1, false);
    }
    failed[at] = true;
    false
}

/// Checks all the `members` of a group (#22), or unchecks them when they
/// are all checked already: the "All of" item of a group's submenu.
pub fn toggle_group(checked: &mut [bool], members: &[usize]) {
    let all = members
        .iter()
        .all(|&i| checked.get(i).copied().unwrap_or(true));
    for &i in members {
        if let Some(on) = checked.get_mut(i) {
            *on = !all;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Overlapping filters and a long search: each position is tried once,
    /// not every split of it (exponential before).
    #[test]
    fn checked_filters_of_a_long_search() {
        let filter = |name: &str, pattern: &str| PredefinedFilter {
            name: name.into(),
            pattern: pattern.into(),
            regex: true,
            group: String::new(),
        };
        let filters = [filter("a", "a"), filter("b", "b"), filter("ab", "a|b")];
        let mode = Mode {
            regex: true,
            boolean: false,
        };
        let long = "a|b|".repeat(40) + "x";
        let start = std::time::Instant::now();
        let checked = checked_filters(&long, &filters, mode);
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
        // Not made of filters (x): each filter is looked for as a part.
        assert_eq!(checked, [true, true, false]);
        let whole = "a|b|".repeat(40) + "a";
        assert_eq!(checked_filters(&whole, &filters, mode), [true, true, false]);
    }

    #[test]
    fn klogg_filter_files() {
        // As klogg 24.11 writes them.
        let klogg = "[PredefinedFiltersCollection]\n\
                     filters\\1\\filter=ERROR|FATAL\n\
                     filters\\1\\name=Errors\n\
                     filters\\1\\regex=true\n\
                     filters\\2\\filter=\"a, b\"\n\
                     filters\\2\\name=Comma text\n\
                     filters\\2\\regex=false\n\
                     filters\\size=2\n\
                     version=1\n";
        let filters = import_klogg_filters(klogg).unwrap();
        assert_eq!(
            filters,
            [
                PredefinedFilter {
                    name: "Errors".into(),
                    pattern: "ERROR|FATAL".into(),
                    regex: true,
                    group: String::new(),
                },
                PredefinedFilter {
                    name: "Comma text".into(),
                    pattern: "a, b".into(),
                    regex: false,
                    group: String::new(),
                },
            ]
        );
        // Round trip, including characters Qt escapes.
        let mut odd = filters.clone();
        odd.push(PredefinedFilter {
            name: "semi;colon \"quoted\" caf\u{e9}".into(),
            pattern: r"\d+\s=\[x\]".into(),
            regex: true,
            group: "Net; \"quoted\"".into(),
        });
        // The group is a key of its own, which klogg ignores.
        let text = export_klogg_filters(&odd);
        assert!(text.contains("filters\\3\\group="), "{text}");
        assert!(!text.contains("filters\\1\\group"), "{text}");
        assert_eq!(
            import_klogg_filters(&export_klogg_filters(&odd)).unwrap(),
            odd
        );
        assert_eq!(import_klogg_filters("[Other]\nx=1\n"), None);
    }

    #[test]
    fn completions_from_history() {
        let mut searches = Searches::default();
        for text in ["ERROR timeout", "error", "Error in worker", "WARN", "ERROR"] {
            searches.add_recent(text);
        }
        // Most recent first; the typed text itself isn't offered.
        assert_eq!(searches.completions("ERROR", true, 8), ["ERROR timeout"]);
        assert_eq!(
            searches.completions("err", false, 8),
            ["ERROR", "Error in worker", "error", "ERROR timeout"]
        );
        assert_eq!(searches.completions("Err", true, 8), ["Error in worker"]);
        assert_eq!(searches.completions("err", false, 1).len(), 1);
        assert!(searches.completions("", false, 8).is_empty());
        assert!(searches.completions("x", false, 8).is_empty());
    }

    const REGEX: Mode = Mode {
        regex: true,
        boolean: false,
    };
    const PLAIN: Mode = Mode {
        regex: false,
        boolean: false,
    };
    const BOOLEAN: Mode = Mode {
        regex: true,
        boolean: true,
    };

    fn filter(name: &str, pattern: &str, regex: bool) -> PredefinedFilter {
        PredefinedFilter {
            name: name.into(),
            pattern: pattern.into(),
            regex,
            group: String::new(),
        }
    }

    fn grouped(name: &str, group: &str) -> PredefinedFilter {
        PredefinedFilter {
            group: group.into(),
            ..filter(name, name, true)
        }
    }

    #[test]
    fn groups_in_drop_down_order() {
        let filters = [
            grouped("Timeouts", "Network"),
            grouped("Errors", ""),
            grouped("Slow SQL", "Database"),
            grouped("DNS", " Network "),
            grouped("Warnings", ""),
        ];
        let (single, groups) = filter_groups(&filters);
        assert_eq!(single, [1, 4]);
        assert_eq!(
            groups,
            [
                ("Network".to_owned(), vec![0, 3]),
                ("Database".to_owned(), vec![2])
            ]
        );
        assert_eq!(filter_groups(&[]), (vec![], vec![]));
    }

    #[test]
    fn group_checks_all_or_none() {
        let mut checked = vec![false, true, false, false];
        // Some unchecked: all checked.
        toggle_group(&mut checked, &[0, 1, 3]);
        assert_eq!(checked, [true, true, false, true]);
        // All checked: all unchecked; the others stay.
        checked[2] = true;
        toggle_group(&mut checked, &[0, 1, 3]);
        assert_eq!(checked, [false, false, true, false]);
        // With the search: Network's filters ORed with the checked one.
        let filters = [
            grouped("Errors", ""),
            PredefinedFilter {
                pattern: "[Tt]ime(d )?out".into(),
                ..grouped("Timeouts", "Network")
            },
            PredefinedFilter {
                pattern: "connection refused".into(),
                regex: false,
                ..grouped("Refused", "Network")
            },
        ];
        let mut checked = checked_filters("Errors", &filters, REGEX);
        toggle_group(&mut checked, &filter_groups(&filters).1[0].1);
        let search = from_filters(
            filters
                .iter()
                .zip(&checked)
                .filter(|(_, on)| **on)
                .map(|(f, _)| f),
            REGEX,
        );
        assert_eq!(search, "Errors|[Tt]ime(d )?out|connection refused");
        assert_eq!(
            checked_filters(&search, &filters, REGEX),
            [true, true, true]
        );
        // A filter with `|` in it is recognized too.
        let filters = [
            filter("Errors", "ERROR|FATAL", true),
            filter("DNS", "NXDOMAIN|SERVFAIL", true),
            filter("Warn", "WARN", true),
        ];
        let search = "ERROR|FATAL|NXDOMAIN|SERVFAIL";
        assert_eq!(
            checked_filters(search, &filters, REGEX),
            [true, true, false]
        );
        // Not all filters: the pieces that are filters, as before.
        assert_eq!(
            checked_filters("WARN|other", &filters, REGEX),
            [false, false, true]
        );
    }

    #[test]
    fn history_is_most_recent_first_and_capped() {
        let mut s = Searches::default();
        s.add_recent("a");
        s.add_recent("b");
        s.add_recent("a");
        s.add_recent("");
        assert_eq!(s.history, ["a", "b"]);
        for i in 0..60 {
            s.add_recent(&i.to_string());
        }
        assert_eq!(s.history.len(), DEFAULT_HISTORY_SIZE);
        assert_eq!(s.history[0], "59");
        s.set_history_size(3);
        assert_eq!(s.history, ["59", "58", "57"]);
        s.set_history("x\n\ny\nx\nz\n");
        assert_eq!(s.history, ["x", "y", "z"]);
    }

    #[test]
    fn escape_and_combine() {
        assert_eq!(escape("a.b", false, REGEX), r"a\.b");
        assert_eq!(escape("a.b", true, REGEX), "a.b");
        assert_eq!(escape("a.b", false, PLAIN), "a.b");
        assert_eq!(escape(r#"say "hi""#, true, BOOLEAN), r#""say \"hi\"""#);
        assert_eq!(combine("", "x", REGEX), "x");
        assert_eq!(combine("x", "y", REGEX), "x|y");
        assert_eq!(combine(r#""x""#, r#""y""#, BOOLEAN), r#""x" or "y""#);
        assert_eq!(combine("x", "y", PLAIN), "xy");
    }

    #[test]
    fn exclude_switches_to_boolean() {
        let (s, m) = exclude("error", "timeout", REGEX);
        assert_eq!(s, r#""error" and not("timeout")"#);
        assert!(m.boolean && m.regex);
        let (s, _) = exclude(r#""error""#, "a.b", BOOLEAN);
        assert_eq!(s, r#""error" and not("a\.b")"#);
        assert_eq!(exclude("", "x", REGEX).0, r#"not("x")"#);
        // The result parses as a boolean search.
        let p = crate::search::Pattern::regex(&s).boolean();
        let m = crate::search::Matcher::new(&p).unwrap();
        assert!(m.is_match(b"error here"));
        assert!(!m.is_match(b"error a.b"));
        assert!(!m.is_match(b"none"));
    }

    #[test]
    fn filters_combine_and_are_recognized() {
        let filters = [
            filter("Errors", "ERROR|FATAL", true),
            filter("Dots", "a.b", false),
            filter("Warn", "WARN", true),
        ];
        let search = from_filters([&filters[0], &filters[1]], REGEX);
        assert_eq!(search, r"ERROR|FATAL|a\.b");
        // A filter's own `|` is told apart from the separator in regex mode
        // when the whole search is made of filters (klogg doesn't: #22).
        assert_eq!(
            checked_filters(&search, &filters, REGEX),
            [true, true, false]
        );
        // Otherwise only the filters without `|` are recognized, as in klogg.
        assert_eq!(
            checked_filters(r"ERROR|FATAL|a\.b|x", &filters, REGEX),
            [false, true, false]
        );
        let search = from_filters([&filters[0], &filters[2]], BOOLEAN);
        assert_eq!(search, r#""ERROR|FATAL" or "WARN""#);
        assert_eq!(
            checked_filters(&search, &filters, BOOLEAN),
            [true, false, true]
        );
        assert_eq!(checked_filters("", &filters, REGEX), [false, false, false]);
    }

    #[test]
    fn boolean_filters_are_kept_as_expressions() {
        // variar/klogg#847: checking a filter that is a boolean expression
        // must not quote it.
        let filters = [
            filter("Expr", r#"("a" or "b") and not("c")"#, true),
            filter("Warn", "WARN", true),
        ];
        let search = from_filters([&filters[0]], BOOLEAN);
        assert_eq!(search, r#"(("a" or "b") and not("c"))"#);
        let search = from_filters([&filters[0], &filters[1]], BOOLEAN);
        assert_eq!(search, r#"(("a" or "b") and not("c")) or "WARN""#);
        assert_eq!(checked_filters(&search, &filters, BOOLEAN), [true, true]);
        let search = from_filters([&filters[1], &filters[0]], BOOLEAN);
        assert_eq!(checked_filters(&search, &filters, BOOLEAN), [true, true]);
        assert_eq!(
            checked_filters(r#""WARN" or "x""#, &filters, BOOLEAN),
            [false, false]
        );
        let p = crate::search::Pattern::regex(&search).boolean();
        let m = crate::search::Matcher::new(&p).unwrap();
        assert!(m.is_match(b"a here"));
        assert!(!m.is_match(b"a and c"));
        assert!(m.is_match(b"WARN c"));
        assert!(!m.is_match(b"none"));
        // Outside boolean mode the filter is used as written, as before.
        assert_eq!(from_filters([&filters[0]], REGEX), filters[0].pattern);
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("kloggr-searches-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Searches::load(&dir), Searches::default());
        let mut s = Searches::default();
        s.add_recent("one");
        s.filters.push(filter("F", "x", false));
        s.save(&dir).unwrap();
        assert_eq!(Searches::load(&dir), s);
        std::fs::write(
            dir.join(SEARCHES_FILE),
            "version = 1\nhistory_size = 1\nhistory = [\"a\", \"b\"]\n[[filters]]\nname = \"n\"\npattern = \"p\"\n",
        )
        .unwrap();
        let s = Searches::load(&dir);
        assert_eq!(s.history, ["a"]);
        assert!(s.filters[0].regex);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
