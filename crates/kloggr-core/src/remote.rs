//! Following a file opened from a URL (#74; klogg: variar/klogg#508,
//! #802, not implemented there).
//!
//! The file is downloaded to the temporary folder, as by
//! [`download`](crate::download::download), and then kept up to date:
//! - every check interval, a request for the bytes from 4 KiB before the
//!   end of the local copy (`Range: bytes=N-`). The 4 KiB must be the same
//!   as the copy's last 4 KiB; the rest is appended to the copy, which the
//!   local watcher then reports as grown, as for any log;
//! - a remote file that is shorter, or whose 4 KiB differ, was truncated,
//!   rewritten or rotated: it is downloaded again, and the copy replaced;
//! - a server that ignores `Range` (it answers `200`) isn't downloaded
//!   again every interval: following stops until a reload;
//! - a response without a length (a stream, such as Azure's log stream) is
//!   shown as soon as it starts and appended as it arrives.
//!
//! With [`Fetch::last_bytes`] only the end of the file is downloaded
//! (`Range: bytes=-N`), from its first whole line; a server that ignores
//! it sends the whole file.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::download::{DownloadError, USER_AGENT, agent, file_name, free_path, parse_url};

/// The bytes before the end of the copy that a check asks for again and
/// compares (as [`LogFile::check`](crate::LogFile::check) does locally).
pub const OVERLAP: u64 = 4 << 10;

/// The longest wait between checks after errors.
pub const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// How the file is fetched (File > Open from URL's choices).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fetch {
    /// Keep fetching what is added to the file, or what a stream sends.
    pub follow: bool,
    /// Only the last bytes, from the first whole line in them.
    pub last_bytes: Option<u64>,
}

/// Shared with the thread running [`follow`].
#[derive(Debug)]
pub struct Control {
    /// Stops it, at once.
    pub cancel: Arc<AtomicBool>,
    /// Downloads the file again (View > Reload), or connects to a stream
    /// again; also resumes following after [`Event::NoRanges`].
    pub reload: AtomicBool,
    /// The time between checks, in milliseconds (read at each wait).
    pub interval_ms: AtomicU64,
}

impl Control {
    pub fn new(cancel: Arc<AtomicBool>, interval: Duration) -> Self {
        Self {
            cancel,
            reload: AtomicBool::new(false),
            interval_ms: AtomicU64::new(interval.as_millis() as u64),
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// What [`follow`] reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bytes received, and the total if known: the first download, or
    /// downloading again.
    Progress(u64, Option<u64>),
    /// The copy can be shown. `streaming`: it is a stream, still arriving.
    /// `whole`: only the end was asked for, but the server sent everything.
    Ready {
        path: PathBuf,
        streaming: bool,
        whole: bool,
    },
    /// A check is done; `n` bytes were added to the copy (0: none).
    Checked(u64),
    /// The remote file was truncated, rewritten or replaced: it is being
    /// downloaded again.
    Replaced,
    /// Downloaded again (or connected to the stream again): the copy was
    /// replaced.
    Reloaded,
    /// The server ignores `Range`: no more checks until a reload.
    NoRanges,
    /// A check failed (the error, with the URL's credentials hidden); the
    /// next one is in the given time.
    Retrying(String, Duration),
    /// The stream ended; a reload connects again.
    StreamEnded,
}

/// What one check found.
#[derive(Debug, PartialEq, Eq)]
enum Poll {
    Appended(u64),
    Replaced,
    NoRanges,
}

/// `Content-Range: bytes a-b/total` (`a-b` or `total` may be `*`).
#[derive(Debug, PartialEq, Eq)]
struct ContentRange {
    start: Option<u64>,
    total: Option<u64>,
}

fn content_range(response: &ureq::http::Response<ureq::Body>) -> Option<ContentRange> {
    parse_content_range(response.headers().get("content-range")?.to_str().ok()?)
}

fn parse_content_range(value: &str) -> Option<ContentRange> {
    let rest = value.trim().strip_prefix("bytes")?.trim_start();
    let (range, total) = rest.split_once('/')?;
    let start = match range.trim() {
        "*" => None,
        r => Some(r.split_once('-')?.0.trim().parse().ok()?),
    };
    Some(ContentRange {
        start,
        total: total.trim().parse().ok(),
    })
}

fn content_length(response: &ureq::http::Response<ureq::Body>) -> Option<u64> {
    response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
}

fn get(
    agent: &ureq::Agent,
    url: &str,
    range: Option<String>,
) -> Result<ureq::http::Response<ureq::Body>, DownloadError> {
    let mut request = agent.get(url).header("User-Agent", USER_AGENT);
    if let Some(range) = range {
        request = request.header("Range", range);
    }
    Ok(request.call()?)
}

/// The file, or its `range`. An empty file has no last bytes (`416`): then
/// the whole of it.
fn get_file(
    agent: &ureq::Agent,
    url: &str,
    range: Option<&str>,
) -> Result<ureq::http::Response<ureq::Body>, DownloadError> {
    let response = get(agent, url, range.map(str::to_owned))?;
    if range.is_some() && response.status().as_u16() == 416 {
        return get(agent, url, None);
    }
    Ok(response)
}

/// How long a stream's read waits before looking whether it must stop (or
/// connect again); then it waits again. A quiet log may send nothing for
/// minutes.
const STREAM_READ_WAIT: Duration = Duration::from_secs(1);

/// A stream's request: reads wait at most [`STREAM_READ_WAIT`] at a time
/// (see [`copy_body`]'s `quiet`).
fn get_stream(
    agent: &ureq::Agent,
    url: &str,
) -> Result<ureq::http::Response<ureq::Body>, DownloadError> {
    let response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .config()
        .timeout_per_read(Some(STREAM_READ_WAIT))
        .build()
        .call()?;
    check_status(&response)?;
    Ok(response)
}

/// A read that timed out: ureq's reader can be read again after it.
fn is_read_timeout(e: &std::io::Error) -> bool {
    e.get_ref()
        .and_then(|inner| inner.downcast_ref::<ureq::Error>())
        .is_some_and(|e| matches!(e, ureq::Error::Timeout(_)))
}

/// A status that isn't a success, as an error.
fn check_status(response: &ureq::http::Response<ureq::Body>) -> Result<u16, DownloadError> {
    match response.status().as_u16() {
        code @ 200..=299 => Ok(code),
        code => Err(DownloadError::Http(ureq::Error::StatusCode(code))),
    }
}

/// A downloaded copy: where it is, and which bytes of the remote file it
/// was given. The end is kept rather than taken from the copy's length, so
/// that a copy cleared meanwhile (Edit > Clear File) goes on with only the
/// new bytes.
struct Copy {
    path: PathBuf,
    remote_end: u64,
}

/// Copies `reader` to `out` in chunks, until its end or `stop()` (checked
/// before each read, and before writing what it read). With `skip_line`,
/// the bytes up to the first line feed are dropped (the partial first line
/// of a file's end). With `quiet`, a read that timed out isn't an error: it
/// reads again (a stream). Returns the bytes received and those dropped.
fn copy_body(
    reader: &mut impl Read,
    out: &mut impl Write,
    skip_line: bool,
    quiet: bool,
    stop: &dyn Fn() -> bool,
    mut progress: impl FnMut(u64),
) -> Result<(u64, u64), DownloadError> {
    let mut buf = vec![0; 256 * 1024];
    let (mut received, mut skipped) = (0u64, 0u64);
    let mut skipping = skip_line;
    loop {
        if stop() {
            return Err(DownloadError::Cancelled);
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if quiet && is_read_timeout(&e) => continue,
            Err(e) => return Err(e.into()),
        };
        if stop() {
            return Err(DownloadError::Cancelled);
        }
        received += n as u64;
        let mut chunk = &buf[..n];
        if skipping {
            match chunk.iter().position(|&b| b == b'\n') {
                Some(i) => {
                    skipped += i as u64 + 1;
                    chunk = &chunk[i + 1..];
                    skipping = false;
                }
                None => {
                    skipped += n as u64;
                    chunk = &[];
                }
            }
        }
        out.write_all(chunk)?;
        progress(received);
    }
    Ok((received, skipped))
}

/// Replaces `path` with the file `new`: renamed over it (the old file stays
/// mapped where it is shown until it is read again); where that is refused
/// (a file in use on Windows), written over it.
fn replace(new: &Path, path: &Path) -> std::io::Result<()> {
    if std::fs::rename(new, path).is_ok() {
        return Ok(());
    }
    let result = (|| {
        let mut from = File::open(new)?;
        let mut to = File::create(path)?;
        std::io::copy(&mut from, &mut to)?;
        to.sync_all()
    })();
    let _ = std::fs::remove_file(new);
    result
}

/// The part file next to `path`.
fn part_of(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.part",
        path.file_name().unwrap_or_default().to_string_lossy()
    ))
}

/// A downloaded copy, or a stream that has started, and what follows it.
pub struct Started {
    /// The copy, in the folder given to [`start`].
    pub path: PathBuf,
    /// It is a stream, still arriving.
    pub streaming: bool,
    /// Only the end was asked for, but the server sent the whole file.
    pub whole: bool,
    /// What keeps it up to date, with [`Fetch::follow`].
    pub follower: Option<Follower>,
}

/// Keeps a copy up to date: see [`Follower::run`].
pub struct Follower {
    agent: ureq::Agent,
    url: String,
    range: Option<String>,
    what: Followed,
}

enum Followed {
    Copy(Copy),
    Stream(ureq::http::Response<ureq::Body>, PathBuf),
}

/// Downloads `url` into a new file of `dir` named after the URL, or, for a
/// stream followed, connects to it and creates the (empty) file; progress
/// gets the bytes received and the total if known. Then, with
/// [`Fetch::follow`], [`Follower::run`] keeps the copy up to date.
pub fn start(
    url: &str,
    dir: &Path,
    fetch: Fetch,
    control: &Control,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<Started, DownloadError> {
    let url = parse_url(url).ok_or_else(|| DownloadError::BadUrl(url.to_owned()))?;
    let agent = agent(false);
    // One byte more: the one before the cut, so that a line starting right
    // at it is kept (the copy starts after the first line feed).
    let range = fetch
        .last_bytes
        .map(|n| format!("bytes=-{}", n.saturating_add(1)));
    let response = get_file(&agent, &url, range.as_deref())?;
    let status = check_status(&response)?;
    std::fs::create_dir_all(dir)?;
    let path = free_path(dir, &file_name(&url));
    let whole = fetch.last_bytes.is_some() && status == 200 && content_length(&response) != Some(0);

    if fetch.follow && status == 200 && content_length(&response).is_none() {
        // Again without the time limit on reads; nothing was written, so
        // the history a log stream starts with isn't repeated.
        drop(response);
        let response = get_stream(&agent, &url)?;
        File::create(&path)?;
        return Ok(Started {
            path: path.clone(),
            streaming: true,
            whole: false,
            follower: Some(Follower {
                agent,
                url,
                range: None,
                what: Followed::Stream(response, path.clone()),
            }),
        });
    }
    let copy = download_to(response, &path, control, &mut progress)?;
    Ok(Started {
        path,
        streaming: false,
        whole,
        follower: fetch.follow.then_some(Follower {
            agent,
            url,
            range,
            what: Followed::Copy(copy),
        }),
    })
}

impl Follower {
    /// Keeps the copy up to date (see the module docs) until `control` is
    /// cancelled or the copy is removed (its tab was closed). Errors are
    /// reported as [`Event::Retrying`].
    pub fn run(self, control: &Control, mut events: impl FnMut(Event)) {
        let Self {
            agent,
            url,
            range,
            what,
        } = self;
        match what {
            Followed::Copy(copy) => poll_loop(&agent, &url, range, copy, control, &mut events),
            Followed::Stream(response, path) => {
                if let Err(e) = stream(&agent, &url, response, &path, control, &mut events) {
                    // The copy couldn't be written: nothing more to do.
                    events(Event::Retrying(
                        crate::download::describe(&e, &url),
                        Duration::ZERO,
                    ));
                }
            }
        }
    }
}

/// [`start`], [`Event::Ready`], then [`Follower::run`]: the whole of it on
/// this thread.
pub fn follow(
    url: &str,
    dir: &Path,
    fetch: Fetch,
    control: &Control,
    mut events: impl FnMut(Event),
) -> Result<(), DownloadError> {
    let started = start(url, dir, fetch, control, |got, total| {
        events(Event::Progress(got, total))
    })?;
    events(Event::Ready {
        path: started.path.clone(),
        streaming: started.streaming,
        whole: started.whole,
    });
    if let Some(follower) = started.follower {
        follower.run(control, events);
    }
    Ok(())
}

/// Writes the body of `response` to `path` through its part file, and
/// returns the copy.
fn download_to(
    response: ureq::http::Response<ureq::Body>,
    path: &Path,
    control: &Control,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Copy, DownloadError> {
    let range = content_range(&response).filter(|_| response.status().as_u16() == 206);
    let start = range.as_ref().and_then(|r| r.start).unwrap_or(0);
    let total = range
        .as_ref()
        .and_then(|r| r.total.map(|t| t.saturating_sub(start)))
        .or_else(|| content_length(&response));
    let part = part_of(path);
    let result = (|| {
        let mut reader = response.into_body().into_reader();
        let mut out = std::io::BufWriter::new(File::create(&part)?);
        progress(0, total);
        let (received, _) = copy_body(
            &mut reader,
            &mut out,
            start > 0,
            false,
            &|| control.cancelled(),
            |got| progress(got, total),
        )?;
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        replace(&part, path)?;
        Ok(Copy {
            path: path.to_path_buf(),
            remote_end: start + received,
        })
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Why a wait ended.
#[derive(Debug, PartialEq, Eq)]
enum Wake {
    Timeout,
    Reload,
    Stop,
}

/// Waits `time`, or until a reload is asked for, or it must stop (cancelled,
/// or the copy is gone). With `time` `None`, waits for one of the last two.
fn wait(control: &Control, path: &Path, time: Option<Duration>) -> Wake {
    let until = time.map(|t| Instant::now() + t);
    loop {
        if control.cancelled() || !path.exists() {
            return Wake::Stop;
        }
        if control.reload.swap(false, Ordering::Relaxed) {
            return Wake::Reload;
        }
        let now = Instant::now();
        if until.is_some_and(|u| now >= u) {
            return Wake::Timeout;
        }
        let step = Duration::from_millis(50);
        std::thread::sleep(until.map_or(step, |u| (u - now).min(step)));
    }
}

fn interval(control: &Control) -> Duration {
    Duration::from_millis(control.interval_ms.load(Ordering::Relaxed).max(10))
}

/// Checks the file every interval, until stopped.
fn poll_loop(
    agent: &ureq::Agent,
    url: &str,
    range: Option<String>,
    mut copy: Copy,
    control: &Control,
    events: &mut dyn FnMut(Event),
) {
    let mut failures = 0u32;
    let mut stopped = false;
    loop {
        let delay = if stopped {
            None
        } else if failures > 0 {
            Some(backoff(interval(control), failures))
        } else {
            Some(interval(control))
        };
        let reload = match wait(control, &copy.path, delay) {
            Wake::Stop => return,
            Wake::Reload => true,
            Wake::Timeout => false,
        };
        if reload {
            stopped = false;
        }
        let result = if reload {
            download_again(agent, url, range.as_deref(), &mut copy, control, events)
        } else {
            match poll(agent, url, &mut copy, control) {
                Ok(Poll::Appended(n)) => {
                    events(Event::Checked(n));
                    Ok(())
                }
                Ok(Poll::NoRanges) => {
                    events(Event::NoRanges);
                    stopped = true;
                    Ok(())
                }
                Ok(Poll::Replaced) => {
                    events(Event::Replaced);
                    download_again(agent, url, range.as_deref(), &mut copy, control, events)
                }
                Err(e) => Err(e),
            }
        };
        match result {
            Ok(()) => failures = 0,
            Err(DownloadError::Cancelled) => return,
            Err(e) => {
                failures += 1;
                let next = backoff(interval(control), failures);
                events(Event::Retrying(crate::download::describe(&e, url), next));
            }
        }
    }
}

/// The wait after `failures` failed checks in a row: the interval, doubled
/// each time from the second, at most [`MAX_BACKOFF`] (or the interval if
/// longer).
fn backoff(interval: Duration, failures: u32) -> Duration {
    let doubled = interval.saturating_mul(1 << failures.saturating_sub(1).min(16));
    doubled.min(MAX_BACKOFF.max(interval))
}

fn download_again(
    agent: &ureq::Agent,
    url: &str,
    range: Option<&str>,
    copy: &mut Copy,
    control: &Control,
    events: &mut dyn FnMut(Event),
) -> Result<(), DownloadError> {
    let response = get_file(agent, url, range)?;
    check_status(&response)?;
    *copy = download_to(response, &copy.path, control, &mut |got, total| {
        events(Event::Progress(got, total))
    })?;
    events(Event::Reloaded);
    Ok(())
}

/// One check (see the module docs).
fn poll(
    agent: &ureq::Agent,
    url: &str,
    copy: &mut Copy,
    control: &Control,
) -> Result<Poll, DownloadError> {
    let local_len = std::fs::metadata(&copy.path)?.len();
    let end = copy.remote_end;
    // Less when the copy was cleared: then only what follows is compared.
    let overlap = local_len.min(OVERLAP).min(end);
    let from = end - overlap;
    let response = get(agent, url, Some(format!("bytes={from}-")))?;
    match response.status().as_u16() {
        200 => Ok(Poll::NoRanges),
        416 => {
            let total = content_range(&response).and_then(|r| r.total);
            Ok(match total {
                Some(total) if total < end => Poll::Replaced,
                Some(_) => Poll::Appended(0),
                // Without the size, nothing tells an unchanged file from
                // a shorter one.
                None => Poll::NoRanges,
            })
        }
        206 => {
            let range = content_range(&response);
            if range.as_ref().and_then(|r| r.start) != Some(from) {
                return Ok(Poll::Replaced);
            }
            if range.and_then(|r| r.total).is_some_and(|t| t < end) {
                return Ok(Poll::Replaced);
            }
            let mut reader = response.into_body().into_reader();
            let mut theirs = vec![0; overlap as usize];
            let got = read_full(&mut reader, &mut theirs)?;
            if got < theirs.len() {
                return Ok(Poll::Replaced);
            }
            let mut ours = vec![0; overlap as usize];
            let mut file = File::open(&copy.path)?;
            // Cleared (Edit > Clear File) while the request was out: not a
            // failure; the next check compares what is left.
            let cleared = || Ok(Poll::Appended(0));
            if file.metadata()?.len() < local_len {
                return cleared();
            }
            file.seek(SeekFrom::Start(local_len - overlap))?;
            match file.read_exact(&mut ours) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return cleared(),
                Err(e) => return Err(e.into()),
            }
            if ours != theirs {
                return Ok(Poll::Replaced);
            }
            let mut out = std::fs::OpenOptions::new().append(true).open(&copy.path)?;
            let path = copy.path.clone();
            let (added, _) = copy_body(
                &mut reader,
                &mut out,
                false,
                false,
                &|| control.cancelled() || !path.exists(),
                |_| {},
            )?;
            copy.remote_end += added;
            Ok(Poll::Appended(added))
        }
        code => Err(DownloadError::Http(ureq::Error::StatusCode(code))),
    }
}

/// Reads until `buf` is full or the end; returns the bytes read.
fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match reader.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}

/// Appends a stream to `path` as it arrives. When it ends (or fails), waits
/// for a reload; a reload while it arrives stops it. Either way the reload
/// connects again and starts a new copy.
fn stream(
    agent: &ureq::Agent,
    url: &str,
    mut response: ureq::http::Response<ureq::Body>,
    path: &Path,
    control: &Control,
    events: &mut dyn FnMut(Event),
) -> Result<(), DownloadError> {
    loop {
        let result = (|| {
            let mut out = std::fs::OpenOptions::new().append(true).open(path)?;
            let mut reader = response.into_body().into_reader();
            copy_body(
                &mut reader,
                &mut out,
                false,
                true,
                &|| control.cancelled() || !path.exists() || control.reload.load(Ordering::Relaxed),
                |_| {},
            )
        })();
        // Connect again on a reload only: a log stream sends its recent
        // history first, which would repeat lines.
        let reload_now = match result {
            Ok(_) => {
                events(Event::StreamEnded);
                false
            }
            Err(DownloadError::Cancelled) => {
                if !control.reload.swap(false, Ordering::Relaxed) || control.cancelled() {
                    return Ok(());
                }
                true
            }
            Err(e) => {
                events(Event::Retrying(
                    crate::download::describe(&e, url),
                    Duration::ZERO,
                ));
                false
            }
        };
        let mut waited = reload_now;
        loop {
            if !waited {
                match wait(control, path, None) {
                    Wake::Stop => return Ok(()),
                    Wake::Timeout => unreachable!("no timeout"),
                    Wake::Reload => {}
                }
            }
            waited = false;
            match get_stream(agent, url) {
                Ok(r) => {
                    // A new, empty copy in the old one's place: the view
                    // reads it again from the start.
                    let part = part_of(path);
                    File::create(&part)?;
                    replace(&part, path)?;
                    events(Event::Reloaded);
                    response = r;
                    break;
                }
                Err(e) => events(Event::Retrying(
                    crate::download::describe(&e, url),
                    Duration::ZERO,
                )),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::net::TcpListener;
    use std::sync::Mutex;

    #[test]
    fn content_ranges() {
        assert_eq!(
            parse_content_range("bytes 100-199/1000"),
            Some(ContentRange {
                start: Some(100),
                total: Some(1000)
            })
        );
        assert_eq!(
            parse_content_range("bytes */1000"),
            Some(ContentRange {
                start: None,
                total: Some(1000)
            })
        );
        assert_eq!(
            parse_content_range("bytes 5-9/*"),
            Some(ContentRange {
                start: Some(5),
                total: None
            })
        );
        assert_eq!(parse_content_range("items 1-2/3"), None);
    }

    #[test]
    fn backoff_doubles_up_to_a_minute() {
        let s = Duration::from_secs;
        assert_eq!(backoff(s(5), 1), s(5));
        assert_eq!(backoff(s(5), 2), s(10));
        assert_eq!(backoff(s(5), 3), s(20));
        assert_eq!(backoff(s(5), 10), s(60));
        assert_eq!(
            backoff(s(120), 3),
            s(120),
            "never shorter than the interval"
        );
    }

    /// What the fake server serves.
    #[derive(Default)]
    struct Served {
        body: Vec<u8>,
        /// Answers `200` with the whole body to range requests.
        ignore_ranges: bool,
        /// Sends the body without a length, then keeps the connection
        /// open until `end_stream`.
        stream: bool,
        end_stream: bool,
        /// Answers `206` as if the range started here.
        wrong_start: Option<u64>,
        /// Answers `416` without a `Content-Range`.
        no_content_range: bool,
        /// The Range headers received, in order.
        ranges: Vec<Option<String>>,
        /// The Authorization headers received.
        auth: Vec<Option<String>>,
        /// Requests wait while it is set (after they are recorded).
        hold: bool,
    }

    /// A local HTTP server answering every request from `served`.
    struct Server {
        url: String,
        served: Arc<Mutex<Served>>,
    }

    impl Server {
        fn new(body: &[u8]) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
            let served = Arc::new(Mutex::new(Served {
                body: body.to_vec(),
                ..Served::default()
            }));
            let shared = served.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { return };
                    let served = shared.clone();
                    std::thread::spawn(move || answer(stream, &served));
                }
            });
            Self { url, served }
        }

        fn set(&self, f: impl FnOnce(&mut Served)) {
            f(&mut self.served.lock().unwrap());
        }

        fn ranges(&self) -> Vec<Option<String>> {
            self.served.lock().unwrap().ranges.clone()
        }
    }

    fn answer(mut stream: std::net::TcpStream, served: &Mutex<Served>) {
        let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
        let (mut range, mut auth) = (None, None);
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 2 {
            let lower = line.to_ascii_lowercase();
            if let Some(v) = lower.strip_prefix("range:") {
                range = Some(v.trim().to_owned());
            }
            if lower.starts_with("authorization:") {
                auth = Some(line["authorization:".len()..].trim().to_owned());
            }
            line.clear();
        }
        served.lock().unwrap().ranges.push(range.clone());
        while served.lock().unwrap().hold {
            std::thread::sleep(Duration::from_millis(5));
        }
        let (body, ignore, is_stream, wrong_start, no_content_range) = {
            let mut s = served.lock().unwrap();
            s.auth.push(auth);
            (
                s.body.clone(),
                s.ignore_ranges,
                s.stream,
                s.wrong_start,
                s.no_content_range,
            )
        };
        if is_stream {
            let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
            stream.write_all(head.as_bytes()).unwrap();
            let chunk = format!("{:x}\r\n", body.len());
            stream.write_all(chunk.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
            stream.write_all(b"\r\n").unwrap();
            stream.flush().unwrap();
            while !served.lock().unwrap().end_stream {
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = stream.write_all(b"0\r\n\r\n");
            return;
        }
        let len = body.len() as u64;
        let range = range.filter(|_| !ignore).and_then(|r| {
            let r = r.strip_prefix("bytes=")?;
            let (a, b) = r.split_once('-')?;
            Some(if a.is_empty() {
                len.saturating_sub(b.parse().ok()?)
            } else {
                a.parse().ok()?
            })
        });
        let (status, extra, part) = match range {
            None => ("200 OK", String::new(), &body[..]),
            Some(from) if from >= len => (
                "416 Range Not Satisfiable",
                if no_content_range {
                    String::new()
                } else {
                    format!("Content-Range: bytes */{len}\r\n")
                },
                &[][..],
            ),
            Some(from) => (
                "206 Partial Content",
                format!(
                    "Content-Range: bytes {}-{}/{len}\r\n",
                    wrong_start.unwrap_or(from),
                    len - 1
                ),
                &body[from as usize..],
            ),
        };
        let head = format!(
            "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
            part.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(part);
    }

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("kloggr-remote-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Runs [`follow`] on a thread, with a 20 ms interval; events are
    /// collected.
    struct Run {
        control: Arc<Control>,
        events: Arc<Mutex<Vec<Event>>>,
        thread: Option<std::thread::JoinHandle<Result<(), DownloadError>>>,
    }

    impl Run {
        fn start(url: String, dir: &Path, fetch: Fetch) -> Self {
            let control = Arc::new(Control::new(Arc::default(), Duration::from_millis(20)));
            let events = Arc::new(Mutex::new(Vec::new()));
            let (c, e, dir) = (control.clone(), events.clone(), dir.to_path_buf());
            let thread = std::thread::spawn(move || {
                follow(&url, &dir, fetch, &c, |ev| e.lock().unwrap().push(ev))
            });
            Self {
                control,
                events,
                thread: Some(thread),
            }
        }

        fn events(&self) -> Vec<Event> {
            self.events.lock().unwrap().clone()
        }

        fn path(&self) -> PathBuf {
            self.wait_for(|e| matches!(e, Event::Ready { .. }));
            self.events()
                .into_iter()
                .find_map(|e| match e {
                    Event::Ready { path, .. } => Some(path),
                    _ => None,
                })
                .unwrap()
        }

        /// Waits (at most 10 s) until an event matches.
        fn wait_for(&self, f: impl Fn(&Event) -> bool) {
            let start = Instant::now();
            while !self.events().iter().any(&f) {
                assert!(
                    start.elapsed() < Duration::from_secs(10),
                    "{:?}",
                    self.events()
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// Waits until `path` holds `bytes`.
        fn wait_content(&self, path: &Path, bytes: &[u8]) {
            let start = Instant::now();
            while std::fs::read(path).ok().as_deref() != Some(bytes) {
                assert!(
                    start.elapsed() < Duration::from_secs(10),
                    "{:?} {:?}",
                    String::from_utf8_lossy(&std::fs::read(path).unwrap_or_default()),
                    self.events()
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn clear(&self) {
            self.events.lock().unwrap().clear();
        }

        fn stop(mut self) -> Result<(), DownloadError> {
            self.control.cancel.store(true, Ordering::Relaxed);
            self.thread.take().unwrap().join().unwrap()
        }
    }

    impl Drop for Run {
        fn drop(&mut self) {
            self.control.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn lines(range: std::ops::Range<usize>) -> Vec<u8> {
        range
            .map(|i| format!("2027-01-01T10:21:{:02}.102Z INFO orders line {i}\n", i % 60))
            .collect::<String>()
            .into_bytes()
    }

    #[test]
    fn appends_what_the_server_adds() {
        let dir = Dir::new("append");
        let first = lines(0..200);
        let server = Server::new(&first);
        let run = Run::start(
            format!("{}/logs/app.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        let path = run.path();
        assert!(path.ends_with("app.log"), "{path:?}");
        assert_eq!(std::fs::read(&path).unwrap(), first);
        // Nothing new: the check asks for the last 4 KiB again.
        run.wait_for(|e| *e == Event::Checked(0));
        let from = first.len() as u64 - OVERLAP;
        assert!(
            server.ranges().contains(&Some(format!("bytes={from}-"))),
            "{:?}",
            server.ranges()
        );
        let all = lines(0..260);
        server.set(|s| s.body = all.clone());
        run.wait_content(&path, &all);
        run.wait_for(|e| matches!(e, Event::Checked(n) if *n > 0));
        assert!(!run.events().contains(&Event::Replaced));
        run.stop().unwrap();
    }

    #[test]
    fn a_rotated_or_truncated_file_is_downloaded_again() {
        let dir = Dir::new("rotate");
        let server = Server::new(&lines(0..200));
        let run = Run::start(
            format!("{}/app.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        let path = run.path();
        // Rotated: a new file, longer, with other bytes before the old end.
        let rotated = lines(1000..1300);
        server.set(|s| s.body = rotated.clone());
        run.wait_content(&path, &rotated);
        run.wait_for(|e| *e == Event::Reloaded);
        assert!(run.events().contains(&Event::Replaced));
        // Truncated: shorter than the copy.
        run.clear();
        server.set(|s| s.body = b"restarted\n".to_vec());
        run.wait_content(&path, b"restarted\n");
        run.wait_for(|e| *e == Event::Reloaded);
        // Then it grows again from there.
        server.set(|s| s.body = b"restarted\nnext\n".to_vec());
        run.wait_content(&path, b"restarted\nnext\n");
        let left: Vec<_> = std::fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left.len(), 1, "no part file left: {left:?}");
        run.stop().unwrap();
    }

    #[test]
    fn a_server_ignoring_ranges_stops_following_until_a_reload() {
        let dir = Dir::new("noranges");
        let server = Server::new(b"one\ntwo\n");
        server.set(|s| s.ignore_ranges = true);
        let run = Run::start(
            format!("{}/app.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        let path = run.path();
        run.wait_for(|e| *e == Event::NoRanges);
        let requests = server.ranges().len();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(server.ranges().len(), requests, "no more requests");
        // A reload downloads it again, then checks once more.
        server.set(|s| s.body = b"one\ntwo\nthree\n".to_vec());
        run.clear();
        run.control.reload.store(true, Ordering::Relaxed);
        run.wait_content(&path, b"one\ntwo\nthree\n");
        run.wait_for(|e| *e == Event::NoRanges);
        run.stop().unwrap();
    }

    #[test]
    fn last_bytes_start_at_a_whole_line() {
        let dir = Dir::new("last");
        let all = lines(0..1000);
        let server = Server::new(&all);
        let run = Run::start(
            format!("{}/big.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: Some(10_000),
            },
        );
        let path = run.path();
        assert_eq!(server.ranges()[0].as_deref(), Some("bytes=-10001"));
        let copy = std::fs::read(&path).unwrap();
        assert!(
            copy.len() < 10_000 && all.ends_with(&copy),
            "{}",
            copy.len()
        );
        let cut = all.len() - copy.len();
        assert_eq!(all[cut - 1], b'\n', "starts after a line feed");
        assert!(run.events().iter().any(|e| matches!(
            e,
            Event::Ready {
                whole: false,
                streaming: false,
                ..
            }
        )));
        // Following asks for the bytes after the remote end, not the copy's.
        let more = lines(0..1010);
        server.set(|s| s.body = more.clone());
        run.wait_content(&path, &more[cut..]);
        run.stop().unwrap();

        // A server without ranges sends the whole file.
        let dir = Dir::new("last-whole");
        let server = Server::new(b"a\nb\n");
        server.set(|s| s.ignore_ranges = true);
        let run = Run::start(
            format!("{}/big.log", server.url),
            &dir.0,
            Fetch {
                follow: false,
                last_bytes: Some(2),
            },
        );
        let path = run.path();
        assert_eq!(std::fs::read(&path).unwrap(), b"a\nb\n");
        assert!(
            run.events()
                .iter()
                .any(|e| matches!(e, Event::Ready { whole: true, .. }))
        );
        run.stop().unwrap();
    }

    #[test]
    fn streams_show_at_once_and_reconnect_on_reload() {
        let dir = Dir::new("stream");
        let server = Server::new(b"Welcome, you are now connected to log-streaming service.\n");
        server.set(|s| s.stream = true);
        let run = Run::start(
            format!("{}/api/logstream", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        let path = run.path();
        assert!(run.events().iter().any(|e| matches!(
            e,
            Event::Ready {
                streaming: true,
                ..
            }
        )));
        run.wait_content(
            &path,
            b"Welcome, you are now connected to log-streaming service.\n",
        );
        server.set(|s| s.end_stream = true);
        run.wait_for(|e| *e == Event::StreamEnded);
        // A reload connects again, with a new copy.
        server.set(|s| {
            s.end_stream = false;
            s.body = b"again\n".to_vec();
        });
        run.control.reload.store(true, Ordering::Relaxed);
        run.wait_content(&path, b"again\n");
        run.wait_for(|e| *e == Event::Reloaded);
        // A read waiting for the stream ends with its next data (or its end).
        server.set(|s| s.end_stream = true);
        run.stop().unwrap();
    }

    #[test]
    fn removing_the_copy_stops_it() {
        let dir = Dir::new("stop");
        let server = Server::new(b"x\n");
        let mut run = Run::start(
            format!("{}/a.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        let path = run.path();
        std::fs::remove_file(&path).unwrap();
        // Not cancelled: it stops by itself.
        assert!(run.thread.take().unwrap().join().unwrap().is_ok());
    }

    #[test]
    fn credentials_in_the_url_are_sent() {
        let dir = Dir::new("auth");
        let server = Server::new(b"x\n");
        let url = server.url.replace("http://", "http://user:secret@") + "/a.log?sig=abc";
        let run = Run::start(url, &dir.0, Fetch::default());
        run.path();
        let auth = server.served.lock().unwrap().auth.clone();
        assert!(
            auth[0].as_deref().is_some_and(|a| a.starts_with("Basic ")),
            "{auth:?}"
        );
        run.stop().unwrap();
        let control = Control::new(Arc::default(), Duration::from_millis(20));
        let err = follow("ftp://h/a", &dir.0, Fetch::default(), &control, |_| {});
        assert!(matches!(err, Err(DownloadError::BadUrl(_))));
    }

    #[test]
    fn failing_checks_are_retried_with_the_url_hidden() {
        let dir = Dir::new("retry");
        let body = lines(0..10);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = Arc::new(AtomicU64::new(0));
        let served = count.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 2 {
                    line.clear();
                }
                // The first request gets the file, the others a 500.
                let head = if served.fetch_add(1, Ordering::Relaxed) == 0 {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                } else {
                    "HTTP/1.1 500 Oops\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()
                };
                let _ = stream.write_all(head.as_bytes());
                if head.starts_with("HTTP/1.1 200") {
                    let _ = stream.write_all(&body);
                }
            }
        });
        let url = format!("http://user:secret@127.0.0.1:{port}/a.log?sig=abc");
        let run = Run::start(
            url,
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        run.path();
        run.wait_for(|e| matches!(e, Event::Retrying(..)));
        run.wait_for(|e| matches!(e, Event::Retrying(_, d) if *d > Duration::from_millis(20)));
        for event in run.events() {
            if let Event::Retrying(text, _) = event {
                assert!(text.contains("500"), "{text}");
                assert!(
                    !text.contains("secret") && !text.contains("sig=abc"),
                    "{text}"
                );
            }
        }
        run.stop().unwrap();
    }

    #[test]
    fn a_cleared_copy_goes_on_with_only_new_bytes() {
        let dir = Dir::new("cleared");
        let server = Server::new(b"one\ntwo\n");
        let run = Run::start(
            format!("{}/app.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        let path = run.path();
        run.wait_for(|e| matches!(e, Event::Checked(_)));
        // Edit > Clear File empties the copy while a check is out: it asked
        // for the 8 bytes to compare, which the copy no longer has.
        server.set(|s| s.hold = true);
        let held = server.ranges().len() + 1;
        while server.ranges().len() < held {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(server.ranges()[held - 1].as_deref(), Some("bytes=0-"));
        std::fs::write(&path, b"").unwrap();
        server.set(|s| {
            s.body.extend_from_slice(b"three\n");
            s.hold = false;
        });
        run.wait_content(&path, b"three\n");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(std::fs::read(&path).unwrap(), b"three\n");
        // Then only what follows the old end, and no failure on the way.
        assert!(
            server.ranges()[held..]
                .iter()
                .all(|r| r.as_deref() == Some("bytes=8-")),
            "{:?}",
            server.ranges()
        );
        assert!(
            !run.events()
                .iter()
                .any(|e| matches!(e, Event::Retrying(..))),
            "{:?}",
            run.events()
        );
        run.stop().unwrap();
    }

    #[test]
    fn the_end_of_an_empty_file_is_the_empty_file() {
        let dir = Dir::new("empty");
        let server = Server::new(b"");
        let run = Run::start(
            format!("{}/empty.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: Some(1000),
            },
        );
        let path = run.path();
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        assert_eq!(server.ranges()[..2], [Some("bytes=-1001".into()), None]);
        assert!(
            run.events()
                .iter()
                .any(|e| matches!(e, Event::Ready { whole: false, .. }))
        );
        server.set(|s| s.body = b"first\n".to_vec());
        run.wait_content(&path, b"first\n");
        run.stop().unwrap();
    }

    #[test]
    fn a_cut_right_after_a_line_feed_keeps_the_next_line() {
        let dir = Dir::new("cut");
        // The last 6 bytes are exactly "three\n", after a line feed.
        let server = Server::new(b"one\ntwo\nthree\n");
        let run = Run::start(
            format!("{}/app.log", server.url),
            &dir.0,
            Fetch {
                follow: false,
                last_bytes: Some(6),
            },
        );
        assert_eq!(std::fs::read(run.path()).unwrap(), b"three\n");
        run.stop().unwrap();
    }

    #[test]
    fn a_416_without_the_size_stops_following() {
        let dir = Dir::new("416");
        let server = Server::new(b"one\n");
        server.set(|s| s.no_content_range = true);
        let run = Run::start(
            format!("{}/app.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        run.path();
        // The copy's whole length is asked for again (the overlap), so the
        // server must see the copy as ending: empty it on the server.
        server.set(|s| s.body.clear());
        run.wait_for(|e| *e == Event::NoRanges);
        run.stop().unwrap();
    }

    #[test]
    fn a_part_starting_elsewhere_downloads_again() {
        let dir = Dir::new("wrong-start");
        let server = Server::new(b"one\ntwo\n");
        let run = Run::start(
            format!("{}/app.log", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        let path = run.path();
        run.clear();
        server.set(|s| s.wrong_start = Some(3));
        run.wait_for(|e| *e == Event::Replaced);
        server.set(|s| s.wrong_start = None);
        run.wait_content(&path, b"one\ntwo\n");
        run.stop().unwrap();
    }

    #[test]
    fn a_quiet_stream_stops_and_reloads_while_open() {
        let dir = Dir::new("quiet");
        let server = Server::new(b"hello\n");
        server.set(|s| s.stream = true);
        let run = Run::start(
            format!("{}/api/logstream", server.url),
            &dir.0,
            Fetch {
                follow: true,
                last_bytes: None,
            },
        );
        let path = run.path();
        run.wait_content(&path, b"hello\n");
        // F5 while it arrives: connects again, into a new copy.
        server.set(|s| s.body = b"again\n".to_vec());
        run.clear();
        run.control.reload.store(true, Ordering::Relaxed);
        run.wait_for(|e| *e == Event::Reloaded);
        run.wait_content(&path, b"again\n");
        assert_eq!(server.ranges().len(), 3, "the first, then two streams");
        // Closing the tab stops it while the server sends nothing.
        let started = Instant::now();
        run.stop().unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(!run_ended(&server));
    }

    fn run_ended(server: &Server) -> bool {
        server.served.lock().unwrap().end_stream
    }
}
