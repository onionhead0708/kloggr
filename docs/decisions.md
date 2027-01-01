# Decisions

Places where kloggr deliberately differs from klogg, and why. klogg stays the
spec of record (see `CLAUDE.md`). Every intentional difference is recorded
so it isn't "fixed" back later by mistake.

Each decision is a file in [`decisions/`](decisions/), named by the UTC time it was written,
so the folder lists them oldest first. Each one gives what klogg does, what kloggr does,
why, and where the code is.

To find one, search the folder, e.g. `grep -ril "wheel" docs/decisions/`. To list every
decision with its title, newest first:

```bash
for f in $(ls -r docs/decisions/*.md); do echo "$(basename "$f" .md): $(head -n1 "$f" | sed 's/^# //')"; done
```

There is no list of the decisions in this file on purpose: every PR adding a decision
inserted its line at the same place, so any two such PRs conflicted here.

## Adding a decision

1. Create `docs/decisions/yyyyMMdd-hhmmss-short-topic.md`, named with the current UTC time
   (`date -u +%Y%m%d-%H%M%S`) and a few lowercase words of the topic joined by `-`.
2. Start it with `# Topic`, then the paragraphs **klogg:**, **kloggr:**, **Why:** and
   **Code:**, as in the other entries. Several small related differences can share one file.
3. `cargo test -p kloggr-core --test decisions` checks every file's name and its
   `# Topic` line. The *Decisions* workflow runs it even for PRs that change only
   documentation. Nothing needs regenerating, so decisions never conflict.

To change a decision, edit its file; give it a new file only when the decision itself
changes, and say in the new one which entry it replaces.

---

<!-- The list below is generated from docs/decisions/: don't edit it by hand. -->

- [20270101-200000](decisions/20270101-200000-block-selection-and-ctrl-click-lines.md) Block selection and Ctrl+click lines
- [20270101-190000](decisions/20270101-190000-export-as-html-with-the-colours.md) Export as HTML with the colours
- [20261231-143304](decisions/20261231-143304-hide-matching-lines.md) Hide matching lines
- [20261231-140914](decisions/20261231-140914-whole-records.md) Whole records
- [20261231-135040](decisions/20261231-135040-watch-list.md) Watch list
- [20261231-133809](decisions/20261231-133809-search-in-all-open-files.md) Search in all open files
- [20261231-132922](decisions/20261231-132922-search-within-results.md) Search within results
- [20261231-131322](decisions/20261231-131322-export-result-and-the-search-count-in-the-status-bar.md) Export result and the search count in the status bar
- [20261231-130342](decisions/20261231-130342-new-matches-badge-title-mark-and-attention.md) New matches: a red tab dot, a status bar badge, a title mark and a request for attention
- [20261231-123404](decisions/20261231-123404-groups-of-predefined-filters.md) Groups of predefined filters
- [20261229-170616](decisions/20261229-170616-import-from-klogg-reads-highlighters-filters-and-history.md) Import from klogg reads highlighters, filters and history, not options
- [20261229-050000](decisions/20261229-050000-notes-on-lines.md) Notes on lines
- [20261229-040000](decisions/20261229-040000-showing-part-of-a-file-open-last-and-clear-before.md) Showing part of a file: Open Last and Clear Before
- [20261229-030000](decisions/20261229-030000-named-sessions-open-in-a-new-window.md) Named sessions, each opening in a new window
- [20261229-020000](decisions/20261229-020000-settings-exported-and-imported-in-one-file.md) Settings exported and imported in one file
- [20261229-010612](decisions/20261229-010612-the-session-keeps-results-tabs-and-their-searches.md) The session keeps the results tabs and their searches
- [20261229-004348](decisions/20261229-004348-open-selection-in-new-tab.md) Open selection in new tab
- [20261228-150001](decisions/20261228-150001-control-characters-drawn-as-pictures-caret-or-bar.md) Control characters drawn as pictures, in caret notation or as a bar
- [20261228-150000](decisions/20261228-150000-ansi-colours-shown-as-text-hidden-or-drawn.md) ANSI colours: shown as text, hidden, or drawn
- [20261228-140000](decisions/20261228-140000-highlighter-sets-per-file-and-color-lines.md) Highlighter sets chosen per file, and color lines
- [20261228-121456](decisions/20261228-121456-separators-while-following.md) Separators while following, and icon buttons in the search bar
- [20261228-121455](decisions/20261228-121455-each-view-tails-while-the-file-is-followed.md) Each view tails on its own while the file is followed
- [20261228-004144](decisions/20261228-004144-context-lines-around-matches.md) Context lines around matches
- [20261228-003230](decisions/20261228-003230-log-view-background-and-text-colours.md) Log view background and text colours
- [20261228-003229](decisions/20261228-003229-search-bar-in-klogg-s-order-with-kloggr-s-own-icons.md) Search bar in klogg's order, with kloggr's own icons
- [20261228-001825](decisions/20261228-001825-highlighters-copy-paste-built-in-sets-and-sets-by-file-name.md) Highlighters: copy and paste, built-in sets, sets chosen by file name
- [20261227-234941](decisions/20261227-234941-an-exclude-field-in-the-search-bar.md) An Exclude field in the search bar
- [20261227-234940](decisions/20261227-234940-boolean-searches-accept-words-without-quotes.md) Boolean searches accept words without quotes
- [20261227-173527](decisions/20261227-173527-right-click-selects-quick-find-count-highlighter.md) Right click selects, quick-find count, highlighter defaults, empty window
- [20261227-171220](decisions/20261227-171220-light-blue-match-highlight-file-name-first-in.md) Light blue match highlight, file name first in the status line
- [20261227-165012](decisions/20261227-165012-the-log-views-show-only-whole-rows.md) The log views show only whole rows
- [20261227-154917](decisions/20261227-154917-open-in-editor-runs-a-chosen-editor-capture.md) Open in Editor runs a chosen editor; capture groups per highlighter; per-user Windows installer
- [20261227-151106](decisions/20261227-151106-reload-f5-keeps-the-marks-and-searches-again.md) Reload (F5) keeps the marks and searches again
- [20261227-151105](decisions/20261227-151105-polling-every-second-by-default.md) Polling every second by default
- [20261227-151104](decisions/20261227-151104-tab-mark-selection-and-colour-label-options.md) Tab, mark, selection and colour label options; position in the status line
- [20261227-151103](decisions/20261227-151103-sha256sums-with-each-release.md) SHA256SUMS with each release
- [20261227-135431](decisions/20261227-135431-boolean-searches-highlight-their-matches.md) Boolean searches highlight their matches
- [20261227-135430](decisions/20261227-135430-pageup-and-pagedown-move-the-selected-line.md) PageUp and PageDown move the selected line
- [20261227-135429](decisions/20261227-135429-results-tabs-restore-their-search-and-results.md) Results tabs restore their search, and results scroll to their match
- [20261227-135428](decisions/20261227-135428-importing-predefined-filters-can-add-to-the-list.md) Importing predefined filters can add to the list
- [20261227-135427](decisions/20261227-135427-quick-find-can-wrap-around-the-results-can-take.md) Quick find can wrap around; the results can take the focus
- [20261227-135426](decisions/20261227-135426-clear-file-keeps-the-byte-order-mark-shortcuts.md) Clear File keeps the byte-order mark; shortcuts for closing other tabs
- [20261227-134635](decisions/20261227-134635-right-to-left-text-in-visual-order-in-a-left-to.md) Right-to-left text in visual order, in a left-to-right line
- [20261227-134634](decisions/20261227-134634-file-names-that-aren-t-valid-unicode.md) File names that aren't valid Unicode
- [20261227-134633](decisions/20261227-134633-predefined-filters-that-are-boolean-expressions.md) Predefined filters that are boolean expressions
- [20261227-122515](decisions/20261227-122515-linux-title-bar-with-the-icon-and-title-menus-on.md) Linux title bar with the icon and title, menus on their own row
- [20261113-082756](decisions/20261113-082756-translations-toml-catalogs-keyed-by-the-english.md) Translations: TOML catalogs keyed by the English text; Chinese ships as drafts
- [20261113-081244](decisions/20261113-081244-no-tray-icon.md) No tray icon
- [20261113-070351](decisions/20261113-070351-text-smoothing-instead-of-force-antialiasing.md) Text smoothing instead of "force antialiasing"
- [20261113-070050](decisions/20261113-070050-mouse-wheel-shift-and-alt-scroll-sideways.md) Mouse wheel: Shift and Alt scroll sideways, nothing scrolls by pages
- [20261111-200416](decisions/20261111-200416-no-empty-bar-above-the-tabs-on-macos.md) No empty bar above the tabs on macOS
- [20261111-141327](decisions/20261111-141327-log-file-kloggr-s-own-messages-levels-by-name.md) Log file: kloggr's own messages, levels by name, set at startup
- [20261111-111712](decisions/20261111-111712-macos-open-with-also-offers-kloggr-for.md) macOS Open With also offers kloggr for compressed logs
- [20261111-111415](decisions/20261111-111415-windows-reads-files-instead-of-keeping-them.md) Windows reads files instead of keeping them mapped
- [20261111-104949](decisions/20261111-104949-full-screen-toggles-with-f11-in-the-view-menu.md) Full Screen toggles, with F11, in the View menu
- [20261111-104516](decisions/20261111-104516-single-instance-over-loopback-tcp-with-a-token.md) Single instance over loopback TCP with a token
- [20261111-103842](decisions/20261111-103842-favorites-no-toolbar-star-temporary-files-can-t.md) Favorites: no toolbar star, temporary files can't be added
- [20261111-103340](decisions/20261111-103340-new-window-is-always-there-and-every-window-is.md) New Window is always there, and every window is reopened
- [20261111-102616](decisions/20261111-102616-open-from-url-progress-in-the-status-line-https.md) Open from URL: progress in the status line, https by default, no SSL override
- [20261111-101024](decisions/20261111-101024-help-menu-a-kloggr-user-guide-no-community-or-qt.md) Help menu: a kloggr user guide, no community or Qt entries
- [20261111-100446](decisions/20261111-100446-clear-file-lets-go-of-the-file-before-emptying.md) Clear File lets go of the file before emptying it
- [20261111-074112](decisions/20261111-074112-hidden-ansi-colour-sequences-not-in-utf-16-kept.md) Hidden ANSI colour sequences: not in UTF-16, kept by Save to file
- [20261111-073035](decisions/20261111-073035-the-split-is-the-filtered-view-s-height.md) The split is the filtered view's height
- [20261111-072658](decisions/20261111-072658-save-to-file-writes-the-lines-as-they-are.md) Save to file writes the lines as they are
- [20261111-072241](decisions/20261111-072241-text-wrap-shows-at-most-a-screen-of-each-line.md) Text wrap shows at most a screen of each line
- [20261111-071536](decisions/20261111-071536-keep-results-tabs-alt-8-and-alt-9-save-as-filter.md) Keep Results tabs; Alt+8 and Alt+9; Save as Filter in the Filters menu
- [20261111-071158](decisions/20261111-071158-search-limits-survive-appended-data.md) Search limits survive appended data
- [20261111-070916](decisions/20261111-070916-encoding-menu-remembered-per-file-no-system.md) Encoding menu: remembered per file, no System entry
- [20261111-070407](decisions/20261111-070407-reload-keeps-showing-the-file-until-it-is.md) Reload keeps showing the file until it is indexed again
- [20261110-141411](decisions/20261110-141411-unsigned-windows-and-macos-packages.md) Unsigned Windows and macOS packages
- [20261110-140132](decisions/20261110-140132-version-check-against-github-releases.md) Version check against GitHub releases
- [20261110-135011](decisions/20261110-135011-renamed-from-rlogg-to-kloggr.md) Renamed from rlogg to kloggr
- [20261110-121900](decisions/20261110-121900-linux-packages-from-a-script-no-rpm-yet.md) Linux packages from a script, no RPM yet
- [20261110-120717](decisions/20261110-120717-crash-reports-stay-local.md) Crash reports stay local
- [20261110-120151](decisions/20261110-120151-large-selections-size-limits-for-copying.md) Large selections: size limits for copying
- [20261110-115625](decisions/20261110-115625-archives-type-from-content-a-file-list-nothing.md) Archives: type from content, a file list, nothing temporary remembered
- [20261110-092309](decisions/20261110-092309-scratchpad-utc-times-json-key-order.md) Scratchpad: UTC times, JSON key order
- [20261110-090118](decisions/20261110-090118-search-history-and-predefined-filters.md) Search history and predefined filters
- [20261110-080154](decisions/20261110-080154-options-dialog-line-numbers-on-by-default-fewer.md) Options dialog: line numbers on by default, fewer options
- [20261110-072601](decisions/20261110-072601-wide-characters-take-two-columns.md) Wide characters take two columns
- [20261110-070215](decisions/20261110-070215-color-label-keys-on-linux-are-also-bound-to-the.md) Color label keys on Linux and macOS are also bound to the shifted symbols
- [20261110-065521](decisions/20261110-065521-highlighters-toml-settings-empty-patterns-colour.md) Highlighters: TOML settings, empty patterns, colour variance and layering
- [20261109-211429](decisions/20261109-211429-changed-files-are-detected-by-sampling-not-by.md) Changed files are detected by sampling, not by hashing the whole file
- [20261109-211428](decisions/20261109-211428-follow-mode-starts-again-from-a-simple-scroll-at.md) Follow mode starts again from a simple scroll at the bottom
- [20261109-211427](decisions/20261109-211427-auto-refresh-searches-the-incomplete-last-line.md) Auto-refresh searches the incomplete last line again
- [20261109-205948](decisions/20261109-205948-search-matches-are-highlighted-in-the-text-by.md) Search matches are highlighted in the text by default
- [20261109-203929](decisions/20261109-203929-digits-in-a-log-view-always-type-a-line-number-1.md) Digits in a log view always type a line number; 1–7 shortcuts move to Alt+1…Alt+7
- [20261109-203928](decisions/20261109-203928-number-g-in-the-filtered-view-goes-to-a-file.md) `[number] g` in the filtered view goes to a file line, not a row
