//! Tools > Import from klogg… (#133): klogg's own settings files, for
//! someone moving from klogg to kloggr.
//!
//! klogg keeps its settings in two `QSettings` files (`PersistentInfo`,
//! `src/settings/src/persistentinfo.cpp`, GPLv3, Copyright (C) 2016 Nicolas
//! Bonnefon, Anton Filimonov and other contributors):
//! - the application settings, `klogg.ini` on Windows and `klogg.conf`
//!   elsewhere, which hold the highlighters (`HighlighterSetCollection`)
//!   and the predefined filters (`PredefinedFiltersCollection`), and
//! - the session settings, `klogg_session.ini` / `.conf` next to it, which
//!   hold the search history (`SavedSearches`).
//!
//! Both are INI files, except on macOS, where Qt's native format is a
//! property list (`~/Library/Preferences/com.klogg.klogg.plist`). Only the
//! highlighters, the filters and the history are read: klogg's options and
//! shortcuts are not mapped (decision in `docs/decisions/`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::bundle::SettingsBundle;
use crate::highlight::klogg_conf;
use crate::qt_ini::{Ini, escape};
use crate::searches::klogg_filters;

/// klogg: `SavedSearches::SAVEDSEARCHES_VERSION`.
const SAVED_SEARCHES_VERSION: i64 = 1;

#[derive(Debug, thiserror::Error)]
pub enum KloggImportError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("not a property list: {0}")]
    Plist(String),
    #[error("no highlighters, filters or search history found")]
    Empty,
}

/// The settings read, and the files they came from.
#[derive(Debug)]
pub struct KloggSettings {
    pub bundle: SettingsBundle,
    pub files: Vec<PathBuf>,
}

/// klogg's application settings file on this computer, if it exists
/// (portable installs keep theirs next to `klogg.exe`: pick it by hand).
pub fn default_path() -> Option<PathBuf> {
    candidates().into_iter().find(|p| p.is_file())
}

/// Where klogg keeps its application settings (Qt's `UserScope` paths).
fn candidates() -> Vec<PathBuf> {
    let home = std::env::home_dir();
    if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .map(|d| vec![PathBuf::from(d).join("klogg").join("klogg.ini")])
            .unwrap_or_default()
    } else if cfg!(target_os = "macos") {
        home.map(|h| vec![h.join("Library/Preferences/com.klogg.klogg.plist")])
            .unwrap_or_default()
    } else {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home.map(|h| h.join(".config")));
        config
            .map(|c| vec![c.join("klogg").join("klogg.conf")])
            .unwrap_or_default()
    }
}

/// The session settings file next to `app` (`klogg.ini` →
/// `klogg_session.ini`, `com.klogg.klogg.plist` →
/// `com.klogg.klogg_session.plist`).
pub fn session_path(app: &Path) -> PathBuf {
    let name = app.file_name().map(|n| n.to_string_lossy().into_owned());
    let renamed = match name.as_deref() {
        Some(n) if n.ends_with(".plist") => {
            format!("{}_session.plist", n.trim_end_matches(".plist"))
        }
        Some(n) => match n.rsplit_once('.') {
            Some((stem, ext)) => format!("{stem}_session.{ext}"),
            None => format!("{n}_session"),
        },
        None => "klogg_session.conf".to_owned(),
    };
    app.with_file_name(renamed)
}

/// Reads klogg's settings from `app` (and the session file next to it, if
/// there is one).
pub fn read_files(app: &Path) -> Result<KloggSettings, KloggImportError> {
    let app_ini = read_ini(app)?;
    let session = session_path(app);
    let mut files = vec![app.to_path_buf()];
    let session_ini = match session.is_file() && session != app {
        true => match read_ini(&session) {
            Ok(ini) => {
                files.push(session);
                Some(ini)
            }
            Err(e) => {
                tracing::warn!("klogg session settings {}: {e}", session.display());
                None
            }
        },
        false => None,
    };
    let bundle = read(&app_ini, session_ini.as_ref());
    if !bundle.parts().any() {
        return Err(KloggImportError::Empty);
    }
    Ok(KloggSettings { bundle, files })
}

/// One file, INI or property list (by its first bytes).
fn read_ini(path: &Path) -> Result<Ini, KloggImportError> {
    let bytes = std::fs::read(path)?;
    if bytes.starts_with(b"bplist") || bytes.starts_with(b"<?xml") {
        return plist_ini(&bytes);
    }
    Ok(Ini::parse(&String::from_utf8_lossy(&bytes)))
}

/// klogg's settings as kloggr reads them: highlighters, filters and history
/// (the options are not mapped). `session` is the session file, where klogg
/// keeps the history; older klogg versions kept everything in one file.
pub(crate) fn read(app: &Ini, session: Option<&Ini>) -> SettingsBundle {
    let highlighters = app
        .contains("HighlighterSetCollection/version")
        .then(|| klogg_conf::import_ini(app));
    let filters = klogg_filters(app);
    let history = session.and_then(history).or_else(|| history(app));
    SettingsBundle::from_parts(highlighters, filters, history)
}

/// The search history, most recent first (klogg:
/// `SavedSearches::retrieveFromStorage`).
fn history(ini: &Ini) -> Option<Vec<String>> {
    let group = "SavedSearches";
    if ini.int(&format!("{group}/version"))? != SAVED_SEARCHES_VERSION {
        return None;
    }
    let mut seen = Vec::new();
    for prefix in ini.array(&format!("{group}/searchHistory")) {
        if let Some(s) = ini.string(&format!("{prefix}/string"))
            && !s.is_empty()
            && !seen.contains(&s)
        {
            seen.push(s);
        }
    }
    Some(seen)
}

/// A property list written by Qt on macOS, as INI settings: its keys are
/// Qt's keys with `/` and `.` swapped (and a literal `.` as `·`:
/// `qsettings_mac.cpp`, `rotateSlashesDotsAndMiddots`), its values strings,
/// booleans, numbers or arrays (string lists).
fn plist_ini(bytes: &[u8]) -> Result<Ini, KloggImportError> {
    let value = plist::Value::from_reader(std::io::Cursor::new(bytes))
        .map_err(|e| KloggImportError::Plist(e.to_string()))?;
    let dict = value
        .into_dictionary()
        .ok_or_else(|| KloggImportError::Plist("not a dictionary".into()))?;
    let mut map = BTreeMap::new();
    for (key, value) in dict {
        let key: String = key
            .chars()
            .map(|c| match c {
                '.' => '/',
                '·' => '.',
                '/' => '·',
                c => c,
            })
            .collect();
        if let Some(raw) = ini_value(&value) {
            map.insert(key, raw);
        }
    }
    Ok(Ini::from_map(map))
}

/// A plist value as Qt would write it in an INI file.
fn ini_value(value: &plist::Value) -> Option<String> {
    use plist::Value;
    Some(match value {
        Value::String(s) => escape(s),
        Value::Boolean(b) => b.to_string(),
        Value::Integer(i) => i
            .as_signed()
            .map(|n| n.to_string())
            .or_else(|| i.as_unsigned().map(|n| n.to_string()))?,
        Value::Real(r) => r.to_string(),
        Value::Array(items) => {
            let items: Vec<String> = items
                .iter()
                .filter_map(|v| match v {
                    Value::String(s) => Some(escape(s)),
                    other => ini_value(other),
                })
                .collect();
            match items.len() {
                // Qt writes an empty list as `@Invalid()`.
                0 => "@Invalid()".to_owned(),
                // One item keeps a comma, so it reads back as a list.
                1 => format!("{}, ", items[0]),
                _ => items.join(", "),
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// klogg.conf as klogg writes it (`saveToStorage` of the highlighter
    /// set collection and the predefined filters), with options that are
    /// not imported.
    const APP: &str = r#"[General]
mainFont.family=Monospace
view.language=en

[HighlighterSetCollection]
version=2
current=@Invalid()
active_sets={7c1b...}
sets\1\HighlighterSet\version=3
sets\1\HighlighterSet\name=Java
sets\1\HighlighterSet\id={7c1b...}
sets\1\HighlighterSet\highlighters\1\regexp="ERROR, FATAL"
sets\1\HighlighterSet\highlighters\1\ignore_case=false
sets\1\HighlighterSet\highlighters\1\match_only=false
sets\1\HighlighterSet\highlighters\1\use_regex=true
sets\1\HighlighterSet\highlighters\1\variate_colors=false
sets\1\HighlighterSet\highlighters\1\color_variance=15
sets\1\HighlighterSet\highlighters\1\fore_colour=#ffff0000
sets\1\HighlighterSet\highlighters\1\back_colour=#ffffffff
sets\1\HighlighterSet\highlighters\size=1
sets\size=1

[PredefinedFiltersCollection]
version=1
filters\1\name=Errors
filters\1\filter=ERROR|FATAL
filters\1\regex=true
filters\2\name=Done
filters\2\filter=done
filters\2\regex=false
filters\size=2
"#;

    const SESSION: &str = r#"[SavedSearches]
version=1
searchHistory\1\string=timeout
searchHistory\2\string="a, b"
searchHistory\3\string=C:\\logs
searchHistory\4\string=timeout
searchHistory\size=4
historySize=50
"#;

    #[test]
    fn reads_highlighters_filters_and_history() {
        let bundle = read(&Ini::parse(APP), Some(&Ini::parse(SESSION)));
        assert!(bundle.options.is_none(), "options are not mapped");
        let sets = bundle.highlighters.as_ref().unwrap();
        assert_eq!(sets.sets.len(), 1);
        assert_eq!(sets.sets[0].name, "Java");
        assert_eq!(sets.sets[0].highlighters[0].pattern, "ERROR, FATAL");
        let filters = bundle.filters.as_ref().unwrap();
        assert_eq!(filters.len(), 2);
        assert_eq!(filters[0].pattern, "ERROR|FATAL");
        assert!(!filters[1].regex);
        assert_eq!(
            bundle.history.as_deref(),
            Some(&["timeout".to_owned(), "a, b".into(), "C:\\logs".into()][..]),
            "most recent first, duplicates dropped"
        );
    }

    #[test]
    fn history_from_the_app_file_of_older_versions() {
        let both = format!("{APP}\n{SESSION}");
        let bundle = read(&Ini::parse(&both), None);
        assert_eq!(bundle.history.map(|h| h.len()), Some(3));
        let none = read(&Ini::parse(APP), None);
        assert!(none.history.is_none());
    }

    #[test]
    fn unknown_versions_and_empty_files() {
        let newer = SESSION.replace("version=1", "version=2");
        assert!(history(&Ini::parse(&newer)).is_none());
        let empty = read(&Ini::parse("[General]\nmainFont.family=Mono\n"), None);
        assert!(!empty.parts().any());
    }

    #[test]
    fn session_file_names() {
        let cases = [
            (
                "C:/Users/a/AppData/Roaming/klogg/klogg.ini",
                "klogg_session.ini",
            ),
            ("/home/a/.config/klogg/klogg.conf", "klogg_session.conf"),
            (
                "/Users/a/Library/Preferences/com.klogg.klogg.plist",
                "com.klogg.klogg_session.plist",
            ),
        ];
        for (app, session) in cases {
            assert_eq!(session_path(Path::new(app)).file_name().unwrap(), session);
        }
    }

    #[test]
    fn files_on_disk() {
        let dir = std::env::temp_dir().join(format!("kloggr-klogg-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = dir.join("klogg.conf");
        std::fs::write(&app, APP).unwrap();
        let only_app = read_files(&app).unwrap();
        assert_eq!(only_app.files, std::slice::from_ref(&app));
        assert!(only_app.bundle.history.is_none());
        std::fs::write(dir.join("klogg_session.conf"), SESSION).unwrap();
        let both = read_files(&app).unwrap();
        assert_eq!(both.files.len(), 2);
        assert_eq!(both.bundle.history.map(|h| h.len()), Some(3));
        let empty = dir.join("other.conf");
        std::fs::write(&empty, "[General]\nx=1\n").unwrap();
        assert!(matches!(read_files(&empty), Err(KloggImportError::Empty)));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The same settings as Qt writes them on macOS: a property list with
    /// dotted keys (written here as XML; klogg's is binary, read the same).
    #[test]
    fn macos_property_list() {
        let mut dict = plist::Dictionary::new();
        let s = |v: &str| plist::Value::String(v.into());
        let key = "HighlighterSetCollection.sets.1.HighlighterSet.";
        dict.insert("HighlighterSetCollection.version".into(), 2.into());
        dict.insert("HighlighterSetCollection.sets.size".into(), 1.into());
        dict.insert(
            "HighlighterSetCollection.active_sets".into(),
            plist::Value::Array(vec![s("{id}")]),
        );
        dict.insert(format!("{key}version"), 3.into());
        dict.insert(format!("{key}name"), s("Web·server"));
        dict.insert("General.view·language".into(), s("en"));
        dict.insert(format!("{key}id"), s("{id}"));
        dict.insert(format!("{key}highlighters.size"), 1.into());
        let h = format!("{key}highlighters.1.");
        dict.insert(format!("{h}regexp"), s("ERROR, FATAL"));
        dict.insert(format!("{h}use_regex"), true.into());
        dict.insert(format!("{h}fore_colour"), s("#ffff0000"));
        dict.insert("PredefinedFiltersCollection.version".into(), 1.into());
        dict.insert("PredefinedFiltersCollection.filters.size".into(), 1.into());
        dict.insert(
            "PredefinedFiltersCollection.filters.1.name".into(),
            s("Errors"),
        );
        dict.insert(
            "PredefinedFiltersCollection.filters.1.filter".into(),
            s("ERROR"),
        );
        dict.insert(
            "PredefinedFiltersCollection.filters.1.regex".into(),
            false.into(),
        );
        dict.insert("SavedSearches.version".into(), 1.into());
        dict.insert("SavedSearches.searchHistory.size".into(), 1.into());
        dict.insert(
            "SavedSearches.searchHistory.1.string".into(),
            s("@timeout, \"x\""),
        );
        let mut bytes = Vec::new();
        plist::Value::Dictionary(dict)
            .to_writer_xml(&mut bytes)
            .unwrap();

        let ini = plist_ini(&bytes).unwrap();
        let bundle = read(&ini, None);
        let sets = bundle.highlighters.unwrap();
        assert_eq!(
            sets.sets[0].name, "Web·server",
            "values are kept as they are"
        );
        assert!(
            ini.contains("General/view.language"),
            "· in a key is a literal dot"
        );
        assert_eq!(sets.sets[0].highlighters[0].pattern, "ERROR, FATAL");
        assert_eq!(sets.active, ["{id}"]);
        let filters = bundle.filters.unwrap();
        assert_eq!(
            (filters[0].pattern.as_str(), filters[0].regex),
            ("ERROR", false)
        );
        assert_eq!(bundle.history.unwrap(), ["@timeout, \"x\""]);
        assert!(plist_ini(b"<?xml nonsense").is_err());
    }
}
