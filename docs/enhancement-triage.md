# Enhancement issues: effort triage and low-effort review

> **Frozen on 2026-12-27.** New triage goes on the issues: labels for the category and a
> triage comment (Category, Now, Change, Pros, Cons, klogg, Estimate, Recommendation) on
> each issue, as `.claude/skills/issue-batch/SKILL.md` describes. This file stays for the
> issues triaged before then, which earlier PRs and comments link to by section.

Date: 2026-12-27. Covers the 77 open issues labelled `enhancement` on
`onionhead0708/kloggr` (all came from the klogg open-issue review, `docs/klogg-issues.md`).

Effort scale used here:

- **low-effort**: one or two files, no new subsystem, existing patterns to copy; about half a day to a day with tests.
- **medium-effort**: several files or a new small module, a design choice or a UI piece that doesn't exist yet, or a change that can only be checked by CI (Windows/macOS); a few days.
- **high-effort**: a new subsystem, a change to a core model (selection, row mapping, the single-file view, the search engine), or an external dependency (network protocols, stores); a week or more.

## 1. Effort tags for every issue

### low-effort (23)

| # | Title | Why low |
|---|---|---|
| 82 | Checksums and signatures for release packages | One `sha256sum` step in `release.yml` (signing would be medium) |
| 75 | Shorter default polling interval | One default in `options.rs` (`poll_interval_ms: 2000`) |
| 68 | Shortcut for Close Other Tabs | One entry in the shortcut table, action exists |
| 65 | Option to hide the tabs' close buttons | One option, the `.suffix(...)` in the tab bar made conditional |
| 64 | Most-recently-used order for Ctrl+Tab | An MRU list in the workspace, used by `cycle_tab` |
| 60 | Option to clear a file without asking | One option, skips one prompt |
| 58 | Open in Editor when kloggr is the default app | An editor command option |
| 50 | Show column and selection length | Status line text from the existing selection |
| 46 | Show how long ago the file last changed | Status line text, a 1 s timer while following |
| 40 | Color labels: whole-word matching | `\b…\b` around the escaped label text, one option |
| 36 | Choose the colours of marks and the selected line | Two colour options, like the match colours |
| 35 | Colour marked lines | A background in the row painter for marked rows |
| 34 | Highlighter: capture groups or whole match | One flag per highlighter, one branch in the matcher |
| 27 | Scroll the main view to the match column | Reuse `Viewport::reveal_col` from quick find |
| 25 | Switching results tabs should restore their search | The pattern is already stored per tab |
| 23 | Import of predefined filters could merge | Append and dedupe instead of replace |
| 13 | Option to focus the results after a search | One option, one focus call |
| 12 | Quick find: wrap around at the end of the file | Restart the find from the other end |
| 7 | PageUp/PageDown should move the selection | Two action handlers in `log_view.rs` |
| 6 | Keep marks when a file is reloaded | Keep marks below the new line count in `apply_replaced`, re-run search |
| 5 | Clear File should keep the BOM | `set_len(bom)` instead of `set_len(0)` |
| 4 | Highlight search matches for boolean searches | `match_ranges` already handles boolean; drop a filter |
| 79 | Per-user Windows install | Low on paper (WiX scope), but only CI can check it — borderline medium |

### medium-effort (34)

| # | Title | Why medium |
|---|---|---|
| 81 | Flatpak, Snap and distribution packages | Manifests plus store submission and upkeep |
| 80 | Windows: Open with kloggr in Explorer | WiX registry entries, only testable by CI |
| 78 | Ship Chinese translations | No code, but ~all strings to translate and review |
| 77 | Leader-key shortcuts | GPUI supports multi-keystroke bindings; the shortcut editor and capture need it |
| 76 | Export and import all settings | Bundle format covering several TOML files |
| 69 | Open the selection in a new tab | Temp file + new tab plumbing (save-selected streaming exists) |
| 67 | Tabs on several rows | gpui-component `TabBar` scrolls only; needs a custom bar |
| 63 | Restore searches and results tabs at startup | Session format change, re-run searches on restore |
| 62 | Named sessions and file groups | Session storage and a File > Sessions menu |
| 61 | Clear the view without deleting the file | A view start offset through views, search and overview |
| 59 | Clear File with admin rights | pkexec / UAC per platform |
| 57 | Open part of a very large file | Index a byte range; offsets throughout |
| 56 | Notes on lines | Session storage, margin UI, editor popup |
| 55 | Resolve IP addresses to host names | Background DNS, tooltip/status UI |
| 52 | Select non-adjacent lines with Ctrl+click | `selection` is one range; copy/mark must handle a set |
| 51 | Column (block) selection | New selection kind, column/byte mapping with wide chars and tabs |
| 49 | Follow main and filtered views separately | Follow state split in two, both views' scrolling |
| 48 | Insert a visual separator while following | Virtual rows in the view's row mapping |
| 47 | Tooltip with the full text of a long line | Windowed long-line tooltip, hover timing |
| 45 | Show control characters | Glyph substitution keeping column mapping; FIX formatter |
| 44 | Render ANSI colour sequences | SGR parser, styled runs mapped to hidden-ANSI columns |
| 42 | Color labels on a multi-line selection | Line labels are a new kind beside text labels |
| 41 | Go to the next/previous highlighted line | A background scan like quick find, over highlighters |
| 39 | Toggle highlighter sets without the menu closing | GPUI menus close on click; needs a popover list |
| 38 | Highlighters dialog: duplicate, copy/paste, keys | Several dialog features |
| 37 | Colour scheme for the log views | Theme options, shipped schemes |
| 33 | Choose highlighter sets by file name | Per-file set resolution, dialog UI |
| 32 | Shared and built-in highlighter sets | Content to write; URL sync |
| 26 | One list of marks across results tabs | Marks moved from tab to file level |
| 21 | Edit alternatives of a search as separate items | New chip-input widget |
| 19 | Boolean searches without quotes | Parser change with ambiguity (`and`/`or` as words) and error messages |
| 18 | Separate exclude field / condition builder | New search bar UI, combine to boolean |
| 17 | Read search patterns from a file | Pattern-file filter kind, CLI flag, reload |
| 14 | Show context lines around matches | Context rows in `FilteredLines`, dimmed rendering |

### high-effort (20)

| # | Title | Why high |
|---|---|---|
| 74 | Follow a file opened from a URL | Range requests/streaming into a growing temp file, follow loop |
| 73 | Open files over SSH/SFTP or FTP | Protocol crates, auth, remote follow |
| 72 | View several files as one | Multi-file line index, timestamp merge |
| 71 | Read from a command's output or stdin | Process spawn, spooling, live follow on a pipe |
| 70 | Dockable panels | Workspace re-layout on gpui-component dock |
| 66 | Move a tab to a new window | Moving crawler state between windows |
| 54 | Show times in another time zone | Timestamp detection and rewriting at render time |
| 53 | Table mode | Columnar renderer, column config |
| 43 | Copy and export with highlight colours | HTML/RTF clipboard formats per platform |
| 31 | Log layouts | Format language, per-field colouring |
| 30 | Alerts when a highlighter matches | Highlighting new lines in the background, actions, OS notifications |
| 29 | Statistics: counts, counters, histogram | Timestamp parsing, chart UI |
| 28 | Substitute view | A rewritten-lines view that isn't backed by the file |
| 24 | Sort search results | Filtered view assumes file order (sync, marks, overview) |
| 22 | Groups of predefined filters and highlighters | Data model, dialogs, import/export |
| 20 | Search within search results | Nested results tabs, search over a line set |
| 16 | Patterns that match across lines | Engine matches per line throughout |
| 15 | Fuzzy matching | New matcher, no `regex` support |
| 11 | Search in all open files | Multi-file results view |
| 10 | Hide lines matching a pattern in the main view | Main view row mapping becomes filtered everywhere |

(Totals: 23 + 34 + 20 = 77. Issue 79 is
counted as low but flagged.)

## 2. Ten low-effort issues in detail

Picked for user value and for being contained in code I read. Each has: current code,
the change, pros, cons, the klogg difference (for `docs/decisions.md`) and a
recommendation. Estimates include tests and user-guide updates.

---

### #4 Highlight search matches for boolean searches

**Now.** `crawler.rs:888` builds the highlight only for `!pattern.exclude && !pattern.boolean`;
`results.rs` `show_results` repeats the same filter. `Matcher::match_ranges`
(`kloggr-core/src/search/matcher.rs:240`) already returns every sub-pattern's matches for
`Kind::Boolean`, *including* sub-patterns under `not`.

**Change.**
1. `boolean.rs`: add `Expr::positive_patterns() -> Vec<usize>`, the `Pattern(i)` leaves under an even number of `Not`s.
2. `Kind::Boolean` keeps that index list; `match_ranges` only runs those regexes.
3. Drop `&& !pattern.boolean` in `crawler.rs` and `results.rs`; update the doc comment at `crawler.rs:775` and the test at `crawler.rs:1990` ("no highlight for … boolean patterns").
4. Core tests: `"a" and not "b"` highlights only `a`; `not not "a"` highlights `a`.
5. `docs/decisions.md` entry, user guide sentence.

**Pros.** Three upstream klogg issues ask for it (#370, #693, #795): a frequently felt gap.
Engine work is already done; only visible lines are matched, so no performance cost.

**Cons.** Differs from klogg (needs a decisions entry). `"a" or "b"` highlights `b` even on
lines matched because of `a`, which is correct but may look noisy. Patterns under
`not(... and ...)` with mixed polarity are skipped entirely, which is simple and conservative.

**Estimate.** ~3–4 h. **Recommendation: do it.**

---

### #5 Clear File should keep the BOM

**Now.** `follow.rs:337` `Crawler::clear_file` truncates with `f.set_len(0)`. Next writes
by a program that doesn't write a BOM (most appenders) leave a UTF-16 file without one,
which detection may then read as something else.

**Change.** Before `drop(log)`, compute `let keep = log.encoding().bom_len(head)` from the
first bytes of the mapping (`Encoding::bom_len`, `encoding.rs:139`), move it into the
worker and call `set_len(keep as u64)`. Test: a UTF-16LE file with BOM is cleared to 2
bytes, reopens as UTF-16LE with 0 lines (check `LineIndex::new(lf, bom)` handles a file
that is only a BOM).

**Pros.** Tiny, correct, matches what klogg's issue asks; prevents a confusing encoding flip
after clearing.

**Cons.** If the user overrode the encoding (View > Encoding) the BOM test uses that
encoding; a BOM that doesn't match it is dropped as today, which is fine. Same Windows
mapped-file limitation as now. Very few users clear UTF-16 logs, so the benefit is narrow.

**Estimate.** ~1–2 h. **Recommendation: do it** (cheap, no downside).

---

### #7 PageUp/PageDown should move the selection

**Now.** `log_view.rs:1621` PageUp/PageDown only `viewport.scroll_lines(±page)`. The
cursor stays, so the next arrow key jumps back pages away.

**Change.** In both handlers also move `self.cursor` by the page (clamped to the row count),
set `Selection::Line(cursor)` and emit `LogViewEvent::LineSelected`, as `move_selection`
does. Optionally Shift+PageUp/Down extend the selection (as `ExtendUp/Down`). Tests in the
log view test module; decisions entry.

**Pros.** Matches editors, `less` and most viewers; fixes a real annoyance. In the
filtered view, paging then also syncs the main view, which is consistent with arrows.

**Cons.** Differs from klogg. Paging now replaces a partial-line selection the user may
have wanted to copy. In the filtered view every PageDown moves the main view too (some
may prefer browsing results without the main view jumping). Interaction with follow mode
(PageDown at the end should still turn following on via `check_follow`) needs a test.
Alternative, smaller change: keep scrolling only, but make the next arrow key start from
the visible page when the cursor is off screen.

**Estimate.** ~3 h. **Recommendation: do it** (the editor-like version; decide whether you prefer the alternative).

---

### #12 Quick find: wrap around at the end of the file

**Now.** `quick_find.rs:424`: on `FindEvent::Done(Ok(None))` it shows "Reached end of file,
no occurrence found." (or beginning).

**Change.** Option `search.quickfind_wrap` (Options > Search, default **off** like klogg,
or on — your call). When set and the find from the selection fails, start one more find
from line 0 col 0 (forward) or the last line (backward), with a flag so it doesn't loop;
on success show "Search wrapped to the beginning/end." in `qf.info`. Ideally bound the
second pass to stop at the original start (`kloggr_core::search::find` may need an end
position; without it, a wrapped pass with no match just scans the whole file once more).

**Pros.** Standard in every editor's find; asked upstream (#48).

**Cons.** On a multi-GB file with no match, a wrapped find scans twice (progress is shown,
Esc cancels). Incremental quick find while typing must not wrap on every keystroke
in a surprising way (wrap only on explicit next/previous, or also incremental — to decide).

**Estimate.** ~4–5 h (+1–2 h if `find` gets an end bound). **Recommendation: do it**, option default off.

---

### #13 Option to focus the results after a search

**Now.** `crawler.rs:745` `start_search` runs the search; focus stays in the search box.

**Change.** Option `search.focus_results` (default off). After `self.run(...)` in
`start_search`, focus the filtered view (`window.focus(&self.filtered.focus_handle(cx))`).
Because results arrive asynchronously, the filtered view should put its cursor on the first
row when it gets its first rows with focus and no selection, so ↓ starts at result 1.

**Pros.** Keyboard-only workflow: type, Enter, arrows through results. Trivial and opt-in.

**Cons.** With it on, refining the search needs Ctrl+F or a click back; typing in the
filtered view triggers view shortcuts (e.g. `w`, `m`) instead of editing the pattern,
which can surprise. Low demand (marked "Minor" upstream).

**Estimate.** ~2–3 h. **Recommendation: do it** (opt-in), lower priority.

---

### #23 Import of predefined filters could merge

**Now.** `saved_searches.rs:253` `import_file` replaces the dialog's rows with
`import_klogg_filters` output; OK keeps them, Cancel discards. The user guide documents
replace (klogg does the same).

**Change.** After a successful parse, ask with `window.prompt`: **Add to the list** /
**Replace the list** / Cancel. Merge appends filters whose (pattern, regex flag) aren't
already present, keeping the existing order; status line "Imported N filter(s), M already
present". Update the test at `saved_searches.rs:459` and the user guide.

**Pros.** Prevents losing your own filters when importing a colleague's file; tiny change;
the dialog's Cancel already protects against mistakes, so the risk is low.

**Cons.** One more prompt on every import. Dedupe rule is a choice: same pattern with a
different name counts as a duplicate (proposed) — someone may expect both kept.

**Estimate.** ~2 h. **Recommendation: do it.**

---

### #25 Switching results tabs should restore their search

**Now.** `results.rs:109` `show_results` swaps `last_pattern`, `searched`, `info`, filter and
highlight per tab, but leaves the search box text and the option toggles as they were.

**Change.** After restoring `self.last_pattern`, if it is `Some(p)`: set the input to
`p.text` (`input.set_value`, needs `window`, so `show_results` gains a `&mut Window`
parameter — its callers are UI handlers that have one) and set the toggles from
`p.case_sensitive`, `p.exclude`, `p.boolean`, `!p.plain_text`, without adding to history
or re-running. Test: two kept tabs with different patterns, switching shows each one's.

**Pros.** Two upstream requests (#746, #781); makes Keep Results usable for comparing
searches — today you can't tell which pattern a tab came from except by its title.

**Cons.** Text typed but not yet searched is lost when switching tabs. The toggles
changing per tab may surprise someone who set Match case before switching. Slight
difference from klogg (decisions entry).

**Estimate.** ~3 h. **Recommendation: do it.**

---

### #27 Scroll the main view to the match column

**Now.** `results.rs:50`: selecting a result calls `main.show_line(line)`, which reveals the
row only (`log_view.rs:706`). Quick find already reveals columns in `show_found`
(`log_view.rs:1005`, `viewport.reveal_col`).

**Change.** Add `LogView::show_line_match(line)`: after `show_line`, if `search_highlight`
is set and text wrap is off, run `matcher.match_ranges` on the line's text (windowed for
very long lines, e.g. the first few MB), map the first range's byte start/end to display
columns with the same mapping the highlighter painter uses (tabs, wide chars, hidden
ANSI), then `reveal_col(end)` and `reveal_col(start)`. Use it from `results.rs`.

**Pros.** Wide logs (JSON, long stack lines) are the main case where results are hard to
read; this makes clicking a result show the hit. Reuses existing pieces.

**Cons.** Moving through results with arrows can jump the main view sideways from line to
line, which some find jarring (an option could turn it off). Does nothing for boolean or
exclude searches until #4 is done (exclude never has a match). One extra regex pass per
selected line — negligible except on huge single lines, hence the window.

**Estimate.** ~4 h. **Recommendation: do it**, after #4.

---

### #60 Option to clear a file without asking

**Now.** `workspace.rs:1556` always shows "Clear file …? Its content will be removed from
disk. This can't be undone."

**Change.** Option `file.clear_without_confirmation` (default off) next to the existing
`extract_without_confirmation`, a checkbox in Options > File, and skip the prompt when set.

**Pros.** Saves a click for people who clear logs repeatedly while testing; trivial.

**Cons.** The default shortcut is Ctrl+X (`workspace.rs:250`, klogg's `QKeySequence::Cut`):
with the option on, a reflexive "cut" deletes a log from disk with no undo. That's the
exact failure the prompt exists for. A safer variant is #61 (clear the *view*), which
covers most of the same need without touching the file.

**Estimate.** ~1–2 h. **Recommendation: hold**, or do it only if the prompt-free path
ignores the Ctrl+X default (shortcut still asks, menu doesn't) — consider #61 instead.

---

### #68 Shortcut for Close Other Tabs

**Now.** `CloseOtherTabs { index }` exists and is in the tab context menu
(`workspace.rs:1812`), but isn't in the shortcut table, so it can't be bound.

**Change.** A parameterless action (e.g. `CloseOtherTabsActive`) handled with
`close_tabs(|i| i != this.active, …)`, and a `Shortcut::new("mainwindow.close_other_tabs",
msg!("Close other tabs"), None, &[], …)` entry with no default key. Optionally the same for
Close to the left/right/all, and a File menu item. Regenerate the translation template.

**Pros.** Trivial; makes Options > Shortcuts complete for tab management.

**Cons.** Introduces shortcut IDs klogg doesn't have (fine: only ids, no default keys;
note in decisions). Very small benefit.

**Estimate.** ~1 h (2 h with the sibling actions). **Recommendation: do it**, bundled with the siblings.

---

## 3. Summary of recommendations

| # | Issue | Estimate | Recommendation |
|---|---|---|---|
| 4 | Boolean search highlighting | 3–4 h | Do (decisions entry) |
| 27 | Scroll to match column | 4 h | Do, after #4 |
| 25 | Results tabs restore their search | 3 h | Do |
| 7 | PageUp/PageDown move the selection | 3 h | Do (pick variant) |
| 12 | Quick find wrap | 4–7 h | Do, option default off |
| 23 | Merge on filter import | 2 h | Do |
| 5 | Keep BOM on clear | 1–2 h | Do |
| 68 | Close others shortcut | 1–2 h | Do, with sibling actions |
| 13 | Focus results after search | 2–3 h | Do, low priority |
| 60 | Clear without asking | 1–2 h | Hold; prefer #61 |

Other low-effort issues not analysed here and worth a quick look next: #75 (polling
default, one line), #82 (SHA256SUMS in the release workflow), #6 (keep marks on reload),
#35/#36 (mark colours), #50/#46 (status line info), #40 (whole-word labels).

Decisions needed from you, per issue: do / don't, and where marked, the default of the
new option (#12, #13) and the variant (#7, #60).

## 4. Outcome (2026-12-27)

Done as recommended, each with tests, a user-guide update and a `docs/decisions.md` entry:

| # | Issue | What was done |
|---|---|---|
| 4 | Boolean search highlighting | Sub-patterns highlighted except under an odd number of `not`/`nand`/`nor` (`Expr::positive_patterns`) |
| 27 | Scroll to match column | `LogView::show_line_match`, used when a result is selected; not with text wrap or on lines over 256 KiB |
| 25 | Results tabs restore their search | Pattern text and case/regex/inverse/boolean toggles restored by `show_results` |
| 7 | PageUp/PageDown move the selection | Editor-like variant: the selected line moves by a page with the scroll; scroll only without a selection |
| 12 | Quick find wrap | Options > General > Quick find > **Wrap around**, off by default; one second pass from the other end |
| 23 | Merge on filter import | Import asks **Add to the list** / **Replace the list** when the list isn't empty; dedupe by pattern + regex flag |
| 5 | Keep BOM on clear | Truncates to the BOM length of the file's encoding |
| 68 | Close others shortcut | `CloseOthers`, `CloseLeft`, `CloseRight` with shortcut entries (no default keys); File > Close Others |
| 13 | Focus results after search | Options > General > **Focus the results after a search**, off by default |

Not done:

| # | Issue | Outcome |
|---|---|---|
| 60 | Clear without asking | On hold: commented on the issue and closed it as not planned (Ctrl+X risk; #61 preferred) |

## 5. Second batch of low-effort issues

Date: 2026-12-27. The ten suggested after the first batch: #82, #75, #65, #64,
#50, #46, #40, #36, #35 and #6. None turned out bigger than expected, so
#58, #34 and #79 were not swapped in. Same format as section 2; estimates
include tests and docs.

---

### #82 Checksums and signatures for release packages

**Now.** `release.yml`'s `publish` job downloads the three platforms' artifacts into
`packages/` and runs `gh release create … packages/*`. No checksum or signature file.

**Change.** A "Checksums" step in `packages/`: `sha256sum -- * > SHA256SUMS`, uploaded
with the packages. README: how to check (`sha256sum -c SHA256SUMS --ignore-missing`,
`shasum -a 256 -c`, `Get-FileHash`). Signing (GPG or minisign) not done: it needs a
private key as a repository secret and a published public key.

**Pros.** One step; lets users detect a corrupted or swapped download. Upstream asked for
it (klogg #590).

**Cons.** A checksum file on the same release page doesn't protect against a compromised
release, only a signature would. Only testable on the next tag (the command was checked
locally on dummy files).

**klogg.** No checksums (decisions entry). **Estimate.** ~0.5 h. **Recommendation: do it**
(checksums now; signing left until a key is set up).

---

### #75 Shorter default polling interval

**Now.** `options::File::poll_interval_ms` defaults to 2000 (klogg's
`pollingIntervalMs`); the fallback poller in `watch.rs` also uses 2 s. Polling is on by
default only on Windows.

**Change.** `DEFAULT_POLL_INTERVAL_MS = 1000`, used by both. Saved settings keep their value.

**Pros.** New lines on shares appear twice as fast. A check is a `stat` per file (and reading
the appended part, which happens anyway), negligible at 1 Hz.

**Cons.** Twice the `stat` calls on slow network shares with many open files; still far
below anything noticeable. Users who set 2000 explicitly aren't affected, but neither are
those who kept a saved default (only new settings files get 1000 — acceptable).

**klogg.** Differs (decisions entry). **Estimate.** ~0.5 h. **Recommendation: do it.**

---

### #65 Option to hide the tabs' close buttons

**Now.** `Workspace::render_tabs` always adds a `.suffix(Button "×")` to each tab;
middle-click and Ctrl+W also close.

**Change.** `view.tab_close_buttons` (default on), a checkbox in Options > View, and the
suffix only `when` it is on.

**Pros.** Trivial; prevents closing a file (and its search) by a stray click.

**Cons.** One more option; closing then needs Ctrl+W, middle-click or the context menu,
which the user guide says.

**klogg.** Differs only when turned off (decisions entry). **Estimate.** ~1 h.
**Recommendation: do it.**

---

### #64 Most-recently-used order for Ctrl+Tab

**Now.** `cycle_tab` moves to `active ± 1`.

**Change.** `general.tabs_mru` (default off, Options > View). The workspace keeps the tabs'
crawler ids in use order (`activate` moves the shown one to the front). With the option,
Ctrl+Tab walks that list; while the modifiers stay held (`on_modifiers_changed` on the
workspace), each Tab goes one further back and the order is frozen; on release, the tab
reached becomes the most recent. Ctrl+Shift+Tab walks forward. Closed tabs drop out.

**Pros.** The editor/browser behaviour many expect: Ctrl+Tab toggles between the last two
files.

**Cons.** Depends on modifier-release events; on X11 without a window manager (e.g. Xvfb)
they only arrive once the window has X focus — fine on real desktops, checked with
`xdotool windowfocus`. Without the release, each Ctrl+Tab would keep walking further back,
which is still usable. No visual switcher list (editors show one); could be added later.

**klogg.** Option, off by default (decisions entry). **Estimate.** ~3 h.
**Recommendation: do it.**

---

### #50 Show column and selection length

**Now.** The status line is one string from `status_of` (path, size, date, lines,
encoding). The selection lives in each `LogView` (`Selection::{Line, Range, Portion}`).

**Change.** `LogView::position_status`: "Line 12, column 5" after a click (the clicked
column is kept; a keyboard move has none), "Line 12, column 5, 8 selected" for a portion
(characters, counted on lines under 256 KiB, else columns), "20 lines selected" for whole
lines. The crawler asks the view that last had the focus; the workspace shows it at the
right of the status line.

**Pros.** Asked upstream (#260); helps with fixed-width formats. Cheap: computed at render
from the selection only.

**Cons.** Columns are display columns (tabs expanded, wide characters two), as everywhere
in kloggr, which may differ from an editor's byte or character column; the count is in
characters. Lines in the filtered view are file line numbers.

**klogg.** New information only (decisions entry). **Estimate.** ~2–3 h.
**Recommendation: do it.**

---

### #46 Show how long ago the file last changed

**Now.** The status line shows the snapshot's modification date (`LogFile::modified`),
updated on each reload.

**Change.** "changed 12 s ago" / "3 min ago" / "2 h ago" (none from a day on) at the right
of the status line, from the current tab's snapshot. A 1 s timer in the workspace redraws
only when the text changes (each second during the first minute, then once a minute).

**Pros.** Tells at a glance whether a followed log is still being written (upstream #34).

**Cons.** The time is the snapshot's: a file whose change isn't noticed (no notifications,
no polling) looks older than it is — which is also what the date shows. Redraws once a
second for a minute after each change.

**klogg.** New information (decisions entry). **Estimate.** ~2 h. **Recommendation: do it.**

---

### #40 Color labels: whole-word matching

**Now.** `ColorLabels::compile` makes a `Highlighter::plain_match` (escaped, case
sensitive) per labelled string.

**Change.** `ColorLabelStyle::whole_words` (per label, default off, a "Whole words" column
in the highlighters dialog's Color labels tab, saved in `highlighters.toml`).
`Highlighter::whole_word_match` adds `\b` only on ends that are word characters, so
`[ERR]` or `id=` still match next to letters.

**Pros.** Labelling `id` no longer lights up `width` and `valid`; upstream #720.

**Cons.** Per label rather than per labelled string (a string doesn't remember how it was
labelled); klogg's `.conf` can't carry the flag (import leaves it off, export drops it).

**klogg.** Option, off by default (decisions entry). **Estimate.** ~2 h.
**Recommendation: do it.**

---

### #36 Choose the colours of marks and the selected line

**Now.** `LogView::paint` uses `theme.blue` for mark bullets and overview ticks and
`theme.selection` (half opacity unfocused) for the selection.

**Change.** `view.mark_color` and `view.selection_color` (`None`: the theme's), colour
pickers with Default buttons in Options > View, read through `Preferences::mark_color` and
`Preferences::selection`, like the match and quick-find colours.

**Pros.** Upstream #692, #704; a stronger selection helps on bright screens.

**Cons.** Fixed colours don't follow light/dark switching (same as the other colour
options; Default goes back to the theme's).

**klogg.** Options, theme colours by default (decisions entry). **Estimate.** ~1.5 h.
**Recommendation: do it**, together with #35.

---

### #35 Colour marked lines

**Now.** Marked lines only get the bullet (and an overview tick).

**Change.** `view.mark_lines` (default off): rows of marked lines get the mark colour at
15 % behind the text, painted after whole-line highlighter backgrounds so both show, and
under matches and the selection.

**Pros.** Marked lines stand out while scrolling (upstream #387, #708). Uses the mark colour
from #36, so one setting.

**Cons.** Translucent tint can look like a pale selection with the default blue (hence
15 %, and the mark colour can be changed).

**klogg.** Option, off by default (decisions entry). **Estimate.** ~1 h.
**Recommendation: do it.**

---

### #6 Keep marks when a file is reloaded

**Now.** View > Reload (F5) calls `Crawler::reindex`; when done, `apply_replaced` replaces
the `FilteredLines` (marks and matches gone) and re-runs the search only with auto-refresh.
A file replaced on disk goes the same way.

**Change.** F5 goes through `reload_file`, which marks the reindex `keep`. Then the marks
below the new line count are put back and the last search runs again even without
auto-refresh. A replaced, truncated or rotated file still drops both (its lines are other
lines). A replace arriving during an F5 reindex makes it a plain reindex.

**Pros.** F5 is mostly pressed on the same file; losing marks there is the surprise (glogg
kept them, upstream #179).

**Cons.** If the file was rewritten with different content between the last check and F5,
kept marks point at other text. A search on a huge file runs again on each F5 (it did with
auto-refresh already).

**klogg.** Differs (decisions entry). **Estimate.** ~2 h. **Recommendation: do it.**

---

### Outcome (2026-12-27)

Done as recommended, each with tests, a user-guide update, a `docs/decisions.md` entry and
the new strings in the translation template:

| # | Issue | What was done |
|---|---|---|
| 82 | Release checksums | `SHA256SUMS` added by the release workflow; how to check it in the README; no signatures yet |
| 75 | Polling interval | Default 1000 ms (`DEFAULT_POLL_INTERVAL_MS`), also for the fallback poller |
| 65 | Hide tab close buttons | Options > View > **Close buttons on the tabs** (on by default) |
| 64 | MRU Ctrl+Tab | Options > View > **Ctrl+Tab: most recently used first** (off); holding Ctrl goes further back |
| 50 | Column and selection length | Right of the status line: line, clicked column, characters or lines selected |
| 46 | Age of the last change | "changed N s/min/h ago" next to it, for up to a day |
| 40 | Whole-word color labels | Per label **Whole words** in the highlighters dialog |
| 36 | Mark and selection colours | Options > View > **Mark colour**, **Selection colour** |
| 35 | Colour marked lines | Options > View > **Colour the background of marked lines** (off) |
| 6 | Keep marks on reload | F5 keeps marks inside the file and searches again; replaced files still drop them |

None held or rejected. Low-effort issues still open: #58, #34, #79.

## 6. Third batch of low-effort issues

Date: 2026-12-27. The last three open low-effort issues, left out of the second batch
(section 5): #58, #34 and #79. Same format as sections 2 and 5; estimates
include tests and docs.

---

### #58 Open in Editor when kloggr is the default app

**Now.** `Workspace`'s `OpenInEditor` handler (`workspace.rs`, "klogg:
`openFileInDefaultApplication`") calls `cx.open_with_system(&tab.path)`. When `.log` files
are associated with kloggr, the system starts kloggr, the single-instance client hands the
path to the running window (`instance::send_to_running` → `receive_files` →
`workspace::open_from_another_launch`), and as the file is already open its tab is just
shown: nothing visible happens. No option names an editor (`options::General` has none).

**Change.**
1. `options::File::editor: Option<String>`, a command line, empty = the system's
   default application as now. `{file}` is replaced by the path and `{line}` by the
   selected line's number (1-based, the main view's selection, else 1); without `{file}`
   the path is appended. Examples in the user guide: `code -g {file}:{line}`,
   `notepad++ -n{line} {file}`, `gnome-text-editor`, `open -a TextEdit` (macOS).
2. A small splitter in `kloggr-core` (quotes `"…"`/`'…'`, no backslash escapes so Windows
   paths work) with unit tests: quoting, placeholders, appended path, empty command.
3. The handler spawns it with `std::process::Command` (detached, stdin/stdout null); a
   failure to start shows a notification with the error.
4. Options > File: an "External editor" input with the placeholders in a hint.
5. Without an editor set: if the running window receives, within 5 s of
   `open_with_system`, a request for exactly that path (in `open_from_another_launch`, and
   the macOS open-URL path), show a notification "kloggr is the default application for
   this file. Choose an editor in Options > File." Portable, needs no association query
   (`xdg-mime`, `AssocQueryString`, Launch Services).

**Pros.** Fixes the "nothing happens" case for anyone who made kloggr the default for logs,
which the Windows MSI and the `.desktop` file invite. The editor option is also useful on
its own (jump to the line in a real editor). Small, contained code; the splitter is
headless-testable.

**Cons.** One more option, and a command-line syntax to document. The loop-back detection
relies on single instance: a second launch that starts its own window (no running server)
isn't caught, and the file then opens in a new window, which at least is visible. `{line}`
semantics differ per editor (left to the user). Spawning the process is only checked on
Linux here; Windows and macOS rely on CI building it.

**klogg.** Only the default application (variar/klogg#116 open). Decisions entry: editor
command and loop-back notice. **Estimate.** ~3–4 h. **Recommendation: do it.**

---

### #34 Highlighters: capture groups or the whole match

**Now.** `CompiledHighlighter::matches` (`kloggr-core/src/highlight/mod.rs`): with
`match_only` and `re.captures_len() > 1`, only each capture group is coloured; otherwise
the whole match (klogg `Highlighter::matchLine`). The highlighters dialog
(`highlighters_dialog.rs`) has Ignore case, Regular expression, Highlight only match and
Variate colors checkboxes. The workaround today is non-capturing groups `(?:…)`, which few
users know.

**Change.**
1. `Highlighter::capture_groups: bool`, default **true** (klogg's behaviour, so existing
   `highlighters.toml` files and klogg `.conf` imports are unchanged); `matches` takes the
   group branch only when it is set.
2. Dialog: a "Capture groups only" checkbox on the Variate colors row, enabled only with
   Highlight only match and Regular expression.
3. `klogg_conf`: import reads an optional `capture_groups` key (absent → true), export
   writes it; klogg ignores unknown keys, so exported files still load there.
4. Tests: a pattern with a group colours the group or the whole match depending on the
   flag; default and serde round-trip; `.conf` round-trip. User guide paragraph at the
   existing capture-group sentence.

**Pros.** A one-branch change; makes patterns written for search (often with groups)
usable as highlighters without rewriting them. No performance cost (`find_iter` is cheaper
than `captures_iter`).

**Cons.** One more checkbox in an already dense editor row. With Variate colors, the colour
is derived from the whole match instead of each group's text, so it can change when the
flag is flipped (expected, but worth a guide sentence).

**klogg.** Same default; the option is new (variar/klogg#373 open). Decisions entry.
**Estimate.** ~1.5–2 h. **Recommendation: do it.**

---

### #79 Per-user Windows install

**Now.** `packaging/windows/kloggr.wxs` is a per-machine package (`Scope="perMachine"`,
`ProgramFiles64Folder\kloggr`, an advertised Start menu shortcut, `MajorUpgrade` by a fixed
UpgradeCode), so installing needs administrator rights. `scripts/package-windows.sh`
builds it with WiX 5 next to the portable `.zip`, which already runs without admin rights
but has no Start menu entry or uninstaller. `release.yml`'s `windows` job builds both (on
tags, or by hand with *Run workflow*); `ci.yml` builds and tests on Windows but doesn't
package.

**Change.** A second installer from the same source rather than changing the existing one:
1. A second source, `kloggr-user.wxs` (so the per-machine one stays untouched):
   `Scope="perUser"`,
   install to `LocalAppDataFolder\Programs\kloggr`, a separate UpgradeCode (per-user and
   per-machine products can't upgrade each other anyway), each component with an `HKCU`
   registry value as key path and a `RemoveFolder` (required by ICE38/ICE64 for
   per-user profile folders), a non-advertised Start menu shortcut.
2. `package-windows.sh` builds `kloggr-<version>-x64.msi` (per machine, unchanged) and
   `kloggr-<version>-x64-user.msi`.
3. `release.yml` `windows` job: a smoke test that installs the per-user MSI with
   `msiexec /i … /qn`, checks `%LOCALAPPDATA%\Programs\kloggr\kloggr.exe` exists and
   `--version` runs, then uninstalls. Checked by starting the Release workflow by hand on
   the branch (its artifacts aren't published without a tag).
4. README installation section and `docs/decisions.md` entry (amend the packaging entry).

**Pros.** Users on locked-down machines get a Start menu entry and an uninstaller without
admin rights; asked upstream (variar/klogg#142). Existing per-machine installs and their
upgrades are untouched.

**Cons.** Only checkable by Windows CI, never run here; the runner is an administrator,
so the "no admin" part isn't really exercised (only that it installs into the profile and
writes nothing machine-wide, which the per-user scope enforces). WiX ICE validation for
per-user components is fiddly and may take a few CI rounds. Two MSIs on the release page
need a clear README line; a user with both installed gets two Start menu entries.
A single dual-purpose MSI (`perUserOrMachine`) was considered and rejected: without a UI it
silently defaults to per-user, so the next release would stop upgrading existing
per-machine installs and leave two copies.

**klogg.** klogg ships only a per-machine installer (issue open). Decisions entry.
**Estimate.** ~3–4 h including CI rounds. **Recommendation: do it**, as a separate
per-user MSI, last in the batch so CI rounds don't hold up the other two.

---

### Summary

| # | Issue | Estimate | Recommendation |
|---|---|---|---|
| 58 | Open in Editor when kloggr is the default app | 3–4 h | Do: editor command option (`{file}`, `{line}`), notice on loop-back |
| 34 | Highlighters: capture groups or whole match | 1.5–2 h | Do: per-highlighter flag, default groups (klogg) |
| 79 | Per-user Windows install | 3–4 h | Do: second, per-user MSI; smoke test in the Release workflow |

### Outcome (2026-12-27)

All three done as recommended, each with tests (except #79, checked by the Release
workflow on Windows), a user-guide or README update and one grouped `docs/decisions.md`
entry:

| # | Issue | What was done |
|---|---|---|
| 58 | Open in Editor when kloggr is the default app | Options > File > **External editor** (`kloggr_core::editor`: `{file}`, `{line}`, quoting); without one, a message when the system hands the file straight back to kloggr (within 5 s) |
| 34 | Highlighters: capture groups or whole match | **Capture groups only** per highlighter, on by default; `capture_groups` in `.conf` exports |
| 79 | Per-user Windows install | `kloggr-<version>-x64-user.msi` from `packaging/windows/kloggr-user.wxs` into `%LOCALAPPDATA%\Programs\kloggr`; install/uninstall smoke test in `release.yml` |

Differences from the analysis: the editor option is on the File tab (with the other
file options) rather than General, the loop-back window is 5 s (a second launch can take
a few seconds to start), and the per-user installer is a separate `.wxs` file instead of a
`-d Scope` switch, so the per-machine package source is unchanged.

## 7. UI bugs from the review of 2026-12-27

Date: 2026-12-27. The five `UI` / `bug` / `low-effort` issues filed after the UI review
run in Xvfb (kloggr 0.4.0): #89, #90, #91, #92 and #93. Same format as section 2.

---

### #89 Tab tooltip covers the tab's context menu

**Now.** `Workspace::render_tabs` gives each tab label a path `tooltip` and a
`context_menu`. gpui-component's context menu is drawn on a full-window overlay that
doesn't occlude what is under it, so the label stays hovered: the next mouse move
shows its tooltip again, on top of the menu's first item.

**Change.** `Workspace::tab_menu` keeps the last tab menu (set by the menu's builder);
while it has the focus (`tab_menu_open`), the labels are drawn without a tooltip, which
also removes one already shown. It comes back once the menu is closed.

**Pros.** Small, local; no change in gpui-component. **Cons.** Relies on the menu having
the focus while it is open (it takes it when it opens and gives it back when it closes).

**klogg.** Qt hides a tooltip on a mouse press; no difference. **Estimate.** ~0.5 h.
**Recommendation: do it.**

---

### #90 Escape doesn't close the About dialog

**Now.** `help::about` opens an alert dialog from the Help menu's action. The menu bar
gives the focus back to where it was when its menu closes (`AppMenuBar`), which happens
after the action has run: the focus leaves the dialog for the log view, where Escape is
`mainwindow.stop`. A `gpui::test` opening About directly didn't show it.

**Change.** Open the dialog with `window.defer`, after the menu has closed, so the dialog
keeps the focus. The test gives the focus back as the menu does.

**Pros.** One line. **Cons.** Other dialogs opened from a menu could meet the same race;
they keep the focus today because they open differently or focus an input.

**klogg.** `QMessageBox` closes on Escape; no difference. **Estimate.** ~0.5 h.
**Recommendation: do it.**

---

### #91 Scratchpad and documentation windows have no title on Linux

**Now.** `scratchpad::show` and `help::show_documentation` set `TitlebarOptions.title`
only when `!OWN_TITLE_BAR`: on Linux the platform window has no name (taskbar, Alt+Tab),
only the drawn title bar shows one. The scratchpad says "kloggr - scratchpad" where the
main window uses an em dash.

**Change.** `window_base_options(title)` sets the platform title for every window,
keeping gpui-component's title bar options on Linux (X11 and Wayland take it from
there). "kloggr — scratchpad", "kloggr documentation"; the main window starts as
"kloggr" and then shows the file as before.

**Pros.** Every window is named everywhere. **Cons.** None.

**klogg.** Its windows are named; no difference. **Estimate.** ~0.25 h.
**Recommendation: do it.**

---

### #92 New fields don't get the keyboard focus

**Now.** `FiltersEditor::add` (Tools > Predefined Filters…) adds an empty row without
focusing it. `Scratchpad::add_tab` focuses the new tab's text, and the text area already
had the focus when the window opened (in a test and in the real app with the X focus on
the scratchpad window; without a window manager Xvfb leaves the X focus on the main
window, which is probably what the review saw). Closing a tab, switching tabs or showing
the window again from a log view didn't refocus the text.

**Change.** Add focuses the new row's Name field. The scratchpad focuses the current
tab's text when shown (also again), after a tab is closed and when a tab is clicked.

**Pros.** Type right away. **Cons.** None.

**klogg.** Not checked (no klogg checkout in this session); focusing what was just
added is what the other dialogs here do. **Estimate.** ~0.5 h.
**Recommendation: do it.**

---

### #93 Horizontal scrollbar covers the last row and shows when not needed

**Now.** `LogViewElement::prepaint` always reserves `SCROLLBAR` at the bottom for the
horizontal bar, even when no line is wider than the view (the thumb then fills the
track) and with text wrap. The rows already end above the bar (clipped to the text
area), and scrolling to the end shows the last line whole (`Viewport::max_top` counts
whole rows): the row cut at the bar's top edge is the fractional last row when the view
isn't a whole number of rows high, which klogg draws too.

**Change.** `needs_hscrollbar`: the bar, and the space for it, only when the widest line
(`Viewport::max_cols`, from the line index) is wider than the columns on screen, or the
view is scrolled sideways; never with text wrap. Without it the rows, the margin and the
vertical bar go down to the bottom and the bar's area is empty (nothing to click). Asked
the owner about the cut row (keep it, as klogg, or draw whole rows): whole rows. The text
area now ends at the last whole row; less than a row stays blank above the bar.

**Pros.** One more row of text in most logs. **Cons.** The index measures lines in code
units, so multi-byte UTF-8 text can show the bar a little before a line is really wider.

**klogg.** Its view uses Qt's scroll bars, shown as needed by default; it draws the cut
row (decisions entry for whole rows). **Estimate.** ~1 h. **Recommendation: do it.**

---

### Outcome (2026-12-27)

All five done, each with a test; the user guide mentions the scrollbar, Add and the
scratchpad's focus. One difference from klogg, whole rows in the log views (#93), is in
`docs/decisions.md`.

| # | Issue | What was done |
|---|---|---|
| 89 | Tab tooltip over its menu | No path tooltips on the tabs while a tab's context menu is open |
| 90 | Escape and About | About opens after the menu has closed, so it keeps the focus and Escape closes it |
| 91 | Window titles on Linux | Every window gets a platform title: "kloggr — scratchpad", "kloggr documentation" |
| 92 | Focus of new fields | Add focuses the new filter's name; the scratchpad refocuses its text when shown, on tab switch and close |
| 93 | Horizontal scrollbar | Shown only when a line is wider than the view, never with text wrap; only whole rows drawn |

None held or rejected.

---

## 8. Low-effort UI enhancements from the review of 2026-12-27

Date: 2026-12-27. The thirteen `UI` / `enhancement` / `low-effort` issues from the same
review: #94, #95, #97, #99, #100, #102, #103, #104, #108, #109, #110, #111 and #112.
Same format as section 2. The owner chose icons for #94 and the file name first for #100.

---

### #94 Clearer search option toggles

**Now.** The search bar's toggles are text (`Aa`, `.*`, `!`, `&|`, `⟳`, `Keep`) and
gpui-component's checked style is a faint accent background.

**Change.** `icons::option_toggle`: a small icon toggle with its tooltip, and when on a
blue border and a blue background at 18 % with blue text. Icons: CaseSensitive, Regex,
Ban (inverse), Ampersands (boolean), RefreshCw (auto-refresh), Pin (keep results);
Follow gets ArrowDownToLine before its label. Quick find's two toggles use it too.
gpui-component embeds only its own icons, so `icons::AppAssets` adds the missing
Lucide ones from `gpui-kit-assets`.

**Pros.** The state reads at a glance, in light and dark. **Cons.** Icons still need the
tooltip the first time.

**klogg.** Icon tool buttons too; no difference. **Estimate.** ~1 h. **Recommendation: do it.**

---

### #95 Consistent search bar buttons and spacing

**Now.** The history drop-down is a ghost button beside the outlined Filters button;
Follow touches the right edge.

**Change.** The history button is outlined; the bar has more padding on the right.

**Pros/Cons.** Trivial. **klogg.** No equivalent. **Estimate.** ~0.1 h. **Recommendation: do it.**

---

### #97 Stronger highlight of the search pattern's matches

**Now.** The text colour at 18 %: light gray on white, dark gray on black.

**Change.** The style's cyan at 35 % (`Preferences::search_highlight`), next to quick
find's yellow at 45 %. Checked in light and dark.

**Pros.** Clearly visible, distinct from quick find. **Cons.** A colour, where gray
didn't compete with highlighters; the translucent fill still lets them show.

**klogg.** Light gray: decisions entry. **Estimate.** ~0.25 h. **Recommendation: do it.**

---

### #99 Make the active tab stand out

**Now.** Only a slightly lighter background.

**Change.** The active tab's label is semibold with a 2 px blue underline (the Tab
component overrides borders on the tab itself, so the label carries it).

**Pros/Cons.** Clear, no layout shift (inactive labels have a transparent underline).
**klogg.** Qt's native tabs; no difference. **Estimate.** ~0.25 h. **Recommendation: do it.**

---

### #100 Status line: file name first, full path in a tooltip

**Now.** The status line starts with the full path.

**Change.** It starts with the file name (also while indexing); hovering over it shows the
full path (`Workspace::status_path`, none for errors, downloads and extraction).

**Pros.** Size, lines and encoding stay visible. **Cons.** Two files with the same name
differ only in the tooltip (and the tab tooltip, window title).

**klogg.** Full path: decisions entry. **Estimate.** ~0.5 h. **Recommendation: do it.**

---

### #102 Consistent dimming behind dialogs

**Now.** Every dialog draws gpui-component's overlay, but the theme's overlay colour is
nearly transparent; only About (an alert) looked dimmed.

**Change.** `Preferences::apply_style` sets the theme's overlay to black at 30 % (light)
or 50 % (dark), so every modal dialog dims the same.

**Pros.** One place. **Cons.** None. **klogg.** Qt dialogs don't dim; small difference
(decisions entry). **Estimate.** ~0.25 h. **Recommendation: do it.**

---

### #103 Options: disable settings that depend on another

**Now.** The log levels, "Extract archives without confirmation" and the polling
interval stay editable when the setting they depend on is off.

**Change.** `options_dialog::off` says which are off; they are drawn disabled (the
interval's label muted too). Their values are kept.

**Pros/Cons.** Clear, nothing lost. **klogg.** Not checked (no klogg checkout in this
session); a usability fix either way. **Estimate.** ~0.5 h. **Recommendation: do it.**

---

### #104 Options: "Default" colour swatches look like checkboxes

**Now.** An unset colour shows an empty swatch.

**Change.** The swatch shows the colour in use (`DefaultColors`: the match, quick-find,
mark and selection defaults, as the log views compute them); the Default button resets
to it and is disabled while the colour is already the default.

**Pros/Cons.** The square always shows the real colour. **klogg.** Its colour buttons
always hold a colour; no difference. **Estimate.** ~0.5 h. **Recommendation: do it.**

---

### #108 Highlighters and filters: list buttons and empty states

**Now.** Faint text buttons in the highlighters dialog; coloured arrows, a `–` for
removal and headers outside the list in Predefined filters; blank boxes when empty.

**Change.** Small outlined icon buttons (Plus, Trash, ArrowUp, ArrowDown) with tooltips
in both dialogs; the filter arrows are disabled on the first and last row; the
Name/Pattern headers are inside the bordered list; an empty list says what to click.

**Pros/Cons.** Consistent with the rest of the app. **klogg.** Qt icon buttons; no
difference. **Estimate.** ~0.75 h. **Recommendation: do it.**

---

### #109 Color labels: sample column

**Now.** Separate foreground and background swatches only.

**Change.** A Sample column with the label's name in its colours (the normal text colour
when it has no foreground, as label 9 by klogg's default), bordered.

**Pros/Cons.** Label 9's "white" swatch turns out to be an unset foreground, which the
sample makes clear. **klogg.** No sample; small addition. **Estimate.** ~0.5 h.
**Recommendation: do it.**

---

### #110 Switch to file: show the file name first

**Now.** Full paths.

**Change.** Each row shows the tab's name in semibold, then its folder muted and cut
with an ellipsis; the filter matches the name or the path (`switcher::Entry`). The
favorites list uses the same rows.

**Pros/Cons.** Easy to scan; renamed tabs show their name. **klogg.** A list of paths;
small difference, not recorded (layout only). **Estimate.** ~0.5 h.
**Recommendation: do it.**

---

### #111 Open from URL: example and disabled Open

**Now.** An empty input with no placeholder, and Open enabled while it is empty (the
clipboard's URL was already prefilled).

**Change.** The placeholder `https://example.com/app.log`; Open (and Enter) only accept
text that `download::parse_url` accepts (`Prompt::accept`).

**Pros/Cons.** No error after a typo'd Open. **klogg.** Same dialog; no difference.
**Estimate.** ~0.5 h. **Recommendation: do it.**

---

### #112 Scratchpad: button style and labels

**Now.** Ghost buttons with mixed capitalisation, `->` arrows, editable-looking computed
fields, no placeholder.

**Change.** Outlined buttons "From Base64", "To Base64", "From Hex", "To Hex",
"Decode URL", "Format JSON", "Format XML"; "Dec → Hex", "Hex → Dec"; the computed fields
on a muted background; a placeholder saying how to fill the text.

**Pros/Cons.** Trivial. **klogg.** Same tools; no difference. **Estimate.** ~0.25 h.
**Recommendation: do it.**

---

### Outcome (2026-12-27)

All thirteen done, with tests where they can see the change (labels, empty hints,
samples, default colours, disabled settings, the URL prompt, the switcher filter, the
style defaults, the bundled icons) and checked in Xvfb. The user guide is updated; the
match colour, the file name first and the dimming are in `docs/decisions.md`.

| # | Issue | What was done |
|---|---|---|
| 94 | Search option toggles | Icon toggles with a blue frame and background when on; Follow has an icon |
| 95 | Search bar buttons | History button outlined like Filters; padding after Follow |
| 97 | Match highlight | Light blue (cyan at 35 %) by default |
| 99 | Active tab | Semibold label with a blue underline |
| 100 | Status line | File name first, full path in a tooltip |
| 102 | Dialog dimming | Every dialog dims the window (30 % light, 50 % dark) |
| 103 | Dependent options | Log levels, extract without asking and the interval greyed out while off |
| 104 | Default colours | Swatches show the colour in use; Default resets, disabled when already default |
| 108 | List buttons | Icon buttons with tooltips, arrows disabled at the ends, headers in the list, empty hints |
| 109 | Label sample | Sample column in the label's colours |
| 110 | Switch to file | Name in bold, folder muted; filter on both |
| 111 | Open from URL | Placeholder; Open disabled until the text is a URL |
| 112 | Scratchpad | Outlined buttons, consistent labels, read-only look, placeholder |

None held or rejected.

---

## 9. Medium-effort UI enhancements from the review of 2026-12-27

Date: 2026-12-27. The seven `UI` / `enhancement` / `medium-effort` issues from the same
review: #96, #98, #101, #105, #106, #107 and #113. Same format as section 2. The owner
decided #98 (select on a right click outside the selection) and #96 (a count with a
limit, 10000 by default); for #101, #105 and #113 the owner took the recommendation.

---

### #96 Match position and "not found" in quick find

**Now.** `quick_find.rs` runs `find::find` on a worker for the next or previous
occurrence only; the bar shows messages ("Reached end of file…"), never a count.

**Change.**
- `find::count` counts the occurrences in the view, in parallel blocks as `find` scans,
  and keeps a prefix sum per 256 rows (`Counts`). It stops after the batch that reaches
  the limit, Options > General > Quick find > *Count up to*
  (`search.quickfind_count_limit`, 10000 by default).
- `Counts::position` then gives the occurrence's number by recounting at most 256 rows.
- The bar counts on a worker when the pattern changes (cancelled on the next change) and
  again when the view's rows change. It shows "3 of 1016", "3 of 10000+" past the
  limit, "3 of … (40 %)" while counting, or "Not found".
- The input gets a red outline when nothing is found.

**Pros.** Exact and quick after the count; the limit keeps the cost small on huge files.
**Cons.** Past the limit the position is only "10000+"; a search shows every match.

**klogg.** "Not found" only: decisions entry. **Estimate.** ~3 h. **Recommendation: do it.**

---

### #98 Right-click selects the line; shorter context menu

**Now.** `LogView::context_menu` uses the selection as it is; 19 items in 9 groups.

**Change.**
- A right-click listener on the log element runs before gpui-component's menu (which
  builds the menu deferred): outside the selection it selects the clicked line, and
  inside it keeps the selection.
- Search limits ▸, Selection ▸ and Save ▸ are submenus, so the menu has 14 rows.

**Pros.** Copy, Mark and Find work on the clicked line at once. **Cons.** A right click
can no longer keep a selection elsewhere (the owner chose this).

**klogg.** Menu on the current selection: decisions entry. **Estimate.** ~1 h.
**Recommendation: do it.**

---

### #101 Empty window: Open button and recent files

**Now.** "Open a file with Ctrl+O, or drop it here" in the middle and in the status line,
with Ctrl+O fixed in the text.

**Change.**
- `Workspace::render_empty` shows an **Open File…** button, with the key of
  `Open` taken from the keymap (`key_text`: Cmd+O on macOS, or the changed key).
- Below it, up to ten recent files and the favorites, as links with the name in bold
  and the folder muted.
- The status line is empty.

**Pros.** One click to reopen a file. **Cons.** None.

**klogg.** Empty window: decisions entry. **Estimate.** ~1.5 h. **Recommendation: do it.**

---

### #105 Options: pick the font from the installed fonts

**Now.** A free text field; a typo falls back silently.

**Change.**
- `fonts.rs` lists GPUI's installed families and measures `i`, `M` and `0` on a worker
  once per run (monospace when equal).
- The Options field is a searchable `Select`: Default (the theme font), then
  Monospace, then Other fonts. A configured font that isn't installed stays listed,
  as "(not installed)".

**Pros.** No typos. **Cons.** Some CJK fonts with fixed-width Latin glyphs count as
monospace; free text can't be typed any more (the not-installed entry keeps an older
choice).

**klogg.** Qt's font dialog: decisions entry. **Estimate.** ~2 h. **Recommendation: do it.**

---

### #106 Options > Shortcuts: search and clearer buttons

**Now.** About 80 rows, no filter; a `...` button per key; two equal key columns.

**Change.**
- A filter box at the top matches the action's name (translated or its id) or a key
  as shown or as stored. It gets the focus when the tab is opened, and a hint shows
  when nothing matches.
- Each key has a pencil button (tooltip "Change…") and an × that clears it (disabled
  when empty).
- The columns are 240 and 200 px.

**Pros/Cons.** Easy to find a key. **klogg.** Its shortcut dialog has no filter; small
addition, not recorded. **Estimate.** ~1 h. **Recommendation: do it.**

---

### #107 Highlighters: useful defaults and colour preview

**Now.** A new highlighter has the pattern "New Highlighter" (matches nothing), black on
white; an invalid regex shows an error line only.

**Change.**
- A new highlighter starts with:
  - an empty pattern, with the placeholder "Text or regular expression to colour";
  - the text's own colour on light yellow;
  - the cursor in the pattern.
- The pattern field is outlined in red while the regex doesn't compile, above the
  error.
- The list already draws each entry in its colours, which now show.

**Pros.** Visible at once. **Cons.** None. **klogg.** Black on white: decisions entry.
**Estimate.** ~1 h. **Recommendation: do it.**

---

### #113 Documentation window: contents and search

**Now.** `help::Documentation` is one scrolling `TextView` of the guide.

**Change.**
- `help::headings` lists the `##` and `###` headings, outside code blocks, in a
  sidebar of 230 px; a click scrolls the guide to the heading
  (`TextViewState::reveal_range` of `range_for_source`).
- Ctrl+F opens a find bar that:
  - highlights every match, case ignored (`find_all` on the rendered text, with
    `set_range_highlights`), and the current one darker;
  - shows "3 of 12" or "Not found";
  - moves with Enter/Shift+Enter, F3/Shift+F3 or the buttons;
  - closes with Esc.

The window is wider (1060 px).

**Pros.** Built on gpui-component's text view; no new widget. **Cons.** A revealed
heading comes into view at the bottom of the page rather than the top (the text view
scrolls as little as it can).

**klogg.** Its HTML help has neither: decisions entry. **Estimate.** ~2.5 h.
**Recommendation: do it.**

---

### Outcome (2026-12-27)

All seven done, each with tests:
- core `counts_and_positions`;
- app `position_and_not_found`, `right_click_selects_outside_the_selection`,
  `shortcuts_filter_and_clear`, `items_put_the_default_and_monospace_first`,
  `headings_of_the_guide`, `find_ignores_case`, `find_in_the_guide`;
- extended highlighter and empty-window tests.

All were checked in Xvfb. The user guide and `docs/decisions.md` are updated.

| # | Issue | What was done |
|---|---|---|
| 96 | Quick find count | "3 of 1016" counted on a worker up to a limit (10000, an option), red outline and "Not found" |
| 98 | Right click | Selects the clicked line outside the selection; Search limits, Selection, Save submenus |
| 101 | Empty window | Open File… with its key, recent files and favorites as links; empty status line |
| 105 | Font list | Searchable installed fonts, Default and monospace first |
| 106 | Shortcuts tab | Filter on action or key, pencil and clear buttons, narrower columns |
| 107 | Highlighter defaults | Empty pattern with placeholder, light yellow, focus; invalid regex outlined |
| 113 | Documentation | Contents sidebar, Ctrl+F find with highlights and "3 of 12" |

None held or rejected.
