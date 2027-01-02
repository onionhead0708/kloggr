# kloggr

A Rust rewrite of [klogg](https://github.com/variar/klogg), a fast, cross-platform
GUI log viewer for very large files (multi-GB), with a GPUI interface.
It was called rlogg until 2026-11-10 (renamed to avoid github.com/jmichaelsturm/rlogg).

License: **GPL-3.0-or-later**, the same as klogg (`LICENSE`). Code ported from klogg
stays GPLv3. Keep klogg's copyright notices where code is translated closely.

## References

| What | Where | Use it for |
|---|---|---|
| klogg source (C++/Qt) | `~/dev/klogg` (local checkout), upstream github.com/variar/klogg | Behavior and algorithms to reproduce. **The spec of record.** |
| klogg user docs | `~/dev/klogg/DOCUMENTATION.md` | Feature list, search syntax, shortcuts |
| kloggr translations | `docs/translating.md` | Catalog format, adding a language, `tr!` for developers |
| kloggr user guide | `docs/user-guide.md` | Shown by Help > Documentation; update it with each user-visible change |
| klogg issue review | `docs/klogg-issues.md` | Which klogg open issues were checked (up to which number) and the kloggr issue filed for each; continue from there |
| Issue triage | labels and a triage comment on each issue (`docs/enhancement-triage.md` is frozen, for issues triaged before 2026-12-27) | Why an issue has its category and effort, its analysis and recommendation; how to triage: `.claude/skills/issue-batch/SKILL.md` |
| kloggr decisions | `docs/decisions.md` (how-to), one file per decision in `docs/decisions/` | Deliberate differences from klogg and why. Read before changing a behavior to match klogg, and add an entry for each new difference (how-to at the top of the index) |
| klogg test data | `~/dev/klogg/test_data`, `~/dev/klogg/tests` | Port the test cases, reuse the sample files |
| dbdelve | https://github.com/ShayanAbbas1/dbdelve (GPL-3.0, GPUI) | Working GPUI app: bootstrap, keymaps, theming, virtualized grids, Linux packaging, its `AGENTS.md` GPUI rules |
| gpui-component | https://github.com/longbridge/gpui-component | Widgets: dock, tabs, table, inputs, menus. Read its examples |
| GPUI | Zed repo `crates/gpui` (republished on crates.io as `gpui-pre`) | Framework source. Docs are thin, so read the code |

### klogg → kloggr module map

| klogg (`~/dev/klogg/src/…`) | kloggr | Rust crates |
|---|---|---|
| `logdata/` FileHolder, LogData, LinePositionArray, CompressedLineStorage, LogDataWorker | `kloggr-core::{file, line_index}` | memmap2, rayon |
| `logdata/` EncodingDetector | `kloggr-core::encoding` | encoding_rs, chardetng |
| `logdata/` LogFilteredData(Worker) | `kloggr-core::search` (search driver, `LineSet`, `FilteredLines` done) | regex, rayon, roaring |
| `regex/` (Hyperscan / QRegularExpression, boolean combos; exprtk) | `kloggr-core::search` (done; own boolean parser instead of exprtk) | regex |
| `filewatch/` (efsw) | `kloggr-core::watch` (done), reload in `kloggr-core::file`, app `follow` | notify |
| `settings/`, `ui/session*`, `ui/recentfiles*` | `kloggr-core::settings` (recent files, open files and per-file state done), `kloggr-core::options` (done) | serde, toml, directories |
| `ui/optionsdialog`, `settings/shortcuts` | `kloggr-app` options_dialog, shortcuts, preferences (done) | gpui-component |
| `ui/abstractlogview`, `logmainview`, `filteredview`, `overview*` | `kloggr-app` log view widget | gpui |
| `ui/frozencolumns` | `kloggr-core::viewport` (column mapping), `settings::FrozenFile` (done) | |
| `ui/crawlerwidget`, `tabbedcrawlerwidget`, `mainwindow`, `menu` | `kloggr-app` workspace, tabs, menus | gpui-component |
| `ui/quickfind*` (QuickFind engine) | `kloggr-core::search::find`, `kloggr-app` quick_find | rayon |
| `ui/highlighterset`, `colorlabelsmanager`, `highlightedmatch` | `kloggr-core::highlight` (done), app `highlighters` | regex |
| `ui/highlightersdialog`, `highlighterset(edit)`, `highlighteredit` | `kloggr-app` highlighters_dialog (done), `kloggr-core::highlight::klogg_conf` | gpui-component |
| `ui/predefinedfilters*`, `savedsearches` | `kloggr-core::searches`, app `saved_searches` (done) | |
| `ui/scratchpad`, `tabbedscratchpad` | `kloggr-core::scratch`, app `scratchpad` (done) | base64, serde_json, quick-xml, crc32fast |
| Qt translations (`translations/*.ts`, `installLanguage`) | `kloggr-core::i18n`, app `i18n` (`tr!`, `msg!`, `locales/template.toml`) | sys-locale |
| (none: klogg has no log formats, klogg#510) | `kloggr-core::format` (formats, presets, detection, time keys, CSV/TSV; #53 PR 1; `format::table` rows, PR 2; `format::rows`, `filter`, PR 3; `format::export`, PR 4), `kloggr-grep --csv`, app `table`, `table_dialogs` (table mode, PR 2), `table_rows` (PR 3), `table_export` (PR 4) | regex |
| `versioncheck/`, `logging/`, `crash_handler/` | `kloggr-core::{crash, version_check}` (done), app `crash_report`, `update_check` | ureq (rustls), tracing, panic hook |

## Architecture

```
crates/
  kloggr-core/   engine: mmap, line index, encodings, search, filtering, watching
  kloggr-app/    GPUI desktop app (binary `kloggr`)
  kloggr-grep/   command-line search with the engine (binary `kloggr-grep`, like klogg_grep; not packaged)
```

Rules:
- **`kloggr-core` must never depend on GPUI** or any UI crate. All logic that can be
  tested headless goes there. This keeps GPUI churn out of the engine.
- Long-running work (indexing, search) runs off the UI thread and reports progress.
  Don't block GPUI's executor, and don't put tokio on it.
- The UI renders only visible rows. Never build per-line UI state for the whole file.
- Very long lines must be truncated or windowed horizontally before text shaping.

## GPUI version policy

- GPUI is pre-1.0 and breaks on minor bumps. `gpui-pre`, `gpui-pre-platform` and
  `gpui-component` are **pinned exactly** in the root `Cargo.toml`, and must be bumped
  together (gpui-component pins its gpui-pre version). `gpui-kit-assets` (the icons
  gpui-component draws, registered in `main.rs`) follows gpui-component's version. Current set: `gpui-pre =0.3.9`
  and `gpui-component =0.8.0`, the same set dbdelve uses.
- The `gpui` crate on crates.io is a stale Oct 2025 snapshot. Use `gpui-pre`, renamed
  to `gpui` in Cargo.
- `[profile.dev.package."*"] opt-level = 3` is required, or debug builds drop frames.

## Commands

```bash
cargo build                      # debug build
cargo run -p kloggr-app -- <file> # run the app on a log file
cargo nextest run                # tests (or: cargo test)
cargo clippy --all-targets -- -D warnings
cargo fmt
bacon                            # watch mode
cargo deny check                 # license / advisory check (GPL-compatible deps only)
cargo bench -p kloggr-core        # criterion benches (KLOGGR_BENCH_SIZE_MB=10240 for 10 GB)
cargo bench -p kloggr-core --bench features  # v0.7.0 features: hidden lines, records, filter groups, follow, Open Last
scripts/bench-vs-klogg.sh 1024   # indexing time vs klogg on the same generated files
scripts/bench-grep-vs-klogg.sh 1024  # kloggr-grep vs klogg_grep (KLOGG_GREP=…), output compared
cargo run -p kloggr-grep --release -- -n PATTERN FILE  # command-line search (--help)
scripts/third-party-licenses.sh # THIRD-PARTY-LICENSES (cargo-about 0.9.3, --features cli); the packages run it
scripts/package-linux.sh         # tarball, .deb (and AppImage with appimagetool) in target/package/
scripts/package-windows.sh       # Windows .zip and .msi (Git Bash on Windows, WiX 5); CI runs it
scripts/package-macos.sh         # macOS universal .dmg (on a Mac); CI runs it
scripts/screenshots.sh           # docs/screenshots/ from the release build under Xvfb (README, user guide, built into Help)
```

### Visual check (headless)

To see the real app without touching the desktop, run it in a virtual X display
(packages `xvfb xdotool imagemagick`; Vulkan falls back to software rendering):

```bash
Xvfb :99 -screen 0 1400x900x24 &
env -u WAYLAND_DISPLAY DISPLAY=:99 KLOGGR_CONFIG_DIR=<scratch dir> target/debug/kloggr <file> &
DISPLAY=:99 xdotool mousemove 300 60 click --repeat 2 1   # input: clicks, keys (xdotool key ctrl+d)
DISPLAY=:99 import -window root shot.png                  # screenshot
pkill -x kloggr                                            # not `pkill -f`: it matches the shell
```

Simulated keystrokes in `gpui::test` don't go through the platform's key translation:
check new shortcuts in the real app too (see `docs/decisions/20261110-070215-color-label-keys-on-linux-are-also-bound-to-the.md`).

- Xvfb has no window manager, so the window never gets X focus: keys still arrive, but
  modifier changes (`on_modifiers_changed`, e.g. releasing Ctrl) don't. First run
  `DISPLAY=:99 xdotool windowfocus $(DISPLAY=:99 xdotool search --name kloggr | head -1)`.
  Hold a modifier across keys with `xdotool keydown ctrl key Tab key Tab keyup ctrl`.
- Crop screenshots to the part checked (`import -window root -crop 400x40+0+62 t.png`) and
  join several with `convert a.png b.png -append all.png`.
- Use a fresh `KLOGGR_CONFIG_DIR` in the scratchpad; a second `kloggr <file>` launched with
  the same dir passes the file to the running window (single instance).
- The screenshots in `docs/screenshots/` are built into the app for Help > Documentation
  (`help::SCREENSHOTS`, shown as `data:` URLs). After a visible change to what they show,
  run `scripts/screenshots.sh` again and check the pictures; a new one needs an entry in
  `SCREENSHOTS` (a test checks the guide, the README and the folder agree).
- Menus under Xvfb: `click` on a menu title doesn't open it; use `mousemove`, then
  `mousedown 1` and `mouseup 1` with short sleeps, for the title and for the item.

## Lessons (GPUI, tests, GitHub)

- **GPUI tests**: `simulate_keystrokes("ctrl-tab")` sends no modifier events; send the
  release with `cx.simulate_modifiers_change(Modifiers::none())`. To test that an element
  is drawn or not, give it `.debug_selector(|| "name".into())` and check
  `cx.debug_bounds("name")` (debug builds only). Endless `timer` loops in entities are fine
  in tests: the clock only moves with `advance_clock`.
- **GPUI events**: modifier-change listeners run along the focus path, so a listener on the
  workspace root sees them wherever the focus is inside it. `Hsla::opacity(f)` multiplies
  the alpha (it doesn't set it). Reading another entity in `render` is enough to redraw
  when it notifies.
- **Shortcuts**: on Windows Ctrl+Alt acts as AltGr and types characters, so don't bind
  Ctrl+Alt+digit. GPUI reports Shift+digit as the shifted symbol on Linux **and** macOS, so
  `shifted_digit_alias` is bound on both (#129). Simulated keys in tests don't show this,
  and a test that assumed the aliases failed on Windows.
- **GPUI overlays**: a tooltip or popup drawn by an element (e.g. the note tooltip in
  `log_view.rs`) goes in `gpui::deferred(anchored().position(p).child(..))`, so it paints
  above the other views. gpui-component's `Button::disabled()` comes from the
  `Disableable` trait (import it; without it the method looks missing); `Entity<T>::focus_handle` and `cx.new` need `Focusable` and
  `AppContext` in scope. `Button::selected` needs `Selectable` in scope. Focusing a
  text box from a menu action is undone when the menu closes and gives the focus back:
  focus it in `cx.defer_in(window, ..)` (the hide bar, #10). `Preferences::set` takes `Option<&mut Window>`.
  A popup that closes with `on_mouse_down_out` and is opened by a toggle opens again
  when the toggle is clicked (the press closes it, the click reopens it): note the press
  in the toggle's `capture_any_mouse_down`, which runs before the out handler, and let
  that click only close (the Whole records popup, #168). Check a popup's fields when
  they change, not in `render`.
- **Scrolling lists** (gpui-component 0.8.0): give the list `.id(..)`, `.overflow_y_scroll()`
  and `.track_scroll(&handle)`, put it in a `relative` wrapper with `flex_1().min_h_0()`, and
  add `.vertical_scrollbar(&handle)` (`ScrollableElement`) to the wrapper.
  `handle.scroll_to_item(i)` in `render` shows child `i` in the same frame (notes, #167).
- **Benchmarks in a cloud VM** (v0.7.0 run, `docs/benchmarks.md`): the same binary varies
  by up to 20% between criterion runs, so compare versions alternately (`KLOGGR_INDEX`,
  `KLOGGR_GREP` point the scripts at another build; `git worktree add ../kloggr-v060 v0.6.0`
  with its own target) and call under ~10% noise. Building klogg here: `apt install ragel
  libuchardet-dev qt6-base-dev qt6-tools-dev qt6-5compat-dev libqt6svg6-dev libboost-dev`,
  then `cmake -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo -DKLOGG_BUILD_TESTS=OFF
  -DKLOGG_USE_LTO=OFF -DCPM_USE_LOCAL_PACKAGES=ON -DUCHARDET_LIBRARY=/usr/lib/x86_64-linux-gnu/libuchardet.so
  -DUCHARDET_INCLUDE_DIR=/usr/include/uchardet ..` (uchardet's gitlab.freedesktop.org is
  blocked), `ninja klogg klogg_grep`, about 15 min. klogg_grep on the 10 GiB short-line file
  takes 70 min: leave it out of quick runs. `drop_caches` works (root). kloggr maps files,
  so RSS counts the file's pages: report `RssAnon` and `RssFile` apart (sample
  `/proc/<pid>/status`). A test HTTP server must write headers and body in one write (or set
  `TCP_NODELAY`), or each request waits 40 ms for the client's delayed ACK.
- **Time the case the app can reach**: a context rebuild with 99% hidden took 12.5 s for
  1.47 M matches, but the results never hold matches on hidden lines (a hide pattern restarts
  the search without them); with only the shown matches it was 0.1 s. Check how the app feeds
  a function before benching or reporting it.
- **Reproduce a reported bug first**: #167's "a new note doesn't get the focus" was a note
  focused below the panel's bottom, out of view; the fix was scrolling it into view.
- **gpui-component widgets** (0.8.0): a split button is `DropdownButton::new(id).button(b)
  .dropdown_menu(..)`; it has no `debug_selector`, so wrap it in a `div` for tests. A menu
  item without an action is `PopupMenuItem::new(label).on_click(..).disabled(..)` (with
  `.item(..)`); `Button::dropdown_menu_with_anchor` needs `DropdownMenu as _`, and `.when` on
  a `PopupMenu` needs `gpui::prelude::FluentBuilder as _`. An `Input`'s focus style
  overrides `border_color`: add `.focus_bordered(false)` to keep a red error border.
- **GPUI platform APIs** (0.3.9): `Window::request_attention()` (X11 urgency, Dock bounce,
  taskbar flash; nothing on Wayland), `window.is_window_active()`,
  `cx.observe_window_activation`. Desktop notifications: `App::show_system_notification`
  (same `tag` replaces), `on_system_notification_response` (one handler per app), and
  `set_app_identity` at start (Windows toasts need the id; kloggr uses the macOS bundle id).
  Linux sends them over D-Bus (`notify-rust`); the cloud container has no notification
  daemon, so they can't be seen here. macOS shows them only from the `.app`.
- **Log view viewport**: its line count is updated at layout only, so revealing a row added
  since (e.g. a line that just arrived) needs `Viewport::set_line_count` first
  (`LogView::show_line` does it).
- **Error messages in the status bar**: regex errors span several lines (with a caret);
  show the last line and put the whole message in a tooltip, or the bar grows.
- **Shortcut names**: GPUI keystrokes are written `secondary-shift-f` (Ctrl, or Cmd on
  macOS): grep for `secondary-` to find a binding, not `ctrl-shift-f`.
- **Colours** in kloggr's options and highlighters parse as `#RRGGBB` or `#AARRGGBB`
  (alpha first, as in Qt), not CSS `#RRGGBBAA`.
- **Options dialog**: the View tab has two columns (appearance, then tabs/marks); the left
  one is `flex_none` so the radio groups don't wrap. Keep new labels short.
- **gpui-component menus and inputs** (0.8.0, #199, #187):
  - `PopupMenu` draws shortcut keys with `Kbd::format`, which uppercases single letters
    ("M" for `m`); it can't be changed from outside.
  - Custom rows (`menu_element`) don't shrink to `max_w`. Give the element its own
    `max_w(..)` before `.truncate()`, or the text runs past the border.
  - `dropdown_menu_with_anchor(Anchor::TopRight, ..)` right-aligns a menu to its button.
    To size a menu from another element, record that element's width with an absolute
    `canvas` child into an `Rc<Cell<Pixels>>` and read it in the menu builder.
  - An `Input`'s suffix sits inside the padding (small: 8 px right, 2 px top and bottom),
    and a negative margin there moves it unpredictably. For a flush button, join it
    outside instead: `Input .rounded_r_none()` plus `Button .outline().rounded_l_none()
    .border_l_0().border_color(theme.input)`.
  - A `deferred` absolute popup with no height limit can stretch down over the window.
    Wrap it in `anchored().anchor(Anchor::TopRight)` inside an absolute `top_full().right_0()`
    box: it is then as high as its contents.
- **Narrow `Input`s** (#202): `Input::new(..).small().px(px(4.))` overrides its side
  padding (its style refinement comes after the size's padding). Check the width
  focused with the caret at the end: an `Input` scrolls to keep the caret in view, so
  "99" that fits unfocused can show as "9". Two digits with an arrow prefix need 52 px
  with 4 px padding.
- **Layout checks**: `debug_selector` on the pieces, plus `cx.debug_bounds` asserts on
  their edges (the ▾ at the box's end, the same height). Such a test catches a collapsed
  button that a screenshot crop can hide; a crop that is too narrow once hid that a menu
  entry ran past its menu. Look at the whole menu before saying it fits.
- **Roaring** (`RoaringTreemap`, 0.12): `rank` costs grow with the number of
  containers. Walk with `iter().advance_to(..)` / `advance_back_to(..)` and the
  double-ended iterator instead, and on growth rebuild from the first changed line
  (`FilteredLines::set_hidden_from`, #196) rather than from 0.
- **Network tests without races** (#197): a test server that can `hold` its answer lets
  the test change the file while a check is out, instead of relying on timing.
- **macOS-only strings in tests**: key names differ on macOS ("⌘D" for Ctrl+D). Compare
  with `shortcuts::display(..)`, not a literal. To check the macOS text here, make
  `display` call `display_on(key, true)` for one test run, then undo it (#193).
- **Catalog conflicts** when merging branches: keep both sides' keys, drop the keys the
  template no longer has, then regenerate the template; `built_in_catalogs_are_complete`
  checks that the zh catalogs have exactly the template's keys.
- **cargo**: `cargo test --workspace` stops at the first crate that fails, so run the
  other crates (`--exclude kloggr-app`) too when one test fails. Clippy's
  `single_range_in_vec_init` rejects `[0..3]` in asserts: write `vec![0..3]`.
  As an argument (`&[1..5]`, even `&vec![1..5]`) it is rejected too: pass
  `std::slice::from_ref(&(1..5))`.
  `serde_json` is a dependency of `kloggr-core` only: app tests check JSON output as text.
- **Several worktrees, one `CARGO_TARGET_DIR`** (to share the build): building another
  worktree can leave `target/debug/kloggr` linked from the wrong sources. Before a visual
  check, `touch` the changed crates' `lib.rs`/`main.rs`, rebuild, copy the binary to the
  scratchpad under its own name, and `grep -c "<a new string>"` it.
- **Xvfb, several windows**: with no window manager every kloggr window opens at the same
  place, the newest on top. Bring one up with `xdotool windowraise <id>` (ids from
  `xdotool search --name kloggr`, names from `getwindowname`), or grab it alone with
  `import -window <id>`. A second launch's files go to the window active last. The
  clipboard can't be read back there (`xclip -o` finds no target); check copied text with
  right-click > Send to scratchpad, the same text path.
- **Xvfb**: a GPUI menu takes up to 2 s to open after a click (wait 3–4 s before the
  screenshot); the menu bar is at y≈50, under the title bar. `Escape` doesn't close a GPUI
  prompt: click its Cancel button. Opening an archive first asks whether to extract it
  (a prompt, unless Options > File extracts without asking). Stop the app (`pkill -x`)
  before copying a new binary over the one it runs ("Text file busy"). Tooltips can be
  wider than their anchor: crop generously. A catalog to try goes in
  `$KLOGGR_CONFIG_DIR/translations/`, with `[general] language = "zh-CN"` in `settings.toml`;
  CJK text needs `fonts-noto-cjk`.
- **Screenshots for PRs and designs** at 2×: `Xvfb :99 -screen 0 2800x1800x24` and
  `GPUI_X11_SCALE_FACTOR=2` on kloggr; halve a full screenshot to read coordinates, then
  double them for xdotool. `scripts/screenshots.sh` clicks fixed positions: when a change
  moves rows (e.g. a line removed above the results), fix the clicks and look at every
  picture. A re-run changes pixels through the sample file's date in the status bar, so
  `compare -metric AE old.png new.png /dev/null` (0: unchanged) tells a real change; restore
  the pictures a PR doesn't change. `xterm` can take the focus to make the window inactive;
  `xprop` isn't installed. ImageMagick can't render SVG here (no `rsvg-convert`):
  check a new icon in `assets/icons/kloggr/` in the running app, zoomed with
  `convert shot.png -crop … -scale 200%`.
- **Orphan screenshot branch in a worktree**: after `git worktree add --detach` and
  `git checkout --orphan B`, clear the copied index and files with
  `git rm -rqf --cached . && git clean -fdq` before adding the pictures. Link them from the
  PR as `https://raw.githubusercontent.com/OWNER/REPO/<commit sha>/DIR/NAME.png` (public
  repository), pinned to the commit so later pushes don't change them.
- **GPUI path prompts** can't open in a given folder: to read a file at a known place
  (e.g. klogg's settings, #133), open it directly when it exists and fall back to the picker.
  `prompt_for_new_path(dir, name)` has no file-type list either: a format is chosen by the
  extension typed (#43, `html_export::is_html`).
- **Mouse buttons and menus**: gpui-component's `context_menu` opens on the right button's
  *press* and stops propagation. To give Shift + right a drag (#51), the element's own
  right-press listener (it bubbles first) calls `cx.stop_propagation()`, and on release
  without a drag sends a plain press and release again with `window.defer` +
  `window.dispatch_event(PlatformInput::MouseDown(..))`. On macOS GPUI turns Ctrl + left
  press into a right press (`gpui-pre-macos` `window.rs`, `control` cleared), so
  Ctrl+click gestures use `modifiers.secondary()` (Cmd there).
- **Several windows in tests**: `open_main_window` works under `gpui::test`; find the new
  workspace with `MainWindows::live(cx)` after `run_until_parked` (#66's
  `move_tab_to_another_window`).
- **Qt settings on macOS** are a plist (`~/Library/Preferences/com.<org>.<app>.plist`):
  Qt maps `/` in keys to `.`, and a literal `.` to `·` (`kloggr-core::klogg_import`).
- **Screenshots for a PR** that aren't `docs/screenshots/` go on an orphan branch (batch 2
  used `claude/hbatch2-screenshots`, one folder per issue) and are linked as
  `https://github.com/OWNER/REPO/blob/BRANCH/PATH?raw=true`. In this environment
  `cargo nextest` isn't installed: `cargo test --workspace --no-fail-fast`.
- **Flaky under load**: `crash::tests::hook_saves_a_report` can fail while another
  build runs at the same time; re-run it alone before looking for a bug.
  `file::tests::saves_lines_as_they_are` wasn't flaky but racy: it looked for any
  `*saved.log.kloggr-part` in the shared temp folder, which matched another test's
  part file in a parallel nextest process (fixed in #156). Tests sharing
  `std::env::temp_dir()` must check only their own file names (they carry the pid).
- **Endless worker loops and tests** (#74): `background::spawn_blocking` runs the job on
  GPUI's deterministic executor under `cfg(test)`, so a job that never ends (a poller, a
  stream) blocks `run_until_parked` forever: the test hangs with no CPU use. Run such loops
  on their own `std::thread` even in tests, have them only write shared state (a `Mutex`)
  that `render` reads, and redraw from an app timer: wake-ups from foreign threads are
  rejected by the test scheduler. Tests don't run the file watcher either: send on the
  crawler's `watch.changed` in the wait loop to pick up a change.
- **ureq 3** (network code, #74): `https://user:pass@host` is sent as Basic, and the
  `Authorization` header is dropped on redirects by default. `http_status_as_error(false)`
  returns 4xx as responses (needed to read `416`'s `Content-Range`). A blocked read can't be
  cancelled, so a stream (which may be quiet for minutes) gets a short per-read timeout
  (`.config().timeout_per_read(Some(1 s)).build()`): the read fails with an io error wrapping
  `ureq::Error::Timeout`, and reading the same body again resumes it. Loop on that, checking
  the cancel (and reload) flags, and check them again before writing a chunk. Show and log
  URLs through `download::shown_url` / `describe`: never with their userinfo or query.
- **Work started by a window** (#177 review): a download whose result a window's task
  handles must stop if the window closes first. Cancel it in `Workspace::released`, don't
  start follow-up threads once cancelled, and give the handle the task owns a `Drop` that
  cancels unless it was handed on (`remote::Pending`). A thread that keeps state about a
  file (a remote follower) should keep its own position, not derive it from the copy's
  length: Edit > Clear File truncates the copy under it.
- **HTTP in visual checks**: Python's `http.server` has no `Range` support (it makes a handy
  "server without ranges"); a 30-line range server in the scratchpad covers the rest. For a
  real-looking host in screenshots, add it to `/etc/hosts` and launch kloggr with
  `NO_PROXY=<host>`, or the request goes to the agent proxy.
- **klogg's issue threads**: `gh api` and the REST API refuse `variar/klogg` (out of
  scope), and `add_repo` only gives git reads. The web-fetch agent reads the github.com issue
  pages.
- **GitHub from a cloud session** (only `gh api` REST, repository-scoped):
  - Issue status (Draft, Backlog, Todo, In progress, In review): read `.status`, set with
    `gh api -X PATCH repos/OWNER/REPO/issues/N -f status="In progress"`. Projects v2 and
    `users/...` endpoints are refused; don't use labels as a stand-in.
  - Milestone: every new PR, and each issue it implements or fixes, goes in the next release's
    milestone: the open milestone with the lowest version, now **v0.8.0 (number 4)** (v0.7.0
    was released on 2027-01-02). Look it up with
    `gh api repos/OWNER/REPO/milestones --jq '.[]|[.number,.title]|@tsv'` and set it with
    `-X PATCH .../issues/N -F milestone=4` (PRs are issues too). After a release, close its
    milestone, move its open issues to the next one, and update this line.
    - Every issue the owner **approves for implementation**, whatever its effort label, goes in
      that milestone **when it is approved** (not when it is closed), and so does its PR.
      Issues that are rejected, on hold (`on-hold`) or not yet decided get no milestone.
    - The screenshots (#83, done) change with visible work: run
      `scripts/screenshots.sh` again after a visible change (see Visual check).
  - **Releasing** (v0.5.0, v0.6.0, v0.7.0): bump `version` in the root `Cargo.toml` (and `Cargo.lock`
    with `cargo update -w`) in a "Release X.Y.Z" PR, merge it, then the owner pushes the
    tag: a cloud session can't push tags or create, edit or publish releases (403). The
    `v*` tag runs `release.yml`, which publishes the packages with generated notes; write
    the notes in `docs/release-notes/vX.Y.Z.md` for the owner to paste over them. Before the
    bump: a performance run vs the last release and klogg (`docs/benchmarks.md`, README),
    and a release check (the milestone's issues all closed, CI green on all OSes, `cargo deny`, the Linux
    packages installed and started, guide and screenshots vs the app, catalogs,
    `THIRD-PARTY-LICENSES` in every package). After the tag, close the milestone, create
    the next one if none is open, and update the Milestone line above.
  - **Rulesets** (since 2026-12-31): `master` can't be deleted or force-pushed, and every
    change goes through a pull request (0 approvals, so a PR opened as the owner can be
    merged with `gh api -X PUT .../pulls/N/merge -f merge_method=merge`; no status checks
    are required, since CI skips docs-only PRs and macOS runners are scarce). `v*` tags
    can't be deleted or force-pushed: a wrong release tag is fixed with a new version, not
    by moving the tag. Repository admins bypass both.
  - Open a PR with `gh api repos/OWNER/REPO/pulls -f title=… -f head=… -f base=master
    -F body=@file.md`; close as not planned with `-f state=closed -f state_reason=not_planned`.
- **Which key a menu shows**: GPUI menus show the binding bound *last* for an action
  (`Keymap::bindings_for_action(..).last()`), while kloggr's tooltip helpers show the
  first key. `Shortcut::menu_shows_first()` binds a shortcut's keys in reverse so both
  show the first (Reload's F5, #207).
- **Third-party licences** (#206): `scripts/third-party-licenses.sh` (cargo-about 0.9.3;
  `cargo install` needs `--features cli`, CI uses `taiki-e/install-action` with
  `cargo-about@0.9.3`). Its output depends on the targets: CI lists all four. Use
  triple braces (`{{{text}}}`) in `about.hbs`, or quotes come out as `&quot;`. Keep the
  default `--threshold` (0.8): 0.9 lists the same crates but drops licence texts with
  their own copyright lines (ring's ISC notices); `about.toml` has no threshold key.
- **Disk**: the benches' generated files (`target/bench-data/`, 1 and 10 GiB of each
  kind) take about 35 GB of the session's disk allowance: delete them once the numbers
  are recorded, or later builds fail with "No space left on device".
- **Checking packages on Windows and macOS**: start the Release workflow by hand on a
  branch (`gh api -X POST repos/OWNER/REPO/actions/workflows/release.yml/dispatches -f
  ref=BRANCH`): it builds all packages without publishing. Its artifacts can't be
  downloaded here (the blob host is blocked): check the job logs
  (`.../actions/jobs/ID/logs`) and put checks in the workflow (the per-user msi test).
- **CI**: the `other (macos-15)` job sometimes never gets a runner (queued 15 min, then
  cancelled with 0 steps; it happens on master too, since batch 1). That isn't the PR's
  failure: re-run it once (`gh api -X POST .../actions/runs/RUN/rerun-failed-jobs`), and if
  it is cancelled again, say so once on the PR. **The owner accepts that** (2027-01-01): a PR
  may be merged when its macOS job only timed out or got no runner, as long as linux,
  windows and index pass. A macOS job that ran and failed on a real error still blocks it.
- **Stacked and sibling PRs**: a PR may target another PR's branch (say so in its body).
  When the lower PR merges and its branch is deleted, GitHub retargets the upper one to
  master by itself; if the branch is kept, retarget it by hand
  (`gh api -X PATCH .../pulls/N -f base=master`) **before** the owner merges it: merged
  into its kept base, a PR never reaches master, and "Closes #N" doesn't fire. Merged
  branches are now deleted automatically (`delete_branch_on_merge`, on since 2027-01-01),
  so GitHub retargets stacked PRs by itself; it was off when #152–#156 were merged within
  minutes into their kept bases and stranded (#165 re-landed them from the top branch with
  master merged in). After each merge of a stack, check with
  `git merge-base --is-ancestor <head> origin/master`. Update its body either way. Each merge can leave the other open PRs of the batch
  in conflict: merge master into each (no rebase), keep both sides, regenerate the template
  (never merge it by hand), and run fmt, clippy and the tests before pushing. Decision
  files don't conflict: `docs/decisions.md` has no list of them since 2027-01-01.
  A branch from before then brings its old list back on a clean merge: take master's
  (`git checkout origin/master -- docs/decisions.md`), or the decisions test fails.
- **A clean merge can still be wrong**: when master splits a function in two (#160 made
  `close_tab` call a new `remove_tab`, shared with moving a tab), git puts a branch's
  hunk in whichever half kept its context, with no conflict. #159's stdin capture
  deletion landed in `remove_tab`, so moving a stdin tab would have ended its input.
  After merging, grep for the branch's new code in functions that master changed, and
  have a test that fails if it sits in the wrong one (`a_moved_stdin_tab_keeps_its_input`).
  Two branches adding methods at the same place do conflict: keep both.
- **Platform-only code**: a value changed only under `#[cfg(unix)]` (e.g. `DirBuilderExt::mode`)
  makes its `mut` unused on Windows, which `-D warnings` rejects there and clippy on Linux
  can't see (#159). Add `#[cfg_attr(not(unix), allow(unused_mut))]`; to check here, delete
  the `cfg(unix)` lines for a moment and run clippy.
- **Prompt answers come later**: a confirmation prompt's answer arrives after other
  events may have changed the state (another tab's `share`, another kloggr's save).
  Act on what the prompt showed: keep its ids and delete only those (Clear all, #167),
  and test it by changing the state while the prompt is pending.
- **Messages between sessions can arrive late**: one came 50–60 minutes after it was
  queued, after later messages that had overtaken it. Read the notification's "queued at"
  time, and before acting on an instruction, check it against the PRs' state and the
  newer messages (#195's "0–99" had already been decided the other way, then changed
  again). A push cancels the CI run on the older head: its "cancelled" jobs aren't
  failures; wait for the new head's run.
- **Owner decisions relayed by another session**: auto mode may refuse to record them on
  GitHub (e.g. editing a triage comment to add a `**Decision (owner, …)**` line). Ask the
  owner in this session, or give the coordinator the exact text to add.
- **Closing an issue**: always leave a comment first, so its reader knows what was done
  without reading the PR. For an implemented issue: what changed, where to find it in the
  app (menu, Options tab, shortcut) and its default, how it differs from klogg, and the PR
  and commit. For one not done: why, and what else may cover it. End every comment with
  `---` / `_Generated by [Claude Code](https://claude.ai/code)_`. A PR's `Closes #N`
  closes the issue on merge without a comment, so post the comment on each issue when the
  PR is opened (saying it closes on merge) or right after the merge.
- Triaging issues (labels, plus a triage comment on each issue with the reasons, Now, Change,
  Pros, Cons, klogg, Estimate and Recommendation) and implementing a batch: follow
  `.claude/skills/issue-batch/SKILL.md`. Don't add to `docs/enhancement-triage.md` (frozen).

## Sessions

- Before a session is closed or archived (by the owner or by a coordinating session),
  ask it to wrap up first: add what it learned (pitfalls, commands, conventions) to the
  Lessons above or to the skill it followed, commit that on a branch, push it, and report.
  A session's experience is lost with its container otherwise.

## Environment (Ubuntu 26.04, Linux first)

- Rust is pinned by `rust-toolchain.toml` (1.99.1), installed through rustup.
- System packages: `build-essential pkg-config cmake libfontconfig-dev libxkbcommon-dev
  libxkbcommon-x11-dev libwayland-dev libdbus-1-dev libvulkan-dev mesa-vulkan-drivers`
- Cargo tools: `bacon cargo-nextest cargo-deny`
- For headless visual checks: `xvfb xdotool imagemagick`
- For packaging: `dpkg-dev fakeroot`, and `appimagetool` (github.com/AppImage/appimagetool releases) on PATH
- Platforms: develop and test on Linux (X11 and Wayland). Keep code portable; Windows
  and macOS are built and tested by CI (`.github/workflows/ci.yml`) on each pull request
  and on master.

## Roadmap

### Phase 0: scaffold ✅
- [x] Workspace, GPUI window, mmap and a simple line index, virtualized list

### Phase 1: core viewer (MVP)
- [x] Parallel, compressed line index with progress reporting (klogg `LogDataWorker`, `CompressedLineStorage`)
- [x] Encoding detection and decoding: UTF-8, UTF-16LE/BE, Latin-1, etc. (`EncodingDetector`)
- [x] Custom log view element: line numbers, selection, copy, horizontal scroll, long-line handling
- [x] Open file (dialog, drag and drop, CLI), recent files
- [x] Benchmarks (criterion) for indexing and search on 1–10 GB files, compared with klogg (indexing and search done, 1 GiB results in `docs/benchmarks.md`; 10 GB runs still to do)

### Phase 2: search and filtering ✅
- [x] Regex, plain-text and case-insensitive search, plus klogg's boolean combinations (`regex/`): engine in `kloggr-core::search`; the search bar UI comes with the filtered view
- [x] Filtered view (bottom pane) synced with the main view; marks (search bar, bullets, `m` `[` `]`, visibility `v` `1`–`3`; match highlighting in the text still todo)
- [x] Quick find (incremental, next/previous): Ctrl+F, `'` `"`, `n` `N` F3 Ctrl+G, `*` `.` `/` `,`; occurrences highlighted in both views
- [x] Jump to line: `[number] g`, `[number] j/k`, and Ctrl+L with a small input box (klogg `digitsBuffer_`, `LogViewJumpToLine`). klogg's `1`–`7` shortcuts are Alt+1…7 (`docs/decisions.md`)
- [x] Overview bar showing match and mark positions (main view; click or drag to scroll)
- [x] Follow-up: highlight the search pattern's matches in the text of both views (on by default, unlike klogg: `docs/decisions.md`)

### Phase 3: live files and workspace ✅
- [x] Follow mode / tail: incremental reindex on growth, detect truncation and rotation (`filewatch/`); `f` / F10, search auto-refresh
- [x] Tabs and multiple files, sessions (open tabs restored at startup with search options, follow and marks), tab renaming and "Open containing folder" (klogg `TabNameMapping`)
- [x] Highlighters and highlighter sets, color labels: engine, line colouring, Tools and context menus, color labels `Ctrl+Shift+1`–`9` / `Ctrl+D` / `Ctrl+Shift+0`, the highlighters dialog (sets, highlighters, label styles), klogg `.conf` import/export
- [x] Frozen columns (klogg `frozencolumns`): View menu and context menu toggles per view, draggable separator, remembered per file in the session
- [x] Wide characters (CJK, emoji): two columns per wide character (Unicode East Asian Width), zero for combining marks, each wide glyph drawn at its column
- [x] Settings and options dialog (Tools > Options…: session, search defaults, match and quick-find highlight colours, font, style, overview, line numbers, follow on scroll, recent files) and editable shortcuts with klogg's defaults (`settings.toml`)

### Phase 4: extras and release
- [x] Predefined filters, saved searches, scratchpad (search history and Filters drop-downs, Tools > Predefined Filters…, Add/Exclude/Replace search, scratchpad window with transforms)
- [x] Archive/compressed file opening (klogg `decompressor`): gzip, bzip2, xz, lzma, zip, 7z, tar (also compressed), extracted to a temporary folder
- [x] Packaging: Linux tarball, .deb and AppImage (`scripts/package-linux.sh`; `appimagetool` in `~/.local/bin`), Windows .zip and .msi (`scripts/package-windows.sh`, WiX 5), macOS universal .dmg (`scripts/package-macos.sh`), unsigned; built by `.github/workflows/release.yml` on `v*` tags. Windows/macOS are only checked by CI, never run here
- [x] Version check against GitHub releases (`kloggr-core::version_check`, app `update_check`), crash/panic reporting (`kloggr-core::crash`, report shown at the next start with a GitHub issue link)
- [x] Copying large selections: size from the line index, ask above 64 MiB and copy on a worker thread, refuse above 1 GiB (`docs/decisions.md`)

### Phase 5: viewing and search parity with klogg ✅
Features of the log views and the search that klogg has and kloggr lacks (found by comparing menus, context menus and `shortcuts.h` on 2026-11-10).
- [x] Reload and Stop: `mainwindow.reload` (F5) reloads the file, `mainwindow.stop` cancels indexing or a search; progress shown when a replaced file is reindexed
- [x] Encoding choice: View > Encoding menu overriding the detected encoding, remembered per file in the session
- [x] Search limits: log view context menu Set search start, Set search end, Clear search limits; the search only scans that line range
- [x] Search bar: Keep results toggle (`crawler.enable_keep_results`), shortcut for auto-refresh (`crawler.enable_auto_refresh`), "Save as Filter" in the search box context menu
- [x] Text wrap (`mainwindow.text_wrap`), still windowing very long lines before shaping
- [x] Save to file and Save selected to file (log view context menu), streamed from the mapping on a worker thread
- [x] Split between the views: `crawler.increase_top_view_size` / `decrease_top_view_size`, "Save splitter position" as the default
- [x] Log view context menu completeness: Mark, Find next, Find previous, Set selection start, Set selection end; `logview.exit_view`
- [x] Overview bar flashes the line when hovering a filtered row (klogg overview)
- [x] Option to hide ANSI colour escape sequences (Options > View)

### Phase 6: application, window and platform ✅
Menus, window management and platform integration still missing, plus open items from earlier phases.
- [x] Edit menu: Copy, Select All, Find, Go to Line, Copy Path (`mainwindow.copy_path_to_clipboard`), Open Containing Folder, Open in Editor, Clear File (`mainwindow.clear_file`)
- [x] Help menu: About, Documentation, Report Issue
- [x] File menu: Open from Clipboard, Open from URL, New Window, Opened Files switcher (`mainwindow.select_open_file`)
- [x] Favorites: add, remove and open favorite files (klogg favorites menu and toolbar button)
- [x] Single instance: a second launch passes its files to the running window
- [x] Window size and position remembered in the session; Fullscreen, Minimize, Maximize shortcuts
- [x] Windows: truncated mapped files (read by blocks instead of mapping, re-enable the skipped tests)
- [x] macOS: open files from Finder (*Open With*): GPUI open-URL events and document types in `Info.plist`
- [x] Benchmarks: the 10 GB runs, also against klogg, and the short-line search speed-up (`docs/benchmarks.md`)

### Phase 7: remaining klogg parity
Gaps found by comparing kloggr 0.2.0 with klogg's shortcuts, menus, options, command line and documentation on 2026-11-11.
- [x] File watching by polling, with an interval option (klogg `filewatch.usePolling`, `pollingIntervalMs`): network shares, sftp mounts and volumes where notifications don't arrive
- [x] Search box autocompletion from the search history as you type (klogg `QCompleter`, case-sensitive with the search option)
- [x] Predefined filters: Import and Export in the dialog (klogg `PredefinedFiltersDialog::importFilters`, `exportFilters`)
- [x] File size and modification date in the status line (klogg toolbar `sizeField`, `dateField`)
- [x] Ctrl+mouse wheel changes the font size in the log views (klogg `changeFontSize`)
- [x] Drag tabs to reorder them (klogg `setMovable`)
- [x] Default encoding for new files (klogg `defaultView.encodingMib`), instead of always detecting
- [x] Command line: `-f/--follow`, `-s/--load-session`, `-n/--new-session`; like klogg, files given on the command line start a new session (or record the difference in `docs/decisions.md`)
- [x] Log file with a verbosity level (klogg `-l/--log`, `-d/--debug`, Options > Advanced logging)

Optional:
- [x] Translations (klogg ships Simplified and Traditional Chinese): the framework (`tr!`, TOML catalogs, Options > General > Language, `docs/translating.md`), and zh-CN and zh-TW catalogs shipped as drafts (#78)
- [x] ~~Minimize to tray (klogg `view.minimizeToTray`)~~: not done, no GPUI tray API and GTK on Linux (`docs/decisions.md`)
- [x] Font bold and antialiasing options (klogg `mainFont.bold`, `mainFont.antialiasing`): Bold font, and Text smoothing System/Subpixel/Grayscale (`docs/decisions.md`)
- [x] Mouse wheel modifiers: Alt + wheel scrolls sideways as in klogg, Shift + wheel too; no page-per-notch wheel (`docs/decisions.md`)
- [x] A command-line search tool like `klogg_grep`, which also lets the benchmarks compare search with klogg (`kloggr-grep`, `scripts/bench-grep-vs-klogg.sh`, results in `docs/benchmarks.md`)
- [x] Indexing files larger than memory: a read-ahead thread (Linux, macOS) and tab widths while indexing; cold 10 GiB 30–50% faster, results in `docs/benchmarks.md`

## Conventions

- Edition 2024. `cargo fmt` and clippy must be clean with `-D warnings`.
- Errors: `thiserror` in `kloggr-core`, `anyhow` at the app boundary.
- Every core feature ports the relevant klogg tests or behaviors and adds unit tests.
- When behavior is unclear, check what klogg does in `~/dev/klogg` before inventing.
- Record every deliberate difference from klogg as a file in `docs/decisions/`
  (`yyyyMMdd-hhmmss-topic.md`, UTC; klogg, kloggr, why, code). There is no index to
  regenerate; `cargo test -p kloggr-core --test decisions` checks the names and titles.
- Every user-visible string goes through `tr!("…")` (or `msg!` in constants, translated with
  `i18n::tr` where shown); regenerate the template with
  `KLOGGR_UPDATE_TEMPLATE=1 cargo test -p kloggr-app template` (`docs/translating.md`).
