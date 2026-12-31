# New matches: a red tab dot, a status bar badge, a title mark and a request for attention

**klogg:** when an auto-refreshed search finds new results in a background tab, the tab's icon turns red ("new filtered data", `CrawlerWidget::newFilteredData`, `TabbedCrawlerWidget`). Nothing else shows it: not with one file open, not while the results are scrolled away, not while the window is in the background (variar/klogg#118, #731).

**kloggr:** (#30, part 1)
- **Tab dot:** a background tab's dot is red for new matches, blue for new lines only. Showing the tab clears it.
- **Status bar badge:** **● N new matches**, in red, counts matches found since the user last looked. Clicking it shows the first one in both views and clears the count, and a new search clears it too. Matches that arrive while their tab is shown in the active window, with the results view at its end, count as seen.
- **Window in the background:**
  - New matches put `●` before the window title until the window is active again.
  - The window calls GPUI's `request_attention` once until then: an urgency hint on X11, a Dock bounce on macOS, a taskbar flash on Windows. It does nothing on Wayland.
  - Each is an option in Options > General > New matches in the background, both on by default.
- No tray icon and no Dock badge: GPUI has no API for either (decision "No tray icon").

**Why:** the owner's decision on #30 (2026-12-31): add the red "new matches" dot, and with one file open the badge, plus the title mark and the taskbar flash in the background, each switchable, on by default.

**Code:** app `crawler` (`CrawlerEvent::NewMatches`, `NewMatches`, `show_new_matches`); `workspace` (`Tab::new_matches`, `Workspace::new_matches`, `new_matches_badge`, `title`); `kloggr-core::options::General::{new_matches_title_mark, new_matches_attention}`; `options_dialog::render_general`.
