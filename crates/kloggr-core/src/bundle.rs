//! Settings bundles: kloggr's settings in one TOML file, to move them to
//! another computer or keep a copy (issue #76; klogg only exports its
//! highlighters and its predefined filters, each to its own file).
//!
//! A bundle holds any of: the options with the shortcuts (`settings.toml`),
//! the highlighters with the color label and Color Lines styles
//! (`highlighters.toml`), the predefined filters and the search history
//! (`searches.toml`). Each part is stored as the file stores it, so a
//! bundle reads like those files. The session (open files, recent files,
//! favorites, windows) is never included: it names this computer's files.

use serde::{Deserialize, Serialize};

use crate::highlight::HighlighterSets;
use crate::options::Options;
use crate::searches::{PredefinedFilter, Searches};

/// Newest format written.
const VERSION: u32 = 1;

/// The parts of the settings a bundle can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    pub options: bool,
    pub highlighters: bool,
    pub filters: bool,
    pub history: bool,
}

impl Default for Parts {
    /// What Export offers checked: everything but the search history.
    fn default() -> Self {
        Self {
            options: true,
            highlighters: true,
            filters: true,
            history: false,
        }
    }
}

impl Parts {
    pub fn any(&self) -> bool {
        self.options || self.highlighters || self.filters || self.history
    }
}

/// One bundle file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SettingsBundle {
    version: u32,
    /// The kloggr that wrote it, for information.
    pub kloggr_version: String,
    pub filters: Option<Vec<PredefinedFilter>>,
    pub history: Option<Vec<String>>,
    pub options: Option<Options>,
    pub highlighters: Option<HighlighterSets>,
}

#[derive(Debug, thiserror::Error)]
pub enum BundleError {
    #[error("not a kloggr settings file: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("made by a newer kloggr (format {0})")]
    NewerVersion(u32),
    #[error("it holds no settings")]
    Empty,
    #[error("cannot write the settings: {0}")]
    Serialize(#[from] toml::ser::Error),
}

/// How an import treats the highlighters, filters and history already
/// there. The options are always replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merge {
    /// Keep them and add the imported ones that are new.
    Add,
    /// Replace them with the imported ones.
    Replace,
}

/// What an import changed, for its message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Imported {
    pub options: bool,
    /// Highlighter sets added (or, replacing, now there).
    pub highlighter_sets: Option<usize>,
    pub filters: Option<usize>,
    pub history: Option<usize>,
}

impl SettingsBundle {
    /// The `parts` of the current settings.
    pub fn export(
        parts: Parts,
        options: &Options,
        highlighters: &HighlighterSets,
        searches: &Searches,
    ) -> Self {
        Self {
            version: VERSION,
            kloggr_version: env!("CARGO_PKG_VERSION").to_owned(),
            options: parts.options.then(|| options.clone()),
            highlighters: parts.highlighters.then(|| highlighters.clone()),
            filters: parts.filters.then(|| searches.filters.clone()),
            history: parts.history.then(|| searches.history.clone()),
        }
    }

    /// A bundle of highlighters, filters and history from elsewhere
    /// (klogg's settings, `klogg_import`), without options.
    pub fn from_parts(
        highlighters: Option<HighlighterSets>,
        filters: Option<Vec<PredefinedFilter>>,
        history: Option<Vec<String>>,
    ) -> Self {
        Self {
            version: VERSION,
            kloggr_version: String::new(),
            options: None,
            highlighters,
            filters,
            history,
        }
    }

    pub fn to_toml(&self) -> Result<String, BundleError> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Reads a bundle. A part in a format this kloggr doesn't know (from a
    /// newer kloggr) is dropped, with a warning; the others are kept.
    pub fn parse(text: &str) -> Result<Self, BundleError> {
        let mut bundle: Self = toml::from_str(text)?;
        if bundle.version > VERSION {
            return Err(BundleError::NewerVersion(bundle.version));
        }
        if bundle.options.as_ref().is_some_and(|o| !o.known_version()) {
            tracing::warn!("settings bundle: options in an unknown format, skipped");
            bundle.options = None;
        }
        if bundle
            .highlighters
            .as_ref()
            .is_some_and(|h| !h.known_version())
        {
            tracing::warn!("settings bundle: highlighters in an unknown format, skipped");
            bundle.highlighters = None;
        }
        if let Some(o) = &mut bundle.options {
            o.sanitize();
        }
        if let Some(h) = &mut bundle.highlighters {
            h.sanitize();
        }
        if !bundle.parts().any() {
            return Err(BundleError::Empty);
        }
        Ok(bundle)
    }

    /// The parts it holds.
    pub fn parts(&self) -> Parts {
        Parts {
            options: self.options.is_some(),
            highlighters: self.highlighters.is_some(),
            filters: self.filters.is_some(),
            history: self.history.is_some(),
        }
    }

    /// Applies the `parts` it holds to the settings.
    pub fn apply(
        &self,
        parts: Parts,
        merge: Merge,
        options: &mut Options,
        highlighters: &mut HighlighterSets,
        searches: &mut Searches,
    ) -> Imported {
        let mut done = Imported::default();
        if parts.options
            && let Some(o) = &self.options
        {
            *options = o.clone();
            done.options = true;
        }
        if parts.highlighters
            && let Some(h) = &self.highlighters
        {
            done.highlighter_sets = Some(match merge {
                Merge::Replace => {
                    *highlighters = h.clone();
                    h.sets.len()
                }
                Merge::Add => {
                    let before: Vec<String> =
                        highlighters.sets.iter().map(|s| s.id.clone()).collect();
                    let added = highlighters.merge_sets(h.sets.clone());
                    // Sets added keep being active if they were.
                    let new_active: Vec<String> = h
                        .active
                        .iter()
                        .filter(|id| {
                            !before.contains(id) && highlighters.sets.iter().any(|s| &s.id == *id)
                        })
                        .cloned()
                        .collect();
                    highlighters.active.extend(new_active);
                    highlighters.sanitize();
                    added
                }
            });
        }
        if parts.filters
            && let Some(filters) = &self.filters
        {
            done.filters = Some(match merge {
                Merge::Replace => {
                    searches.filters = filters.clone();
                    filters.len()
                }
                Merge::Add => {
                    let mut added = 0;
                    for f in filters {
                        let known = searches
                            .filters
                            .iter()
                            .any(|g| g.pattern == f.pattern && g.regex == f.regex);
                        if !known {
                            searches.filters.push(f.clone());
                            added += 1;
                        }
                    }
                    added
                }
            });
        }
        if parts.history
            && let Some(history) = &self.history
        {
            let before = searches.history.len();
            match merge {
                Merge::Replace => searches.history = history.clone(),
                // This computer's searches stay first (most recent).
                Merge::Add => {
                    for h in history {
                        if !searches.history.contains(h) {
                            searches.history.push(h.clone());
                        }
                    }
                }
            }
            searches.trim();
            done.history = Some(match merge {
                Merge::Replace => searches.history.len(),
                Merge::Add => searches.history.len().saturating_sub(before),
            });
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::HighlighterSet;

    fn set(name: &str) -> HighlighterSet {
        HighlighterSet::new(name)
    }

    fn filter(name: &str, pattern: &str) -> PredefinedFilter {
        PredefinedFilter {
            name: name.into(),
            pattern: pattern.into(),
            regex: true,
            group: String::new(),
        }
    }

    fn settings() -> (Options, HighlighterSets, Searches) {
        let mut options = Options::default();
        options.view.font_size = Some(15.0);
        options
            .shortcuts
            .insert("mainwindow.open".into(), vec!["ctrl-shift-o".into()]);
        let mut highlighters = HighlighterSets::default();
        let java = set("Java");
        highlighters.active.push(java.id.clone());
        highlighters.sets.push(java);
        let mut searches = Searches::default();
        searches.filters.push(filter("Errors", "ERROR|FATAL"));
        searches.add_recent("timeout");
        (options, highlighters, searches)
    }

    /// Everything round-trips; the history only when asked for.
    #[test]
    fn round_trip() {
        let (options, highlighters, searches) = settings();
        let bundle = SettingsBundle::export(Parts::default(), &options, &highlighters, &searches);
        let text = bundle.to_toml().unwrap();
        assert!(text.contains("kloggr_version"), "{text}");
        let read = SettingsBundle::parse(&text).unwrap();
        assert_eq!(read, bundle);
        assert_eq!(read.parts(), Parts::default());
        assert_eq!(read.options.unwrap().shortcuts, options.shortcuts);
        assert_eq!(read.highlighters.unwrap().sets[0].name, "Java");
        assert_eq!(read.history, None);

        let all = Parts {
            history: true,
            ..Parts::default()
        };
        let text = SettingsBundle::export(all, &options, &highlighters, &searches)
            .to_toml()
            .unwrap();
        let read = SettingsBundle::parse(&text).unwrap();
        assert_eq!(read.history.as_deref(), Some(&["timeout".to_owned()][..]));
    }

    /// Only the parts present change; the options are replaced, the rest
    /// added to or replaced.
    #[test]
    fn apply_adds_or_replaces() {
        let (options, highlighters, searches) = settings();
        let only_highlighters = Parts {
            options: false,
            filters: false,
            ..Parts::default()
        };
        let bundle = SettingsBundle::export(only_highlighters, &options, &highlighters, &searches);
        let bundle = SettingsBundle::parse(&bundle.to_toml().unwrap()).unwrap();

        let mut mine = (
            Options::default(),
            HighlighterSets::default(),
            Searches::default(),
        );
        mine.1.sets.push(set("Mine"));
        mine.2.filters.push(filter("Mine", "x"));
        let done = bundle.apply(
            Parts {
                history: true,
                ..Parts::default()
            },
            Merge::Add,
            &mut mine.0,
            &mut mine.1,
            &mut mine.2,
        );
        assert_eq!(
            done,
            Imported {
                highlighter_sets: Some(1),
                ..Imported::default()
            }
        );
        assert_eq!(mine.0, Options::default(), "options untouched");
        let names: Vec<_> = mine.1.sets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Mine", "Java"]);
        assert_eq!(mine.1.active, [highlighters.sets[0].id.clone()]);
        assert_eq!(mine.2.filters.len(), 1);
        // Again: nothing new.
        let again = bundle.apply(
            Parts::default(),
            Merge::Add,
            &mut mine.0,
            &mut mine.1,
            &mut mine.2,
        );
        assert_eq!(again.highlighter_sets, Some(0));

        let full = SettingsBundle::export(
            Parts {
                history: true,
                ..Parts::default()
            },
            &options,
            &highlighters,
            &searches,
        );
        let mut other = Searches::default();
        other.filters.push(filter("Errors", "ERROR|FATAL"));
        other.filters.push(filter("Mine", "x"));
        other.add_recent("mine");
        let mut o = Options::default();
        let mut h = HighlighterSets::default();
        let done = full.apply(Parts::default(), Merge::Add, &mut o, &mut h, &mut other);
        assert!(done.options);
        assert_eq!(o.view.font_size, Some(15.0));
        assert_eq!(done.filters, Some(0), "same pattern already there");
        assert_eq!(done.history, None, "not asked for");
        let done = full.apply(
            Parts {
                history: true,
                ..Parts::default()
            },
            Merge::Add,
            &mut o,
            &mut h,
            &mut other,
        );
        assert_eq!(done.history, Some(1));
        assert_eq!(other.history, ["mine", "timeout"]);
        // Replacing.
        let done = full.apply(
            Parts {
                history: true,
                ..Parts::default()
            },
            Merge::Replace,
            &mut o,
            &mut h,
            &mut other,
        );
        assert_eq!(done.filters, Some(1));
        assert_eq!(other.filters, searches.filters);
        assert_eq!(other.history, ["timeout"]);
        assert_eq!(h, highlighters);
    }

    /// Unknown fields are ignored; a newer format, a part in a newer
    /// format, or a file with nothing in it are refused or skipped.
    #[test]
    fn foreign_files() {
        let read = SettingsBundle::parse(
            "version = 1\nfuture_field = 3\n[[filters]]\nname = \"E\"\npattern = \"ERROR\"\n",
        )
        .unwrap();
        assert_eq!(read.filters.unwrap()[0].pattern, "ERROR");
        assert!(matches!(
            SettingsBundle::parse("version = 9\nhistory = []"),
            Err(BundleError::NewerVersion(9))
        ));
        assert!(matches!(
            SettingsBundle::parse("version = 1\n[options]\nversion = 99\n"),
            Err(BundleError::Empty)
        ));
        assert!(matches!(
            SettingsBundle::parse("version = 1\n"),
            Err(BundleError::Empty)
        ));
        assert!(matches!(
            SettingsBundle::parse("[[[ not toml"),
            Err(BundleError::Parse(_))
        ));
        // Out-of-range values are dropped as when loading settings.toml.
        let read = SettingsBundle::parse(
            "version = 1\n[options]\nversion = 1\n[options.view]\nfont_size = 900.0\n",
        )
        .unwrap();
        assert_eq!(read.options.unwrap().view.font_size, None);
    }
}
