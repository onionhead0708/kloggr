# Hide matching lines

**klogg:** the main view always shows every line. Hiding lines was asked for many times (klogg issues #22, #73, #472, #538, #717, #764) and planned, but never built: "many parts assume line numbers equal array index".

**kloggr:** (#10, first step)
- View > **Hide Matching Lines…** opens a bar above the main view: "Hide lines matching:" with one pattern (Aa, regex), ☐ **Search hidden lines**, a **Hide** toggle, the count ("1,402 lines hidden") and ✕. **Ctrl+H** (`crawler.toggle_hidden_lines`, Ctrl+H on macOS too, as Cmd+H hides the application) hides the lines again or shows them all without searching anew.
- Hidden lines are removed from the main view: a thin line labelled "N hidden lines" marks where, and the line numbers jump. The filtered view is unchanged.
- The search skips hidden lines by default and the status bar counts what it left out ("(N in hidden lines)"); with Search hidden lines it finds them too, and opening such a result shows its line in the main view.
- The pattern, Hide and Search hidden lines are kept per file in the session (`FileContext::hide`).
- Words have one meaning each: "hidden" for these lines; the part-of-a-file header (Clear Before, Open Last) now says "⋯ N earlier lines not shown" and "showing from line N (earlier lines not shown)", instead of "lines hidden"; "skipped" stays for Open Last's bytes.
- Not in this first step: hiding by highlighter, collapsed rows that open one gap, and several hide patterns.

**Why:** owner's decisions on #10 (2026-12-31): build the first step; removed lines with a thin separator and jumping line numbers; the search skips hidden lines by default, with an option; Ctrl+H; kept per file; and the wording "hidden" / "not shown" / "skipped".

**Code:** core `search::HiddenLines` (rows from the hidden set by rank arithmetic, no set of shown lines), `search::find::Rows::Shown`, `search::line_matches`, `settings::SavedHide`; app `hide` (the bar, `apply_hide`, `grow_hidden`, `unhide_line`), `log_view` (`set_hidden`, `row_count`/`line_of`/`row_of` through the hidden lines, the gap label, the overview in file lines, `SaveLines::Shown`), `crawler` (`SearchEvent::Hidden`, `count_text`), `quick_find` (`TargetRows`), `part` (the "not shown" wording).
