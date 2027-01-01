# Highlighters: copy and paste, built-in sets, sets chosen by file name

**klogg:** the highlighters dialog adds, removes and moves sets and highlighters with buttons only, and imports and exports `.conf` files (variar/klogg#502). No sets ship with klogg, and none can be fetched from a URL (#224, #433, #509). The active sets apply to every file (#237, #271).

**kloggr:**
- The dialog's lists also **duplicate**, **copy** and **paste**. A copy is TOML text on the clipboard (`[[highlighters]]`, `[[sets]]`), so it pastes into another set, window or kloggr; a pasted set gets a new id. When a list has the focus: Insert, Delete, Ctrl+D (duplicate), Alt+Up/Alt+Down (move), Ctrl+C/Ctrl+V, Up/Down. These keys are bound in the lists only (context `HighlighterList`), kept ahead of the window's shortcuts like the text inputs' keys, and are not in Options > Shortcuts.
- **Add built-in set** adds a copy of a set from `crates/kloggr-core/src/highlight/builtin/` (*Log levels*, *syslog*, *HTTP access log*, *Stack traces*, and since #31 *logback / log4j*, *Python logging*, *Android logcat*, *journalctl*, which colour each field of those formats: the answer kloggr gives to klogg#145's "layouts"); none is active on a fresh install. **Import from URL…** downloads a file and imports it; Import… and Import from URL read klogg `.conf`, kloggr's `highlighters.toml`, one set as in `builtin/`, or copied text. There is no automatic sync (owner decision: later).
- A set's **Files** patterns (globs on the full path; `*`, `?` within a folder, `**` across) make it colour matching files even when it is off, in addition to the active sets (owner decision: added, not replacing). The menu marks such sets "(and by file name)". `.conf` export drops the patterns (klogg has no such key).

**Why:** asked for in klogg's issues; the clipboard text format also lets users share sets without files. Adding to the active sets keeps one rule: the menu's sets always apply.

**Code:** `kloggr_core::highlight::{sharing::{Clip, builtin_sets, import_text}, glob_matches, HighlighterSet::{file_patterns, applies_to}, HighlighterSets::{sets_for, compile_sets, merge_sets}}`, `Highlighters::for_path`, `highlighters_dialog::{list_op, LIST_CONTEXT, key_bindings}`, `shortcuts::OWN_KEYS`.
