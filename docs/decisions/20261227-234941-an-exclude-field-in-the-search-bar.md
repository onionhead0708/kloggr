# An Exclude field in the search bar

**klogg:** one search box; lines can be left out only with the inverse option (which keeps only the lines that don't match), a boolean expression with `not`, or "Exclude from search" in the context menu, which rewrites the search as a boolean expression (variar/klogg#191, #332).

**kloggr:** a toggle (funnel with a cross) after the Search and Pin buttons shows a second field, **Exclude**, under the search box. A line is in the results if the search selects it (after Inverse) and it doesn't match the Exclude pattern. The Exclude pattern is one pattern, read with the same case and regex options, never boolean. Hidden, it excludes nothing; its text stays. A results tab keeps its exclusion, and its title says `Find "x" without "y"`. The field builder of klogg #191 ("field contains…") is not done: boolean expressions cover it.

**Why:** "X but not Y" with phrases or regexes still needs quotes in a boolean expression (`"connection (refused|reset)" and not "retry 2"`); two fields need none. Matching the exclusion separately keeps the fast block search, which a boolean expression loses.

**Code:** `kloggr_core::search::{Pattern::without, Matcher::match_block}`, `Crawler::{exclusion, set_show_exclude, render_exclude_row}`.
