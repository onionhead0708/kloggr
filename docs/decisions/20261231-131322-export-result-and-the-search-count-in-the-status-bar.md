# Export result and the search count in the status bar

**klogg:**
- The search's state ("259 matches found", progress, a pattern error in red) is a line of its own above the results (`CrawlerWidget::searchInfoLine`).
- The results view's right-click menu has Save to file and Save selected to file, like the main view's.
- Copying all the results takes Select All, then Copy.

**kloggr:** (#147)
- The count is at the end of the status bar.
- **Export result ▾** follows it, with four items:
  - Export to clipboard: every row of the results view, without changing the selection.
  - Export to file…
  - Export selection to clipboard, with the line count in its label, "(7 lines)".
  - Export selection to file…, also with the line count.
- The selection items are greyed only when nothing is selected. Exporting asks for confirmation, and refuses, at the same sizes as Copy, and writes files on a worker thread as Save to file does.
- The results view's right-click menu loses its Save submenu; the main view keeps its own.
- A pattern error turns the search box's border red, and the message goes in the status bar, cut short, with the whole message in its tooltip.
- The results get the line the count took.

**Why:** owner's request (#147, replacing the rejected #24 and #28) and design decision (2026-12-31): getting the results out should be easy and visible, and the count shouldn't take a whole line above them.

**Code:** app `workspace` (`search_count`, `export_button`); `log_view` (`copy_all`, `copy`, `selected_lines`, the context menu); `crawler` (no info line, the search box's border).
