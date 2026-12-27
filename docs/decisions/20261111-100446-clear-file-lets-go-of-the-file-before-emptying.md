# Clear File lets go of the file before emptying it

**klogg:** Edit > Clear File (`Ctrl+X`) asks, then truncates the file with `QFile::resize(0)` while it is still mapped; the file watcher then reloads it.

**kloggr:** the same menu item, key and question. Before truncating, the tab stops its search, quick find and Save to file, and drops every snapshot of the file; it truncates once no thread holds the mapping (waiting up to 5 seconds), then opens the empty file. Marks and results are dropped, as on any reload. If the file can't be emptied, an error says why.

**Why:** reading a mapping past the end of a truncated file raises SIGBUS and kills the app on Linux and macOS. (On Windows the file isn't kept mapped; see "Windows reads files instead of keeping them mapped".)

**Code:** `Crawler::clear_file`, `Workspace::clear_file`.
