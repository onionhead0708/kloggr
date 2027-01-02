//! A log file and its line index (klogg: `FileHolder` + `LogData`).
//!
//! The file is mapped into memory to be indexed. Afterwards its bytes come
//! from the mapping ([`Access::Map`], Linux and macOS) or from reads at an
//! offset ([`Access::Read`], Windows): Windows refuses to truncate a file
//! that is mapped, so a kept mapping would stop the program writing the log
//! from truncating it (`copytruncate` rotation). Reading also never crashes
//! on a file truncated under it, where a mapping raises SIGBUS.

use std::borrow::Cow;
use std::fs::File;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use memmap2::Mmap;

use crate::encoding::{self, Encoding};
use crate::line_index::{Cancelled, IndexProgress, LineIndex};

/// Options for [`LogFile::open_with`].
#[derive(Debug, Default, Clone, Copy)]
pub struct OpenOptions {
    /// Use this encoding instead of the detected one (klogg: forced encoding).
    pub encoding: Option<Encoding>,
    /// Remove ANSI colour sequences from the text of lines (klogg:
    /// `hideAnsiColorSequences`, a prefilter on decoded lines).
    pub hide_ansi: bool,
    /// How the bytes are read once the file is indexed.
    pub access: Access,
    /// Which part of the file is shown (#57, #61).
    pub start: Start,
}

/// Where the shown part of a file starts (#57 Open Last, #61 Clear
/// Before). Line numbers count from 1 at that point.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// The whole file.
    #[default]
    Whole,
    /// The last `n` bytes, from the first whole line in them (File > Open
    /// Last). Applied again when the file is opened again, so after a
    /// rotation it is the last bytes of the new file.
    LastBytes(u64),
    /// From byte `offset`, a line start, if the bytes there still hash to
    /// `check` ([`Start::check_at`]); otherwise the whole file (Clear
    /// Before, or a part kept in the session).
    At { offset: u64, check: u64 },
}

/// Bytes hashed for [`Start::At`].
const START_CHECK: usize = 4 << 10;

impl Start {
    /// The hash that [`Start::At`] checks: of the bytes of `data` just
    /// before `offset` (up to 4 KiB, FNV-1a, stable across versions). They
    /// are before the cut, so they stay the same while the file grows.
    pub fn check_at(data: &[u8], offset: u64) -> u64 {
        let at = (offset as usize).min(data.len());
        let bytes = &data[at.saturating_sub(START_CHECK)..at];
        bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// Where the first line of the part starts in `data`, whose first line
    /// would otherwise start at `bom`.
    fn origin(self, data: &[u8], lf: encoding::LineFeed, bom: usize) -> usize {
        let w = lf.width as usize;
        match self {
            Self::Whole => bom,
            Self::LastBytes(n) => {
                let len = data.len();
                let Some(cut) = len.checked_sub(n as usize).filter(|&c| c > bom) else {
                    return bom;
                };
                // Aligned on code units after the byte-order mark.
                let cut = cut - (cut - bom) % w;
                // The part starts after the first line feed at or after the
                // cut, so that its first line is whole; without one there,
                // after the line feed before the cut; without any, the
                // whole file.
                let after = (cut..=len).step_by(w).find(|&e| lf.ends_with_lf(data, e));
                match after {
                    Some(e) if e < len => e,
                    _ => (bom + w..=cut)
                        .rev()
                        .step_by(w)
                        .find(|&e| lf.ends_with_lf(data, e))
                        .unwrap_or(bom),
                }
            }
            Self::At { offset, check } => {
                let at = offset as usize;
                let fits = at > bom
                    && at <= data.len()
                    && (at - bom).is_multiple_of(w)
                    && lf.ends_with_lf(data, at)
                    && Self::check_at(data, offset) == check;
                if fits { at } else { bom }
            }
        }
    }
}

/// How a [`LogFile`]'s bytes are read once it is indexed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Kept mapped: lines are borrowed from the mapping.
    Map,
    /// Read at an offset when needed, the mapping dropped after indexing.
    Read,
}

impl Default for Access {
    /// [`Read`](Self::Read) on Windows (see the module docs) or with the
    /// `KLOGGR_READ_FILES` environment variable set, else
    /// [`Map`](Self::Map).
    fn default() -> Self {
        if cfg!(windows) || std::env::var_os("KLOGGR_READ_FILES").is_some() {
            Self::Read
        } else {
            Self::Map
        }
    }
}

/// Where a snapshot's bytes come from.
#[derive(Clone)]
enum Source {
    /// The file is empty (mapping 0 bytes fails on some platforms).
    Empty,
    /// Shared by snapshots that only differ by encoding or ANSI hiding.
    Mapped(Arc<Mmap>),
    /// The first `len` bytes of `file`, read when needed.
    Read { file: Arc<File>, len: usize },
}

impl Source {
    fn new(map: Option<Mmap>, file: File, access: Access) -> Self {
        match (map, access) {
            (None, _) => Self::Empty,
            (Some(map), Access::Map) => Self::Mapped(Arc::new(map)),
            (Some(map), Access::Read) => Self::Read {
                file: Arc::new(file),
                len: map.len(),
            },
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Mapped(map) => map.len(),
            Self::Read { len, .. } => *len,
        }
    }

    /// Bytes `range` (clamped) of the snapshot. Read from the file when it
    /// isn't mapped: a file truncated since then gives fewer bytes.
    fn get(&self, range: Range<usize>) -> Cow<'_, [u8]> {
        let end = range.end.min(self.len());
        let start = range.start.min(end);
        match self {
            Self::Empty => Cow::Borrowed(&[]),
            Self::Mapped(map) => Cow::Borrowed(&map[start..end]),
            Self::Read { file, .. } => {
                let mut buf = vec![0; end - start];
                let n = read_at_most(file, &mut buf, start as u64);
                buf.truncate(n);
                Cow::Owned(buf)
            }
        }
    }
}

/// Reads up to `buf.len()` bytes at `offset`; returns how many were read
/// before the end of the file or an error.
fn read_at_most(file: &File, buf: &mut [u8], offset: u64) -> usize {
    let mut done = 0;
    while done < buf.len() {
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(file, &mut buf[done..], offset + done as u64);
        #[cfg(windows)]
        let n =
            std::os::windows::fs::FileExt::seek_read(file, &mut buf[done..], offset + done as u64);
        match n {
            Ok(0) => break,
            Ok(n) => done += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    done
}

/// `buf[range]`, clamped: lines past a truncation read as empty.
fn clamped(buf: &[u8], range: Range<usize>) -> &[u8] {
    let end = range.end.min(buf.len());
    &buf[range.start.min(end)..end]
}

/// Lines read together: one read for the whole range (see
/// [`LogFile::text_block`]).
pub struct TextBlock<'a> {
    data: Cow<'a, [u8]>,
    /// Line starts relative to `data`, then the end of the last line.
    bounds: Vec<usize>,
    lf: encoding::LineFeed,
    strip: Option<Encoding>,
}

impl TextBlock<'_> {
    /// The block's bytes and each line's start in them, then the end of
    /// the last line; `None` when lines are shown without their ANSI
    /// sequences, so their text differs from the bytes.
    pub fn raw(&self) -> Option<(&[u8], &[usize])> {
        self.strip
            .is_none()
            .then(|| (&self.data[..], &self.bounds[..]))
    }

    /// The first `limit` bytes of each line, as shown and searched (see
    /// [`LogFile::text_line_head`]): cut before the ANSI sequences are
    /// taken out.
    pub fn iter_heads(&self, limit: usize) -> impl ExactSizeIterator<Item = Cow<'_, [u8]>> + '_ {
        (1..self.bounds.len().max(1)).map(move |k| {
            let line = self
                .lf
                .strip_eol(clamped(&self.data, self.bounds[k - 1]..self.bounds[k]));
            let line = &line[..cut_len(line.len(), limit, self.lf.width)];
            match self.strip {
                Some(encoding) => strip_ansi(line, encoding),
                None => Cow::Borrowed(line),
            }
        })
    }

    /// The lines as shown and searched (see [`LogFile::text_line`]).
    pub fn iter(&self) -> impl ExactSizeIterator<Item = Cow<'_, [u8]>> + '_ {
        (1..self.bounds.len().max(1)).map(move |k| {
            let line = self
                .lf
                .strip_eol(clamped(&self.data, self.bounds[k - 1]..self.bounds[k]));
            match self.strip {
                Some(encoding) => strip_ansi(line, encoding),
                None => Cow::Borrowed(line),
            }
        })
    }
}

/// `len` cut to `limit`, in whole code units of `width` bytes.
fn cut_len(len: usize, limit: usize, width: u8) -> usize {
    let unit = usize::from(width.max(1));
    let end = len.min(limit);
    end - end % unit
}

/// `line` without ANSI colour sequences. Only ASCII-compatible encodings:
/// in UTF-16 the escape is two bytes, and lines are left as they are.
fn strip_ansi(line: &[u8], encoding: Encoding) -> Cow<'_, [u8]> {
    if encoding.line_feed().width != 1 || !line.contains(&0x1B) {
        return Cow::Borrowed(line);
    }
    match crate::ansi::SEQUENCE.replace_all(line, &b""[..]) {
        Cow::Borrowed(_) => Cow::Borrowed(line),
        Cow::Owned(v) => Cow::Owned(v),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("cannot open {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Cancelled(#[from] Cancelled),
}

/// Bytes compared at the start and at the end of the indexed part to tell
/// whether a file was rewritten (klogg: `fastModificationDetection`, which
/// hashes a header and a tail).
const SAMPLE: usize = 64 << 10;

/// What happened to the file on disk since it was opened (klogg:
/// `MonitoredFileStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChange {
    Unchanged,
    /// Data was appended: [`LogFile::reload_grown`] indexes only the new part.
    Grew,
    /// Truncated, rewritten, or replaced by another file under the same name
    /// (log rotation): the file must be opened again (klogg: `Truncated`).
    Replaced,
}

/// Identity of the file behind a path: changes when a rotated log is
/// recreated (klogg: `FileId`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileId {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

impl FileId {
    fn of(meta: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Self {
                dev: meta.dev(),
                ino: meta.ino(),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = meta;
            Self {}
        }
    }
}

/// A log file together with its line index.
///
/// A `LogFile` is a snapshot: when the file grows,
/// [`reload_grown`](Self::reload_grown) makes a new one that shares the
/// already-indexed part, and readers of the old one keep reading theirs.
pub struct LogFile {
    path: PathBuf,
    options: OpenOptions,
    source: Source,
    index: LineIndex,
    encoding: Encoding,
    detected_encoding: Encoding,
    id: FileId,
    /// When the file was last modified, as of this snapshot.
    modified: Option<std::time::SystemTime>,
    /// The first and last [`SAMPLE`] bytes of the mapping, to detect
    /// rewrites.
    head: Vec<u8>,
    tail: Vec<u8>,
}

/// Maps `path` (`None` for an empty file) and returns the open file and its
/// identity.
fn map_file(path: &Path) -> Result<(Option<Mmap>, File, FileId), OpenError> {
    let io_err = |source| OpenError::Io {
        path: path.to_path_buf(),
        source,
    };
    let file = File::open(path).map_err(io_err)?;
    let meta = file.metadata().map_err(io_err)?;
    let map = if meta.len() == 0 {
        None
    } else {
        // SAFETY: the file may be modified by another process while mapped;
        // reads of a truncated region raise SIGBUS. Accepted risk with
        // `Access::Map`, same as klogg; follow mode checks for truncation
        // (`LogFile::check`) and opens the file again before reading past a
        // change.
        Some(unsafe { Mmap::map(&file) }.map_err(io_err)?)
    };
    Ok((map, file, FileId::of(&meta)))
}

/// How far the read-ahead thread may run ahead of the indexer. Far enough
/// to keep the drive busy, small enough not to push out of memory pages the
/// indexer hasn't reached on a file larger than memory.
#[cfg(unix)]
const READ_AHEAD_WINDOW: u64 = 512 << 20;

/// How far the read-ahead thread must be ahead before the indexer starts a
/// batch (a batch is 8 MiB per thread). Reading faults in the mapping would
/// compete with the thread for the drive.
const READ_AHEAD_LEAD: u64 = 128 << 20;

/// Shared between the indexer and the read-ahead thread (none on Windows).
#[derive(Default)]
#[cfg_attr(not(unix), allow(dead_code))]
struct ReadAhead {
    /// Bytes indexed.
    indexed: AtomicU64,
    /// Bytes read, or `u64::MAX` once the thread has stopped.
    read: AtomicU64,
    stop: AtomicBool,
}

impl ReadAhead {
    /// Waits until the bytes up to `done + READ_AHEAD_LEAD` are read, or the
    /// thread stopped, or `cancel` is set.
    fn wait(&self, done: u64, len: u64, cancel: &AtomicBool) {
        self.indexed.store(done, Ordering::Relaxed);
        let want = done.saturating_add(READ_AHEAD_LEAD).min(len);
        while self.read.load(Ordering::Acquire) < want && !cancel.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
    }

    /// Reads the mapped file sequentially, at most [`READ_AHEAD_WINDOW`]
    /// bytes ahead of the indexer (klogg reads files in blocks while
    /// indexing them), so the page cache fills at the drive's sequential
    /// speed instead of at the pace of page faults. The data read is
    /// discarded: the indexer reads the mapping, which then finds the pages
    /// cached. Blocks already cached are skipped, which keeps the cost on a
    /// cached file to a `mincore` call per block.
    ///
    /// Unix only: Windows has no `mincore`, and reading a cached file again
    /// would slow its indexing by about a fifth.
    #[cfg(unix)]
    fn run(&self, file: &File, map: &Mmap, from: usize) {
        const BLOCK: usize = 4 << 20;
        let len = map.len();
        let mut buf = Vec::new();
        // From the page holding `from` (the start of the part shown).
        let page = 64 << 10;
        let mut at = from - from % page;
        self.read.store(at as u64, Ordering::Release);
        while at < len && !self.stop.load(Ordering::Relaxed) {
            if at as u64 >= self.indexed.load(Ordering::Relaxed) + READ_AHEAD_WINDOW {
                std::thread::sleep(std::time::Duration::from_millis(1));
                continue;
            }
            let n = BLOCK.min(len - at);
            if !is_cached(&map[at..at + n]) {
                buf.resize(BLOCK, 0);
                if read_exact_at(file, &mut buf[..n], at as u64).is_err() {
                    break;
                }
            }
            at += n;
            self.read.store(at as u64, Ordering::Release);
        }
        self.read.store(u64::MAX, Ordering::Release);
    }
}

/// Whether every page of `data`, which starts on a page boundary of a
/// mapping, is in memory (`mincore`). `false` if it can't tell.
#[cfg(unix)]
fn is_cached(data: &[u8]) -> bool {
    // SAFETY: sysconf has no preconditions.
    let page = match unsafe { libc::sysconf(libc::_SC_PAGESIZE) } {
        p if p > 0 => p as usize,
        _ => return false,
    };
    let mut pages = vec![0u8; data.len().div_ceil(page)];
    // SAFETY: `data` is part of a live mapping and starts on a page
    // boundary; `pages` has one byte per page of it.
    let ok = unsafe {
        libc::mincore(
            data.as_ptr() as *mut libc::c_void,
            data.len(),
            pages.as_mut_ptr().cast(),
        )
    } == 0;
    ok && pages.iter().all(|p| p & 1 == 1)
}

fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
    }
    #[cfg(windows)]
    {
        let mut done = 0;
        while done < buf.len() {
            let n = std::os::windows::fs::FileExt::seek_read(
                file,
                &mut buf[done..],
                offset + done as u64,
            )?;
            if n == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            done += n;
        }
        Ok(())
    }
}

impl LogFile {
    /// Maps and fully indexes `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        Self::open_with(
            path,
            OpenOptions::default(),
            &AtomicBool::new(false),
            |_| {},
        )
    }

    /// Maps `path`, detects its encoding and indexes it, reporting progress
    /// and stopping early with [`OpenError::Cancelled`] once `cancel` is set.
    /// Blocks; call it off the UI thread (klogg: `FullIndexOperation`).
    ///
    /// To switch encodings, open the file again with
    /// [`OpenOptions::encoding`]: the line layout may change (klogg reindexes
    /// too).
    pub fn open_with(
        path: impl AsRef<Path>,
        options: OpenOptions,
        cancel: &AtomicBool,
        on_progress: impl FnMut(IndexProgress),
    ) -> Result<Self, OpenError> {
        let path = path.as_ref().to_path_buf();
        let (map, file, id) = map_file(&path)?;
        let data = map.as_deref().unwrap_or_default();
        let detected_encoding =
            encoding::detect(&data[..data.len().min(encoding::DETECTION_SAMPLE)]);
        let encoding = options.encoding.unwrap_or(detected_encoding);
        let bom = encoding.bom_len(data);
        let origin = options.start.origin(data, encoding.line_feed(), bom);
        let mut index = LineIndex::new(encoding.line_feed(), origin);
        let mut on_progress = on_progress;
        let ahead = ReadAhead::default();
        let len = data.len() as u64;
        let result = std::thread::scope(|scope| {
            #[cfg(unix)]
            let reading = map
                .as_ref()
                .map(|map| scope.spawn(|| ahead.run(&file, map, origin)))
                .is_some();
            // No read-ahead thread on Windows (see `ReadAhead::run`).
            #[cfg(not(unix))]
            let reading = {
                let _ = scope;
                false
            };
            if reading {
                ahead.wait(origin as u64, len, cancel);
            } else {
                ahead.read.store(u64::MAX, Ordering::Relaxed);
            }
            let result = index.extend_with(data, cancel, |p| {
                ahead.wait(p.done, len, cancel);
                // Progress counts from the start of the part shown.
                let from = origin as u64;
                on_progress(IndexProgress {
                    done: p.done.saturating_sub(from),
                    total: p.total.saturating_sub(from),
                })
            });
            ahead.stop.store(true, Ordering::Relaxed);
            result
        });
        result?;
        Ok(Self::assemble(
            path,
            options,
            (map, file),
            index,
            encoding,
            detected_encoding,
            id,
        ))
    }

    fn assemble(
        path: PathBuf,
        options: OpenOptions,
        (map, file): (Option<Mmap>, File),
        index: LineIndex,
        encoding: Encoding,
        detected_encoding: Encoding,
        id: FileId,
    ) -> Self {
        let data = map.as_deref().unwrap_or_default();
        let head = data[..data.len().min(SAMPLE)].to_vec();
        let tail = data[data.len().saturating_sub(SAMPLE)..].to_vec();
        let modified = file.metadata().and_then(|m| m.modified()).ok();
        Self {
            modified,
            path,
            options,
            source: Source::new(map, file, options.access),
            index,
            encoding,
            detected_encoding,
            id,
            head,
            tail,
        }
    }

    /// Opens the file again from scratch with the same options, e.g. after
    /// [`FileChange::Replaced`] (klogg: `FullReindexOperation`).
    pub fn reopen(
        &self,
        cancel: &AtomicBool,
        on_progress: impl FnMut(IndexProgress),
    ) -> Result<Self, OpenError> {
        Self::open_with(&self.path, self.options, cancel, on_progress)
    }

    /// The same snapshot decoded with another encoding (`None`: the
    /// detected one), without indexing again. `None` if the line layout
    /// differs (UTF-16 against a single-byte encoding, or a byte-order mark
    /// only one of them skips): the file must then be opened again with
    /// [`OpenOptions::encoding`] (klogg: `setDisplayEncoding`, which also
    /// reindexes when the line feed changes).
    pub fn with_encoding(&self, encoding: Option<Encoding>) -> Option<Self> {
        let new = encoding.unwrap_or(self.detected_encoding);
        // A byte-order mark is at most 3 bytes.
        let data = self.source.get(0..4);
        if new.line_feed() != self.encoding.line_feed()
            || new.bom_len(&data) != self.encoding.bom_len(&data)
        {
            return None;
        }
        Some(Self {
            path: self.path.clone(),
            options: OpenOptions {
                encoding,
                ..self.options
            },
            source: self.source.clone(),
            index: self.index.clone(),
            encoding: new,
            detected_encoding: self.detected_encoding,
            id: self.id,
            modified: self.modified,
            head: self.head.clone(),
            tail: self.tail.clone(),
        })
    }

    /// Writes `lines` (ascending, `count` of them) to `path` as they are in
    /// the file, line endings included (klogg: `saveLinesToFile`, which
    /// encodes the decoded text again). Adjacent lines are written in one
    /// piece. The data goes to a temporary file next to `path`, renamed
    /// once complete, so a cancelled or failed save leaves `path` as it was
    /// (klogg: `QSaveFile`). Cancelling returns an `Interrupted` error.
    pub fn save_lines(
        &self,
        path: &Path,
        lines: impl IntoIterator<Item = usize>,
        count: usize,
        cancel: &AtomicBool,
        mut on_progress: impl FnMut(u8),
    ) -> std::io::Result<()> {
        use std::io::Write;
        use std::sync::atomic::Ordering;

        /// Bytes written in one piece at most, so that progress moves.
        const PIECE: usize = 8 << 20;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let part = path.with_file_name(format!(".{name}.kloggr-part"));
        let result = (|| {
            let mut out = std::io::BufWriter::new(File::create(&part)?);
            let mut pending: Option<Range<usize>> = None;
            let mut last_percent = None;
            for (done, line) in lines.into_iter().enumerate() {
                let Some(span) = self.index.line_span(line) else {
                    break;
                };
                pending = match pending {
                    Some(p) if p.end == span.start && p.len() < PIECE => Some(p.start..span.end),
                    Some(p) => {
                        out.write_all(&self.source.get(p))?;
                        Some(span)
                    }
                    None => Some(span),
                };
                let percent = ((done + 1) * 100 / count.max(1)).min(100) as u8;
                if last_percent.replace(percent) != Some(percent) {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(std::io::ErrorKind::Interrupted.into());
                    }
                    on_progress(percent);
                }
            }
            if let Some(p) = pending {
                out.write_all(&self.source.get(p))?;
            }
            out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
            std::fs::rename(&part, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        result
    }

    /// The same snapshot with ANSI colour sequences hidden or shown (see
    /// [`OpenOptions::hide_ansi`]); nothing is indexed again.
    pub fn with_hide_ansi(&self, hide: bool) -> Self {
        Self {
            path: self.path.clone(),
            options: OpenOptions {
                hide_ansi: hide,
                ..self.options
            },
            source: self.source.clone(),
            index: self.index.clone(),
            encoding: self.encoding,
            detected_encoding: self.detected_encoding,
            id: self.id,
            modified: self.modified,
            head: self.head.clone(),
            tail: self.tail.clone(),
        }
    }

    /// The options the file was opened with; their
    /// [`start`](OpenOptions::start) is the part shown (see
    /// [`start`](Self::start)).
    pub fn options(&self) -> OpenOptions {
        self.options
    }

    /// The part of the file shown: [`Start::Whole`] when it is the whole
    /// file, also when a part was asked for but didn't apply (a
    /// [`Start::At`] whose bytes changed, or Open Last of a file smaller
    /// than the part). A [`Start::LastBytes`] stays itself, to be applied
    /// again on reopening.
    pub fn start(&self) -> Start {
        if self.skipped_bytes() == 0 {
            Start::Whole
        } else {
            self.options.start
        }
    }

    /// Bytes before the part shown, after the byte-order mark: 0 for the
    /// whole file.
    pub fn skipped_bytes(&self) -> u64 {
        let bom = self.encoding.bom_len(&self.source.get(0..4)) as u64;
        self.index.origin().saturating_sub(bom)
    }

    /// Whether the last line ends with a line feed (or there is none).
    pub fn ends_with_line_feed(&self) -> bool {
        let end = self.index.indexed_len() as usize;
        let w = self.encoding.line_feed().width as usize;
        let last = self.source.get(end.saturating_sub(w)..end);
        self.index.indexed_len() <= self.index.origin()
            || self.encoding.line_feed().ends_with_lf(&last, last.len())
    }

    /// The same snapshot from line `k` on, which becomes line 0 (Clear
    /// Before, #61). Nothing is read or indexed again. With `k` at the line
    /// count, the part is empty and lines appended later are its first; if
    /// the last line has no line feed yet, it is kept instead (`k` is one
    /// less), as text appended to it would continue it.
    pub fn starting_at_line(&self, k: usize) -> Self {
        let count = self.line_count();
        let mut k = k.min(count);
        if k == count && count > 0 && !self.ends_with_line_feed() {
            k -= 1;
        }
        let index = self.index.starting_at_line(k);
        let offset = index.origin();
        let before = (offset as usize).saturating_sub(START_CHECK)..offset as usize;
        let bytes = self.source.get(before);
        let check = Start::check_at(&bytes, bytes.len() as u64);
        Self {
            path: self.path.clone(),
            options: OpenOptions {
                start: Start::At { offset, check },
                ..self.options
            },
            source: self.source.clone(),
            index,
            encoding: self.encoding,
            detected_encoding: self.detected_encoding,
            id: self.id,
            modified: self.modified,
            head: self.head.clone(),
            tail: self.tail.clone(),
        }
    }

    /// Compares the file on disk with this snapshot (klogg:
    /// `CheckFileChangesOperation`). Reads at most 2 × 64 KiB. Errors (the
    /// file is gone, e.g. during a rotation) are for the caller to retry.
    pub fn check(&self) -> std::io::Result<FileChange> {
        let file = File::open(&self.path)?;
        let meta = file.metadata()?;
        let len = self.source.len() as u64;
        if FileId::of(&meta) != self.id || meta.len() < len || (meta.len() == 0 && len > 0) {
            return Ok(FileChange::Replaced);
        }
        let mut buf = vec![0; self.head.len()];
        read_exact_at(&file, &mut buf, 0)?;
        if buf != self.head {
            return Ok(FileChange::Replaced);
        }
        buf.resize(self.tail.len(), 0);
        read_exact_at(&file, &mut buf, len - self.tail.len() as u64)?;
        if buf != self.tail {
            return Ok(FileChange::Replaced);
        }
        Ok(if meta.len() > len {
            FileChange::Grew
        } else {
            FileChange::Unchanged
        })
    }

    /// A new snapshot of the file after data was appended: maps it again
    /// and indexes only the new bytes (klogg: `PartialIndexOperation`). The
    /// index of the old part is shared, not copied. Call it after
    /// [`check`](Self::check) returned [`FileChange::Grew`].
    pub fn reload_grown(
        &self,
        cancel: &AtomicBool,
        on_progress: impl FnMut(IndexProgress),
    ) -> Result<Self, OpenError> {
        let (map, file, id) = map_file(&self.path)?;
        let data = map.as_deref().unwrap_or_default();
        let mut index = self.index.clone();
        index.extend_with(data, cancel, on_progress)?;
        Ok(Self::assemble(
            self.path.clone(),
            self.options,
            (map, file),
            index,
            self.encoding,
            self.detected_encoding,
            id,
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// When the file was last modified, as of this snapshot (klogg: the
    /// toolbar's date field).
    pub fn modified(&self) -> Option<std::time::SystemTime> {
        self.modified
    }

    /// The size of this snapshot in bytes.
    pub fn byte_len(&self) -> usize {
        self.source.len()
    }

    pub fn line_count(&self) -> usize {
        self.index.line_count()
    }

    /// Raw bytes of line `n` (no terminator; see
    /// [`text_line`](Self::text_line) for the text as shown).
    pub fn line(&self, n: usize) -> Option<Cow<'_, [u8]>> {
        let span = self.index.line_span(n)?;
        let lf = self.encoding.line_feed();
        Some(match self.source.get(span) {
            Cow::Borrowed(b) => Cow::Borrowed(lf.strip_eol(b)),
            Cow::Owned(b) => Cow::Owned(lf.strip_eol(&b).to_vec()),
        })
    }

    /// The lines in `range` (clamped) as shown and searched, read together
    /// in one piece: what searching a block of lines uses.
    pub fn text_block(&self, range: Range<usize>) -> TextBlock<'_> {
        let bounds = self.index.line_bounds(range);
        let (Some(&first), Some(&last)) = (bounds.first(), bounds.last()) else {
            return TextBlock {
                data: Cow::Borrowed(&[]),
                bounds: Vec::new(),
                lf: self.encoding.line_feed(),
                strip: None,
            };
        };
        TextBlock {
            data: self.source.get(first as usize..last as usize),
            bounds: bounds.iter().map(|&b| (b - first) as usize).collect(),
            lf: self.encoding.line_feed(),
            strip: self.options.hide_ansi.then_some(self.encoding),
        }
    }

    pub fn index(&self) -> &LineIndex {
        &self.index
    }

    /// Encoding used to index and decode the file.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Encoding guessed from the file content (klogg: `getDetectedEncoding`).
    pub fn detected_encoding(&self) -> Encoding {
        self.detected_encoding
    }

    /// The bytes of line `n` as shown and searched: without ANSI colour
    /// sequences if [`OpenOptions::hide_ansi`] is set, else as
    /// [`line`](Self::line).
    pub fn text_line(&self, n: usize) -> Option<Cow<'_, [u8]>> {
        let line = self.line(n)?;
        Some(match (self.options.hide_ansi, line) {
            (false, line) => line,
            (true, Cow::Borrowed(line)) => strip_ansi(line, self.encoding),
            (true, Cow::Owned(line)) => Cow::Owned(strip_ansi(&line, self.encoding).into_owned()),
        })
    }

    /// The first `limit` bytes of line `n` (in whole code units) as
    /// [`text_line`](Self::text_line) gives them: cut before the ANSI
    /// sequences are taken out, so a huge line costs no more than `limit`.
    pub fn text_line_head(&self, n: usize, limit: usize) -> Option<Cow<'_, [u8]>> {
        let span = self.index.line_span(n)?;
        let lf = self.encoding.line_feed();
        // A line ends with at most two code units of line end (CR LF).
        let eol = 2 * usize::from(lf.width.max(1));
        let cut = |b: &[u8], whole: bool| -> usize {
            let line_len = if whole {
                lf.strip_eol(b).len()
            } else {
                b.len()
            };
            cut_len(line_len, limit, lf.width)
        };
        let whole = span.len() <= limit + eol;
        let range = if whole {
            span
        } else {
            span.start..span.start + limit
        };
        let line: Cow<'_, [u8]> = match self.source.get(range) {
            Cow::Borrowed(b) => Cow::Borrowed(&b[..cut(b, whole)]),
            Cow::Owned(mut b) => {
                let end = cut(&b, whole);
                b.truncate(end);
                Cow::Owned(b)
            }
        };
        Some(match (self.options.hide_ansi, line) {
            (false, line) => line,
            (true, Cow::Borrowed(line)) => strip_ansi(line, self.encoding),
            (true, Cow::Owned(line)) => Cow::Owned(strip_ansi(&line, self.encoding).into_owned()),
        })
    }

    /// [`text_line`](Self::text_line) for the lines in `range` (clamped).
    /// Borrowed from the mapping, or each line its own copy when the file
    /// is read: for many lines, [`text_block`](Self::text_block) reads less.
    pub fn text_lines(&self, range: Range<usize>) -> impl ExactSizeIterator<Item = Cow<'_, [u8]>> {
        let lines: Vec<Cow<'_, [u8]>> = match &self.source {
            Source::Mapped(map) => {
                let (hide, encoding) = (self.options.hide_ansi, self.encoding);
                self.index
                    .lines(map, range)
                    .map(|l| {
                        if hide {
                            strip_ansi(l, encoding)
                        } else {
                            Cow::Borrowed(l)
                        }
                    })
                    .collect()
            }
            _ => {
                let block = self.text_block(range);
                block.iter().map(|l| Cow::Owned(l.into_owned())).collect()
            }
        };
        lines.into_iter()
    }

    /// Decoded text of line `n` (see [`text_line`](Self::text_line)).
    /// Invalid sequences become U+FFFD.
    pub fn line_text(&self, n: usize) -> Option<Cow<'_, str>> {
        self.text_line(n).map(|l| decode_cow(self.encoding, l))
    }

    /// The ANSI colours of line `n` (#44), in bytes of its decoded text
    /// without the sequences ([`line_text`](Self::line_text) with
    /// [`OpenOptions::hide_ansi`]). Only ASCII-compatible encodings, as for
    /// hiding them.
    pub fn ansi_spans(&self, n: usize) -> Vec<crate::ansi::AnsiSpan> {
        if self.encoding.line_feed().width != 1 {
            return Vec::new();
        }
        match self.line(n) {
            Some(raw) if raw.contains(&0x1B) => {
                crate::ansi::spans(decode_cow(self.encoding, raw).as_bytes())
            }
            _ => Vec::new(),
        }
    }

    /// Decoded text of the lines in `range` (clamped).
    pub fn lines_text(&self, range: Range<usize>) -> impl ExactSizeIterator<Item = Cow<'_, str>> {
        let encoding = self.encoding;
        self.text_lines(range).map(move |l| decode_cow(encoding, l))
    }
}

/// Decodes bytes that may be owned (stripped of ANSI sequences).
fn decode_cow(encoding: Encoding, bytes: Cow<'_, [u8]>) -> Cow<'_, str> {
    match bytes {
        Cow::Borrowed(b) => encoding.decode(b),
        Cow::Owned(b) => Cow::Owned(encoding.decode(&b).into_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_file(name: &str, content: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("kloggr-{}-{name}", std::process::id()));
        File::create(&path).unwrap().write_all(content).unwrap();
        path
    }

    #[test]
    fn opens_a_file_of_many_read_ahead_blocks() {
        // Larger than the read-ahead lead, so the indexer waits for the
        // read-ahead thread between batches.
        let line = b"0123456789 abcdefghij\tklmnopqrstuvwxyz\n";
        let count = ((READ_AHEAD_LEAD as usize) + (5 << 20)) / line.len();
        let path = temp_file("read-ahead.log", &line.repeat(count));
        let log = LogFile::open(&path).unwrap();
        assert_eq!(log.line_count(), count);
        assert_eq!(log.index().max_line_len(), 40);
        assert_eq!(
            log.line(count - 1).as_deref(),
            Some(&line[..line.len() - 1])
        );
        drop(log);
        std::fs::remove_file(&path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn written_file_is_cached() {
        let path = temp_file("cached.log", &vec![b'x'; 3 << 20]);
        let (map, _, _) = map_file(&path).unwrap();
        assert!(is_cached(&map.unwrap()[..]));
        std::fs::remove_file(&path).unwrap();
    }

    fn open_part(path: &Path, start: Start) -> LogFile {
        let options = OpenOptions {
            start,
            ..OpenOptions::default()
        };
        LogFile::open_with(path, options, &AtomicBool::new(false), |_| {}).unwrap()
    }

    fn texts(log: &LogFile) -> Vec<String> {
        log.lines_text(0..log.line_count())
            .map(|l| l.into_owned())
            .collect()
    }

    /// Open Last (#57): the part starts at the first whole line in the last
    /// bytes.
    #[test]
    fn opens_the_last_bytes() {
        let path = temp_file("last.log", b"aaa\nbbb\nccc\n");
        // Mid-line: the partial line is left out.
        let log = open_part(&path, Start::LastBytes(6));
        assert_eq!(texts(&log), ["ccc"]);
        assert_eq!(log.skipped_bytes(), 8);
        assert_eq!(log.start(), Start::LastBytes(6));
        // On a line start: that line is whole, and kept.
        assert_eq!(
            texts(&open_part(&path, Start::LastBytes(8))),
            ["bbb", "ccc"]
        );
        // The whole file or more: the whole file.
        for n in [12, 13, 1 << 40] {
            let log = open_part(&path, Start::LastBytes(n));
            assert_eq!((log.line_count(), log.start()), (3, Start::Whole));
        }
        std::fs::remove_file(&path).unwrap();

        // No line feed in the part (one long last line): from the line
        // before; no line feed at all: the whole file.
        let path = temp_file("last-long.log", b"aaaa\nbbbbbbbbbb");
        assert_eq!(
            texts(&open_part(&path, Start::LastBytes(5))),
            ["bbbbbbbbbb"]
        );
        std::fs::write(&path, b"abcdefghij").unwrap();
        assert_eq!(open_part(&path, Start::LastBytes(3)).start(), Start::Whole);
        std::fs::remove_file(&path).unwrap();
    }

    /// UTF-16: the cut stays on code units, after the byte-order mark.
    #[test]
    fn opens_the_last_bytes_of_utf16() {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(
            "one\ntwo\nthree\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        let path = temp_file("last16.log", &bytes);
        // 13 bytes from the end: an odd count, inside "two".
        let log = open_part(&path, Start::LastBytes(13));
        assert_eq!(texts(&log), ["three"]);
        assert_eq!(log.encoding(), Encoding::UTF_16LE);
        std::fs::remove_file(&path).unwrap();
    }

    /// Clear Before (#61): the snapshot from a line on, kept when the file
    /// grows and when it is opened again, dropped when it was rewritten.
    #[test]
    fn starts_at_a_line() {
        let path = temp_file("cut.log", b"l0\nl1\nl2\nl3\n");
        let log = LogFile::open(&path).unwrap();
        let part = log.starting_at_line(2);
        assert_eq!(texts(&part), ["l2", "l3"]);
        assert_eq!(part.skipped_bytes(), 6);
        assert!(matches!(part.start(), Start::At { offset: 6, .. }));
        // Searching and saving read the part.
        let saved = temp_file("cut-saved.log", b"");
        part.save_lines(&saved, 0..2, 2, &AtomicBool::new(false), |_| {})
            .unwrap();
        assert_eq!(std::fs::read(&saved).unwrap(), b"l2\nl3\n");
        std::fs::remove_file(&saved).unwrap();

        // Following: new lines come after the part.
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"l4\n")
            .unwrap();
        assert_eq!(part.check().unwrap(), FileChange::Grew);
        let grown = part.reload_grown(&AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(texts(&grown), ["l2", "l3", "l4"]);
        // Opened again (a restart): the same part.
        let again = open_part(&path, part.start());
        assert_eq!(texts(&again), ["l2", "l3", "l4"]);
        // Rewritten before the cut: the whole file.
        std::fs::write(&path, b"x0\nx1\nx2\nx3\nl4\n").unwrap();
        let rewritten = open_part(&path, part.start());
        assert_eq!(
            (rewritten.line_count(), rewritten.start()),
            (5, Start::Whole)
        );
        std::fs::remove_file(&path).unwrap();
    }

    /// Clear All Lines So Far: an empty part, whose next lines are new;
    /// an unfinished last line is kept.
    #[test]
    fn starts_after_the_last_line() {
        let path = temp_file("cut-all.log", b"a\nb\n");
        let log = LogFile::open(&path).unwrap();
        let empty = log.starting_at_line(2);
        assert_eq!(empty.line_count(), 0);
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"c\n")
            .unwrap();
        let grown = empty.reload_grown(&AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(texts(&grown), ["c"]);
        assert_eq!(texts(&open_part(&path, empty.start())), ["c"]);

        std::fs::write(&path, b"a\nb").unwrap();
        let log = LogFile::open(&path).unwrap();
        assert!(!log.ends_with_line_feed());
        assert_eq!(texts(&log.starting_at_line(2)), ["b"]);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn opens_and_indexes() {
        let path = temp_file("basic.log", b"first\nsecond\n");
        let log = LogFile::open(&path).unwrap();
        assert_eq!(log.line_count(), 2);
        assert_eq!(log.line(1).as_deref(), Some(&b"second"[..]));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn empty_file_has_no_lines() {
        let path = temp_file("empty.log", b"");
        assert_eq!(LogFile::open(&path).unwrap().line_count(), 0);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn open_reports_progress_and_can_be_cancelled() {
        let path = temp_file("progress.log", b"a\nb\n");
        let mut last = None;
        let opts = OpenOptions::default();
        LogFile::open_with(&path, opts, &AtomicBool::new(false), |p| last = Some(p)).unwrap();
        assert_eq!(last.map(|p| p.percent()), Some(100));
        let cancelled = LogFile::open_with(&path, opts, &AtomicBool::new(true), |_| {});
        assert!(matches!(cancelled, Err(OpenError::Cancelled(_))));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn detects_and_decodes_utf16() {
        let text = "caf\u{e9}\r\n\u{520A}\u{65e5}\u{672c}\n";
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let path = temp_file("utf16.log", &bytes);
        let log = LogFile::open(&path).unwrap();
        assert_eq!(log.encoding(), Encoding::UTF_16LE);
        assert_eq!(
            log.lines_text(0..10).collect::<Vec<_>>(),
            ["caf\u{e9}", "\u{520A}\u{65e5}\u{672c}"]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn forced_encoding_overrides_detection() {
        let path = temp_file("latin1.log", b"caf\xe9\n");
        let opts = OpenOptions {
            encoding: Encoding::for_label("latin1"),
            ..OpenOptions::default()
        };
        let log = LogFile::open_with(&path, opts, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(log.line_text(0).as_deref(), Some("caf\u{e9}"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn switching_encodings() {
        let path = temp_file("switch.log", b"caf\xc3\xa9\nx\n");
        let log = LogFile::open(&path).unwrap();
        assert_eq!(log.encoding(), Encoding::UTF_8);
        // Same layout: decoded again, nothing indexed.
        let latin = log.with_encoding(Encoding::for_label("latin1")).unwrap();
        assert_eq!(latin.line_text(0).as_deref(), Some("caf\u{c3}\u{a9}"));
        assert_eq!(latin.options().encoding, Encoding::for_label("latin1"));
        let auto = latin.with_encoding(None).unwrap();
        assert_eq!(auto.encoding(), Encoding::UTF_8);
        assert_eq!(auto.line_text(0).as_deref(), Some("caf\u{e9}"));
        // UTF-16 lays the lines out differently.
        assert!(log.with_encoding(Some(Encoding::UTF_16LE)).is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn saves_lines_as_they_are() {
        let path = temp_file("save-src.log", b"a\r\nb\nc\nd");
        let log = LogFile::open(&path).unwrap();
        let out = path.with_file_name(format!("kloggr-{}-saved.log", std::process::id()));
        let never = AtomicBool::new(false);
        let mut progress = Vec::new();
        log.save_lines(&out, 0..4, 4, &never, |p| progress.push(p))
            .unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"a\r\nb\nc\nd");
        assert_eq!(progress, [25, 50, 75, 100]);
        log.save_lines(&out, [0, 2, 3], 3, &never, |_| {}).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"a\r\nc\nd");
        // Cancelled: the earlier file stays, no temporary file is left.
        let err = log
            .save_lines(&out, [1], 1, &AtomicBool::new(true), |_| {})
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::Interrupted);
        assert_eq!(std::fs::read(&out).unwrap(), b"a\r\nc\nd");
        // Only this save's own part file: other tests, run at the same time
        // in other processes, save next to it ("cut-saved.log").
        let name = out.file_name().unwrap().to_string_lossy();
        assert!(!out.with_file_name(format!(".{name}.kloggr-part")).exists());
        std::fs::remove_file(out).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn hides_ansi_colour_sequences() {
        let path = temp_file(
            "ansi.log",
            b"\x1b[1;31mERROR\x1b[0m x\x1b[K\nplain\n\x1b[2Jkept\n",
        );
        // Mapped: lines without a sequence aren't copied.
        let options = OpenOptions {
            access: Access::Map,
            ..OpenOptions::default()
        };
        let log = LogFile::open_with(&path, options, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(
            log.line_text(0).unwrap(),
            "\u{1b}[1;31mERROR\u{1b}[0m x\u{1b}[K"
        );
        let hidden = log.with_hide_ansi(true);
        assert_eq!(hidden.line_text(0).unwrap(), "ERROR x");
        assert!(matches!(hidden.text_line(1), Some(Cow::Borrowed(b"plain"))));
        // Only colour and erase-in-line sequences, as in klogg.
        assert_eq!(hidden.line_text(2).unwrap(), "\u{1b}[2Jkept");
        assert_eq!(
            hidden.lines_text(0..2).collect::<Vec<_>>(),
            ["ERROR x", "plain"]
        );
        // The raw bytes stay as they are.
        assert_eq!(hidden.line(1).as_deref(), Some(&b"plain"[..]));
        std::fs::remove_file(path).unwrap();
    }

    fn append(path: &Path, content: &[u8]) {
        std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(content)
            .unwrap();
    }

    #[test]
    fn grows_incrementally() {
        let path = temp_file("grow.log", b"one\ntw");
        let log = LogFile::open(&path).unwrap();
        assert_eq!(log.check().unwrap(), FileChange::Unchanged);
        append(&path, b"o\nthree\n");
        assert_eq!(log.check().unwrap(), FileChange::Grew);
        let grown = log.reload_grown(&AtomicBool::new(false), |_| {}).unwrap();
        // The unterminated last line got longer.
        assert_eq!(
            grown.lines_text(0..9).collect::<Vec<_>>(),
            ["one", "two", "three"]
        );
        assert_eq!(grown.check().unwrap(), FileChange::Unchanged);
        // The old snapshot still reads its own content.
        assert_eq!(log.lines_text(0..9).collect::<Vec<_>>(), ["one", "tw"]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn detects_truncation_and_rewrites() {
        let path = temp_file("truncate.log", b"aaaa\nbbbb\n");
        let log = LogFile::open(&path).unwrap();
        std::fs::write(&path, b"aaaa\n").unwrap();
        assert_eq!(log.check().unwrap(), FileChange::Replaced);
        // Same size, different content.
        std::fs::write(&path, b"aaaa\nbbbc\n").unwrap();
        assert_eq!(log.check().unwrap(), FileChange::Replaced);
        // Rewritten and longer: the old part changed, so not "grew".
        std::fs::write(&path, b"xaaa\nbbbb\nmore\n").unwrap();
        assert_eq!(log.check().unwrap(), FileChange::Replaced);
        std::fs::write(&path, b"").unwrap();
        assert_eq!(log.check().unwrap(), FileChange::Replaced);
        let again = log.reopen(&AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(again.line_count(), 0);
        std::fs::remove_file(path).unwrap();
    }

    fn open_read(path: &Path) -> LogFile {
        let options = OpenOptions {
            access: Access::Read,
            ..OpenOptions::default()
        };
        LogFile::open_with(path, options, &AtomicBool::new(false), |_| {}).unwrap()
    }

    #[test]
    fn reading_gives_what_mapping_gives() {
        let content = b"\x1b[31mred\x1b[0m\r\nplain\n\nlast";
        let path = temp_file("read.log", content);
        let read = open_read(&path);
        let mapped = LogFile::open(&path).unwrap();
        for log in [&read, &mapped] {
            assert_eq!(log.line_count(), 4);
            assert_eq!(log.byte_len(), content.len());
            assert_eq!(log.line(1).as_deref(), Some(&b"plain"[..]));
            assert_eq!(log.line(3).as_deref(), Some(&b"last"[..]));
            assert_eq!(log.line(4), None);
        }
        let all = |log: &LogFile| -> Vec<Vec<u8>> {
            log.text_block(0..10)
                .iter()
                .map(|l| l.into_owned())
                .collect()
        };
        assert_eq!(all(&read), all(&mapped));
        assert_eq!(
            read.text_lines(1..3).collect::<Vec<_>>(),
            mapped.text_lines(1..3).collect::<Vec<_>>()
        );
        let hidden = read.with_hide_ansi(true);
        assert_eq!(hidden.text_line(0).as_deref(), Some(&b"red"[..]));
        assert_eq!(all(&hidden)[0], b"red");
        assert_eq!(
            read.with_encoding(Some(Encoding::WINDOWS_1252))
                .unwrap()
                .line_count(),
            4
        );
        assert!(read.text_block(9..12).iter().next().is_none());

        let out = path.with_extension("saved");
        read.save_lines(&out, [1, 3], 2, &AtomicBool::new(false), |_| {})
            .unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"plain\nlast");
        let _ = std::fs::remove_file(out);
        std::fs::remove_file(path).unwrap();
    }

    /// A snapshot that reads its file survives the file being truncated
    /// (with a mapping, that is SIGBUS; on Windows, the truncation fails).
    #[test]
    fn reading_a_truncated_file() {
        let path = temp_file("read-truncated.log", b"aaaa\nbbbb\ncccc\n");
        let log = open_read(&path);
        std::fs::write(&path, b"aaaa\nbb").unwrap();
        assert_eq!(log.line(0).as_deref(), Some(&b"aaaa"[..]));
        assert_eq!(log.line(1).as_deref(), Some(&b"bb"[..]));
        assert_eq!(log.line(2).as_deref(), Some(&b""[..]));
        let lines: Vec<_> = log
            .text_block(0..3)
            .iter()
            .map(|l| l.into_owned())
            .collect();
        assert_eq!(lines, [&b"aaaa"[..], b"bb", b""]);
        assert_eq!(log.check().unwrap(), FileChange::Replaced);
        std::fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn detects_rotation() {
        let path = temp_file("rotate.log", b"old\n");
        let log = LogFile::open(&path).unwrap();
        let rotated = path.with_extension("log.1");
        std::fs::rename(&path, &rotated).unwrap();
        assert!(log.check().is_err(), "gone during the rotation");
        // A new file with the same content and name is another file.
        std::fs::write(&path, b"old\nnew\n").unwrap();
        assert_eq!(log.check().unwrap(), FileChange::Replaced);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(rotated).unwrap();
    }

    #[test]
    fn empty_file_grows() {
        let path = temp_file("empty-grow.log", b"");
        let log = LogFile::open(&path).unwrap();
        append(&path, b"first\n");
        assert_eq!(log.check().unwrap(), FileChange::Grew);
        let grown = log.reload_grown(&AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(grown.line_text(0).as_deref(), Some("first"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(LogFile::open("/nonexistent/kloggr.log").is_err());
    }
}
