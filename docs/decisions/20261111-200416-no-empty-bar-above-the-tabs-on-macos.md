# No empty bar above the tabs on macOS

**klogg:** Qt's native title bar on every platform, with the menu bar under it on Windows and Linux, and in the screen's menu bar on macOS.

**kloggr:** the same on Windows and macOS. Linux draws its own title bar holding the menus (GNOME on Wayland has no server decorations). Before this, macOS drew an empty row under the native title bar, kept for a menu bar that only the other systems have. The scratchpad window also drew a second title bar under the native one on Windows and macOS.

**Why:** a fix, not a difference: the empty row and the repeated title looked broken.

**Code:** `OWN_TITLE_BAR` in `main.rs`, `Workspace::render`.
