# Color label keys on Linux are also bound to the shifted symbols

**klogg:** `Ctrl+Shift+1`…`9` set color labels 1–9 and `Ctrl+Shift+0` clears them. Qt matches these by key, whatever the layout.

**kloggr:** binds `ctrl-shift-1`…`9` and `ctrl-shift-0` as klogg does. On Linux, any shortcut with Shift and a digit is also bound as the US layout's shifted symbol: `ctrl-!` `ctrl-@` … `ctrl-(` for the labels and `ctrl-)` to clear. The shortcut editor records such a key as `ctrl-shift-1`, as klogg shows it.

**Why:** GPUI's X11 and Wayland backends report Ctrl+Shift+1 as `ctrl-!`: the shifted character, without `shift`. Their keyboard mapper is a no-op, so `ctrl-shift-1` never matches a real key press (it only matches in tests). The extra bindings make the keys work on US-style layouts. On other layouts (e.g. German, where Shift+3 is `§`) the keys may not work; the log view's right-click menu sets labels on any layout. Revisit when GPUI gains a Linux keyboard mapper.

**Code:** `shortcuts::shifted_digit_alias`, `key_capture::canonical`.
