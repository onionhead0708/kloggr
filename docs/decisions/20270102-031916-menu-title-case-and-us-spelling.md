# Title Case menus and US spelling

**klogg:** its menus and context menus mix Title Case and sentence case
("Open containing folder", "Copy", "Select All", "Find next"), and its strings use
both "color" ("Color labels") and "colour".

**kloggr** (#187; owner's decision, 2027-01-02): every menu item, in the main
menus and the context menus alike, is in Title Case ("Close Others", "Copy Full
Path", "Save Search as Filter…"; short words such as *to*, *in*, *as*, *with*
stay lower case inside a label). Buttons, checkboxes, labels and tooltips are in
sentence case ("Show records", "Use as default"). The spelling is US: "color"
everywhere, the user guide included. klogg's `.conf` keys (`fore_colour`,
`back_colour`) are read and written as they are. The Tools submenu with the
file's highlighter sets is **Highlighter Sets**, apart from the **Highlighters…**
dialog, and the shortcut names in Options > Shortcuts are the menus' words
(**Options**, **Exit** or **Quit**; **Settings** and **Quit kloggr** on macOS).

**Why:** one rule is easier to keep, and Title Case menus are what macOS's
guidelines ask for and what Windows and GNOME accept when used consistently.
US spelling matches "Color labels", which kloggr took from klogg.

**Code:** app menu and context-menu labels and the shortcut names
(`workspace.rs`, `log_view.rs`, `highlighters.rs`, `crawler.rs`,
`saved_searches.rs`), the color labels in `options_dialog.rs`,
`highlighters_dialog.rs` and `records_toggle.rs`, `kloggr-core` `color.rs`
errors, `kloggr-grep --help`; the style notes in `docs/translating.md`.
