# Linux title bar with the icon and title, menus on their own row

**klogg:** Qt's native title bar, with the menu bar under it on Windows and Linux.

**kloggr:** the same layout. On Linux kloggr still draws the title bar itself, now holding only the app icon, the window title (the current file, then "kloggr") and the window buttons; the menus moved to a row under it, as on Windows. The scratchpad and documentation windows show their icon and title the same way. X11 windows also get the icon (`WindowOptions::icon`). The icon itself is new, in the line style of rr-commander's (`packaging/icon`).

**Why:** with the menus inside the title bar, the window had no title and looked unlike other Linux and Windows programs.

**Code:** `title_bar` and `window_icon` in `main.rs`, `Workspace::render`.
