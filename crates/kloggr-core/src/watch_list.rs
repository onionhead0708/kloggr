//! The watch list (#30): patterns checked against the lines appended to the
//! open files, with actions when one matches (stop following, mark the
//! line, mark the tab, a desktop notification). Not in klogg, whose
//! highlighters only colour lines (klogg issue #674 asked for alerts).
//!
//! The list is global, in `watch.toml` in the configuration folder. Only
//! new lines are checked, never the file as it is opened or reloaded.

use std::ops::Range;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};

use crate::file::LogFile;
use crate::highlight::glob_matches;
use crate::line_index::Cancelled;
use crate::search::{self, Matcher, Pattern};
use crate::settings::{self, SettingsError};

const WATCH_FILE: &str = "watch.toml";

/// Lines a watch marks in a file between restarts, so a flood of matches
/// can't grow the marks without bound.
pub const MAX_MARKS: usize = 10_000;

/// One pattern of the watch list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watch {
    pub on: bool,
    pub pattern: String,
    pub regex: bool,
    pub match_case: bool,
    /// Globs of the files it applies to, separated by `;`; empty: all
    /// files. A glob without `/` is matched against the file name.
    pub files: String,
    /// Follow stops, with the matched line selected.
    pub stop_follow: bool,
    /// The matched lines are marked.
    pub mark_line: bool,
    /// The tab gets the red "new matches" dot, the status bar badge and
    /// the window title mark (#30 part 1).
    pub mark_tab: bool,
    /// A desktop notification.
    pub notify: bool,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            on: true,
            pattern: String::new(),
            regex: false,
            match_case: true,
            files: String::new(),
            stop_follow: false,
            mark_line: true,
            mark_tab: true,
            notify: true,
        }
    }
}

impl Watch {
    pub fn search_pattern(&self) -> Pattern {
        let p = if self.regex {
            Pattern::regex(self.pattern.clone())
        } else {
            Pattern::plain(self.pattern.clone())
        };
        if self.match_case {
            p
        } else {
            p.case_insensitive()
        }
    }

    /// Whether the watch is on and applies to `path`.
    pub fn applies_to(&self, path: &Path) -> bool {
        if !self.on || self.pattern.is_empty() {
            return false;
        }
        let globs: Vec<&str> = self
            .files
            .split(';')
            .map(str::trim)
            .filter(|g| !g.is_empty())
            .collect();
        if globs.is_empty() {
            return true;
        }
        let full = path.to_string_lossy().replace('\\', "/");
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        globs.iter().any(|g| {
            if g.contains('/') || g.contains('\\') {
                glob_matches(g, &full)
            } else {
                glob_matches(g, &name)
            }
        })
    }
}

/// The watch list, as saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchList {
    #[serde(rename = "watch")]
    pub watches: Vec<Watch>,
}

impl WatchList {
    pub fn load(dir: &Path) -> Self {
        settings::load_toml::<Self>(dir, WATCH_FILE).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<(), SettingsError> {
        settings::save_toml(self, dir, WATCH_FILE)
    }

    /// The list as Export writes it.
    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }

    /// A list written by Export.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    /// The watches that apply to `path`, compiled, with their index in the
    /// list. Patterns that don't compile are left out.
    pub fn matchers_for(&self, path: &Path) -> Vec<(usize, Matcher)> {
        self.watches
            .iter()
            .enumerate()
            .filter(|(_, w)| w.applies_to(path))
            .filter_map(|(i, w)| Matcher::new(&w.search_pattern()).ok().map(|m| (i, m)))
            .collect()
    }
}

/// What a watch found in the lines checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchHit {
    /// Its index in the list.
    pub watch: usize,
    /// The first matching lines, at most [`MAX_MARKS`].
    pub lines: Vec<usize>,
    /// All the matching lines.
    pub count: usize,
}

/// Checks `lines` of `log` with each watch; the watches that found
/// something, in the list's order.
pub fn check(
    log: &LogFile,
    watches: &[(usize, Matcher)],
    lines: Range<usize>,
    cancel: &AtomicBool,
) -> Result<Vec<WatchHit>, Cancelled> {
    let mut hits = Vec::new();
    for (watch, matcher) in watches {
        let mut hit = WatchHit {
            watch: *watch,
            lines: Vec::new(),
            count: 0,
        };
        search::search(log, matcher, lines.clone(), cancel, |_, found| {
            hit.count += found.len();
            let room = MAX_MARKS - hit.lines.len();
            hit.lines.extend(found.iter().take(room));
        })?;
        if hit.count > 0 {
            hits.push(hit);
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn watch(pattern: &str) -> Watch {
        Watch {
            pattern: pattern.into(),
            ..Watch::default()
        }
    }

    #[test]
    fn files_and_patterns() {
        let path = PathBuf::from("/var/log/payments-2.log");
        let mut w = watch("OutOfMemory");
        assert!(w.applies_to(&path));
        w.files = "*orders*.log; *payments*.log".into();
        assert!(w.applies_to(&path));
        w.files = "*orders*".into();
        assert!(!w.applies_to(&path));
        w.files = "/var/log/*.log".into();
        assert!(w.applies_to(&path));
        w.files.clear();
        w.on = false;
        assert!(!w.applies_to(&path));
        // An empty pattern watches nothing.
        assert!(!watch("").applies_to(&path));
        let m = Matcher::new(&watch("error").search_pattern()).unwrap();
        assert!(!m.is_match(b"ERROR"));
        let w = Watch {
            match_case: false,
            ..watch("error")
        };
        assert!(
            Matcher::new(&w.search_pattern())
                .unwrap()
                .is_match(b"ERROR")
        );
        let w = Watch {
            regex: true,
            ..watch("a.c")
        };
        assert!(Matcher::new(&w.search_pattern()).unwrap().is_match(b"abc"));
        assert!(
            !Matcher::new(&watch("a.c").search_pattern())
                .unwrap()
                .is_match(b"abc")
        );
    }

    #[test]
    fn checks_a_range() {
        let dir = std::env::temp_dir().join(format!("kloggr-watch-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.log");
        let text: String = (0..20)
            .map(|i| match i % 5 {
                0 => format!("{i} ERROR boom\n"),
                3 => format!("{i} OutOfMemoryError\n"),
                _ => format!("{i} ok\n"),
            })
            .collect();
        std::fs::write(&path, text).unwrap();
        let log = LogFile::open(&path).unwrap();
        let list = WatchList {
            watches: vec![
                watch("ERROR"),
                Watch {
                    on: false,
                    ..watch("ok")
                },
                Watch {
                    files: "other.log".into(),
                    ..watch("ok")
                },
                watch("OutOfMemory"),
                Watch {
                    regex: true,
                    ..watch("(")
                },
            ],
        };
        let matchers = list.matchers_for(&path);
        assert_eq!(matchers.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 3]);
        let never = AtomicBool::new(false);
        let hits = check(&log, &matchers, 8..20, &never).unwrap();
        assert_eq!(
            hits,
            [
                WatchHit {
                    watch: 0,
                    lines: vec![10, 15],
                    count: 2
                },
                WatchHit {
                    watch: 3,
                    lines: vec![8, 13, 18],
                    count: 3
                },
            ]
        );
        assert!(check(&log, &matchers, 11..13, &never).unwrap().is_empty());

        // Saved and read back, and as Export writes it.
        list.save(&dir).unwrap();
        assert_eq!(WatchList::load(&dir), list);
        assert_eq!(WatchList::from_toml(&list.to_toml()).unwrap(), list);
        assert!(WatchList::from_toml("watch = 3").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
