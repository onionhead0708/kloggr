# Right click selects, quick-find count, highlighter defaults, empty window

**klogg:** a right click opens the log view's menu for the current selection, and the menu lists every item at one level (kloggr 0.4.0 did the same). Quick find says only "Not found" or "Reached end of file". A new highlighter is black on white with "New Highlighter" as its pattern. The window without a file is empty. The font is chosen with Qt's font dialog. The built-in documentation has no contents list or find.

**kloggr:**
- A right click outside the selection selects the clicked line first; inside it, the selection is kept. Search limits, Selection and Save are submenus.
- Quick find shows "3 of 1016": a worker counts the occurrences of the pattern in the view and is cancelled when the pattern changes. It stops at a limit, Options > General > Quick find > *Count up to* (`search.quickfind_count_limit`, 10000 by default), and then shows "3 of 10000+". The input is outlined in red when nothing is found.
- A new highlighter has an empty pattern, which matches nothing, with a placeholder, the text's own colour on light yellow (`#fff3a0`), and the cursor in the pattern.
- Without a file, the window shows an Open File… button with its key from the keymap, then the recent files and the favorites as links. The status line is empty.
- Options > View > Font family is a searchable list of the installed fonts: Default first, then the monospaced ones (those whose `i`, `M` and `0` are equally wide, measured once per run on a worker), then the others.
- The documentation window has a contents list of the `##` and `###` headings, and Ctrl+F to find text.

**Why:** the UI review of 2026-12-27 (issues #96, #98, #101, #105, #107, #113). The owner chose to select on a right click outside the selection (#98), and a count with a limit (#96): a search shows every match when that's needed. The rest follows the recommendations the owner accepted.

**Code:** `LogView::on_right_mouse_down`, `find::count` / `Counts::position`, `quick_find` `ensure_count`, `highlighters_dialog::new_highlighter`, `Workspace::render_empty`, `fonts.rs`, `help::Documentation`.

---
