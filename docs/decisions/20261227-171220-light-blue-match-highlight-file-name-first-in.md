# Light blue match highlight, file name first in the status line

**klogg:** the search pattern's matches are highlighted in light gray (`mainSearchBackColor`). The status bar shows the file's full path.

**kloggr:**
- The default match highlight is the style's cyan at 35 % (kloggr used its text colour at 18 % before; see the 2026-11-09 entry), still changeable in Options > General.
- The status line starts with the file's name; its tooltip shows the full path.
- Every modal dialog dims the window behind it (black at 30 % in the light style, 50 % in the dark one).

**Why:** the UI review of 2026-12-27 (issues #97, #100, #102): gray matches were hard to see next to quick find's yellow, a long path cut off the size, line count and encoding, and the owner chose the file name first with the path in a tooltip.

**Code:** `Preferences::search_highlight`, `preferences::dialog_overlay`, `Workspace::status_path`.

---
