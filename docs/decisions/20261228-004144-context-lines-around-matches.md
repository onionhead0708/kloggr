# Context lines around matches

**klogg:** the filtered view shows only matching and marked lines; showing the lines around matches is an open request (variar/klogg#266).

**kloggr:** two fields in the search bar, **↑ Before** and **↓ After** (after the lines-shown menu), show that many lines before and after each match, like `grep -B` and `-A` (up to 1000 each; empty is 0). Context lines are dimmed and have no bullet; highlighters still colour them; a thin line separates groups of rows that aren't consecutive in the file (grep's `--`, without an extra row). They show with *Marks and matches* and *Matches*, not with *Marks* alone. The match count, the overview bar and search highlighting count only the matches; Save to file from the filtered view saves the rows as shown. Defaults are in **Options > General > Context lines**; the search bar changes them for every results tab of the file, and they are not saved per file, tab or session (owner's decision on #14).

**Why:** context is the most asked-for addition to a filtered log view and saves going back and forth to the main view. Separate counts match grep. Keeping the numbers out of the session keeps a quick look from changing how the file opens next time.

**Code:** `kloggr_core::search::FilteredLines::{set_context, set_line_count, rows, kind}`, `kloggr_core::options::{Search::context_before, Search::context_after, parse_context_lines}`, `Crawler::{context_fields, context_edited, apply_context}`, `LogElement` (`Row::gap`, `CONTEXT_OPACITY`).
