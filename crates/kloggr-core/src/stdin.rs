//! Reading standard input (#71): `cmd | kloggr -`.
//!
//! kloggr reads files by mapping them, so input from a pipe is first
//! copied to a temporary file (as klogg's maintainer proposed in
//! variar/klogg#482), which a followed tab shows as it grows. The file is a
//! *capture*: it lives in its own folder, `kloggr-stdin-<pid>-<n>` in the
//! system's temporary folder, so that the kloggr reading stdin and the one
//! showing the file (when a kloggr is already running, it gets the file
//! through [`crate::instance`]) agree on it without sharing state.
//!
//! The folder and the file are readable by their owner only (Unix; on
//! Windows the temporary folder is already the user's own), so that other
//! users can't read what was piped. Only captures this kloggr made or was
//! given ([`track`]) are removed.
//!
//! Closing the tab removes the file ([`remove`]); the copy stops at its next
//! chunk ([`pump`] checks that the file is still there), which closes the
//! pipe, so the command gets a broken pipe the next time it writes, as
//! with `cmd | head`. kloggr never runs the command: the user's shell does.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// The start of a capture folder's name, in the system's temporary folder.
pub const DIR_PREFIX: &str = "kloggr-stdin-";

/// The name of the captured file in its folder.
pub const FILE_NAME: &str = "stdin.log";

/// How much is read from the pipe at a time.
const CHUNK: usize = 64 * 1024;

/// The captures this kloggr made or showed: the only ones it removes.
static TRACKED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// Records `path` as a capture this kloggr made or was given to show (by
/// the kloggr reading standard input), so that [`remove`] may delete it.
pub fn track(path: &Path) {
    let mut tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    let tracked = tracked.get_or_insert_with(HashSet::new);
    tracked.insert(path.to_path_buf());
    if let Ok(resolved) = std::fs::canonicalize(path) {
        tracked.insert(resolved);
    }
}

fn is_tracked(path: &Path) -> bool {
    let tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    tracked.as_ref().is_some_and(|t| {
        t.contains(path) || std::fs::canonicalize(path).is_ok_and(|p| t.contains(&p))
    })
}

/// Creates an empty capture file in a new folder of `temp` (the system's
/// temporary folder, `std::env::temp_dir()`, outside tests), readable by
/// its owner only, and [`track`]s it.
pub fn create_capture(temp: &Path) -> std::io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = temp.join(format!("{DIR_PREFIX}{}-{n}", std::process::id()));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&dir) {
            Ok(()) => {
                let path = dir.join(FILE_NAME);
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
                options.open(&path)?;
                track(&path);
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Whether `path` is a capture file: a [`FILE_NAME`] in a folder whose name
/// starts with [`DIR_PREFIX`].
pub fn is_capture(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == FILE_NAME)
        && path
            .parent()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(DIR_PREFIX))
}

/// Removes a capture file and its folder, if it is one this kloggr
/// [`track`]s. Other paths are left alone.
pub fn remove(path: &Path) {
    if !is_capture(path) || !is_tracked(path) {
        return;
    }
    let _ = std::fs::remove_file(path);
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Why [`pump`] stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// The input ended.
    End,
    /// The capture file was removed (its tab was closed).
    Removed,
}

/// Copies `input` to the end of the capture file `path` until the input
/// ends or the file is removed. Each chunk is written as soon as it is
/// read, so a follow sees the lines as they arrive. Returns the reason and
/// the number of bytes copied.
pub fn pump(mut input: impl Read, path: &Path) -> std::io::Result<(Stopped, u64)> {
    let mut out = std::fs::OpenOptions::new().append(true).open(path)?;
    let mut buf = vec![0; CHUNK];
    let mut copied = 0;
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => return Ok((Stopped::End, copied)),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if !path.exists() {
            return Ok((Stopped::Removed, copied));
        }
        out.write_all(&buf[..n])?;
        out.flush()?;
        copied += n as u64;
    }
}

/// Standard input, read directly from the process's handle, so that
/// dropping it closes the pipe (on Unix; on Windows the handle stays open
/// until kloggr exits).
pub fn open() -> Box<dyn Read + Send> {
    #[cfg(unix)]
    {
        use std::os::fd::FromRawFd;
        // SAFETY: nothing else in kloggr reads standard input, and it is
        // opened once (`main`); the `File` owns descriptor 0 from now on and
        // closes it when dropped.
        Box::new(unsafe { std::fs::File::from_raw_fd(0) })
    }
    #[cfg(not(unix))]
    {
        Box::new(std::io::stdin())
    }
}

/// Whether standard input is a terminal (then `kloggr -` has nothing to
/// read).
pub fn is_terminal() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kloggr-stdin-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn captures_are_recognised_and_removed() {
        let temp = temp();
        let a = create_capture(&temp).unwrap();
        let b = create_capture(&temp).unwrap();
        assert_ne!(a, b);
        assert!(is_capture(&a) && is_capture(&b));
        assert_eq!(std::fs::read(&a).unwrap(), b"");
        assert!(!is_capture(Path::new("/var/log/stdin.log")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&a), 0o600, "the file is its owner's only");
            assert_eq!(mode(a.parent().unwrap()), 0o700, "and its folder");
        }
        assert!(!is_capture(&temp.join("app.log")));
        let other = temp.join("keep.log");
        std::fs::write(&other, "x").unwrap();
        remove(&other);
        assert!(other.exists());
        remove(&a);
        assert!(!a.exists() && !a.parent().unwrap().exists());
        remove(&b);
        // Named like a capture but not made or shown by this kloggr: kept.
        let foreign = temp.join(format!("{DIR_PREFIX}other")).join(FILE_NAME);
        std::fs::create_dir_all(foreign.parent().unwrap()).unwrap();
        std::fs::write(&foreign, "x").unwrap();
        assert!(is_capture(&foreign));
        remove(&foreign);
        assert!(foreign.exists(), "not tracked");
        track(&foreign);
        remove(&foreign);
        assert!(!foreign.exists());
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn pumps_until_the_end() {
        let temp = temp();
        let path = create_capture(&temp).unwrap();
        let input: &[u8] = b"line 1\nline 2\n";
        assert_eq!(pump(input, &path).unwrap(), (Stopped::End, 14));
        assert_eq!(std::fs::read(&path).unwrap(), input);
        remove(&path);
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// Input that removes the capture after its first chunk, as closing
    /// the tab does while the command still writes.
    struct Closing {
        path: PathBuf,
        chunks: usize,
    }

    impl Read for Closing {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.chunks += 1;
            if self.chunks == 2 {
                remove(&self.path);
            }
            buf[..5].copy_from_slice(b"more\n");
            Ok(5)
        }
    }

    #[test]
    fn stops_when_the_capture_is_removed() {
        let temp = temp();
        let path = create_capture(&temp).unwrap();
        let input = Closing {
            path: path.clone(),
            chunks: 0,
        };
        assert_eq!(pump(input, &path).unwrap(), (Stopped::Removed, 5));
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&temp);
    }
}
