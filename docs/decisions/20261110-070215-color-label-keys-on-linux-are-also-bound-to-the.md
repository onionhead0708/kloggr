# Color label keys on Linux and macOS are also bound to the shifted symbols

**klogg:** `Ctrl+Shift+1`…`9` set color labels 1–9 and `Ctrl+Shift+0` clears them. Qt matches these by key, whatever the layout.

**kloggr:** binds `ctrl-shift-1`…`9` and `ctrl-shift-0` as klogg does. On Linux and macOS, any shortcut with Shift and a digit is also bound as the US layout's shifted symbol: `ctrl-!` `ctrl-@` … `ctrl-(` for the labels and `ctrl-)` to clear, and `alt-!` … `alt-(` and `alt-)` for Color Lines (Alt+Shift+1…9, Alt+Shift+0, #42). The shortcut editor records such a key as `ctrl-shift-1`, as klogg shows it.

**Why:** GPUI's X11 and Wayland backends report Ctrl+Shift+1 as `ctrl-!`: the shifted character, without `shift`. Their keyboard mapper is a no-op, so `ctrl-shift-1` never matches a real key press (it only matches in tests). The extra bindings make the keys work on US-style layouts. On other layouts (e.g. German, where Shift+3 is `§`) the keys may not work; the log view's right-click menu sets labels on any layout. GPUI's macOS backend does the same with Ctrl or Option held (`parse_keystroke` drops `shift` and keeps the shifted character, so Ctrl+Shift+1 is `ctrl-!` and Option+Shift+1 `alt-!`), and kloggr loads its bindings without a keyboard mapper, so macOS gets the aliases too (since #42). That was checked from GPUI's source and CI only, not on a Mac. Revisit when GPUI gains a Linux keyboard mapper.

**Code:** `shortcuts::shifted_digit_alias`, `shortcuts::BINDS_SHIFTED_ALIASES`, `key_capture::canonical`.
