//! Files opened from a URL (#74): File > Open from URL's dialog, and the
//! files it follows (`kloggr_core::remote`).
//!
//! The download and the checks run on a `kloggr-download` thread. Until
//! the file is ready, it reports to the workspace that asked (progress in
//! its status line, Esc cancels). Then the tab is a temporary file like
//! any download, and the thread writes its state in a [`Remote`] kept by
//! path in the app's [`Remotes`], which every window's status line reads:
//! a tab moved to another window keeps following. Closing the tab, or its
//! window, stops the thread.
//!
//! The URL is never saved (the tab is temporary), and is shown and logged
//! without its user name, password and query (`download::shown_url`).

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use gpui::{App, AppContext as _, Focusable as _, Global, ParentElement, Styled, Window, div, px};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::radio::{Radio, RadioGroup};
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _, h_flex};
use kloggr_core::download;
use kloggr_core::remote::{Control, Event, Fetch};

use crate::archives;
use crate::dialogs::Role;
use crate::preferences::Preferences;
use crate::tr;

/// What a URL tab's thread is doing, for the status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Downloaded once, not followed.
    Downloaded,
    /// Followed; last checked then (`None`: not yet).
    Following(Option<SystemTime>),
    /// Downloading the file again: bytes received, the total, and whether
    /// it changed on the server (else F5 asked for it).
    Downloading(u64, Option<u64>, bool),
    /// A check failed: the error (the URL's credentials hidden).
    Retrying(String),
    /// The server ignores `Range`: not followed until F5.
    NoRanges,
    /// A stream, still arriving.
    Streaming,
    /// The stream ended; F5 connects again.
    StreamEnded,
}

impl State {
    /// After `event`, which the thread sent once the file was ready, in
    /// this state; `streaming`: the file is a stream.
    fn after(&self, event: &Event, streaming: bool) -> Self {
        match event {
            Event::Progress(got, total) => {
                let changed = matches!(self, Self::Downloading(_, _, true));
                Self::Downloading(*got, *total, changed)
            }
            Event::Ready { .. } | Event::Reloaded if streaming => Self::Streaming,
            Event::Ready { .. } => Self::Following(None),
            Event::Checked(_) | Event::Reloaded => Self::Following(Some(SystemTime::now())),
            Event::Replaced => Self::Downloading(0, None, true),
            Event::NoRanges => Self::NoRanges,
            Event::Retrying(error, _) => Self::Retrying(error.clone()),
            Event::StreamEnded => Self::StreamEnded,
        }
    }
}

/// A tab's file from a URL.
pub struct Remote {
    /// The URL as shown: without credentials or query.
    shown: String,
    /// Only the end was asked for, and the server sent the whole file.
    whole: bool,
    state: Arc<Mutex<State>>,
    control: Arc<Control>,
}

/// The files from URLs, by path, in every window.
#[derive(Default)]
pub struct Remotes {
    by_path: HashMap<PathBuf, Remote>,
}

impl Global for Remotes {}

/// What the Open from URL dialog chose last, for the next time (while
/// kloggr runs).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Choice {
    pub follow: bool,
    /// Only the last N MB (one of File > Open Last's sizes).
    pub last_mb: Option<u32>,
}

impl Global for Choice {}

impl Choice {
    pub fn fetch(self) -> Fetch {
        Fetch {
            follow: self.follow,
            last_bytes: self.last_mb.map(|mb| u64::from(mb) << 20),
        }
    }
}

/// The check interval of Options > File.
pub fn interval(cx: &App) -> Duration {
    Duration::from_secs(u64::from(Preferences::get(cx).file.remote_check_interval_s))
}

/// Gives every running thread the interval of Options > File.
pub fn update_intervals(cx: &App) {
    let ms = interval(cx).as_millis() as u64;
    if let Some(remotes) = cx.try_global::<Remotes>() {
        for remote in remotes.by_path.values() {
            remote.control.interval_ms.store(ms, Ordering::Relaxed);
        }
    }
}

/// A download started from the dialog, until its file is ready.
/// A download's state until its file is ready. Dropped unregistered (its
/// window closed first), it stops the download and any follower.
pub struct Pending {
    pub shown: String,
    pub state: Arc<Mutex<State>>,
    pub control: Arc<Control>,
    registered: bool,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.registered {
            self.control.cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Pending {
    pub fn new(url: &str, control: Arc<Control>) -> Self {
        Self {
            shown: download::shown_url(url),
            state: Arc::new(Mutex::new(State::Downloaded)),
            control,
            registered: false,
        }
    }

    /// The file is ready at `path`: its tab shows this state from now on.
    pub fn register(mut self, path: &Path, whole: bool, cx: &mut App) {
        self.registered = true;
        let remote = Remote {
            shown: self.shown.clone(),
            whole,
            state: self.state.clone(),
            control: self.control.clone(),
        };
        let old = cx
            .default_global::<Remotes>()
            .by_path
            .insert(path.to_path_buf(), remote);
        if let Some(old) = old {
            old.control.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Set when a thread changes a state, for [`refresh_windows_on_changes`].
static CHANGED: AtomicBool = AtomicBool::new(false);

/// The state after `event`, for the thread (after the file was ready, a
/// stream if `streaming`).
pub fn apply(state: &Mutex<State>, event: &Event, streaming: bool) {
    let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
    *state = state.after(event, streaming);
    CHANGED.store(true, Ordering::Relaxed);
}

/// Redraws the windows, twice a second at most, after a thread changed a
/// state (the threads don't wake the UI themselves). Started once.
pub fn refresh_windows_on_changes(cx: &mut App) {
    struct Started;
    impl Global for Started {}
    if cx.has_global::<Started>() {
        return;
    }
    cx.set_global(Started);
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            if CHANGED.swap(false, Ordering::Relaxed) {
                cx.update(|cx| cx.refresh_windows());
            }
        }
    })
    .detach();
}

/// Whether `path` is a tab's copy of a file from a URL.
pub fn is_from_url(path: &Path, cx: &App) -> bool {
    cx.try_global::<Remotes>()
        .is_some_and(|r| r.by_path.contains_key(path))
}

/// Stops following `path` (its tab was closed).
pub fn stop(path: &Path, cx: &mut App) {
    if cx.has_global::<Remotes>()
        && let Some(remote) = cx.global_mut::<Remotes>().by_path.remove(path)
    {
        remote.control.cancel.store(true, Ordering::Relaxed);
    }
}

/// View > Reload on `path`: downloads it again, or connects to its stream
/// again. False if it isn't followed from a URL (it is reloaded as a local
/// file).
pub fn reload(path: &Path, cx: &mut App) -> bool {
    let Some(remote) = cx.try_global::<Remotes>().and_then(|r| r.by_path.get(path)) else {
        return false;
    };
    let mut state = remote.state.lock().unwrap_or_else(|e| e.into_inner());
    if *state == State::Downloaded {
        return false;
    }
    *state = State::Downloading(0, None, false);
    CHANGED.store(true, Ordering::Relaxed);
    remote.control.reload.store(true, Ordering::Relaxed);
    true
}

/// The state of `path`'s URL, for the status line: "following https://… —
/// checked 10:21:05".
/// The key of View > Reload, for the status texts (#186).
fn reload_key(cx: &App) -> Option<String> {
    crate::shortcuts::keys_text(&["mainwindow.reload"], cx)
}

pub fn status(path: &Path, cx: &App) -> Option<String> {
    let remote = cx.try_global::<Remotes>()?.by_path.get(path)?;
    let url = remote.shown.as_str();
    let state = remote
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let text = match state {
        State::Downloaded => tr!("from {url}", url = url).to_string(),
        State::Following(None) => tr!("following {url}", url = url).to_string(),
        State::Following(Some(at)) => tr!(
            "following {url}, checked at {time}",
            url = url,
            time = chrono::DateTime::<chrono::Local>::from(at)
                .format("%H:%M:%S")
                .to_string(),
        )
        .to_string(),
        State::Downloading(got, total, changed) => {
            let done = match total {
                Some(total) => format!("{}%", got * 100 / total.max(1)),
                None => archives::human_size(got).to_string(),
            };
            if changed {
                tr!(
                    "{url} changed on the server: downloading it again… {done}",
                    url = url,
                    done = done
                )
                .to_string()
            } else {
                tr!("downloading {url} again… {done}", url = url, done = done).to_string()
            }
        }
        State::Retrying(error) => tr!(
            "cannot check {url}: {error}; trying again",
            url = url,
            error = error
        )
        .to_string(),
        State::NoRanges => match reload_key(cx) {
            Some(key) => tr!(
                "not following {url}: its server doesn't send parts of files ({key} downloads it again)",
                url = url,
                key = key
            ),
            None => tr!(
                "not following {url}: its server doesn't send parts of files (Reload downloads it again)",
                url = url
            ),
        }
        .to_string(),
        State::Streaming => tr!("receiving {url}", url = url).to_string(),
        State::StreamEnded => match reload_key(cx) {
            Some(key) => tr!("the stream from {url} ended ({key} connects again)", url = url, key = key),
            None => tr!("the stream from {url} ended (Reload connects again)", url = url),
        }
        .to_string(),
    };
    Some(if remote.whole {
        tr!("{status} (the server sent the whole file)", status = text).to_string()
    } else {
        text
    })
}

/// File > Open from URL's dialog: the URL (the clipboard's, if it is
/// one), Follow, and how much to download. `open` gets the URL and the
/// choice.
pub fn open_dialog(
    initial: String,
    open: impl Fn(String, Choice, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let input = cx.new(|cx| {
        let mut s = InputState::new(window, cx).placeholder("https://example.com/app.log");
        s.set_value(initial, window, cx);
        s
    });
    let choice = Rc::new(Cell::new(*cx.default_global::<Choice>()));
    let accept = |text: &str| download::parse_url(text).is_some();
    let finish = {
        let (input, choice, open) = (input.clone(), choice.clone(), open.clone());
        move |window: &mut Window, cx: &mut App| {
            let text = input.read(cx).value().to_string();
            if !accept(&text) {
                return;
            }
            let chosen = choice.get();
            cx.set_global(chosen);
            window.close_dialog(cx);
            open(text, chosen, window, cx);
        }
    };
    let on_enter = finish.clone();
    let subscription = window.subscribe(&input, cx, move |_, e: &InputEvent, window, cx| {
        if let InputEvent::Change = e {
            window.refresh();
        }
        if let InputEvent::PressEnter { .. } = e {
            on_enter(window, cx);
        }
    });
    let sizes = Preferences::get(cx).file.open_last_mb.clone();
    let first = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        // Kept while the dialog is open.
        let _ = &subscription;
        if first.replace(false) {
            input.focus_handle(cx).focus(window, cx);
        }
        let accepted = accept(&input.read(cx).value());
        let now = choice.get();
        let on_ok = {
            let finish = finish.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| finish(window, cx)
        };
        let set_follow = {
            let choice = choice.clone();
            move |checked: &bool, window: &mut Window, _: &mut App| {
                choice.set(Choice {
                    follow: *checked,
                    ..choice.get()
                });
                window.refresh();
            }
        };
        let set_size = {
            let (choice, sizes) = (choice.clone(), sizes.clone());
            move |index: &usize, window: &mut Window, _: &mut App| {
                choice.set(Choice {
                    last_mb: index.checked_sub(1).and_then(|i| sizes.get(i).copied()),
                    ..choice.get()
                });
                window.refresh();
            }
        };
        let selected = now
            .last_mb
            .and_then(|mb| sizes.iter().position(|&s| s == mb))
            .map_or(0, |i| i + 1);
        dialog
            .title(tr!("Open from URL"))
            .w(px(640.))
            // The dialog's own Enter: the input's handles it, once the
            // text is a URL.
            .on_ok(|_, _, _| false)
            .child(
                gpui_component::v_flex()
                    .gap_2()
                    .child(div().text_sm().child(tr!("URL to download")))
                    .child(Input::new(&input))
                    .child(
                        Checkbox::new("url-follow")
                            .label(tr!("Follow (keep fetching new data)"))
                            .checked(now.follow)
                            .on_click(set_follow),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().text_sm().child(tr!("Download")))
                            .child(
                                RadioGroup::horizontal("url-size")
                                    .child(Radio::new("whole").label(tr!("Whole file")))
                                    .children(sizes.iter().map(|&mb| {
                                        Radio::new(("last", mb as usize))
                                            .label(tr!("Last {size}", size = crate::workspace::mb_text(mb)))
                                    }))
                                    .selected_index(Some(selected))
                                    .on_click(set_size),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr!(
                                "A user name and password in the URL are sent, and never saved or shown."
                            )),
                    ),
            )
            .footer(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .children(crate::dialogs::ordered(vec![
                        (
                            Role::Cancel,
                            Button::new("url-cancel")
                                .label(tr!("Cancel"))
                                .small()
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                        (
                            Role::Ok,
                            Button::new("url-ok")
                                .label(tr!("Open"))
                                .small()
                                .primary()
                                .disabled(!accepted)
                                .on_click(on_ok),
                        ),
                    ])),
            )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A download whose window closed before its file was ready stops,
    /// follower included; a registered one is stopped by its tab.
    #[test]
    fn an_unregistered_download_stops_when_dropped() {
        let control = Arc::new(Control::new(Arc::default(), Duration::from_secs(5)));
        drop(Pending::new("https://h/a.log", control.clone()));
        assert!(control.cancelled());
    }

    #[test]
    fn a_reload_is_not_a_change_on_the_server() {
        let replaced = State::Following(None).after(&Event::Replaced, false);
        let progress = Event::Progress(10, Some(20));
        assert_eq!(
            replaced.after(&progress, false),
            State::Downloading(10, Some(20), true)
        );
        let reload = State::Downloading(0, None, false);
        assert_eq!(
            reload.after(&progress, false),
            State::Downloading(10, Some(20), false)
        );
    }
}
