//! kloggr's temporary folder, `kloggr-<pid>` in the system's temporary
//! folder: extracted archives, downloads and pasted text (#188).
//!
//! The app removes it when it quits, but a crash or a kill skips that, and
//! on Windows a file still mapped can't be deleted. So each run holds a lock
//! on a `.lock` file in its folder, and at start removes the folders of
//! earlier runs whose lock is free: their kloggr has ended.
//!
//! The lock is taken on a new file that no one else can see, which is then
//! renamed to `.lock`: a sweep never finds a `.lock` that isn't held yet,
//! and never holds the owner's lock while the owner takes it. A folder
//! without a lock file is being set up, or comes from a kloggr before the
//! lock (one still running after an upgrade): it is removed only once it is
//! a week old.
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

const PREFIX: &str = "kloggr-";
const LOCK: &str = ".lock";
/// Folders without a lock file older than this are removed.
const UNLOCKED_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// A folder changed more recently than this is left alone, even with a free
/// lock: a new run may be setting it up (a reused pid).
const GRACE: Duration = Duration::from_secs(10);

/// This run's folder and its held lock (see [`claim`]).
static HELD: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);

/// The folder of this run, under `parent` (the system's temporary folder).
pub fn path_in(parent: &Path) -> PathBuf {
    parent.join(format!("{PREFIX}{}", std::process::id()))
}

/// Locks this run's folder in `parent`, keeps the lock until [`remove`],
/// and removes the folders of ended runs. Returns the folder.
pub fn claim(parent: &Path) -> std::io::Result<PathBuf> {
    let own = path_in(parent);
    let file = lock(&own)?;
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some((own.clone(), file));
    sweep(parent, &own);
    Ok(own)
}

/// Creates `root` (only its owner may read it, on Unix) and locks its lock
/// file; keep the file open for as long as the folder is in use.
pub fn lock(root: &Path) -> std::io::Result<File> {
    // A sweep may remove a stale folder of the same name (a reused pid)
    // while this one is set up: try again.
    let mut last = None;
    for _ in 0..5 {
        match lock_once(root) {
            Ok(file) => return Ok(file),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(last.expect("tried"))
}

fn lock_once(root: &Path) -> std::io::Result<File> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(root)?;
    // It may have been made before this run took its lock (an archive
    // extracted at start).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700))?;
    }
    let hidden = root.join(format!(
        "{LOCK}.{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&hidden)?;
    // No one else has the file yet: this doesn't wait.
    let locked = file
        .lock()
        .and_then(|()| std::fs::rename(&hidden, root.join(LOCK)));
    if let Err(e) = locked {
        let _ = std::fs::remove_file(&hidden);
        return Err(e);
    }
    Ok(file)
}

/// Removes the folders of ended runs in `parent`, all but `own`; returns
/// how many.
pub fn sweep(parent: &Path, own: &Path) -> usize {
    sweep_with(parent, own, GRACE)
}

fn sweep_with(parent: &Path, own: &Path, grace: Duration) -> usize {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let is_ours = entry
            .file_name()
            .to_str()
            .and_then(|n| n.strip_prefix(PREFIX))
            .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()));
        if !is_ours || path == own || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if ended(&path, grace) && std::fs::remove_dir_all(&path).is_ok() {
            tracing::debug!("removed the temporary folder {}", path.display());
            removed += 1;
        }
    }
    removed
}

/// How long ago `path` was changed.
fn age(path: &Path) -> Option<Duration> {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    SystemTime::now().duration_since(modified).ok()
}

/// Whether the run that made `root` has ended.
fn ended(root: &Path, grace: Duration) -> bool {
    match File::open(root.join(LOCK)) {
        // Free: its kloggr is gone. (The lock is released here on drop.)
        Ok(file) => file.try_lock().is_ok() && age(root).is_some_and(|a| a >= grace),
        Err(_) => age(root).is_some_and(|a| a >= UNLOCKED_AGE),
    }
}

/// Removes `root` when the app quits: everything but the lock file first,
/// then, if that worked, the lock and the folder. On Windows files still
/// mapped can't be deleted: the folder then keeps its lock file, free once
/// this run ends, and the next start removes it.
pub fn remove(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut kept = false;
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name() == LOCK {
            continue;
        }
        let gone = if entry.file_type().is_ok_and(|t| t.is_dir()) {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if let Err(e) = gone {
            tracing::debug!("temporary file kept: {}: {e}", path.display());
            kept = true;
        }
    }
    if kept {
        return;
    }
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if held.as_ref().is_some_and(|(own, _)| own == root) {
        *held = None;
    }
    drop(held);
    let _ = std::fs::remove_file(root.join(LOCK));
    let _ = std::fs::remove_dir(root);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    fn parent(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kloggr-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn removes_the_folders_of_ended_runs_only() {
        let parent = parent("sweep");
        let own = parent.join("kloggr-1");
        let _own_lock = lock(&own).unwrap();
        // A run still going: its lock is held.
        let live = parent.join("kloggr-2");
        let _live_lock = lock(&live).unwrap();
        // An ended run: its lock file is there, not held.
        let ended = parent.join("kloggr-3");
        drop(lock(&ended).unwrap());
        std::fs::write(ended.join("big.log"), "x").unwrap();
        // Without a lock file, new: kept; and folders that aren't kloggr's.
        let recent = parent.join("kloggr-4");
        std::fs::create_dir_all(&recent).unwrap();
        let other = parent.join("kloggr-notes");
        std::fs::create_dir_all(&other).unwrap();

        // Just changed: within the grace period, kept.
        assert_eq!(sweep(&parent, &own), 0);
        assert!(ended.exists());
        assert_eq!(sweep_with(&parent, &own, Duration::ZERO), 1);
        assert!(own.exists() && live.exists() && recent.exists() && other.exists());
        assert!(!ended.exists());
        // Only the lock file is left in a live folder.
        let names: Vec<_> = std::fs::read_dir(&live)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [LOCK]);
        let _ = std::fs::remove_dir_all(&parent);
    }

    /// Runs starting while others sweep (#190's review): a started run's
    /// folder is never removed, and its lock is always taken.
    #[test]
    fn concurrent_sweeps_leave_live_folders() {
        let parent = Arc::new(parent("race"));
        let stop = Arc::new(AtomicBool::new(false));
        let sweepers: Vec<_> = (0..4)
            .map(|_| {
                let (parent, stop) = (parent.clone(), stop.clone());
                std::thread::spawn(move || {
                    let none = parent.join("none");
                    while !stop.load(Ordering::Relaxed) {
                        sweep_with(&parent, &none, Duration::ZERO);
                    }
                })
            })
            .collect();
        for n in 0..300 {
            let root = parent.join(format!("kloggr-{n}"));
            let file = lock(&root).expect("the lock is always taken");
            std::fs::write(root.join("extracted.log"), "x").unwrap();
            for _ in 0..3 {
                std::thread::yield_now();
                assert!(
                    root.join("extracted.log").exists(),
                    "{n}: removed while live"
                );
            }
            // Ended: the next sweeps remove it.
            drop(file);
        }
        stop.store(true, Ordering::Relaxed);
        for s in sweepers {
            s.join().unwrap();
        }
        sweep_with(&parent, &parent.join("none"), Duration::ZERO);
        assert_eq!(std::fs::read_dir(&*parent).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&*parent);
    }

    #[cfg(unix)]
    #[test]
    fn folder_and_lock_are_the_owners_only() {
        use std::os::unix::fs::PermissionsExt;
        let parent = parent("mode");
        let root = parent.join("kloggr-1");
        let _lock = lock(&root).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&root), 0o700);
        assert_eq!(mode(&root.join(LOCK)), 0o600);
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn remove_takes_the_lock_last() {
        let parent = parent("remove");
        let root = parent.join("kloggr-1");
        let file = lock(&root).unwrap();
        *HELD.lock().unwrap() = Some((root.clone(), file));
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        std::fs::write(root.join("downloads/a.log"), "x").unwrap();
        remove(&root);
        assert!(!root.exists());
        assert!(HELD.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn path_carries_the_pid() {
        let p = path_in(Path::new("/tmp"));
        assert_eq!(
            p.file_name().unwrap().to_str().unwrap(),
            format!("kloggr-{}", std::process::id())
        );
    }
}
