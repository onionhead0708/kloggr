# Options dialog: line numbers on by default, fewer options

**klogg:** the main view hides line numbers by default (`lineNumbersVisibleInMain_ = false`). The options dialog also has text wrap, language, High DPI, ANSI colour hiding, archives, https verification, the regex engine, read buffers, the search cache, logging and version checking.

**kloggr:**
- Line numbers show in both views by default, as kloggr always did. View > Line Numbers in Main View turns them off.
- Shortcuts work as in klogg: a primary and a secondary key per action, each set by pressing it in a small dialog, with duplicates shown in red and OK disabled. kloggr's "Find next" and "Find previous" are split in two actions, the F3 / Ctrl+G keys and the `n` / `N` keys of the log views, so that each fits in two keys.
- Changed shortcuts apply at once. GPUI's keymap can only grow, so a key that no longer applies is bound to `NoAction` in its context.
- Options for features kloggr doesn't have yet are left out, and come with those features. The font is any installed font, typed by name.
- Options are saved in `settings.toml` next to `session.toml`.

**Why:** the line numbers are what `[number] g` and Ctrl+L refer to. Options that do nothing would be misleading.

**Code:** `kloggr_core::options`, `crate::preferences`, `crate::shortcuts`, `crate::options_dialog`, `crate::key_capture`.
