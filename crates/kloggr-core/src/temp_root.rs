//! kloggr's temporary folder, `kloggr-<pid>` in the system's temporary
//! folder: extracted archives, downloads and pasted text (#188).
//!
//! The app removes it when it quits, but a crash or a kill skips that, and
//! on Windows a file still mapped can't be deleted. So each run holds a lock
//! on a `.lock` file in its folder, and at start removes the folders of
//! earlier runs whose lock is free: their kloggr has ended. A folder without
//! a lock file (from a kloggr before the lock) is removed once it is a day
//! old.
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const PREFIX: &str = "kloggr-";
const LOCK: &str = ".lock";
/// Folders without a lock file older than this are removed.
const UNLOCKED_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// The folder of this run, under `parent` (the system's temporary folder).
pub fn path_in(parent: &Path) -> PathBuf {
    parent.join(format!("{PREFIX}{}", std::process::id()))
}

/// Creates `root` and locks its lock file; keep the file open for as long
/// as the folder is in use.
pub fn lock(root: &Path) -> std::io::Result<File> {
    std::fs::create_dir_all(root)?;
    let file = File::create(root.join(LOCK))?;
    file.try_lock().map_err(std::io::Error::other)?;
    Ok(file)
}

/// Removes the folders of ended runs in `parent`, all but `own`; returns
/// how many.
pub fn sweep(parent: &Path, own: &Path) -> usize {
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
        if ended(&path) && std::fs::remove_dir_all(&path).is_ok() {
            tracing::debug!("removed the temporary folder {}", path.display());
            removed += 1;
        }
    }
    removed
}

/// Whether the run that made `root` has ended.
fn ended(root: &Path) -> bool {
    match File::open(root.join(LOCK)) {
        // Free: its kloggr is gone. (The lock is released here on drop.)
        Ok(file) => file.try_lock().is_ok(),
        Err(_) => std::fs::metadata(root)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age >= UNLOCKED_AGE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

        assert_eq!(sweep(&parent, &own), 1);
        assert!(own.exists() && live.exists() && recent.exists() && other.exists());
        assert!(!ended.exists());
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
