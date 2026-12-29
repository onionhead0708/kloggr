# Named sessions, each opening in a new window

**klogg:** only the last session is kept; there is no way to save a set of files under a name and open it again (klogg issues #178, #515).

**kloggr:** **File > Sessions** saves the current window's tabs, with their state (marks, results tabs, searches, search limits, view settings), under a name, as a TOML file in `sessions/` in the configuration directory. Choosing a saved session opens it in a new window, leaving the current window's tabs alone; **Remove Session…** deletes one, and saving under a name already used asks first. `kloggr --session NAME` opens a saved session at startup instead of the last one (files given also open, in its first window), or, when kloggr is already running, sends the name to it and the session opens in a new window there. A saved session does not follow later changes to its window: save it again with Save Session As to update it.

**Why:** issue #62, for users who switch between sets of logs; a new window keeps the open tabs, the owner's choice (2026-12-29). Names differing only by case are the same session, so that the files behave alike on every system.

**Code:** `kloggr-core::named_sessions`, `instance::Message`, `workspace::{open_named_session, Workspace::sessions_menu}`, `Args::session` in `main.rs`.
