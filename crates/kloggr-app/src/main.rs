//! kloggr desktop app. See CLAUDE.md for the roadmap.

// No console window next to the app on Windows (debug builds keep it for
// logs and panics).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod archives;
mod background;
mod crash_report;
mod crawler;
mod dialogs;
mod follow;
mod fonts;
mod go_to_line;
mod help;
mod hide;
mod highlighters;
mod highlighters_dialog;
mod i18n;
mod icons;
mod key_capture;
mod log_view;
mod notes;
mod options_dialog;
mod part;
mod preferences;
mod quick_find;
mod records_toggle;
mod remote;
mod results;
mod saved_searches;
mod scratchpad;
mod settings_bundle;
mod shortcuts;
mod switcher;
mod table;
mod table_dialogs;
mod table_export;
mod table_rows;
mod update_check;
mod watch_list;
mod workspace;

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use gpui::{App, AppContext, SharedString, WindowOptions};
use gpui_component::Root;
use workspace::{Quit, Workspace};

/// Window app id (Wayland) and class (X11): the `.desktop` file's name, so
/// desktops show the launcher's icon for kloggr's windows.
pub const APP_ID: &str = "kloggr";

/// The log file of this run, if one is written (shown in Help > About).
pub(crate) static LOG_FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// A release build on Windows is a GUI program, started without a console:
/// to show `--help` or a command-line error in the console it was started
/// from, attach to that console first (variar/klogg#299). Output already
/// redirected to a file or pipe keeps going there.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    // SAFETY: a plain Win32 call; it fails harmlessly without a parent
    // console or when the process already has one.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Elsewhere stdout is already the terminal's, if any.
#[cfg(not(all(windows, not(debug_assertions))))]
fn attach_parent_console() {}

fn main() {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            attach_parent_console();
            println!("{message}");
            return;
        }
    };
    let options =
        kloggr_core::settings::config_dir().map(|d| kloggr_core::options::Options::load(&d));
    if let Some(path) = init_logging(&args, options.as_ref()) {
        LOG_FILE.set(path).ok();
    }
    i18n::init(
        options.as_ref().and_then(|o| o.general.language.as_deref()),
        kloggr_core::settings::config_dir().as_deref(),
    );
    tracing::info!(
        "kloggr {} on {}-{}, files {:?}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        args.files
    );
    // `kloggr -` (#71): standard input is copied to a temporary file,
    // which a tab follows.
    let stdin = match args
        .stdin
        .then(|| start_stdin(args.name.clone()))
        .transpose()
    {
        Ok(capture) => capture,
        Err(message) => {
            attach_parent_console();
            eprintln!("kloggr: {message}");
            std::process::exit(1);
        }
    };
    // klogg: a second kloggr hands its files to the first, unless
    // -m/--multi. With --last-mb they open here, as with -m: the running
    // kloggr gets only paths.
    let single = !args.multi && args.last_mb.is_none();
    if let Some(dir) = kloggr_core::settings::config_dir().filter(|_| single) {
        match kloggr_core::instance::send_message(
            &dir,
            &args.files,
            args.session.as_deref(),
            stdin.as_ref(),
        ) {
            Ok(true) => {
                // The running kloggr shows the capture: this one only
                // copies standard input into it, until the input ends or
                // the tab is closed.
                if let Some(capture) = stdin {
                    copy_stdin_for_another(&capture.path);
                }
                return;
            }
            Ok(false) => {}
            Err(e) => tracing::warn!("cannot reach the running kloggr: {e}"),
        }
    }
    if let Some(capture) = &stdin {
        let path = capture.path.clone();
        std::thread::Builder::new()
            .name("kloggr-stdin".into())
            .spawn(move || copy_stdin(&path))
            .expect("failed to spawn a thread");
    }
    if let Some(dir) = kloggr_core::settings::config_dir() {
        kloggr_core::crash::install_hook(dir);
    }
    let cli = Args {
        files: Vec::new(),
        ..args.clone()
    };
    let how = OpenHow {
        follow: cli.follow,
        last_mb: cli.last_mb,
    };
    let paths = args.files;

    // macOS: files opened from Finder (Open With, double-click) arrive as
    // file:// URLs, at launch or while running.
    let (opened_tx, opened_rx) = async_channel::unbounded::<Vec<String>>();
    let app = gpui_platform::application()
        // SVG icons: gpui-component's (menu check marks, chevrons) and ours.
        .with_assets(icons::AppAssets);
    app.on_open_urls(move |urls| {
        opened_tx.try_send(urls).ok();
    });
    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        // GPUI has no native prompts on Linux: kloggr's own, themed (#181).
        if cfg!(any(target_os = "linux", target_os = "freebsd")) {
            cx.set_prompt_builder(dialogs::build_prompt);
        }
        cx.on_action(|_: &Quit, cx| cx.quit());
        // The macOS application menu (#180); GPUI implements these on macOS
        // only (Windows panics).
        if cfg!(target_os = "macos") {
            cx.on_action(|_: &workspace::HideApp, cx| cx.hide());
            cx.on_action(|_: &workspace::HideOtherApps, cx| cx.hide_other_apps());
            cx.on_action(|_: &workspace::ShowAllApps, cx| cx.unhide_other_apps());
            cx.bind_keys([
                gpui::KeyBinding::new("cmd-h", workspace::HideApp, None),
                gpui::KeyBinding::new("alt-cmd-h", workspace::HideOtherApps, None),
            ]);
        }
        let config_dir = kloggr_core::settings::config_dir();
        // Options first: they bind the shortcuts.
        preferences::Preferences::init(config_dir.clone(), cx);
        cx.bind_keys(scratchpad::key_bindings());
        cx.bind_keys(highlighters_dialog::key_bindings());
        preferences::Preferences::apply_style(None, cx);
        highlighters::Highlighters::init(config_dir.clone(), cx);
        saved_searches::SavedSearches::init(config_dir.clone(), cx);
        table::TableFormats::init(config_dir.clone(), cx);
        watch_list::WatchLists::init(config_dir.clone(), cx);
        // The watch list's notifications (#30): Windows needs the id, the
        // others show the name.
        cx.set_app_identity("io.github.onionhead0708.kloggr", "kloggr");
        workspace::handle_watch_notifications(cx);
        // klogg: the last session's windows, then the files given in
        // the first one. Files given start a new session (unless -s).
        let load_last = preferences::Preferences::get(cx).general.load_last_session;
        let reopen = cli.reopen_session(!paths.is_empty(), load_last);
        // --session NAME: that session's windows instead of the last one.
        let named = cli.session.as_deref().and_then(|name| {
            let found = config_dir
                .as_deref()
                .and_then(|dir| kloggr_core::named_sessions::load(dir, name));
            if found.is_none() {
                eprintln!("kloggr: no session called {name:?}");
            }
            found
        });
        let mut windows = if let Some(named) = named {
            named.windows
        } else if reopen {
            config_dir
                .as_deref()
                .map(|dir| kloggr_core::settings::Session::load(dir).all_windows())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if windows.is_empty() {
            windows.push(Default::default());
        }
        // Notes of files not opened for a while go (#56), on a thread.
        if let Some(dir) = config_dir.clone() {
            let days = preferences::Preferences::get(cx).file.notes_keep_days;
            let open: Vec<PathBuf> = windows
                .iter()
                .flat_map(|w| w.open_files.iter().map(|f| f.path.clone()))
                .chain(paths.iter().cloned())
                .collect();
            std::thread::spawn(move || {
                kloggr_core::notes::NotesStore::new(&dir).clean(days, &open)
            });
        }
        let mut paths = paths;
        let mut first = None;
        for files in windows {
            let paths = std::mem::take(&mut paths);
            let handle = open_main_window(config_dir.clone(), Some(files), paths, how, cx);
            first = first.or(handle);
        }
        if single && let Some(dir) = config_dir.clone() {
            receive_files(dir, cx);
        }
        claim_temp_root();
        if let Some(capture) = stdin.clone() {
            workspace::open_stdin(capture, config_dir.clone(), cx);
        }
        let finder_dir = config_dir.clone();
        cx.spawn(async move |cx| {
            while let Ok(urls) = opened_rx.recv().await {
                let files = urls
                    .iter()
                    .filter_map(|u| kloggr_core::instance::path_from_file_url(u))
                    .collect();
                let dir = finder_dir.clone();
                cx.update(|cx| workspace::open_from_another_launch(files, dir, cx));
            }
        })
        .detach();
        let main_window = first.expect("failed to open window");
        if let Some(dir) = config_dir.clone() {
            main_window
                .update(cx, |_, window, cx| {
                    window.defer(cx, move |window, cx| {
                        crash_report::show_pending(&dir, window, cx)
                    })
                })
                .ok();
        }
        if let Some(dir) = config_dir {
            update_check::start(dir, main_window, cx);
        }
        // The scratchpad and documentation windows don't keep the app
        // open (klogg's are children of the main window).
        cx.on_window_closed(|cx, _| {
            let windows = cx.windows();
            if windows.iter().all(|w| {
                scratchpad::is_scratchpad_window(*w, cx) || help::is_documentation_window(*w, cx)
            }) {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// For `kloggr -` (#71): a new capture file for standard input, named after
/// `--name`. Fails if standard input is a terminal.
fn start_stdin(name: Option<String>) -> Result<kloggr_core::instance::Capture, String> {
    if kloggr_core::stdin::is_terminal() {
        return Err("`-` reads standard input, which is a terminal here: \
                    pipe a command into kloggr (`command | kloggr -`)"
            .to_owned());
    }
    let path = kloggr_core::stdin::create_capture(&std::env::temp_dir())
        .map_err(|e| format!("cannot create a file for standard input: {e}"))?;
    Ok(kloggr_core::instance::Capture { path, name })
}

/// Copies standard input into the capture `path` until the input ends or
/// the capture is removed (its tab closed), which closes the pipe.
fn copy_stdin(path: &std::path::Path) {
    match kloggr_core::stdin::pump(kloggr_core::stdin::open(), path) {
        Ok((why, bytes)) => tracing::info!("standard input: {why:?} after {bytes} bytes"),
        Err(e) => tracing::warn!("cannot copy standard input: {e}"),
    }
}

/// [`copy_stdin`] in a kloggr that handed the capture to the running one:
/// it exits as soon as the capture is removed, even while the command
/// writes nothing, so that the pipe closes; and at the end of the input.
fn copy_stdin_for_another(path: &std::path::Path) {
    let watched = path.to_path_buf();
    std::thread::spawn(move || {
        while watched.exists() {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        std::process::exit(0);
    });
    copy_stdin(path);
}

/// The command line (klogg: `CliParameters`).
#[derive(Debug, Default, Clone, PartialEq)]
struct Args {
    files: Vec<PathBuf>,
    /// -m, --multi: don't hand the files to a running kloggr.
    multi: bool,
    /// -f, --follow: follow the files given.
    follow: bool,
    /// -s, --load-session: reopen the last session even with files given.
    load_session: bool,
    /// -n, --new-session: don't reopen the last session.
    new_session: bool,
    /// -l, --log: write a log file.
    log: bool,
    /// -d, --debug, once per level above warnings.
    debug: usize,
    /// --session NAME: open a saved session (issue #62).
    session: Option<String>,
    /// --last-mb N: open only the last N MB of the files given (#57).
    last_mb: Option<u32>,
    /// `-`: read standard input (#71).
    stdin: bool,
    /// --name NAME: the tab name of standard input (#71).
    name: Option<String>,
}

/// How the files given on the command line are opened.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct OpenHow {
    pub(crate) follow: bool,
    pub(crate) last_mb: Option<u32>,
}

impl Args {
    const HELP: &str = "Usage: kloggr [options] [files…]

A fast log viewer for very large files.

Options:
  -                  read standard input, followed, in a tab named stdin:
                     `command | kloggr -`
      --name NAME    name that tab NAME
  -f, --follow       follow the files given
      --last-mb N    open only the last N MB of the files given (they open
                     in this kloggr, not in one already running)
  -s, --load-session reopen the last session (the default without files)
  -n, --new-session  don't reopen the last session (the default with files)
      --session NAME open the session saved as NAME (File > Sessions), in a
                     new window if kloggr is running
  -l, --log          write a log file in the temporary folder
  -d, --debug        log more: -d info, -dd debug, -ddd trace
  -m, --multi        allow several kloggr to run, instead of opening the files
                     in the one already running
  -h, --help         print this help and exit
  -v, --version      print the version and exit";

    /// The arguments, or the text to print and exit with. Short options
    /// can be combined (`-fm`).
    fn parse(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Self, String> {
        let mut out = Self::default();
        let mut only_files = false;
        let mut want_mb = false;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let text = arg.to_str();
            if std::mem::take(&mut want_mb) {
                let range = kloggr_core::options::OPEN_LAST_MB_RANGE;
                match text
                    .and_then(|t| t.parse::<u32>().ok())
                    .filter(|n| range.contains(n))
                {
                    Some(n) => out.last_mb = Some(n),
                    None => {
                        return Err(format!(
                            "--last-mb needs a number of MB from {} to {}",
                            range.start(),
                            range.end()
                        ));
                    }
                }
                continue;
            }
            let flags: Vec<String> = match text {
                _ if only_files => {
                    out.files.push(arg.into());
                    continue;
                }
                Some("--") => {
                    only_files = true;
                    continue;
                }
                // Older macOS passes a process serial number to apps
                // started from Finder.
                Some(a) if a.starts_with("-psn_") => continue,
                Some("-") => {
                    out.stdin = true;
                    continue;
                }
                Some("--name") => {
                    match args.next().and_then(|n| n.into_string().ok()) {
                        Some(name) => out.name = Some(name),
                        None => return Err(format!("--name needs a name\n\n{}", Self::HELP)),
                    }
                    continue;
                }
                Some(a) if a.starts_with("--name=") => {
                    out.name = Some(a["--name=".len()..].to_owned());
                    continue;
                }
                Some("--session") => {
                    let name = args.next().and_then(|n| n.into_string().ok());
                    match name
                        .as_deref()
                        .and_then(kloggr_core::named_sessions::valid_name)
                    {
                        Some(name) => out.session = Some(name.to_owned()),
                        None => return Err(format!("--session needs a name\n\n{}", Self::HELP)),
                    }
                    continue;
                }
                Some(a) if a.starts_with("--session=") => {
                    match kloggr_core::named_sessions::valid_name(&a["--session=".len()..]) {
                        Some(name) => out.session = Some(name.to_owned()),
                        None => return Err(format!("--session needs a name\n\n{}", Self::HELP)),
                    }
                    continue;
                }
                Some("--last-mb") => {
                    want_mb = true;
                    continue;
                }
                Some(a) if a.starts_with("--last-mb=") => {
                    let value = a["--last-mb=".len()..].to_owned();
                    out.last_mb = Self::parse(["--last-mb".into(), value.into()])?.last_mb;
                    continue;
                }
                Some(a) if a.starts_with("--") => vec![a.to_owned()],
                Some(a) if a.starts_with('-') && a.len() > 1 => {
                    a[1..].chars().map(|c| format!("-{c}")).collect()
                }
                _ => {
                    out.files.push(arg.into());
                    continue;
                }
            };
            for flag in flags {
                match flag.as_str() {
                    "-m" | "--multi" => out.multi = true,
                    "-f" | "--follow" => out.follow = true,
                    "-s" | "--load-session" => out.load_session = true,
                    "-n" | "--new-session" => out.new_session = true,
                    "-l" | "--log" => out.log = true,
                    "-d" | "--debug" => out.debug += 1,
                    "-h" | "--help" => return Err(Self::HELP.to_owned()),
                    "-v" | "--version" => {
                        return Err(format!("kloggr {}", env!("CARGO_PKG_VERSION")));
                    }
                    other => return Err(format!("Unknown option {other}\n\n{}", Self::HELP)),
                }
            }
        }
        if want_mb {
            return Err("--last-mb needs a number of MB".to_owned());
        }
        out.name = out
            .name
            .map(|n| n.trim().replace(['\n', '\r'], " "))
            .filter(|n| !n.is_empty());
        if out.name.is_some() && !out.stdin {
            return Err("--name names the tab of standard input: use it with -".to_owned());
        }
        Ok(out)
    }

    /// Whether to reopen the last session (klogg: `load_session ||
    /// (filenames.empty() && !new_session && loadLastSession)`).
    fn reopen_session(&self, files_given: bool, load_last_session: bool) -> bool {
        self.load_session || (!files_given && !self.new_session && load_last_session)
    }
}

/// Sets up the log (klogg: `enableLogging`, `enableFileLogging`): errors
/// on the terminal, or more with `-d`; with `-l` or Options > General > "Write
/// a log file", also a file in the temporary folder at the higher of the two
/// levels. Only kloggr's own messages go below warnings. `RUST_LOG`
/// overrides both. Returns the file's path.
fn init_logging(args: &Args, options: Option<&kloggr_core::options::Options>) -> Option<PathBuf> {
    use kloggr_core::options::LogLevel;
    use tracing_subscriber::{EnvFilter, Layer, layer::SubscriberExt, util::SubscriberInitExt};

    let env = std::env::var("RUST_LOG").ok().filter(|e| !e.is_empty());
    let filter = |level: Option<LogLevel>| match (&env, level) {
        (Some(directives), _) => EnvFilter::new(directives),
        (None, Some(level)) => EnvFilter::new(format!(
            "warn,kloggr={0},kloggr_core={0}",
            level.directive()
        )),
        (None, None) => EnvFilter::new("error"),
    };
    let cli = (args.debug > 0).then(|| LogLevel::from_debug_flags(args.debug));
    let terminal = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_filter(filter(cli));
    let file_level = [
        args.log.then(|| cli.unwrap_or(LogLevel::Warning)),
        options
            .filter(|o| o.general.log_file)
            .map(|o| o.general.log_level),
    ]
    .into_iter()
    .flatten()
    .max();
    let mut path = None;
    let file = file_level.and_then(|level| {
        let name = format!(
            "kloggr_{}_{}.log",
            chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"),
            std::process::id()
        );
        let file_path = std::env::temp_dir().join(name);
        let file = std::fs::File::create(&file_path).ok()?;
        path = Some(file_path);
        Some(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
                .with_filter(filter(Some(level))),
        )
    });
    tracing_subscriber::registry()
        .with(terminal)
        .with(file)
        .init();
    path
}

/// Locks this run's temporary folder and removes those that ended runs
/// left (#188), on a thread: the folders can hold large extracted files.
fn claim_temp_root() {
    std::thread::Builder::new()
        .name("kloggr-temp".into())
        .spawn(|| {
            let parent = std::env::temp_dir();
            if let Err(e) = kloggr_core::temp_root::claim(&parent) {
                tracing::warn!(
                    "cannot lock the temporary folder in {}: {e}",
                    parent.display()
                );
            }
        })
        .map(drop)
        .unwrap_or_else(|e| tracing::warn!("cannot start the temporary folder sweep: {e}"));
}

/// Files sent by later launches open in the last active window (klogg:
/// `MessageReceiver`, `loadFileNonInteractive`); a session sent by
/// `--session` opens in new windows.
fn receive_files(config_dir: PathBuf, cx: &mut App) {
    let server = match kloggr_core::instance::Server::start(&config_dir) {
        Ok(server) => Arc::new(server),
        Err(e) => {
            tracing::warn!("other launches won't find this kloggr: {e}");
            return;
        }
    };
    let (tx, rx) = async_channel::unbounded();
    let serving = server.clone();
    std::thread::Builder::new()
        .name("kloggr-instance".into())
        .spawn(move || {
            serving.serve(|message| {
                tx.send_blocking(message).ok();
            })
        })
        .expect("failed to spawn a thread");
    cx.on_app_quit(move |_| {
        server.stop();
        async {}
    })
    .detach();
    cx.spawn(async move |cx| {
        while let Ok(kloggr_core::instance::Message {
            files,
            session,
            stdin,
        }) = rx.recv().await
        {
            let dir = config_dir.clone();
            cx.update(|cx| {
                // A session opens in new windows; files given with it go in
                // the window active last, as without.
                if let Some(name) = session {
                    workspace::open_named_session(&dir, &name, cx);
                }
                if !files.is_empty() || stdin.is_none() {
                    workspace::open_from_another_launch(files, Some(dir.clone()), cx);
                }
                if let Some(capture) = stdin {
                    workspace::open_stdin(capture, Some(dir), cx);
                }
            });
        }
    })
    .detach();
}

/// Opens a main window: a workspace with `files` from the session, then
/// `paths` (klogg: `MainWindow`, File > New Window).
pub(crate) fn open_main_window(
    config_dir: Option<PathBuf>,
    files: Option<kloggr_core::settings::WindowFiles>,
    paths: Vec<PathBuf>,
    how: OpenHow,
    cx: &mut App,
) -> Option<gpui::AnyWindowHandle> {
    let options = WindowOptions {
        app_id: Some(APP_ID.into()),
        window_bounds: files
            .as_ref()
            .and_then(|f| f.geometry)
            .and_then(|g| window_bounds(g, cx)),
        ..window_base_options("kloggr")
    };
    cx.open_window(options, |window, cx| {
        let workspace = cx.new(|cx| {
            let mut workspace = Workspace::new(config_dir, window, cx);
            if let Some(files) = files {
                workspace.restore(files, window, cx);
            }
            for path in paths {
                workspace.open_following(path, how, window, cx);
            }
            workspace
        });
        cx.new(|cx| Root::new(workspace, window, cx))
    })
    .inspect_err(|e| tracing::error!("cannot open a window: {e}"))
    .ok()
    .map(Into::into)
}

/// Where a window saved in the session opens again (klogg:
/// `restoreGeometry`). A window that would be off every display (one was
/// unplugged) keeps its size but is centred instead.
fn window_bounds(g: kloggr_core::settings::WindowGeometry, cx: &App) -> Option<gpui::WindowBounds> {
    use gpui::{Bounds, point, px, size};
    if !(g.width >= 200. && g.height >= 150.) {
        return None;
    }
    let saved = Bounds::new(point(px(g.x), px(g.y)), size(px(g.width), px(g.height)));
    let visible = cx.displays().iter().any(|d| {
        let shown = d.bounds().intersect(&saved);
        f32::from(shown.size.width) >= 100. && f32::from(shown.size.height) >= 50.
    });
    let bounds = if visible {
        saved
    } else {
        Bounds::centered(None, saved.size, cx)
    };
    Some(if g.fullscreen {
        gpui::WindowBounds::Fullscreen(bounds)
    } else if g.maximized {
        gpui::WindowBounds::Maximized(bounds)
    } else {
        gpui::WindowBounds::Windowed(bounds)
    })
}

/// Whether windows draw their own title bar: only on Linux, where GNOME on
/// Wayland has no server decorations. Windows and macOS keep the native one.
pub(crate) const OWN_TITLE_BAR: bool = cfg!(target_os = "linux");

/// Window options shared by every window (see [`OWN_TITLE_BAR`]), with the
/// platform title `title` (taskbar, Alt+Tab), also when the title bar is ours.
pub(crate) fn window_base_options(title: impl Into<SharedString>) -> WindowOptions {
    let mut options = if OWN_TITLE_BAR {
        WindowOptions {
            icon: window_icon().map(|(_, rgba)| rgba),
            ..gpui_component::TitleBar::window_options()
        }
    } else {
        WindowOptions::default()
    };
    options.titlebar = Some(gpui::TitlebarOptions {
        title: Some(title.into()),
        ..options.titlebar.unwrap_or_default()
    });
    options
}

/// kloggr's icon (`packaging/icon`), for X11 windows and our own title bar.
/// Wayland takes it from the desktop file named like the app id, Windows
/// from `kloggr.exe`, macOS from the `.app`.
fn window_icon() -> Option<(Arc<gpui::Image>, Arc<image::RgbaImage>)> {
    static ICON: LazyLock<Option<(Arc<gpui::Image>, Arc<image::RgbaImage>)>> =
        LazyLock::new(|| {
            let png = include_bytes!("../assets/kloggr-128.png");
            let rgba = image::load_from_memory(png)
                .inspect_err(|e| tracing::warn!("window icon: {e}"))
                .ok()?;
            let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, png.to_vec());
            Some((Arc::new(image), Arc::new(rgba.into_rgba8())))
        });
    ICON.clone()
}

/// Our title bar (Linux, [`OWN_TITLE_BAR`]): the icon, `title` in the
/// middle, and the window buttons. The menus go on a row of their own under it.
pub(crate) fn title_bar(title: impl Into<SharedString>) -> gpui_component::TitleBar {
    use gpui::{ParentElement as _, Styled as _, div, img, px};
    gpui_component::TitleBar::new()
        .children(window_icon().map(|(icon, _)| img(icon).size(px(18.)).flex_none()))
        .child(
            div()
                .flex_1()
                .text_sm()
                .text_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(title.into()),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        Args::parse(args.iter().map(std::ffi::OsString::from))
    }

    #[gpui::test]
    fn saved_bounds(cx: &mut gpui::TestAppContext) {
        use kloggr_core::settings::WindowGeometry;
        let g = WindowGeometry {
            x: 40.,
            y: 30.,
            width: 900.,
            height: 600.,
            ..WindowGeometry::default()
        };
        cx.update(|cx| {
            let display = cx.displays()[0].bounds();
            let bounds = |w: Option<gpui::WindowBounds>| match w {
                Some(gpui::WindowBounds::Windowed(b)) => b,
                other => panic!("{other:?}"),
            };
            let shown = bounds(window_bounds(g, cx));
            assert_eq!(
                (f32::from(shown.origin.x), f32::from(shown.size.width)),
                (40., 900.)
            );
            // Off every display: centred, same size.
            let away = WindowGeometry { x: 90_000., ..g };
            let shown = bounds(window_bounds(away, cx));
            assert!(display.intersect(&shown).size == shown.size, "{shown:?}");
            assert_eq!(f32::from(shown.size.height), 600.);
            assert!(matches!(
                window_bounds(
                    WindowGeometry {
                        maximized: true,
                        ..g
                    },
                    cx
                ),
                Some(gpui::WindowBounds::Maximized(_))
            ));
            // Nonsense sizes are ignored.
            assert_eq!(window_bounds(WindowGeometry::default(), cx), None);
        });
    }

    #[test]
    fn command_line() {
        assert_eq!(parse(&[]), Ok(Args::default()));
        assert_eq!(
            parse(&["a.log", "-m", "/var/log/b.log"]),
            Ok(Args {
                files: vec!["a.log".into(), "/var/log/b.log".into()],
                multi: true,
                ..Args::default()
            })
        );
        // Combined short options, and the session rule (klogg's).
        let args = parse(&["-fn", "--load-session", "x.log"]).unwrap();
        assert!(args.follow && args.new_session && args.load_session && !args.multi);
        assert!(args.reopen_session(true, false), "-s reopens it anyway");
        let none = Args::default();
        assert!(none.reopen_session(false, true));
        assert!(
            !none.reopen_session(true, true),
            "files start a new session"
        );
        assert!(!none.reopen_session(false, false), "the option is off");
        // --last-mb N (#57).
        assert_eq!(
            parse(&["--last-mb", "100", "a.log"]).unwrap().last_mb,
            Some(100)
        );
        assert_eq!(parse(&["--last-mb=5"]).unwrap().last_mb, Some(5));
        for bad in [&["--last-mb"][..], &["--last-mb", "x"], &["--last-mb=0"]] {
            assert!(parse(bad).unwrap_err().starts_with("--last-mb needs"));
        }
        let n = parse(&["-n"]).unwrap();
        assert!(!n.reopen_session(false, true));
        assert!(
            parse(&["-fx"])
                .unwrap_err()
                .starts_with("Unknown option -x")
        );
        assert_eq!(parse(&["--", "-m"]).unwrap().files, [PathBuf::from("-m")]);
        // `-` is standard input (#71); after `--`, a file named `-`.
        let args = parse(&["-"]).unwrap();
        assert!(args.stdin && args.files.is_empty() && args.name.is_none());
        assert_eq!(parse(&["--", "-"]).unwrap().files, [PathBuf::from("-")]);
        let args = parse(&["-", "--name", " build log ", "a.log"]).unwrap();
        assert!(args.stdin);
        assert_eq!(args.name.as_deref(), Some("build log"));
        assert_eq!(args.files, [PathBuf::from("a.log")]);
        assert_eq!(
            parse(&["--name=npm test", "-"]).unwrap().name.as_deref(),
            Some("npm test")
        );
        assert_eq!(parse(&["-", "--name", "  "]).unwrap().name, None);
        assert!(
            parse(&["-", "--name"])
                .unwrap_err()
                .starts_with("--name needs")
        );
        assert!(
            parse(&["--name", "x", "a.log"])
                .unwrap_err()
                .starts_with("--name names")
        );
        assert_eq!(parse(&["-psn_0_1234"]), Ok(Args::default()));
        assert!(parse(&["--help"]).unwrap_err().starts_with("Usage: kloggr"));
        assert!(parse(&["-v"]).unwrap_err().starts_with("kloggr 0."));
        assert!(parse(&["-x"]).unwrap_err().starts_with("Unknown option -x"));
        // klogg: -l writes a file, each -d is one level more than warnings.
        let args = parse(&["-l", "-dd"]).unwrap();
        assert!(args.log);
        assert_eq!(args.debug, 2);
        // --session NAME (issue #62), or --session=NAME.
        let args = parse(&["--session", " work ", "a.log"]).unwrap();
        assert_eq!(args.session.as_deref(), Some("work"));
        assert_eq!(args.files, [PathBuf::from("a.log")]);
        assert_eq!(
            parse(&["--session=two words"]).unwrap().session.as_deref(),
            Some("two words")
        );
        assert!(
            parse(&["--session"])
                .unwrap_err()
                .starts_with("--session needs")
        );
        assert!(parse(&["--session", " "]).is_err());
    }
}
