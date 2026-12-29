# Open selection in new tab

**klogg:** to work on part of a file, the lines are copied and opened with Open from Clipboard, which is slow for big selections, or saved with Save selected to file and opened again (klogg issue #778, no reply).

**kloggr:** the log view context menu's **Open selection in new tab** (below the scratchpad items) writes the selected lines (in the filtered view, the selected matches) to a temporary file, streamed from the file on a worker thread like Save selected to file, and opens it in a new tab. The file is named after the lines (`app lines 1200-1203.log`, `app 12 filtered lines.log`), its lines are numbered from 1, and like clipboard tabs it isn't kept in the session and is deleted when kloggr quits. The shortcut entry `logview.open_selection_in_tab` has no default key.

**Why:** one step instead of copy and paste, without the clipboard's 1 GiB limit (issue #69).

**Code:** `LogView::open_selection_in_tab`, `LogViewEvent::OpenFile`, `CrawlerEvent::OpenFile`, `Workspace::temp_named`.
