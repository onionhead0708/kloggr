//! Live files: reloading a file that changes on disk, and follow mode
//! (klogg: `LogData::fileChangedOnDisk`, `CrawlerWidget::fileChangedHandler`,
//! `loadingFinishedHandler`, and the "Follow File" action).
//!
//! A [`Watcher`] reports that the file may have changed; a worker thread then
//! [checks](LogFile::check) it and makes a new snapshot:
//! - appended data: the new snapshot shares the old index and the views keep
//!   their place; with auto-refresh on, the new lines are searched;
//! - truncated, rewritten or rotated: the file is indexed again, and marks
//!   and search results are dropped (klogg does the same); with auto-refresh
//!   on, the search runs again.
//!
//! View > Reload (F5) indexes the file again the same way (klogg:
//! `CrawlerWidget::reload`), and View > Stop (Esc) cancels a search or the
//! indexing (klogg: `stopLoading`). Indexing shows its progress in the status
//! line.
//!
//! In follow mode both views stay at the bottom. Scrolling one of them up or
//! jumping elsewhere in it stops that view tailing, while the file is still
//! followed and the other view goes on; that view tails again at the bottom
//! or with Shift+G (#49). `f`, F10 and the Follow button turn following the
//! file on and off. Without it, Shift+G or scrolling down at the bottom
//! starts following.

use crate::msg;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Focusable as _, Window};
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Context, Task, actions};
use kloggr_core::file::OpenError;
use kloggr_core::search::FilteredLines;
use kloggr_core::{Encoding, FileChange, LogFile, OpenOptions, Watcher};

use crate::background;
use crate::crawler::{self, Crawler, CrawlerEvent, SearchInfo};
use crate::preferences::Preferences;
use crate::shortcuts::Shortcut;

actions!(
    follow,
    [
        ToggleFollow,
        Reload,
        Stop,
        InsertSeparator,
        PreviousSeparator,
        NextSeparator,
        ClearSeparators
    ]
);

/// klogg: `MainWindowFollowFile` (F and F10), `MainWindowReload`
/// (`QKeySequence::Refresh`) and `MainWindowStop` (`QKeySequence::Cancel`).
pub fn shortcuts() -> Vec<Shortcut> {
    vec![
        Shortcut::new(
            "mainwindow.follow_file",
            msg!("Follow file"),
            Some(crawler::CONTEXT),
            &["f", "f10"],
            ToggleFollow,
        ),
        Shortcut::new(
            "mainwindow.reload",
            msg!("Reload file"),
            None,
            &["f5", "secondary-r"],
            Reload,
        )
        // View > Reload shows F5 (#207).
        .menu_shows_first(),
        Shortcut::new(
            "mainwindow.stop",
            msg!("Stop file loading"),
            None,
            &["escape"],
            Stop,
        ),
        // kloggr (#48): a line under the last line, to see what comes next.
        Shortcut::new(
            "crawler.insert_separator",
            msg!("Insert separator"),
            Some(crawler::CONTEXT),
            &["secondary-enter"],
            InsertSeparator,
        ),
        // Next to the marks' `[` `]`.
        Shortcut::new(
            "logview.next_separator",
            msg!("Jump to next separator"),
            Some(crate::log_view::CONTEXT),
            &["}"],
            NextSeparator,
        ),
        Shortcut::new(
            "logview.prev_separator",
            msg!("Jump to previous separator"),
            Some(crate::log_view::CONTEXT),
            &["{"],
            PreviousSeparator,
        ),
    ]
}

#[cfg(test)]
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    crate::shortcuts::default_bindings(shortcuts())
}

/// The watcher of the open file and the task that applies its changes.
#[derive(Default)]
pub struct Watch {
    _watcher: Option<Watcher>,
    /// Wakes the reload task; tests send on it directly.
    pub(crate) changed: Option<async_channel::Sender<()>>,
    _task: Option<Task<()>>,
    /// Wakes it every polling interval (klogg: `FileWatcher::checkTimer_`).
    _poll: Option<Task<()>>,
    /// The options it was started with: native, polling, interval.
    pub(crate) settings: (bool, bool, u32),
}

/// The file watching options (Options > File).
pub(crate) fn watch_settings(cx: &gpui::App) -> (bool, bool, u32) {
    let file = &Preferences::get(cx).file;
    (file.native_watch, file.poll, file.poll_interval_ms)
}

/// The longest time between two checks of a file kloggr itself writes.
const OWN_FILE_INTERVAL: Duration = Duration::from_secs(1);

/// How often to check `path`, if at all: at the interval of Options > File
/// when it is on. A file kloggr writes as it arrives (standard input, a
/// URL) is checked at least every second whatever the options: its writer
/// keeps it open, and macOS reports the change only when it is closed
/// (#212).
fn check_interval(
    path: &Path,
    (_, poll, ms): (bool, bool, u32),
    cx: &gpui::App,
) -> Option<Duration> {
    let option = poll.then(|| Duration::from_millis(u64::from(ms.max(10))));
    if kloggr_core::stdin::is_capture(path) || crate::remote::is_from_url(path, cx) {
        return Some(option.map_or(OWN_FILE_INTERVAL, |i| i.min(OWN_FILE_INTERVAL)));
    }
    option
}

/// The file is indexed again from the start (klogg: `FullReindexOperation`).
pub(crate) struct Reindex {
    /// Progress shown in the status line.
    pub(crate) percent: u8,
    /// View > Reload: keep the marks and search again when it is done.
    keep: bool,
    cancel: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for Reindex {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

enum ReindexEvent {
    Progress(u8),
    Done(Result<Arc<LogFile>, OpenError>),
}

/// What changed on disk.
enum Change {
    /// A newer snapshot with the appended data.
    Grew(Arc<LogFile>),
    /// The file must be indexed again.
    Replaced,
}

/// The lines of `log` that are complete: all of them, but the last if it
/// has no line feed yet (text appended to it would continue it).
pub(crate) fn complete_lines(log: &LogFile) -> usize {
    let n = log.line_count();
    if log.ends_with_line_feed() {
        n
    } else {
        n.saturating_sub(1)
    }
}

/// Checks the file and, if it grew, makes the new snapshot (on a worker
/// thread).
fn reload(log: &LogFile) -> Option<Change> {
    match log.check() {
        Ok(FileChange::Unchanged) => None,
        // Gone, e.g. between the two steps of a rotation: the next event
        // will tell.
        Err(_) => None,
        Ok(FileChange::Grew) => log
            .reload_grown(&AtomicBool::new(false), |_| {})
            .inspect_err(|e| tracing::warn!("cannot reload {}: {e}", log.path().display()))
            .ok()
            .map(|l| Change::Grew(Arc::new(l))),
        Ok(FileChange::Replaced) => Some(Change::Replaced),
    }
}

impl Crawler {
    /// Watches the open file for changes; replaces the previous watch.
    pub(crate) fn start_watching(&mut self, cx: &mut Context<Self>) {
        self.watch = Watch::default();
        let settings = watch_settings(cx);
        self.watch.settings = settings;
        let Some(log) = &self.log else { return };
        let (tx, rx) = async_channel::unbounded::<()>();
        let native = settings.0;
        if let Some(interval) = check_interval(log.path(), settings, cx) {
            let tx = tx.clone();
            self.watch._poll = Some(cx.spawn(async move |_, cx| {
                loop {
                    cx.background_executor().timer(interval).await;
                    if tx.try_send(()).is_err() {
                        break;
                    }
                }
            }));
        }
        // GPUI's test scheduler can't be woken from the watcher's thread:
        // tests send changes through `watch.changed`.
        #[cfg(not(test))]
        if native {
            let tx = tx.clone();
            match Watcher::new(log.path(), move || {
                tx.try_send(()).ok();
            }) {
                Ok(w) => self.watch._watcher = Some(w),
                Err(e) => tracing::warn!("{e}; the file won't be reloaded"),
            }
        }
        #[cfg(test)]
        let _ = (log, native);
        self.watch.changed = Some(tx);
        self.watch._task = Some(cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                // One check covers a burst of events.
                while rx.try_recv().is_ok() {}
                let Ok((log, reindexing)) =
                    this.read_with(cx, |c, _| (c.log.clone(), c.reindex.is_some()))
                else {
                    break;
                };
                // A running reindex checks again when it is done.
                let Some(log) = log.filter(|_| !reindexing) else {
                    continue;
                };
                let executor = cx.background_executor().clone();
                let result =
                    background::run_blocking("kloggr-reload", &executor, move || reload(&log))
                        .await
                        .flatten();
                if let Some(result) = result
                    && this.update(cx, |c, cx| c.apply_reload(result, cx)).is_err()
                {
                    break;
                }
                // At most ~10 reloads a second for a busy log.
                #[cfg(not(test))]
                executor.timer(std::time::Duration::from_millis(100)).await;
            }
        }));
    }

    fn apply_reload(&mut self, change: Change, cx: &mut Context<Self>) {
        match change {
            Change::Grew(log) => {
                cx.emit(CrawlerEvent::NewData);
                // The context after the last matches reaches the new lines.
                let count = log.line_count();
                self.filter.update(cx, |f, cx| {
                    f.set_line_count(count);
                    cx.notify();
                });
                self.log = Some(log.clone());
                for view in [&self.main, &self.filtered] {
                    let log = log.clone();
                    view.update(cx, |v, cx| v.update_log(log, cx));
                }
                self.grow_hidden(cx);
                // Table mode with no format found yet (an empty file that is
                // followed, a session restored while it grows): the new
                // lines may have one (#53).
                // Throttled: while the first lines fill, then each time the
                // file doubled.
                if self.is_table_mode()
                    && self.main.read(cx).table().is_none()
                    && self.rows.detect_again(log.line_count())
                {
                    self.apply_table(cx);
                }
                self.refresh_search(cx);
                self.table_grew(cx);
                self.update_notes(cx);
                self.check_watches(cx);
            }
            Change::Replaced => {
                // Rotated or rewritten: new content for the watch list.
                self.watch_rotated = true;
                self.reindex(cx)
            }
        }
        cx.notify();
    }

    /// Indexes the file again from the start, with progress in the status
    /// line (the file was replaced, or its encoding changed). The views
    /// keep the old snapshot until it is done; then the marks and results
    /// are dropped, as in klogg.
    pub(crate) fn reindex(&mut self, cx: &mut Context<Self>) {
        self.reindex_keeping(false, cx);
    }

    /// View > Reload (F5): like [`reindex`](Self::reindex), but the marks
    /// still inside the file are kept and the last search runs again (klogg
    /// drops both; issue #179, glogg kept them).
    pub(crate) fn reload_file(&mut self, cx: &mut Context<Self>) {
        // A reload while the file is replaced and indexed keeps its marks.
        let keep = self.reindex.as_ref().is_none_or(|r| r.keep);
        self.reindex_keeping(keep, cx);
    }

    fn reindex_keeping(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(log) = self.log.clone() else { return };
        let path = log.path().to_path_buf();
        // The same part of the file (#57, #61), unless another was chosen.
        let start = self.part.next_start.take().unwrap_or(log.options().start);
        let options = OpenOptions {
            encoding: self.encoding,
            hide_ansi: Preferences::get(cx).view.ansi.strips(),
            start,
            ..OpenOptions::default()
        };
        let (tx, rx) = async_channel::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let thread_cancel = cancel.clone();
        background::spawn_blocking(
            "kloggr-reindex",
            move || {
                let mut last = None;
                let result = LogFile::open_with(&path, options, &thread_cancel, |p| {
                    // One event per percent: progress comes per block.
                    if last.replace(p.percent()) != Some(p.percent()) {
                        tx.send_blocking(ReindexEvent::Progress(p.percent())).ok();
                    }
                });
                tx.send_blocking(ReindexEvent::Done(result.map(Arc::new)))
                    .ok();
            },
            cx,
        );
        let task = cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if this
                    .update(cx, |c, cx| c.on_reindex_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        // Replacing a running reindex cancels it.
        self.reindex = Some(Reindex {
            percent: 0,
            keep,
            cancel,
            _task: task,
        });
        cx.emit(CrawlerEvent::Status);
        cx.notify();
    }

    fn on_reindex_event(&mut self, event: ReindexEvent, cx: &mut Context<Self>) {
        match event {
            ReindexEvent::Progress(p) => {
                if let Some(r) = &mut self.reindex {
                    r.percent = p;
                }
            }
            ReindexEvent::Done(result) => {
                let keep = self.reindex.take().is_some_and(|r| r.keep);
                match result {
                    Ok(log) => {
                        self.apply_replaced(log, keep, cx);
                        cx.emit(CrawlerEvent::NewData);
                    }
                    Err(e) => {
                        // The snapshot shown stays, with its marks.
                        self.part.next_start = None;
                        self.part.take_for_cancelled();
                        if !matches!(e, OpenError::Cancelled(_)) {
                            tracing::warn!("cannot reload: {e}");
                        }
                    }
                }
                // The file may have changed again while it was indexed.
                if let Some(changed) = &self.watch.changed {
                    changed.try_send(()).ok();
                }
            }
        }
        cx.emit(CrawlerEvent::Status);
        cx.notify();
    }

    /// Shows a new snapshot of a replaced file. klogg (`fileChangedHandler`,
    /// `reload`): the marks and the search results are dropped;
    /// auto-refresh runs the search again. With `keep` (View > Reload), the
    /// marks on lines the file still has are kept, and the last search
    /// runs again even without auto-refresh.
    pub(crate) fn apply_replaced(&mut self, log: Arc<LogFile>, keep: bool, cx: &mut Context<Self>) {
        self.stop_search();
        self.drop_kept_results();
        let count = log.line_count();
        // Clear Before and Show Whole File move them with their lines.
        let moved = self.part.take_for(&log);
        self.part.snapshot_changed(&log);
        let (moved_marks, moved_colors) = moved.unzip();
        self.filter.update(cx, |f, cx| {
            let marks: Vec<usize> = match moved_marks {
                Some(marks) => marks,
                None if keep => f.marks().iter().take_while(|&l| l < count).collect(),
                None => Vec::new(),
            };
            *f = FilteredLines::new();
            f.toggle_marks(marks, count);
            cx.notify();
        });
        // Line colours stay on the lines the file still has with Reload,
        // like the marks (#42).
        match moved_colors {
            Some(colors) => self.color_lines = colors,
            None if keep => self.color_lines.truncate(count),
            None => self.color_lines.clear(),
        }
        self.show_color_lines(cx);
        self.log = Some(log.clone());
        self.apply_context(cx);
        // New content: its format is found again (#53).
        if self.is_table_mode() {
            self.apply_table(cx);
        }
        self.current_line = 0;
        self.searched = None;
        // klogg: `loadingFinishedHandler` clears the search limits (Clear
        // Before moves them).
        let limits = self.part.carry_limits.take().unwrap_or(0..usize::MAX);
        self.set_search_limits(limits, cx);
        for view in [&self.main, &self.filtered] {
            let log = log.clone();
            view.update(cx, |v, cx| v.set_log(Some(log), cx));
        }
        self.apply_hide(cx);
        let following = self.following;
        self.set_follow(following, cx);
        let separators = self.part.carry_separators.take().unwrap_or_default();
        self.set_separators(separators, cx);
        self.show_part_header(cx);
        self.update_notes(cx);
        self.info = SearchInfo::default();
        match self.last_pattern.clone() {
            Some(pattern) if keep || self.options.auto_refresh => self.run(pattern, cx),
            _ => self.last_pattern = None,
        }
        // The watch list: a rotated file is checked from its start once;
        // after Reload, Clear Before or another part, only new lines are.
        self.watched_to = if std::mem::take(&mut self.watch_rotated) {
            0
        } else {
            complete_lines(&log)
        };
        self.check_watches(cx);
    }

    /// View > Stop (klogg: `stopLoading`): stops the search, keeping the
    /// matches found so far, a Save to file, and the indexing. Returns whether indexing was
    /// stopped: the caller closes the tab, as klogg does.
    pub(crate) fn stop(&mut self, cx: &mut Context<Self>) -> bool {
        self.stop_search();
        // Table mode's pass (#53): the table keeps the rows it had.
        self.stop_rows(cx);
        for view in [&self.main, &self.filtered] {
            view.update(cx, |v, _| v.cancel_save());
        }
        let stopped = self.reindex.take().is_some();
        cx.emit(CrawlerEvent::Status);
        cx.notify();
        stopped
    }

    /// Edit > Clear File (klogg: `MainWindow::clearLog`): empties the file
    /// on disk, then shows it again. A byte-order mark of the file's encoding
    /// is kept, so that what is written next is still read in that encoding
    /// (klogg issue #132). Everything that reads the file lets go
    /// of it first: reading a mapping past the end of a truncated file
    /// crashes (SIGBUS), and Windows refuses to truncate a mapped file.
    pub(crate) fn clear_file(&mut self, cx: &mut Context<Self>) -> Task<std::io::Result<()>> {
        let Some(log) = self.log.take() else {
            return Task::ready(Ok(()));
        };
        let path = log.path().to_path_buf();
        let encoding = log.encoding();
        let mapped = Arc::downgrade(&log);
        drop(log);
        self.stop(cx);
        self.qf.stop();
        self.set_log(None, cx);
        cx.emit(CrawlerEvent::Status);
        let options = OpenOptions {
            encoding: self.encoding,
            hide_ansi: Preferences::get(cx).view.ansi.strips(),
            ..OpenOptions::default()
        };
        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            // Cancelled workers stop at their next block.
            for _ in 0..250 {
                if mapped.strong_count() == 0 {
                    break;
                }
                executor.timer(std::time::Duration::from_millis(20)).await;
            }
            let busy = mapped.strong_count() > 0;
            let Some((cleared, log)) =
                background::run_blocking("kloggr-clear", &executor, move || {
                    let cleared = if busy {
                        Err(std::io::Error::other("the file is still being read"))
                    } else {
                        clear_keeping_bom(&path, encoding)
                    };
                    let log = LogFile::open_with(&path, options, &AtomicBool::new(false), |_| {});
                    (cleared, log)
                })
                .await
            else {
                return Err(std::io::Error::other("clearing the file failed"));
            };
            this.update(cx, |c, cx| {
                match log {
                    Ok(log) => c.set_log(Some(Arc::new(log)), cx),
                    Err(e) => tracing::warn!("cannot reopen after clearing: {e}"),
                }
                cx.emit(CrawlerEvent::Status);
            })
            .ok();
            cleared
        })
    }

    /// With auto-refresh on, searches the lines added since the last search
    /// (klogg: `updateSearch`). The last searched line is checked again: it
    /// may have been incomplete.
    pub(crate) fn refresh_search(&mut self, cx: &mut Context<Self>) {
        let (Some(pattern), Some(log), Some((lines, bytes))) =
            (self.last_pattern.clone(), &self.log, self.searched)
        else {
            return;
        };
        // More bytes, not only more lines: the last line may have grown. A
        // search within results is a snapshot (#20).
        if self.options.auto_refresh
            && self.within.is_empty()
            && !self.is_searching()
            && log.byte_len() > bytes
        {
            self.run_from(pattern, Some(lines.saturating_sub(1)), cx);
        }
    }

    /// A view stopped or started tailing (it left the bottom, or came back
    /// to it). Only a view coming back while the file isn't followed starts
    /// following the file (klogg: Shift+G at the bottom, scrolling down
    /// there); otherwise the file stays followed and the other view goes on
    /// tailing (#49; klogg stops following the file).
    pub(crate) fn view_follow_changed(&mut self, on: bool, cx: &mut Context<Self>) {
        if on && !self.following {
            self.set_follow(true, cx);
        }
    }

    /// Inserts a separator under the last line (#48): a line drawn in both
    /// views, to tell what comes after. Only on screen: the file isn't
    /// changed, and separators go when the tab closes or the file is
    /// replaced.
    pub(crate) fn insert_separator(&mut self, cx: &mut Context<Self>) {
        let Some(last) = self
            .log
            .as_ref()
            .and_then(|l| l.line_count().checked_sub(1))
        else {
            return;
        };
        if self.separators.contains(&last) {
            return;
        }
        let mut separators = self.separators.to_vec();
        separators.push(last);
        separators.sort_unstable();
        self.set_separators(separators.into(), cx);
    }

    /// View > Clear Separators, and a replaced file.
    pub(crate) fn set_separators(&mut self, separators: Arc<[usize]>, cx: &mut Context<Self>) {
        self.separators = separators;
        let views =
            std::iter::once(self.main.clone()).chain(self.results.iter().map(|r| r.view.clone()));
        for view in views {
            let separators = self.separators.clone();
            view.update(cx, |v, cx| v.set_separators(separators, cx));
        }
        cx.notify();
    }

    /// Jumps to the next or previous separator in the focused view (the
    /// main one when the focus is elsewhere, e.g. on the search bar).
    pub(crate) fn jump_to_separator(
        &mut self,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filtered_focus = self.filtered.focus_handle(cx);
        let view = if filtered_focus.contains_focused(window, cx) {
            self.filtered.clone()
        } else {
            self.main.clone()
        };
        view.update(cx, |v, cx| v.jump_to_separator(next, cx));
    }

    /// Turns follow mode on or off in both views (klogg: `followSet`).
    pub(crate) fn set_follow(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.following != on {
            cx.emit(CrawlerEvent::Status);
        }
        self.following = on;
        for view in [&self.main, &self.filtered] {
            view.update(cx, |v, cx| v.set_following(on, cx));
        }
        cx.notify();
    }
}

/// Truncates `path` to the length of its byte-order mark for `encoding` (0
/// without one).
fn clear_keeping_bom(path: &std::path::Path, encoding: Encoding) -> std::io::Result<()> {
    use std::io::Read;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let mut head = Vec::with_capacity(4);
    (&mut file).take(4).read_to_end(&mut head)?;
    file.set_len(encoding.bom_len(&head) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_keeps_the_bom_of_the_encoding() {
        let dir = std::env::temp_dir().join(format!("kloggr-clear-bom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cases: [(&[u8], Encoding, &[u8]); 4] = [
            (b"\xFF\xFEa\0\n\0", Encoding::UTF_16LE, b"\xFF\xFE"),
            (b"\xEF\xBB\xBFabc\n", Encoding::UTF_8, b"\xEF\xBB\xBF"),
            (b"abc\n", Encoding::UTF_8, b""),
            // A BOM of another encoding than the one shown isn't kept.
            (b"\xFF\xFEa\0\n\0", Encoding::UTF_8, b""),
        ];
        for (i, (content, encoding, kept)) in cases.into_iter().enumerate() {
            let path = dir.join(format!("{i}.log"));
            std::fs::write(&path, content).unwrap();
            clear_keeping_bom(&path, encoding).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), kept, "case {i}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
