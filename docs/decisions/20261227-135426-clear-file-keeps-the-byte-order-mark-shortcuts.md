# Clear File keeps the byte-order mark; shortcuts for closing other tabs

**klogg:** Clear File truncates to 0 bytes, dropping a UTF-8/UTF-16 BOM (klogg issue #132). Close others, left and right are only in the tab's context menu (#752).

**kloggr:** Clear File truncates to the length of the BOM of the file's encoding, so a program appending without a BOM is still read in that encoding. **File > Close Others** closes the other tabs, and it and closing the tabs to the left or right of the current one have shortcut entries (`mainwindow.close_other_files`, `close_files_left`, `close_files_right`) with no default keys.

**Why:** small fixes for things klogg users asked for. Clearing without asking (klogg issue #454, kloggr #60) was not done: Clear File's default key is Ctrl+X, and without the prompt a reflexive "cut" would empty a log with no undo.

**Code:** `follow::clear_keeping_bom`, `CloseOthers`, `CloseLeft`, `CloseRight` in `workspace.rs`.
