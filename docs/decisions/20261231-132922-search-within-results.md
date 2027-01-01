# Search within results

**klogg:** not implemented. Every search scans the file within the search limits, and Keep Results tabs are independent (klogg issues #409, #574, #780). variar's workaround is to copy the results and paste them back in as a new file.

**kloggr:** (#20)
- The Search button is split. Its drop-down has **Search within results**, which searches the current tab's matches for the text in the search box, in a new results tab titled `Find "orders" in "Timeout"`. The line numbers stay the file's.
- It scans the matches only, not context lines or marks.
- The new tab is a snapshot: it doesn't follow its parent, and auto-refresh doesn't add to it. A new search in it replaces its own search and keeps the ones it was made within.
- The session keeps each tab's chain of searches (`SavedSearch::within`), not a link to the parent tab, so a restored tab searches the file through the chain again.
- No default shortcut (`crawler.search_within_results` can be set in Options > Shortcuts).
- The engine reads runs of consecutive lines as blocks (`search::search_lines`), so the work scales with the parent's matches, not the file.

**Why:** owner's decision on #20 (2026-12-31): the first step, matches only, snapshot tabs, the command in the Search button's drop-down (the split button design approved with #11).

**Code:** core `search::search_lines`, `settings::SavedSearch::within`; app `results` (`search_within_results`, `can_search_within`), `crawler` (`within`, `within_lines`, the split Search button), `follow` (`refresh_search`).
