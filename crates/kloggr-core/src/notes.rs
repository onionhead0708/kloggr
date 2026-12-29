//! Notes on log lines (#56): a text attached to lines, or to part of one,
//! kept per file in the configuration folder.
//!
//! A note is anchored by the byte offset of its first line's start, so it
//! stays on its lines when the file grows and when only part of the file
//! is shown (Open Last, Clear Before). A hash of the line checks that the
//! line is still the same; a note whose line changed is an orphan.
//!
//! Storage: `notes/index.json` lists the files that have notes, and each
//! file's notes are in `notes/<key>.json`. A save reads the file again and
//! merges by note id first (the later change of a note wins; deleted notes
//! stay as tombstones until the file is cleaned), then writes a temporary
//! file and renames it, so that two kloggr processes don't lose notes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::LogFile;

/// The format of the files written; files of a newer one are not read.
const VERSION: u32 = 1;

/// Bytes of the first line kept in a note, to show an orphan's line.
const HEAD_BYTES: usize = 256;

/// How long tombstones of deleted notes are kept, in milliseconds.
const TOMBSTONE_MS: u64 = 30 * 24 * 3600 * 1000;

/// A note on lines of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// Unique, kept across saves and merges.
    pub id: String,
    /// The byte offset in the file where the note's first line starts.
    pub offset: u64,
    /// How many lines the note covers, from the first.
    pub lines: u32,
    /// Columns `[start, end)` for part of a line (one line only).
    pub cols: Option<[u32; 2]>,
    /// FNV-1a hash of the first line's bytes.
    pub hash: u64,
    /// The start of the first line, as text.
    pub head: String,
    /// The first line's number (from 0) when the note was made, in the
    /// view that showed it: only a hint, the offset is what counts.
    pub line_hint: u64,
    /// The note itself.
    pub text: String,
    /// When the note last changed, in milliseconds since 1970.
    pub modified: u64,
    /// Deleted: kept so that a merge doesn't bring the note back.
    pub deleted: bool,
}

impl Default for Note {
    fn default() -> Self {
        Self {
            id: String::new(),
            offset: 0,
            lines: 1,
            cols: None,
            hash: 0,
            head: String::new(),
            line_hint: 0,
            text: String::new(),
            modified: 0,
            deleted: false,
        }
    }
}

/// Where a note is in a snapshot of its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    /// On lines `first..first + count` of the snapshot.
    Lines { first: usize, count: usize },
    /// Before the part of the file shown.
    Hidden,
    /// Its line is not in the file any more.
    Orphan,
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A new note id: the time and a counter, unique within a process, and
/// the process id against other kloggr processes.
fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{:x}-{:x}-{n:x}", now_ms(), std::process::id())
}

impl Note {
    /// A note on `count` lines of `log` from line `first`, or on columns
    /// `cols` of that line; `None` if the line isn't in the snapshot.
    pub fn new(
        log: &LogFile,
        first: usize,
        count: usize,
        cols: Option<std::ops::Range<usize>>,
        text: String,
    ) -> Option<Self> {
        let span = log.index().line_span(first)?;
        let bytes = log.line(first)?;
        let head = log
            .line_text(first)
            .map(|t| {
                let mut end = t.len().min(HEAD_BYTES);
                while !t.is_char_boundary(end) {
                    end -= 1;
                }
                t[..end].to_owned()
            })
            .unwrap_or_default();
        let count = count.clamp(1, log.line_count() - first);
        Some(Self {
            id: new_id(),
            offset: span.start as u64,
            lines: count as u32,
            cols: cols
                .filter(|_| count == 1)
                .map(|c| [c.start as u32, c.end as u32]),
            hash: fnv1a(&bytes),
            head,
            line_hint: first as u64,
            text,
            modified: now_ms(),
            deleted: false,
        })
    }

    /// Where the note is in `log`.
    pub fn resolve(&self, log: &LogFile) -> Anchor {
        let index = log.index();
        if self.offset < index.origin() {
            return Anchor::Hidden;
        }
        let Some(first) = index.line_at_offset(self.offset) else {
            return Anchor::Orphan;
        };
        let starts_here = index
            .line_span(first)
            .is_some_and(|s| s.start as u64 == self.offset);
        let same = log.line(first).is_some_and(|b| fnv1a(&b) == self.hash);
        if !starts_here || !same {
            return Anchor::Orphan;
        }
        let count = (self.lines.max(1) as usize).min(log.line_count() - first);
        Anchor::Lines { first, count }
    }
}

/// The name notes of a file extracted from an archive are kept under
/// (#136): the archive's path, `!`, and the member's path in it with `/`
/// (`/x/logs.zip!/app/app.log`), so they come back when the archive is
/// opened again rather than staying with the temporary copy.
pub fn archive_key(archive: &Path, member: &Path) -> PathBuf {
    let member: Vec<String> = member
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    PathBuf::from(format!("{}!/{}", archive.display(), member.join("/")))
}

/// Merges two versions of a file's notes by id: of two versions of a note,
/// the later change wins. Old tombstones are dropped.
pub fn merge(ours: Vec<Note>, theirs: Vec<Note>) -> Vec<Note> {
    let mut by_id: BTreeMap<String, Note> = BTreeMap::new();
    for note in theirs.into_iter().chain(ours) {
        match by_id.get(&note.id) {
            Some(old) if old.modified > note.modified => {}
            _ => {
                by_id.insert(note.id.clone(), note);
            }
        }
    }
    let now = now_ms();
    let mut notes: Vec<Note> = by_id
        .into_values()
        .filter(|n| !n.deleted || now.saturating_sub(n.modified) < TOMBSTONE_MS)
        .collect();
    notes.sort_by_key(|n| (n.offset, n.modified));
    notes
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct NotesFile {
    version: u32,
    path: PathBuf,
    notes: Vec<Note>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Index {
    version: u32,
    files: BTreeMap<String, IndexEntry>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct IndexEntry {
    path: PathBuf,
    /// When the file's notes were last loaded or saved, in seconds.
    used: u64,
}

/// Notes kept in `<config>/notes`.
#[derive(Debug, Clone)]
pub struct NotesStore {
    dir: PathBuf,
}

impl NotesStore {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            dir: config_dir.join("notes"),
        }
    }

    /// The name of a file's notes file.
    fn key(path: &Path) -> String {
        format!("{:016x}", fnv1a(path.to_string_lossy().as_bytes()))
    }

    fn notes_path(&self, path: &Path) -> PathBuf {
        self.dir.join(format!("{}.json", Self::key(path)))
    }

    fn read_notes(&self, path: &Path) -> Vec<Note> {
        let Ok(text) = std::fs::read_to_string(self.notes_path(path)) else {
            return Vec::new();
        };
        match serde_json::from_str::<NotesFile>(&text) {
            Ok(f) if f.version <= VERSION && f.path == path => f.notes,
            Ok(_) => Vec::new(),
            Err(e) => {
                tracing::warn!("cannot read the notes of {}: {e}", path.display());
                Vec::new()
            }
        }
    }

    /// The notes of `path`, deleted ones included (see [`Note::deleted`]).
    pub fn load(&self, path: &Path) -> Vec<Note> {
        let notes = self.read_notes(path);
        if !notes.is_empty() {
            self.touch(path, false);
        }
        notes
    }

    /// Saves `notes` of `path`, merged with what is on disk; returns the
    /// merged notes (another process may have added some).
    pub fn save(&self, path: &Path, notes: &[Note]) -> std::io::Result<Vec<Note>> {
        std::fs::create_dir_all(&self.dir)?;
        let merged = merge(notes.to_vec(), self.read_notes(path));
        let file = NotesFile {
            version: VERSION,
            path: path.to_path_buf(),
            notes: merged.clone(),
        };
        write_atomic(
            &self.notes_path(path),
            &serde_json::to_string_pretty(&file)?,
        )?;
        self.touch(path, merged.is_empty());
        Ok(merged)
    }

    /// Records in the index that `path`'s notes were used now, or removes
    /// it (and its notes file) when it has none left.
    fn touch(&self, path: &Path, remove: bool) {
        let index_path = self.dir.join("index.json");
        let mut index: Index = std::fs::read_to_string(&index_path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let key = Self::key(path);
        if remove {
            index.files.remove(&key);
            let _ = std::fs::remove_file(self.notes_path(path));
        } else {
            index.files.insert(
                key,
                IndexEntry {
                    path: path.to_path_buf(),
                    used: now_ms() / 1000,
                },
            );
        }
        index.version = VERSION;
        let written = serde_json::to_string_pretty(&index)
            .map_err(std::io::Error::other)
            .and_then(|t| write_atomic(&index_path, &t));
        if let Err(e) = written {
            tracing::warn!("cannot write the notes index: {e}");
        }
    }

    /// Deletes the notes of files not used for `days` days (0: never),
    /// except those of `open` files. Returns how many files went.
    pub fn clean(&self, days: u32, open: &[PathBuf]) -> usize {
        if days == 0 {
            return 0;
        }
        let index_path = self.dir.join("index.json");
        let Some(mut index) = std::fs::read_to_string(&index_path)
            .ok()
            .and_then(|t| serde_json::from_str::<Index>(&t).ok())
        else {
            return 0;
        };
        let limit = (now_ms() / 1000).saturating_sub(u64::from(days) * 24 * 3600);
        let old: Vec<String> = index
            .files
            .iter()
            .filter(|(_, e)| e.used < limit && !open.contains(&e.path))
            .map(|(k, _)| k.clone())
            .collect();
        for key in &old {
            index.files.remove(key);
            let _ = std::fs::remove_file(self.dir.join(format!("{key}.json")));
        }
        if !old.is_empty()
            && let Ok(text) = serde_json::to_string_pretty(&index)
        {
            let _ = write_atomic(&index_path, &text);
        }
        old.len()
    }
}

/// Writes `text` to a temporary file next to `path`, then renames it.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// One note in an export: where it is (the line number, from 1, in the
/// view it was exported from, and the byte offset in the file), the noted
/// text and the note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exported {
    pub line: Option<u64>,
    pub lines: u32,
    pub offset: u64,
    pub columns: Option<[u32; 2]>,
    pub text: String,
    pub note: String,
}

/// The JSON of File > notes export: the file's path and its notes.
pub fn export_json(path: &Path, notes: &[Exported]) -> String {
    #[derive(Serialize)]
    struct Export<'a> {
        file: &'a Path,
        notes: &'a [Exported],
    }
    serde_json::to_string_pretty(&Export { file: path, notes }).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kloggr-notes-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn anchors_follow_the_file() {
        let dir = temp("anchor");
        let path = dir.join("a.log");
        std::fs::write(&path, "zero\none\ntwo\nthree\n").unwrap();
        let log = LogFile::open(&path).unwrap();
        let note = Note::new(&log, 1, 2, None, "look".into()).unwrap();
        assert_eq!((note.offset, note.lines, note.head.as_str()), (5, 2, "one"));
        assert_eq!(note.resolve(&log), Anchor::Lines { first: 1, count: 2 });
        let part = Note::new(&log, 2, 1, Some(1..3), String::new()).unwrap();
        assert_eq!(part.cols, Some([1, 3]));

        // Grown: the same lines.
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"four\n")
            .unwrap();
        let log = LogFile::open(&path).unwrap();
        assert_eq!(note.resolve(&log), Anchor::Lines { first: 1, count: 2 });
        // A part from line 2 on: the note's first line is hidden; a note on
        // line 2 is on the part's line 0.
        let cut = log.starting_at_line(2);
        assert_eq!(note.resolve(&cut), Anchor::Hidden);
        assert_eq!(part.resolve(&cut), Anchor::Lines { first: 0, count: 1 });
        // Rewritten: an orphan.
        std::fs::write(&path, "zero\nONE\ntwo\n").unwrap();
        let log = LogFile::open(&path).unwrap();
        assert_eq!(note.resolve(&log), Anchor::Orphan);
        std::fs::write(&path, "z\n").unwrap();
        let log = LogFile::open(&path).unwrap();
        assert_eq!(note.resolve(&log), Anchor::Orphan);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn merge_keeps_the_later_change() {
        let note = |id: &str, text: &str, modified| Note {
            id: id.into(),
            text: text.into(),
            modified: now_ms() - 1000 + modified,
            ..Note::default()
        };
        let ours = vec![note("a", "mine", 5), note("b", "new", 1)];
        let theirs = vec![note("a", "theirs", 3), note("c", "other window", 2)];
        let merged = merge(ours, theirs);
        let mut texts: Vec<_> = merged
            .iter()
            .map(|n| (n.id.as_str(), n.text.as_str()))
            .collect();
        texts.sort();
        assert_eq!(texts, [("a", "mine"), ("b", "new"), ("c", "other window")]);
        // A deletion wins when later; old tombstones go.
        let gone = Note {
            deleted: true,
            ..note("a", "", 9)
        };
        let merged = merge(vec![gone], merged);
        assert!(merged.iter().any(|n| n.id == "a" && n.deleted));
        let old = Note {
            deleted: true,
            modified: 1,
            ..note("x", "", 0)
        };
        assert!(merge(vec![old], Vec::new()).is_empty());
    }

    #[test]
    fn store_saves_merges_and_cleans() {
        let dir = temp("store");
        let store = NotesStore::new(&dir);
        let log_path = dir.join("app.log");
        assert!(store.load(&log_path).is_empty());
        let a = Note {
            id: "a".into(),
            text: "first".into(),
            modified: now_ms(),
            ..Note::default()
        };
        store.save(&log_path, std::slice::from_ref(&a)).unwrap();
        // Another process saves its own note: both are kept.
        let b = Note {
            id: "b".into(),
            ..a.clone()
        };
        let merged = store.save(&log_path, &[b]).unwrap();
        assert_eq!(merged.len(), 2);
        assert_eq!(store.load(&log_path).len(), 2);
        // No temporary files left.
        let names: Vec<String> = std::fs::read_dir(dir.join("notes"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| n.ends_with(".json")), "{names:?}");
        assert_eq!(names.len(), 2);

        // Not cleaned while open, nor with 0 days; cleaned when old.
        assert_eq!(store.clean(0, &[]), 0);
        assert_eq!(store.clean(30, &[]), 0, "just used");
        let index = dir.join("notes/index.json");
        let text = std::fs::read_to_string(&index).unwrap();
        let mut parsed: Index = serde_json::from_str(&text).unwrap();
        for e in parsed.files.values_mut() {
            e.used = 0;
        }
        std::fs::write(&index, serde_json::to_string(&parsed).unwrap()).unwrap();
        assert_eq!(store.clean(30, std::slice::from_ref(&log_path)), 0);
        assert_eq!(store.clean(30, &[]), 1);
        assert!(store.load(&log_path).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn archive_keys() {
        let key = archive_key(Path::new("/x/logs.zip"), Path::new("app/app.log"));
        assert_eq!(key, PathBuf::from("/x/logs.zip!/app/app.log"));
        assert_eq!(key.file_name().unwrap(), "app.log");
        // Notes saved under the key come back with it.
        let dir = temp("archive-key");
        let store = NotesStore::new(&dir);
        let note = Note {
            id: "a".into(),
            text: "kept".into(),
            ..Note::default()
        };
        store.save(&key, &[note]).unwrap();
        assert_eq!(store.load(&key)[0].text, "kept");
        assert!(store.load(Path::new("/x/logs.zip")).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn export() {
        let json = export_json(
            Path::new("/var/log/a.log"),
            &[Exported {
                line: Some(12),
                lines: 1,
                offset: 345,
                columns: Some([4, 9]),
                text: "ERROR".into(),
                note: "why?".into(),
            }],
        );
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["notes"][0]["line"], 12);
        assert_eq!(value["notes"][0]["offset"], 345);
        assert_eq!(value["file"], "/var/log/a.log");
    }
}
