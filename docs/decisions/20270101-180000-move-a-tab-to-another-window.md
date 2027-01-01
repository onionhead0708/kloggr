# Moving a tab to another window

**klogg:** can open several windows (File > New window), but a tab can't leave the window it was opened in: to see a file in another window, it is opened there again, indexed again, and its marks and search are lost.

**kloggr:** the tab's context menu has **Move to new window** and **Move to window ▸** (the other main windows, by the name of their current tab) (#66). The tab moves with its state:
- marks, search limits, line colours and color labels, the search options and results tabs, follow mode, the encoding and the part shown, its name;
- its notes (#56): saved ones are saved first and loaded again, and every note also comes with the tab, merged by id, so a temporary tab's notes (kept in memory) and a failed save lose nothing;
- the indexed file itself: it isn't indexed again. A file still being indexed is indexed again in the new window.

The searches run again in the new window rather than being handed over: a search is a task of the window's crawler, and running it again on an indexed file is quick. If the file is already open in the target window, that tab is shown and the moved tab's notes and marks are in the store (notes) or lost (marks), as when the file is opened twice.

Not done (owner's decision, 2027-01-01): no shortcut, and no dragging a tab out of the window or onto another one. GPUI has no drag and drop across windows, and gpui-component's dock has no floating panels.

**Why:** the owner's decision on #66; the owner insisted that marks and notes move with the tab.

**Code:** app `workspace::{MoveTabToNewWindow, MoveTabToWindow, MovedTab, Workspace::move_tab_to_window, adopt_tab, remove_tab, other_windows, open_indexed}`, `notes::Notes::{for_move, adopt}`.
