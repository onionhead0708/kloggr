# The session keeps the results tabs and their searches

**klogg:** the session keeps each file's marks and search options; the search box shows the last search of the history, and nothing runs until the search button is pressed. Keep Results tabs are lost when klogg closes (klogg issues #465, #756).

**kloggr:** the session also keeps each file's results tabs (pattern, Exclude field, case, regex, inverse and boolean), which one was shown, and the search limits. When the session is restored, the tabs come back with their titles; the shown tab's pattern goes in the search bar and its search runs once the file is indexed, and each other tab's search runs when the tab is first shown, so many tabs on a big file don't all search at startup. **Options > General > Run the restored searches** (on by default) can turn the running off: the tabs and patterns come back, and nothing is searched until a search is started. Results are searched again, not stored. The session saved before a restored file is indexed keeps its searches and marks.

**Why:** losing tens of search tabs on every restart was the cost klogg users reported (issue #63).

**Code:** `settings::FileContext::{searches, current_search, search_limits}`, `Crawler::saved_searches`, `restore_searches`, `Results::unrun`, `options::General::run_restored_searches`.
