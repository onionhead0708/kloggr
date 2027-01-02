# macOS application menu, and Exit or Quit by platform

**klogg:** the File menu ends with Options… and, below a separator,
**Exit** on every platform (`mainwindow.cpp`, `exitAction`, "E&xit"). On macOS
Qt moves Options (`PreferencesRole`), About and Exit (by their text) into the
application menu, which also has Services, Hide, Hide Others and Show All.

**kloggr** (#180, #187; owner's decisions, 2027-01-02): GPUI uses the first menu
as the application menu, so kloggr builds it itself on macOS: About kloggr,
Settings… (⌘,), Services, Hide kloggr (⌘H), Hide Others (⌥⌘H), Show All and
Quit kloggr (⌘Q). File, Tools and Help then leave out Quit, Options… and About.
`mainwindow.preference` is ⌘, by default on macOS and has no key elsewhere,
as in klogg. ⌘H and ⌥⌘H are fixed keys, not in Options > Shortcuts (klogg
doesn't list them either); a shortcut the user sets to `cmd-h` or `alt-cmd-h`
runs its action instead of Hide. On Windows the File menu ends with **Exit**, on Linux with
**Quit** (the GNOME and KDE word), below a separator. There is no Window menu:
Minimize and Maximize are shortcuts.

**Why:** a Mac app without its application menu puts File's items under the
app's name and has no Settings, Hide or Services where users look for them.
Exit and Quit are the words each platform's guidelines use.

**Code:** app `workspace.rs` (`MenuOs`, `Workspace::menus_for`, `app_menu`,
`HideApp`, `HideOtherApps`, `ShowAllApps`, the `mainwindow.preference`
shortcut), `main.rs` (their handlers and the ⌘H keys).
