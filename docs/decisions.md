# Decisions

Places where kloggr deliberately differs from klogg, and why. klogg stays the
spec of record (see `CLAUDE.md`). Every intentional difference is recorded
here so it isn't "fixed" back later by mistake.

Newest first. Each entry gives the date, what klogg does, what kloggr does, and why.

---

## 2026-12-27: Right click selects, quick-find count, highlighter defaults, empty window

**klogg:** a right click opens the log view's menu for the current selection, and the menu lists every item at one level (kloggr 0.4.0 did the same). Quick find says only "Not found" or "Reached end of file". A new highlighter is black on white with "New Highlighter" as its pattern. The window without a file is empty. The font is chosen with Qt's font dialog. The built-in documentation has no contents list or find.

**kloggr:**
- A right click outside the selection selects the clicked line first; inside it, the selection is kept. Search limits, Selection and Save are submenus.
- Quick find shows "3 of 1016": a worker counts the occurrences of the pattern in the view and is cancelled when the pattern changes. It stops at a limit, Options > General > Quick find > *Count up to* (`search.quickfind_count_limit`, 10000 by default), and then shows "3 of 10000+". The input is outlined in red when nothing is found.
- A new highlighter has an empty pattern, which matches nothing, with a placeholder, the text's own colour on light yellow (`#fff3a0`), and the cursor in the pattern.
- Without a file, the window shows an Open File… button with its key from the keymap, then the recent files and the favorites as links. The status line is empty.
- Options > View > Font family is a searchable list of the installed fonts: Default first, then the monospaced ones (those whose `i`, `M` and `0` are equally wide, measured once per run on a worker), then the others.
- The documentation window has a contents list of the `##` and `###` headings, and Ctrl+F to find text.

**Why:** the UI review of 2026-12-27 (issues #96, #98, #101, #105, #107, #113). The owner chose to select on a right click outside the selection (#98), and a count with a limit (#96): a search shows every match when that's needed. The rest follows the recommendations the owner accepted.

**Code:** `LogView::on_right_mouse_down`, `find::count` / `Counts::position`, `quick_find` `ensure_count`, `highlighters_dialog::new_highlighter`, `Workspace::render_empty`, `fonts.rs`, `help::Documentation`.

---

## 2026-12-27: Light blue match highlight, file name first in the status line

**klogg:** the search pattern's matches are highlighted in light gray (`mainSearchBackColor`). The status bar shows the file's full path.

**kloggr:**
- The default match highlight is the style's cyan at 35 % (kloggr used its text colour at 18 % before; see the 2026-11-09 entry), still changeable in Options > General.
- The status line starts with the file's name; its tooltip shows the full path.
- Every modal dialog dims the window behind it (black at 30 % in the light style, 50 % in the dark one).

**Why:** the UI review of 2026-12-27 (issues #97, #100, #102): gray matches were hard to see next to quick find's yellow, a long path cut off the size, line count and encoding, and the owner chose the file name first with the path in a tooltip.

**Code:** `Preferences::search_highlight`, `preferences::dialog_overlay`, `Workspace::status_path`.

---

## 2026-12-27: The log views show only whole rows

**klogg:** when the view's height isn't a whole number of rows, the last row is drawn cut off at the bottom of the view, just above the horizontal scroll bar.

**kloggr:** only whole rows are drawn; the rest, less than a row, stays blank above the scroll bar (or the bottom of the view). Scrolling to the end shows the last line whole, as before. The horizontal scroll bar itself is shown only when a line is wider than the view, as Qt's are.

**Why:** a row cut by the scroll bar looked hidden by it (issue #93); the owner chose whole rows.

**Code:** `text_bounds` and `needs_hscrollbar` in `LogViewElement::prepaint` (`log_view.rs`).

## 2026-12-27: Open in Editor runs a chosen editor; capture groups per highlighter; per-user Windows installer

**klogg:** Open in Editor opens the system's default application, which does nothing visible when that application is klogg (variar/klogg#116). In "highlight only match" mode, a highlighter pattern with capture groups always colours only the groups (#373). Windows has only a per-machine installer, which needs administrator rights (#142).

**kloggr:**
- **Options > File > External editor**: a command line with `{file}` and `{line}` (the selected line) placeholders, the path appended when `{file}` is missing, `"…"` / `'…'` quoting without backslash escapes (Windows paths). Empty: the system's default application, as klogg. When that sends the file straight back to kloggr (it arrives from another launch within 5 s), kloggr explains that it is the default application and offers to open the options, instead of silently showing the tab.
- Each highlighter has **Capture groups only**, on by default (klogg's behaviour); off, the whole match is coloured. Written to klogg `.conf` exports as `capture_groups`, which klogg ignores.
- A second Windows installer, `kloggr-<version>-x64-user.msi` (`packaging/windows/kloggr-user.wxs`), installs for the current user into `%LOCALAPPDATA%\Programs\kloggr`, without administrator rights. It is a separate product (own UpgradeCode): per-user and per-machine installs can't upgrade each other. The per-machine `.msi` is unchanged. The Release workflow installs and uninstalls it as a smoke test.

**Why:** associating `.log` files with kloggr is common, and then Open in Editor looked broken; an editor command also lets it open at the selected line. Patterns copied from searches often have groups for other reasons, and `(?:…)` is little known. Locked-down machines can't run a per-machine installer, and the portable .zip has no Start menu entry or uninstaller. A single dual-purpose (`perUserOrMachine`) MSI was rejected: without an installer UI it defaults to per-user, so updating would leave the existing per-machine installs behind as a second copy.

**Code:** `kloggr_core::editor`, `Workspace::open_in_editor`, `Workspace::came_back`; `Highlighter::capture_groups`; `packaging/windows/kloggr-user.wxs`, `scripts/package-windows.sh`, `.github/workflows/release.yml`.

## 2026-12-27: Reload (F5) keeps the marks and searches again

**klogg:** View > Reload drops the marks and the search results, as for a file that was replaced (klogg issue #179; glogg kept them).

**kloggr:** Reload keeps the marks on lines the file still has and runs the last search again, with or without auto-refresh. A file that is truncated, rewritten or rotated on disk still drops both, as in klogg: its lines are not the same lines any more.

**Why:** F5 is usually pressed on the same file (e.g. after a missed change on a share), where losing the marks is the surprise.

**Code:** `Crawler::reload_file`, `apply_replaced(keep)` in `follow.rs`.

## 2026-12-27: Polling every second by default

**klogg:** `filewatch.pollingIntervalMs` defaults to 2000 ms (klogg issue #301).

**kloggr:** 1000 ms, for Options > File > Check files at an interval and for the fallback when native watching can't start. Values saved in `settings.toml` are kept.

**Why:** new lines on a share show up within a second, and a check is a `stat` plus reading what was added.

**Code:** `options::DEFAULT_POLL_INTERVAL_MS`, `watch::POLL_INTERVAL`.

## 2026-12-27: Tab, mark, selection and colour label options; position in the status line

**klogg:** every tab has a close button (klogg issue #383); Ctrl+Tab cycles left to right (#214); mark bullets are a fixed blue and marked lines have no background (#387, #692, #708); the selection uses the palette's highlight (#704); a color label colours every occurrence of its text (#720); the status bar has no column or selection length (#260) and no age of the last change (#34).

**kloggr:** new options, all off or as klogg by default: **Options > View** > *Close buttons on the tabs* (on), *Ctrl+Tab: most recently used first* (off; while Ctrl is held, Tab goes further back, as in editors), *Mark colour* (the theme's blue), *Colour the background of marked lines* (off; the mark colour at 15 % so highlighters still show) and *Selection colour* (the theme's). Each color label has *Whole words* in the highlighters dialog (off): a word boundary is required where the text starts or ends with a word character. It is kept in `highlighters.toml` only; klogg's `.conf` has no such key, so import leaves it off and export drops it. The status line shows, on the right, the line and clicked column, the number of characters or lines selected, and "changed N s/min/h ago" for up to a day, updated every second.

**Why:** small, asked-for options that leave klogg's look unless turned on. The column is only shown after a click because a keyboard move has no column.

**Code:** `options::View::{tab_close_buttons, mark_color, mark_lines, selection_color}`, `General::tabs_mru`, `Workspace::{cycle_tab, end_mru_cycle, file_age}`, `ColorLabelStyle::whole_words`, `Highlighter::whole_word_match`, `LogView::position_status`.

## 2026-12-27: SHA256SUMS with each release

**klogg:** CI packages come without checksums or signatures (klogg issue #590).

**kloggr:** the release workflow adds a `SHA256SUMS` file covering every package. Packages are still not signed: signing needs a key kept as a repository secret and a decision on GPG or minisign, left for later.

**Why:** a checksum file costs one step and lets users check a download.

**Code:** `.github/workflows/release.yml` (Checksums).

## 2026-12-27: Boolean searches highlight their matches

**klogg:** with logical combining on, the matches aren't highlighted in the text (klogg issues #370, #693, #795).

**kloggr:** the matches of each sub-pattern are highlighted, except sub-patterns under an odd number of negations (`not`, `nand`, `nor`), which only reject lines. The operands of `xor` and `xnor` count as positive. As for a single pattern, only the lines the search selects are highlighted.

**Why:** the matcher already knows each sub-pattern, and it is the most asked-for gap in klogg's search highlighting. Highlighting a sub-pattern under `not` would mark text the search is avoiding.

**Code:** `Expr::positive_patterns` in `kloggr_core::search::boolean`, `Matcher::match_ranges`, `Crawler::run_from`.

## 2026-12-27: PageUp and PageDown move the selected line

**klogg:** PageUp/PageDown only scroll; the next arrow key goes on from the selected line, possibly pages away (klogg issue #440).

**kloggr:** they scroll a page and move the selected line by a page with it (as editors and `less` do), so the arrows go on from there. In the filtered view this also moves the main view, as the arrows do. Without a selection they only scroll.

**Why:** the klogg behaviour makes the arrow keys jump back after paging, which surprises everyone who uses both.

**Code:** `LogView::page`.

## 2026-12-27: Results tabs restore their search, and results scroll to their match

**klogg:** switching between Keep Results tabs leaves the search box as it was (klogg issues #746, #781). Selecting a result shows its line in the main view without scrolling sideways (#767).

**kloggr:** a results tab that has searched puts its pattern and its options (case, regex, inverse, boolean) back in the search bar when it is selected; a tab that hasn't searched yet leaves the bar alone. Selecting a result also scrolls the main view sideways to the first match on its line, as quick find does (not with text wrap, nor on lines too long to highlight).

**Why:** without the pattern there is no telling which search a tab came from, and on wide lines the match is often off screen.

**Code:** `Crawler::show_results`, `LogView::show_line_match`.

## 2026-12-27: Importing predefined filters can add to the list

**klogg:** Import replaces all predefined filters (klogg issue #539).

**kloggr:** when the list isn't empty, Import asks whether to add the imported filters to it or to replace it. Adding skips filters whose pattern and regex flag are already in the list, whatever their name. The dialog's OK still has to keep the result.

**Why:** importing a colleague's filters shouldn't drop your own.

**Code:** `FiltersEditor::import_file`, `ImportMode`.

## 2026-12-27: Quick find can wrap around; the results can take the focus

**klogg:** quick find stops at the end (or start) of the file (klogg issue #48). After a search the focus stays in the search box (#171).

**kloggr:** two options, both off by default so that the behaviour stays klogg's: **Options > General > Quick find > Wrap around** goes on from the other end of the file once, then says it wrapped; **Focus the results after a search** moves the focus to the filtered view after Enter.

**Why:** both are common in other tools and cheap, but change familiar behaviour, so they are opt-in.

**Code:** `Crawler::run_find` (`wrapped`), `Crawler::start_search`, `options::Search::{quickfind_wrap, focus_results}`.

## 2026-12-27: Clear File keeps the byte-order mark; shortcuts for closing other tabs

**klogg:** Clear File truncates to 0 bytes, dropping a UTF-8/UTF-16 BOM (klogg issue #132). Close others, left and right are only in the tab's context menu (#752).

**kloggr:** Clear File truncates to the length of the BOM of the file's encoding, so a program appending without a BOM is still read in that encoding. **File > Close Others** closes the other tabs, and it and closing the tabs to the left or right of the current one have shortcut entries (`mainwindow.close_other_files`, `close_files_left`, `close_files_right`) with no default keys.

**Why:** small fixes for things klogg users asked for. Clearing without asking (klogg issue #454, kloggr #60) was not done: Clear File's default key is Ctrl+X, and without the prompt a reflexive "cut" would empty a log with no undo.

**Code:** `follow::clear_keeping_bom`, `CloseOthers`, `CloseLeft`, `CloseRight` in `workspace.rs`.

## 2026-12-27: Right-to-left text in visual order, in a left-to-right line

**klogg:** draws each line with Qt, chunk by chunk; highlighted right-to-left text comes out mangled (variar/klogg#839).

**kloggr:** each visible line is laid out with the Unicode bidirectional algorithm, with the paragraph direction always left to right: a Hebrew or Arabic run reads right to left, numbers in it left to right, and the line stays left-aligned with its timestamp first. Columns stay logical for selection, search matches, quick find and highlighters, and are mapped to where the characters are drawn (a logical range over mixed text can become several drawn ranges). The frozen columns and the rest of the line are laid out separately. Each right-to-left run is shaped as one piece, so Arabic letters join.

**Why:** log lines are left-to-right records even when a message is in a right-to-left language; detecting the direction per line would move timestamps and line layout around from line to line.

**Code:** `kloggr_core::text::VisualLine`, used by the log view's paint and hit testing.

## 2026-12-27: File names that aren't valid Unicode

**klogg:** stores paths as Qt strings, which can't hold such names (variar/klogg#223).

**kloggr:** a path that is valid Unicode is written as a string in `session.toml`, as before; any other path is written as an array of its raw units (bytes on Unix, UTF-16 units on Windows), and the single-instance message sends it as `%` and the units in hexadecimal. Such files can be opened, remembered and handed to the running kloggr.

**Why:** TOML strings must be Unicode, so one such open file used to make saving the whole session fail. Arrays keep old session files readable and Unicode paths readable by hand.

**Code:** `kloggr_core::raw_path`.

## 2026-12-27: Predefined filters that are boolean expressions

**klogg:** in boolean mode, checking a predefined filter puts its pattern in quotes, which breaks a filter that is itself a boolean expression such as `("a") and not("b")` (variar/klogg#847).

**kloggr:** a filter whose pattern parses as a boolean search is used as it is, in parentheses, so that it combines with `or`; other filters are quoted as in klogg. The Filters drop-down still shows which filters the search is made of.

**Why:** a filter is saved to be reused as written.

**Code:** `kloggr_core::searches::filter_piece`.

## 2026-12-27: Linux title bar with the icon and title, menus on their own row

**klogg:** Qt's native title bar, with the menu bar under it on Windows and Linux.

**kloggr:** the same layout. On Linux kloggr still draws the title bar itself, now holding only the app icon, the window title (the current file, then "kloggr") and the window buttons; the menus moved to a row under it, as on Windows. The scratchpad and documentation windows show their icon and title the same way. X11 windows also get the icon (`WindowOptions::icon`). The icon itself is new, in the line style of rr-commander's (`packaging/icon`).

**Why:** with the menus inside the title bar, the window had no title and looked unlike other Linux and Windows programs.

**Code:** `title_bar` and `window_icon` in `main.rs`, `Workspace::render`.

## 2026-11-13: Translations: TOML catalogs keyed by the English text, none shipped yet

**klogg:** Qt Linguist `.ts` files compiled into the app; Simplified and Traditional Chinese ship. Options > General > Language, applied after a restart.

**kloggr:** every message goes through `tr!` with its English text as the key, looked up in a TOML catalog (`docs/translating.md`). Catalogs are built in or read from the configuration folder's `translations` folder; the language is chosen in Options > General > Language (default: the system's) and applies from the next start, as in klogg. `crates/kloggr-app/locales/template.toml` lists every message and a test keeps it current. No translation ships yet: only the framework.

**Why:** TOML needs no Qt tools to edit, and a catalog in the configuration folder can be tried without building kloggr. Translations written without a native speaker reviewing them would be worse than English, so they wait for contributors. Key names, encoding names, system error details and the command line stay English.

**Code:** `kloggr_core::i18n`, `crates/kloggr-app/src/i18n.rs`.

## 2026-11-13: No tray icon

**klogg:** Options > View "Minimize to tray" (`view.minimizeToTray`) puts a tray icon up and hides the window when it is minimized or closed; the icon's menu shows the window again or quits.

**kloggr:** no tray icon. Minimizing minimizes, closing the last window quits.

**Why:** GPUI has no tray support. The usual crate (`tray-icon`) needs GTK and libappindicator on Linux, which would add build dependencies and libraries to the .deb and AppImage of an app that otherwise has none, and GNOME shows tray icons only with an extension. Not worth it for an optional feature; revisit if GPUI gains a tray API.

## 2026-11-13: Text smoothing instead of "force antialiasing"

**klogg:** Options > View has "Force font antialiasing" (`mainFont.antialiasing`), which asks Qt to antialias the log views' font even where the system wouldn't, and "Use bold font" (`mainFont.bold`).

**kloggr:** "Bold font" as in klogg. Instead of the antialiasing checkbox, "Text smoothing" chooses System (default), Subpixel or Grayscale, and applies to every window, not only the log views.

**Why:** GPUI always antialiases text, so the checkbox would do nothing; what it can change is subpixel against grayscale smoothing, and only for the whole app (`App::set_text_rendering_mode`). Subpixel is used only where the display supports it.

**Code:** `kloggr_core::options::TextRendering`, `Preferences::apply_style`.

## 2026-11-13: Mouse wheel: Shift and Alt scroll sideways, nothing scrolls by pages

**klogg:** Qt's scroll area: Alt + wheel scrolls sideways, Shift + wheel scrolls a page per notch.

**kloggr:** Alt + wheel scrolls sideways as in klogg, and so does Shift + wheel. There is no page-per-notch wheel.

**Why:** Shift + wheel scrolling sideways is the convention in browsers, editors and file managers on Linux and Windows. macOS turns Shift + wheel into a sideways scroll before the app sees it, so klogg's page scrolling never worked there. Page Up and Page Down still scroll by pages.

**Code:** `LogView::on_scroll`.

## 2026-11-11: No empty bar above the tabs on macOS

**klogg:** Qt's native title bar on every platform, with the menu bar under it on Windows and Linux, and in the screen's menu bar on macOS.

**kloggr:** the same on Windows and macOS. Linux draws its own title bar holding the menus (GNOME on Wayland has no server decorations). Before this, macOS drew an empty row under the native title bar, kept for a menu bar that only the other systems have. The scratchpad window also drew a second title bar under the native one on Windows and macOS.

**Why:** a fix, not a difference: the empty row and the repeated title looked broken.

**Code:** `OWN_TITLE_BAR` in `main.rs`, `Workspace::render`.

## 2026-11-11: Log file: kloggr's own messages, levels by name, set at startup

**klogg:** `-l/--log` writes `klogg_<date>_<pid>.log` in the temporary folder; `-d` adds a level each time, from warnings; Options > Advanced "Enable logging" with a verbosity number (4 = info) also writes the file and logs to the console.

**kloggr:** the same flags and file (`kloggr_<date>_<pid>.log`), and Options > General > Logging with Error, Warning, Info, Debug and Trace (default Info). The file gets the higher of the command line's and the option's levels; the terminal shows errors only unless `-d` is given. Below warnings only kloggr's own messages are written (libraries such as the graphics stack stay at warnings), and `RUST_LOG` overrides everything. The option applies from the next start. Help > About shows the file's path.

**Why:** at debug level GPUI and wgpu write thousands of lines a second, which would bury kloggr's. Changing the subscriber of a running process isn't worth it for an option used to report a problem.

**Code:** `init_logging` in `main.rs`, `kloggr_core::options::LogLevel`.

## 2026-11-11: macOS Open With also offers kloggr for compressed logs

**klogg:** its `Info.plist` declares `public.text` as a Viewer document type, so Finder offers klogg in Open With for text files; files arrive through `QFileOpenEvent`.

**kloggr:** `public.text`, `public.plain-text` and `public.log`, plus gzip, bzip2, xz, zip, 7z and tar archives, all with rank Alternate (offered, never the default app). The files arrive as `file://` URLs through GPUI's `on_open_urls`, at launch or while running, and open in the last active window like files from a second launch.

**Why:** kloggr opens compressed logs and archives itself, so Open With should offer it for them too. Alternate keeps kloggr from taking over any file type.

**Code:** `scripts/package-macos.sh`, `on_open_urls` in `main.rs`, `kloggr_core::instance::path_from_file_url`.

## 2026-11-11: Windows reads files instead of keeping them mapped

**klogg:** `FileHolder` keeps the file open for reading; Qt maps or reads it as needed.

**kloggr:** the file is mapped to be indexed (also when appended data is indexed), and the mapping is dropped right after. On Windows, the lines are then read at an offset from a handle opened with full sharing (`Access::Read`); Linux and macOS keep the mapping (`Access::Map`), and `KLOGGR_READ_FILES=1` switches them to reading too. A file truncated under a reading snapshot gives short or empty lines until it is indexed again, never a crash.

**Why:** Windows refuses to truncate a file while any process has it mapped, so a kept mapping made the program writing the log fail to truncate it (`copytruncate` rotation), and kloggr's own Clear File and tests failed the same way. Reading costs some speed, measured on Linux with 256 MiB in the page cache: search 7–32% slower, quick find about 40%, a screen of lines 8 µs instead of 5. That is why the other platforms keep the mapping, where it can't block anyone; there a truncated file can still raise SIGBUS (the risk klogg accepts too).

**Code:** `kloggr_core::file::{Access, Source, TextBlock}`.

## 2026-11-11: Full Screen toggles, with F11, in the View menu

**klogg:** `mainwindow.fullscreen`, `mainwindow.max_window` and `mainwindow.min_window` are shortcuts without default keys or menu items; they call `showFullScreen`, `showMaximized` and `showMinimized`, so full screen can't be left with the same key. Window geometry is saved with the session (`saveGeometry`).

**kloggr:** Full Screen toggles, has F11 by default (Ctrl+Cmd+F on macOS) and is in the View menu, checked when on. Maximize toggles too (GPUI's `zoom_window`); Minimize is the same. Each window's size, place and maximized or full-screen state is saved with its tabs; a window that would open off every display (one was unplugged) is centred with its size.

**Why:** a full-screen key that can't bring the window back is a trap; F11 is what other Linux and Windows apps use. Wayland compositors don't let apps choose their place, so there only the size comes back.

**Code:** `geometry_of` in `workspace.rs`, `window_bounds` in `main.rs`, `WindowGeometry`.

## 2026-11-11: Single instance over loopback TCP with a token

**klogg:** `SingleApplication` (a local socket named after the user) makes a second launch send its files to the first, which opens them in its active window; `-m/--multi` allows several instances. The command line also has `-s/--load-session`, `-n/--new-session`, `-l/--log`, `-f/--follow`, `-d/--debug` and window size options.

**kloggr:** the first kloggr listens on a loopback TCP port and writes the port and a random 128-bit token to `instance` in the config folder (mode 0600 on Unix). A later launch sends the token and its files (made absolute) and exits; the files open in the last active main window, which comes to the front. A wrong token is ignored; a stale file from a crash just fails to connect, and the new kloggr takes over. The command line has klogg's `-m/--multi`, `-f/--follow`, `-s/--load-session`, `-n/--new-session`, `-h/--help`, `-v/--version` and files, with klogg's rule that files given start a new session (2026-11-11, Phase 7); `-l/--log` and `-d/--debug` are covered by the log file entry.

**Why:** std has no local sockets on Windows, and loopback TCP with a token works the same on every platform without a new dependency; the token keeps other local users from making kloggr open files.

**Code:** `kloggr_core::instance`, `Args` and `receive_files` in `main.rs`, `workspace::open_from_another_launch`.

## 2026-11-11: Favorites: no toolbar star, temporary files can't be added

**klogg:** a Favorites menu (Add to Favorites, Remove from Favorites…, then the files sorted by name) and a star button on the toolbar that adds or removes the current file. Favorites are kept with the session settings.

**kloggr:** the same menu, kept in `session.toml` and sorted by path. There is no toolbar, so no star. Files from the clipboard, downloads and archives can't be added (they are deleted on quit). Long folders are shortened in the middle in the Favorites and Open Recent menus (klogg shortens the whole path to 128 characters).

**Why:** kloggr has no toolbar; a favorite that is deleted on quit would only lead to the "Could not read file" question.

**Code:** `Workspace::{favorites_menu, add_to_favorites, prompt_remove_favorite, open_favorite}`, `Session::{add_favorite, remove_favorite}`.

## 2026-11-11: New Window is always there, and every window is reopened

**klogg:** File > New Window only shows with Options > General > "Enable multiple windows" (off by default). With it on, the session keeps the windows open at exit and reopens them; without it, a second launch reuses the window.

**kloggr:** File > New Window is always in the menu and opens an empty window with its own tabs. The session keeps every main window's tabs (the first window where single-window sessions had them, the others under `windows`), and the next start reopens all of them. Closing a window while others stay open drops its tabs from the session; the last window closed keeps its tabs for the next start. Every session write reads the file again first, so windows don't overwrite each other's recent files or tab names. The menus are the active window's.

**Why:** an option that only makes a menu item appear adds a setting without protecting anything; the session handling it needs is the same either way.

**Code:** `MainWindows`, `Workspace::{save_open_files, update_session, released}`, `open_main_window` in `main.rs`, `Session::{windows, all_windows, set_windows}`.

## 2026-11-11: Open from URL: progress in the status line, https by default, no SSL override

**klogg:** File > Open URL… asks for the URL (offering the clipboard's), downloads it with a modal progress dialog, and opens it. `QUrl::fromUserInput` turns `host/path` into `http://host/path`. Options > File has "Ignore SSL errors" for self-signed certificates.

**kloggr:** the same dialog and clipboard offer. The download runs on a thread with its progress in the status line, like extracting an archive, and Stop (Esc) cancels it; the window stays usable. A URL without a scheme gets `https://`. Certificates are always checked by the system's verifier; there is no option to ignore errors. Downloads go to the temporary folder, so they are removed on quit and not kept in the session or recent files.

**Why:** a modal dialog would block every tab for a long download. https is the safer guess today, and turning off certificate checks is easy to leave on by mistake; an http URL can still be typed in full.

**Code:** `kloggr_core::download`, `Workspace::open_url`.

## 2026-11-11: Help menu: a kloggr user guide, no community or Qt entries

**klogg:** Help has Documentation (its `DOCUMENTATION.md` built in as HTML, shown in a window), Report Issue, Join Discord, Join Telegram, Generate Dump, About Qt and About.

**kloggr:** Documentation, Report Issue… and About kloggr. Documentation shows `docs/user-guide.md`, built into the binary and rendered as Markdown in its own window; the guide is adapted from klogg's but describes kloggr (Rust regex syntax, Alt+1…9, local crash reports, no Hyperscan or Qt sections). Report Issue opens a GitHub issue with klogg's bug template and the version and system. The documentation window, like the scratchpad, doesn't keep the app open.

**Why:** kloggr has no Discord or Telegram community, no Qt, and its crash reports are plain text written by the panic hook, so there is no dump to generate. Keeping the guide as Markdown in `docs/` lets it be read on GitHub too, and edited with the code.

**Code:** `help.rs`, `kloggr_core::crash::bug_report_url`.

## 2026-11-11: Clear File lets go of the file before emptying it

**klogg:** Edit > Clear File (`Ctrl+X`) asks, then truncates the file with `QFile::resize(0)` while it is still mapped; the file watcher then reloads it.

**kloggr:** the same menu item, key and question. Before truncating, the tab stops its search, quick find and Save to file, and drops every snapshot of the file; it truncates once no thread holds the mapping (waiting up to 5 seconds), then opens the empty file. Marks and results are dropped, as on any reload. If the file can't be emptied, an error says why.

**Why:** reading a mapping past the end of a truncated file raises SIGBUS and kills the app on Linux and macOS. (On Windows the file isn't kept mapped; see "Windows reads files instead of keeping them mapped".)

**Code:** `Crawler::clear_file`, `Workspace::clear_file`.

## 2026-11-11: Hidden ANSI colour sequences: not in UTF-16, kept by Save to file

**klogg:** Options > "Hide ANSI color sequences" removes `ESC [ … m` and `ESC [ … K` from every decoded line (a prefilter), so they are neither shown nor searched. Save to file writes the decoded lines, so without them.

**kloggr:**
- Same option (View tab) and the same pattern; lines are shown, searched, copied and quick-found without the sequences.
- Only ASCII-compatible encodings: in UTF-16 files the sequences stay.
- Save to file copies the file's bytes (see the Save to file entry), so the sequences stay in the saved file.

**Why:** the stripping works on the raw bytes, before decoding, which keeps the fast UTF-8 search path; in UTF-16 the escape is two bytes and such logs are rare. Save to file is an exact copy by design.

**Code:** `LogFile::{text_line, text_lines, with_hide_ansi}`, `Crawler::set_hide_ansi`.

## 2026-11-11: The split is the filtered view's height

**klogg:** the splitter sizes of both views are saved by "Save splitter position" (`splitterSizes`) and with each file in the session; `+` and `-` move the splitter by 10 pixels.

**kloggr:** the same keys and menu item, in the log views (so `+` and `-` can still be typed in the search box). Only the filtered view's height is stored, in pixels (`view.filtered_height`, and `filtered_height` per file in the session); the main view takes the rest of the window.

**Why:** with the window resized between runs, a fixed bottom pane keeps the search results the size the user chose, and one number can't disagree with itself.

**Code:** `Crawler::{change_top_view_size, save_split, filtered_height}`.

## 2026-11-11: Save to file writes the lines as they are

**klogg:** Save to file and Save selected to file decode the lines and encode them again with the display encoding, ending each with a line feed (and a carriage return outside Windows). A modal progress dialog can cancel.

**kloggr:**
- The bytes of each line are copied from the file with their own line endings: no re-encoding, nothing lost, CRLF stays CRLF. The main view saves file lines, the filtered view its rows.
- The save dialog suggests `<name>-saved.<ext>` (`-filtered` from the filtered view) next to the file. The open file itself can't be chosen: it is mapped.
- The lines are written on a worker thread to a temporary file that replaces the target once complete. Progress shows in the status line; Esc (View > Stop) cancels and leaves the target as it was.

**Why:** a byte copy is faster and exact; re-encoding would turn undecodable bytes into U+FFFD.

**Code:** `LogFile::save_lines`, `LogView::{save_to_file, start_save}`.

## 2026-11-11: Text wrap shows at most a screen of each line

**klogg:** View > Text Wrap (`W`) wraps every line at the view's width; scrolling stays by whole lines and the end of the file is adjusted so the last lines fit. Frozen columns are off while wrapping.

**kloggr:** the same, with one limit: a line wraps to at most one screen of rows. The rest of a longer line is not shown while wrapping; turn wrap off to scroll through it. `W` works in the log views only, so it can still be typed in the search box.

**Why:** a multi-megabyte line would wrap to thousands of rows, all decoded and measured on each frame. Scrolling is by whole lines, so rows past one screen could never be reached anyway.

**Code:** `Viewport::wrapped`, `LogView` prepaint (`ScreenRow`, `wrap_width`).

## 2026-11-11: Keep Results tabs; Alt+8 and Alt+9; Save as Filter in the Filters menu

**klogg:** Keep Results (key `9`) makes the next search open a new tab in the bottom pane, with its own results and marks; tabs can be closed. Auto-refresh is key `8`. "Save as Filter" is in the search box's context menu.

**kloggr:**
- Keep Results works the same; switching tabs stops the running search. The last tab can't be closed.
- When the file is reloaded, replaced or another file is shown, only the current tab is kept: the others' line numbers no longer match the file.
- Auto-refresh and Keep Results are Alt+8 and Alt+9, like Alt+1…Alt+7 (see the digits entry below).
- "Save search as filter…" is in the Filters drop-down, next to the filters, and the history items are in the history drop-down: gpui-component's input has no custom context menu.

**Why:** consistency with the other search option keys, and stale results after a reload would point at the wrong lines.

**Code:** `crate::results`, `Crawler::start_search`.

## 2026-11-11: Search limits survive appended data

**klogg:** Set search start / end set the limits at the selected line; lines outside are drawn in the disabled colour. Every finished load clears the limits, also when the file only grew.

**kloggr:**
- Same menu items and drawing. A range of lines selected sets the start at its first line and the end at its last.
- The limits are cleared when the file is reloaded or replaced, not when it grows. An end that was never set follows the end of the file.
- Setting a start after the end drops the end (and an end before the start drops the start), so the range is never empty.

**Why:** with follow mode and auto-refresh, clearing the limits on every append would make them useless on a live log.

**Code:** `Crawler::change_search_limits`, `LogView::search_limits`.

## 2026-11-11: Encoding menu: remembered per file, no System entry

**klogg:** the Encoding menu has Auto, "System (locale codec)" and Qt's codecs by group. The choice holds for the tab while it is open; Options has a default encoding for new files (`defaultView.encodingMib`).

**kloggr:**
- Auto, then klogg's groups with the encodings `encoding_rs` has (`encoding::MENU`). UTF-32 and IBM850 are missing; US-ASCII and ISO-8859-1 are windows-1252, GB2312 is GBK, CP949 is EUC-KR, TIS-620 is windows-874, as in browsers.
- No "System" entry and no default-encoding option: Auto already detects legacy encodings with `chardetng`.
- The choice is saved with the file in the session and used when it is opened again.
- If the new encoding lays out lines the same way, the file is only decoded again and the marks stay; between UTF-16 and a single-byte encoding it is indexed again, which drops them. The search runs again either way.

**Why:** a file that needed a manual encoding once needs it every time. The system codec is almost always UTF-8 on Linux and macOS.

**Code:** `kloggr_core::encoding::MENU`, `LogFile::with_encoding`, `Crawler::set_encoding`, `Workspace::encoding_menu`.

## 2026-11-11: Reload keeps showing the file until it is indexed again

**klogg:** View > Reload (F5) clears the search results and the marks, empties the views and indexes the file again. Stop (Esc, toolbar only) interrupts the search and the indexing; an interrupted load closes the tab. A file replaced on disk is indexed again with its progress in the status bar.

**kloggr:**
- Reload and a replaced file go through the same full reindex. The views keep the old snapshot until the new one is ready, then the marks and results are dropped (auto-refresh runs the search again, as for a replaced file).
- The status line shows "indexing N%" during the reindex.
- Stop is also in the View menu. Stopping the indexing closes the tab, as in klogg; stopping only a search keeps the matches found so far.
- Reload is also bound to Ctrl+R (Cmd+R on macOS): `QKeySequence::Refresh` has both on X11 and macOS.

**Why:** an empty view during the reindex shows nothing useful, and keeping the old snapshot until the swap avoids a blank flash for a small file.

**Code:** `Crawler::{reindex, stop}` in `follow.rs`, `Workspace::{reload, stop}`.

## 2026-11-10: Archives: type from content, a file list, nothing temporary remembered

**klogg:** finds an archive's type from its MIME type (content and name) and asks "Extract archive to temp folder?". It decompresses gzip, bzip2 and xz/lzma to a temporary file, and extracts zip, 7z and tar, also compressed, to a temporary folder. Then it opens a file dialog on that folder to choose files. Extracted files go into recent files and the session like any other.

**kloggr:**
- The type comes from the magic bytes, then the name (`.tar.gz`, `.tgz`, `.lzma`). A `.gz` that holds a tar is extracted as an archive.
- After extracting, a list of the extracted files with check boxes replaces the file dialog. An archive with one file opens it directly.
- Progress shows in the status line. There's no cancel button; quitting stops the extraction.
- Recent files keep the archive. Extracted files are not saved in the session, and the temporary folder is removed when kloggr quits.
- Paths that would leave the folder (zip slip) are skipped.

**Why:** GPUI's file dialog can't start in a given folder. Remembering temporary files would leave broken entries after a restart.

**Code:** `kloggr_core::archive`, `Workspace::{open, extract}`, `crate::archives`.

## 2026-11-10: Scratchpad: UTC times, JSON key order

**klogg:** the scratchpad shows a Unix time in a time zone picked from a list, and "Format json" sorts the object keys (`QJsonObject` keeps them sorted). A tab of instructions ("You can add tabs by pressing +") comes first.

**kloggr:** times (Unix seconds and Windows FILETIME) are shown in UTC only, "Format json" keeps the keys in their order, and there is no instructions tab (the `+` button has a tooltip, and Ctrl+N works as in klogg). The scratchpad is its own window, as in klogg, and closes with the app.

**Why:** time zone data would need another dependency, and UTC is how logs are usually compared. Keeping the key order shows the JSON as it was logged.

**Code:** `kloggr_core::scratch`, `crate::scratchpad`.

## 2026-11-10: Search history and predefined filters

**klogg:** the search box is an editable combo box that lists the history. Predefined filters are a check-list combo box, and checking one replaces the search with the checked filters joined by `|` (or `or`). In boolean mode, pieces are quoted without escaping their quotes, and "Exclude from search" on an empty search gives `"" and not(...)`. The predefined filters dialog can import and export `.conf` files.

**kloggr:**
- The history is a drop-down button next to the search box: a recent search runs at once. It also has "Clear search history" and "Edit search history…".
- The filters are a "Filters" drop-down with check marks. It also has "Save search as filter…" (klogg has this in the search box's context menu) and "Edit predefined filters…".
- In boolean mode, quotes inside a piece are escaped (`\"`), and excluding from an empty search gives just `not("...")`.
- A filter counts as checked when it is exactly one of the alternatives of the search.
- Importing and exporting predefined filters is not done.
- History, history size and filters are saved in `searches.toml`.

**Why:** GPUI has no editable combo box. Escaping the quotes keeps the boolean search valid. Filter import and export can follow if it's asked for.

**Code:** `kloggr_core::searches`, `crate::saved_searches`, `Crawler::{history_button, filters_button, search_from_view}`.

## 2026-11-10: Options dialog: line numbers on by default, fewer options

**klogg:** the main view hides line numbers by default (`lineNumbersVisibleInMain_ = false`). The options dialog also has text wrap, language, High DPI, ANSI colour hiding, archives, https verification, the regex engine, read buffers, the search cache, logging and version checking.

**kloggr:**
- Line numbers show in both views by default, as kloggr always did. View > Line Numbers in Main View turns them off.
- Shortcuts work as in klogg: a primary and a secondary key per action, each set by pressing it in a small dialog, with duplicates shown in red and OK disabled. kloggr's "Find next" and "Find previous" are split in two actions, the F3 / Ctrl+G keys and the `n` / `N` keys of the log views, so that each fits in two keys.
- Changed shortcuts apply at once. GPUI's keymap can only grow, so a key that no longer applies is bound to `NoAction` in its context.
- Options for features kloggr doesn't have yet are left out, and come with those features. The font is any installed font, typed by name.
- Options are saved in `settings.toml` next to `session.toml`.

**Why:** the line numbers are what `[number] g` and Ctrl+L refer to. Options that do nothing would be misleading.

**Code:** `kloggr_core::options`, `crate::preferences`, `crate::shortcuts`, `crate::options_dialog`, `crate::key_capture`.

## 2026-11-10: Wide characters take two columns

**klogg:** a column is one UTF-16 code unit of the line (`QString`), drawn on a fixed-width grid. CJK characters and emoji are wider than a column in most fonts, so the text after them drifts from the grid. Selections, quick-find and highlights then cover the wrong characters, and characters outside the BMP count as two columns.

**kloggr:** a character takes its display width, from Unicode's East Asian Width (`unicode-width`): 2 columns for CJK and most emoji, 0 for combining marks and other zero-width characters (they stay with the character before), 1 otherwise. Tab stops count these columns. Each wide character is drawn alone at its column, so its glyph can't shift the rest of the line. A wide character cut by the left edge (or the frozen-columns separator) shows as blank.

**Why:** logs with CJK text or emoji stay aligned, and the mouse, selections and highlights land on the right characters. "Ambiguous" width characters (e.g. some Greek and box drawing in CJK locales) count as 1, as in most terminals.

**Code:** `kloggr_core::text::{width, window, grid_segments}`, `LogView` row pieces.

## 2026-11-10: Color label keys on Linux are also bound to the shifted symbols

**klogg:** `Ctrl+Shift+1`…`9` set color labels 1–9 and `Ctrl+Shift+0` clears them. Qt matches these by key, whatever the layout.

**kloggr:** binds `ctrl-shift-1`…`9` and `ctrl-shift-0` as klogg does. On Linux, any shortcut with Shift and a digit is also bound as the US layout's shifted symbol: `ctrl-!` `ctrl-@` … `ctrl-(` for the labels and `ctrl-)` to clear. The shortcut editor records such a key as `ctrl-shift-1`, as klogg shows it.

**Why:** GPUI's X11 and Wayland backends report Ctrl+Shift+1 as `ctrl-!`: the shifted character, without `shift`. Their keyboard mapper is a no-op, so `ctrl-shift-1` never matches a real key press (it only matches in tests). The extra bindings make the keys work on US-style layouts. On other layouts (e.g. German, where Shift+3 is `§`) the keys may not work; the log view's right-click menu sets labels on any layout. Revisit when GPUI gains a Linux keyboard mapper.

**Code:** `shortcuts::shifted_digit_alias`, `key_capture::canonical`.

## 2026-11-10: Highlighters: TOML settings, empty patterns, colour variance and layering

**klogg:** highlighter sets and color label styles are kept in `QSettings` (`HighlighterSetCollection`), exported and imported as `.conf` files. A highlighter with an empty pattern matches every line (an empty `QRegularExpression` matches anywhere), so an empty whole-line highlighter colours the whole file. "Variate colours" seeds `std::minstd_rand0` with the CRC32 of the matched text and draws a factor from `uniform_int_distribution`. Color labels are drawn over the search-match highlight.

**kloggr:**
- Sets, active sets and color label styles are saved in `highlighters.toml` next to `session.toml`, with colours as klogg's `#aarrggbb` strings. The highlighters dialog imports and exports klogg's `.conf` files (`highlight::klogg_conf`), so sets move between klogg and kloggr.
- A highlighter with an empty pattern never matches.
- "Variate colours" hashes the matched text with FNV-1a for the factor (same range, `100 ± variance`, and Qt's `darker`). The shades differ from klogg's, but each string still always gets the same colour.
- Highlighter and color label colours are opaque and drawn first. The search-match highlight (translucent gray), quick-find occurrences and the selection are drawn over them, so the search highlight tints a labelled word instead of hiding under it.

**Why:** TOML matches the rest of kloggr's settings. An empty pattern is almost always a highlighter that hasn't been filled in yet, and colouring every line would be surprising. The standard library's distribution algorithm isn't specified, so klogg's exact shades can't be reproduced portably anyway. The layering keeps the translucent search highlight (see the 2026-11-09 entry) visible everywhere.

**Code:** `kloggr_core::highlight`, `crate::highlighters` (app), `LogView::context_menu`, `colored_columns`.

## 2026-11-09: Changed files are detected by sampling, not by hashing the whole file

**klogg:** when the file changes on disk, klogg hashes the whole indexed part again by default (`fastModificationDetection_ = false`) to tell appended data from a rewrite. A faster header-and-tail hash is an option.

**kloggr:** compares the file's identity (device and inode), its size, and the first and last 64 KiB of the indexed part with the file on disk (`LogFile::check`). This always reads at most 128 KiB.

**Why:** hashing a multi-GB file on every write makes following a busy log impossible. A rewrite of the same size that leaves both ends unchanged goes unnoticed, which is the same limit as klogg's fast mode. If that becomes a problem, add a setting for a full check, as klogg has.

## 2026-11-09: Follow mode starts again from a simple scroll at the bottom

**klogg:** while you're at the bottom, follow mode starts again after you "pull" the view past the end by a set distance (`followElasticHook_`, `HookThreshold`), and the view draws the pull.

**kloggr:** any wheel scroll down while already at the bottom starts follow mode again, as does Shift+G at the bottom (also in klogg). Scrolling up, Page Up, a jump (marks, `g`, Ctrl+L, quick find) or selecting a row in the filtered view stops it.

**Why:** this is simpler, and it doesn't need the elastic animation. Revisit it if starting follow by accident turns out to be annoying.

## 2026-11-09: Auto-refresh searches the incomplete last line again

**klogg:** `updateSearch` continues from the number of lines already processed.

**kloggr:** continues from the last searched line, so a line that was still being written during the last search is searched again once it's complete. Duplicate matches are dropped. Auto-refresh is off by default, as in klogg.

**Why:** logs are often read while a line is half written. Without this, such a line would never match.

## 2026-11-09: Search matches are highlighted in the text by default

**klogg:** the main search pattern's matches can be highlighted in both views. This option ("main search highlight", `enableMainSearchHighlight_`) is **off** by default, and its colour is light gray. Excluding and boolean patterns are never highlighted.

**kloggr:** highlighting is **on**, with a translucent gray (the theme's text colour at 18 %) so it works in both light and dark themes. Like klogg, kloggr highlights nothing for excluding patterns. (Boolean patterns were not highlighted either until 2026-12-27; see that entry.) Quick-find occurrences (yellow) and the selection are drawn on top of it.

**Why:** the user asked for it as the Phase 2 follow-up. There is no options dialog yet; when Phase 3 adds settings, this becomes a setting that defaults to on, with a colour chooser for the highlight that applies while it is on (klogg: `mainSearchBackColor`).

**Code:** `Crawler::set_search_highlight`, `LogView::search_highlight`.

## 2026-11-09: Digits in a log view always type a line number; 1–7 shortcuts move to Alt+1…Alt+7

**klogg:** the bare keys `1`–`7` are crawler shortcuts:
- `1` / `2` / `3` set the filtered view's visibility (marks and matches / marks / matches).
- `4` / `5` / `6` / `7` toggle match case / regex / inverse / boolean combining.

klogg also has a digits buffer: `[number] g` jumps to a line, and `[number] j/k` moves by that many lines. The Qt shortcuts take the key before the view's `keyPressEvent` sees it, so a number that starts with 1–7 never reaches the buffer. Typing `123g` switches visibility three times and then jumps to line 1. Only numbers starting with 8 or 9 work.

**kloggr:**
- Digits typed in a log view always go to the number buffer, so `123g` jumps to line 123 and `5j` moves down 5 lines.
- The seven shortcuts are **Alt+1 … Alt+7**, in the same order.
- The visibility dropdown and the option toggles still work with the mouse, and their tooltips show the Alt keys.

**Why:** klogg's behavior makes `[number] g` unusable for most numbers. The user chose this option over matching klogg exactly or a mixed scheme.

**Code:** `crawler::key_bindings`, `LogView::on_key_down`, `kloggr_core::digits`.

## 2026-11-09: `[number] g` in the filtered view goes to a file line, not a row

**klogg:** `LogViewJumpToLineNumber` selects *row* `number - 1` of whichever view has focus. In the filtered view, that row usually holds a different file line than the one typed.

**kloggr:** the number is always a file line, as shown in the line-number gutter. In the filtered view, kloggr selects the row that shows that line, or the closest row before it. Ctrl+L uses the same rule, and klogg's `goToLine` does too (`getLineIndexNumber`).

**Why:** the filtered view shows file line numbers, so a number typed there should mean the same thing as the number shown.

**Code:** `LogView::jump_to_line_number`.

## 2026-11-10: Large selections: size limits for copying

**klogg:** copies any selection at once on the UI thread, and also puts every mouse selection into the X11 primary selection. Selecting all of a multi-GB file and copying freezes the window while the whole text is built.

**kloggr:**
- The selection's size is found from the line index, without reading the file.
- Up to 64 MiB is copied at once. Above that, kloggr asks "The selection is … Copy it to the clipboard?" and builds the text on a worker thread; the window stays usable.
- Above 1 GiB nothing is copied: a message says the selection is too large.
- The primary selection is only set for selections up to 8 MiB. Sending to the scratchpad stops at 8 MiB too, as its text editor lays out all of it.

**Why:** GPUI's clipboard takes one string, so the text can't be streamed in chunks. The clipboard and the receiving app hold the whole text in memory, often more than once.

**Code:** `Selection::{byte_len, byte_len_mapped}`, `LogView::{copy_selection, copy_in_background}`, `CopyLimits`.

## 2026-11-10: Crash reports stay local

**klogg:** Crashpad writes a minidump on a crash. At the next start klogg asks whether to send it to Sentry, and on an exception it offers to open a pre-filled GitHub issue.

**kloggr:**
- A panic hook writes a plain-text report (message, place, thread, version, OS, backtrace) to `<config dir>/crashes/new/`. It covers panics on any thread; native crashes (signals) aren't caught.
- At the next start a dialog shows the first line and where the report is, with a "Copy report" button. The report then moves to `crashes/`, which keeps the last 10.
- Nothing is sent automatically. "Report issue" copies the report and opens a new GitHub issue on github.com/onionhead0708/kloggr with the start of the report filled in (klogg's `IssueReporter` does the same for exceptions).

**Why:** there is no crash server. A text report is enough for a bug report and needs no extra dependencies.

**Code:** `kloggr_core::crash`, `crate::crash_report`.

## 2026-11-10: Linux packages from a script, no RPM yet

**klogg:** CMake's CPack builds .deb and .rpm (dependencies found with shlibdeps), and linuxdeployqt builds an AppImage that bundles Qt and other libraries.

**kloggr:**
- `scripts/package-linux.sh` builds a tarball (a `bin/` + `share/` tree to extract into `~/.local` or `/usr/local`) and a .deb with `dpkg-deb`. The .deb's dependencies come from `dpkg-shlibdeps`, plus `libvulkan1` and `libwayland-client0`, which GPUI loads at run time.
- An AppImage is built only when `appimagetool` is installed. It bundles nothing besides the binary: kloggr links only libc, libxcb and libxkbcommon, which desktops have.
- No .rpm yet.
- The icon is kloggr's own (`packaging/icon/kloggr.svg`), not klogg's. Windows use app id `kloggr`, matching `kloggr.desktop`.

**Why:** a Rust binary has few shared-library dependencies, so plain tools are enough and no extra cargo tools are needed. Using klogg's icon would make the two apps look the same.

## 2026-11-10: Renamed from rlogg to kloggr

**Before:** the project, crates, binary and config folder were called rlogg.

**Now:** kloggr (crates `kloggr-core`, `kloggr-app`, binary `kloggr`, `~/.config/kloggr`, `KLOGGR_*` variables). On first start, settings in `~/.config/rlogg` move to `~/.config/kloggr`. Older entries in this file were updated to the new name.

**Why:** github.com/jmichaelsturm/rlogg is another Rust viewer for very large text files. The new name keeps the link to klogg and avoids confusing the two.

## 2026-11-10: Version check against GitHub releases

**klogg:** when "check for new versions" is on (the default), downloads a version file from klogg's site at most once every 7 days and announces a newer version with its changes.

**kloggr:**
- Same option (on by default, Options > General) and the same 7-day interval, saved in `version_check.toml`. A failed check also waits a week.
- Asks GitHub's API for the latest release of github.com/onionhead0708/kloggr, on a worker thread with a 20 s timeout. The request carries only a `kloggr/<version>` user agent.
- A newer version shows its version, the start of the release notes and "Open download page".
- HTTPS uses rustls with the system's certificate store (`rustls-platform-verifier`), not a bundled CA list.
- Debug builds read `KLOGGR_RELEASE_URL` to try the notice against another repository.

**Why:** GitHub releases are where the packages are published, so no separate version file is needed.

**Code:** `kloggr_core::version_check`, `crate::update_check`.

## 2026-11-10: Unsigned Windows and macOS packages

**klogg:** ships an .msi and a portable .zip for Windows, and a .dmg for macOS. Its macOS app is unsigned too.

**kloggr:**
- Windows: `kloggr.exe` carries the icon and has no console window in release builds; `--help` and command-line errors attach to the console it was started from, if any (variar/klogg#299). Packages are a portable .zip and an .msi made with WiX 5 (per-machine, Start menu shortcut, upgrades in place); since 2026-12-27 also a per-user .msi (see that entry). Not code-signed.
- macOS: one universal `kloggr.app` (Apple Silicon and Intel) in a .dmg, ad-hoc signed only: no Developer ID, no notarization. The README explains how to allow it.
- The X11/Wayland primary selection only exists on Linux and FreeBSD; elsewhere selecting text no longer touches it.
- macOS doesn't yet open files from Finder (*Open With*): it would need GPUI's open-URL events and document types in `Info.plist`.
- Known Windows limitation: kloggr memory-maps the files it shows, and Windows refuses to truncate a file while another program has it mapped (error 1224, found by CI). A program that truncates or rewrites its log in place gets an error while the log is open in kloggr. Appending works. klogg reads files in blocks instead of mapping them, so it doesn't have this problem. The two truncation tests are skipped on Windows until this is fixed (by reading in blocks, or by mapping and releasing on each read).

**Why:** signing needs a paid Apple Developer account and a Windows code-signing certificate. GitHub's Windows and macOS runners build and test the code on each push, since it can't be run on those systems here.
