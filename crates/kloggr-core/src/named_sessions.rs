//! Named sessions: sets of open files saved under a name and opened again
//! later, each in its own window (issue #62; klogg issues #178, #515; klogg
//! has only the last session).
//!
//! Each one is a TOML file in the `sessions` folder of the configuration
//! directory, named after the session, holding its windows' tabs with their
//! state, as `session.toml` does. The files can be written by hand or by a
//! script.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::settings::{self, SettingsError, WindowFiles};

/// The folder of the named sessions, in the configuration directory.
pub const SESSIONS_DIR: &str = "sessions";

/// Newest format written.
const VERSION: u32 = 1;

/// One named session (a file in [`SESSIONS_DIR`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamedSession {
    version: u32,
    /// The name shown in File > Sessions (the file name may differ: see
    /// [`file_name`]).
    pub name: String,
    /// Its windows; a session saved from kloggr has one.
    pub windows: Vec<WindowFiles>,
}

impl Default for NamedSession {
    fn default() -> Self {
        Self {
            version: VERSION,
            name: String::new(),
            windows: Vec::new(),
        }
    }
}

impl NamedSession {
    pub fn new(name: &str, window: WindowFiles) -> Self {
        Self {
            name: name.trim().to_owned(),
            windows: vec![window],
            ..Self::default()
        }
    }

    /// How many files its windows hold.
    pub fn file_count(&self) -> usize {
        self.windows.iter().map(|w| w.open_files.len()).sum()
    }
}

/// A session's name as it is saved: trimmed, at most 100 characters, and
/// not empty.
pub fn valid_name(name: &str) -> Option<&str> {
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= 100 && !name.contains(['\n', '\r']))
        .then_some(name)
}

/// The file a session is saved in: its name with the characters that file
/// systems refuse (`/ \ : * ? " < > |`, control characters) replaced by
/// `_`, lowercased so that names differing only by case are the same
/// session on every system.
pub fn file_name(name: &str) -> String {
    let stem: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect();
    // Not hidden, not `.` or `..`.
    let stem = stem.trim_start_matches('.');
    format!("{}.toml", if stem.is_empty() { "_" } else { stem })
}

fn dir_of(config_dir: &Path) -> PathBuf {
    config_dir.join(SESSIONS_DIR)
}

/// Saves `session`, replacing one with the same name.
pub fn save(config_dir: &Path, session: &NamedSession) -> Result<(), SettingsError> {
    settings::save_toml(session, &dir_of(config_dir), &file_name(&session.name))
}

/// The session called `name`, if there is one.
pub fn load(config_dir: &Path, name: &str) -> Option<NamedSession> {
    let mut session: NamedSession = settings::load_toml(&dir_of(config_dir), &file_name(name))?;
    if session.version > VERSION {
        tracing::warn!(
            "ignoring session {name:?}: unknown version {}",
            session.version
        );
        return None;
    }
    if session.name.trim().is_empty() {
        session.name = name.trim().to_owned();
    }
    Some(session)
}

/// Whether a session called `name` exists.
pub fn exists(config_dir: &Path, name: &str) -> bool {
    dir_of(config_dir).join(file_name(name)).is_file()
}

/// Deletes the session called `name`.
pub fn remove(config_dir: &Path, name: &str) -> std::io::Result<()> {
    std::fs::remove_file(dir_of(config_dir).join(file_name(name)))
}

/// The saved sessions, most recently saved first.
pub fn list(config_dir: &Path) -> Vec<NamedSession> {
    let Ok(entries) = std::fs::read_dir(dir_of(config_dir)) else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, NamedSession)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "toml"))
        .filter_map(|e| {
            let modified = e.metadata().and_then(|m| m.modified()).ok()?;
            let stem = e.path().file_stem()?.to_string_lossy().into_owned();
            let mut session: NamedSession =
                toml::from_str(&std::fs::read_to_string(e.path()).ok()?)
                    .inspect_err(|err| tracing::warn!("ignoring {}: {err}", e.path().display()))
                    .ok()?;
            if session.version > VERSION {
                return None;
            }
            if session.name.trim().is_empty() {
                session.name = stem;
            }
            Some((modified, session))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    found.into_iter().map(|(_, s)| s).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{FileContext, OpenFile};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "kloggr-named-sessions-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn window(paths: &[&str]) -> WindowFiles {
        WindowFiles {
            current_file: paths.len() - 1,
            open_files: paths
                .iter()
                .map(|p| OpenFile {
                    path: p.into(),
                    context: FileContext {
                        marks: vec![2],
                        ..FileContext::default()
                    },
                })
                .collect(),
            geometry: None,
        }
    }

    #[test]
    fn file_names() {
        assert_eq!(file_name("payments"), "payments.toml");
        assert_eq!(file_name("  Auth Incident "), "auth incident.toml");
        assert_eq!(file_name("a/b:c*?"), "a_b_c__.toml");
        assert_eq!(file_name("../etc"), "_etc.toml");
        assert_eq!(file_name("..."), "_.toml");
        assert_eq!(valid_name("  x  "), Some("x"));
        assert_eq!(valid_name("   "), None);
        assert_eq!(valid_name(&"x".repeat(101)), None);
    }

    #[test]
    fn save_list_load_remove() {
        let dir = TempDir::new("round-trip");
        assert!(list(&dir.0).is_empty());
        let pay = NamedSession::new("Payments", window(&["/srv/api.log", "/srv/worker.log"]));
        save(&dir.0, &pay).unwrap();
        // Saved a bit later: listed first.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let auth = NamedSession::new("auth/incident", window(&["/var/log/auth.log"]));
        save(&dir.0, &auth).unwrap();
        let names: Vec<_> = list(&dir.0).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["auth/incident", "Payments"]);
        // Found whatever the case of the name.
        let loaded = load(&dir.0, "payments").unwrap();
        assert_eq!(loaded, pay);
        assert_eq!(loaded.file_count(), 2);
        assert_eq!(loaded.windows[0].open_files[1].context.marks, [2]);
        assert!(exists(&dir.0, "PAYMENTS"));
        // Saving under the same name replaces it.
        save(
            &dir.0,
            &NamedSession::new("payments", window(&["/srv/api.log"])),
        )
        .unwrap();
        assert_eq!(load(&dir.0, "Payments").unwrap().file_count(), 1);
        assert_eq!(list(&dir.0).len(), 2);
        remove(&dir.0, "Payments").unwrap();
        assert!(load(&dir.0, "payments").is_none());
        assert_eq!(list(&dir.0).len(), 1);
    }

    #[test]
    fn hand_written_file() {
        let dir = TempDir::new("by-hand");
        std::fs::create_dir_all(dir_of(&dir.0)).unwrap();
        // No name: the file's name is used; unknown keys are ignored.
        std::fs::write(
            dir_of(&dir.0).join("group.toml"),
            "[[windows]]\n[[windows.open_files]]\npath = \"/a.log\"\n\
             [[windows]]\n[[windows.open_files]]\npath = \"/b.log\"\nextra = 1\n",
        )
        .unwrap();
        std::fs::write(dir_of(&dir.0).join("broken.toml"), "[[[").unwrap();
        std::fs::write(dir_of(&dir.0).join("future.toml"), "version = 99\n").unwrap();
        let sessions = list(&dir.0);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].name, "group");
        assert_eq!(sessions[0].windows.len(), 2);
        assert_eq!(load(&dir.0, "group").unwrap().file_count(), 2);
        assert!(load(&dir.0, "future").is_none());
    }
}
