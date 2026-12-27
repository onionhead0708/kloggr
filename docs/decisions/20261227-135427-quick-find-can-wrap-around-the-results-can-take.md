# Quick find can wrap around; the results can take the focus

**klogg:** quick find stops at the end (or start) of the file (klogg issue #48). After a search the focus stays in the search box (#171).

**kloggr:** two options, both off by default so that the behaviour stays klogg's: **Options > General > Quick find > Wrap around** goes on from the other end of the file once, then says it wrapped; **Focus the results after a search** moves the focus to the filtered view after Enter.

**Why:** both are common in other tools and cheap, but change familiar behaviour, so they are opt-in.

**Code:** `Crawler::run_find` (`wrapped`), `Crawler::start_search`, `options::Search::{quickfind_wrap, focus_results}`.
