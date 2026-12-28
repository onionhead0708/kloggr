# Separators while following, and icon buttons in the search bar

**klogg:** no separators (asked in variar/klogg#167). Its toolbar and search bar buttons are icons; kloggr's Search and Follow had text labels.

**kloggr:**
- Ctrl+Enter (Cmd+Enter on macOS), a search bar button or View > Insert Separator draws a green line under the current last line, in both views and on the overview bar. `}` and `{` (and two search bar buttons, View > Previous/Next Separator) go to the line after the next or previous separator. View > Clear Separators removes them.
- Separators are only drawn: the file isn't changed. They are not saved in the session: they go when the tab closes, and when the file is replaced or reloaded (like the search results).
- The search bar's Search (Stop while searching), Follow and the three separator buttons are icons with tooltips, to save space.

**Why:** a visual mark of "now" while tailing, as asked upstream; separators belong to a moment, so they aren't kept (owner's decision on #48). The keys sit next to the marks' `[` `]`.

**Code:** `Crawler::{insert_separator, set_separators, jump_to_separator}` (`follow.rs`), `LogView::{set_separators, jump_to_separator}`, `Row::separator`, `paint_overview`, `Crawler::render_search_bar`.
