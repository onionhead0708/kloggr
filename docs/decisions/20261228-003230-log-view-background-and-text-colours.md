# Log view background and text colours

**klogg:** the views use the Qt style's palette; their colours can't be set (variar/klogg#550, #650, #753 are open requests).

**kloggr:** **Options > View > Background** and **Text colour** set both log views' colours (main and filtered). Unset, they are the theme's. A set background also gives the gutter and its border lines a shade of it, and a set text colour gives the line numbers a translucent version of it. It is one pair whatever the light/dark style (owner's decision on #37), so a set background doesn't follow a style switch. "Schemes" such as VS Code's log colouring are left to highlighter sets.

**Why:** asked for in three klogg issues; one pair is simple to understand and to set. Highlighters already cover per-token colouring, which a scheme system would duplicate.

**Code:** `kloggr_core::options::View::{view_background, view_foreground}`, `Preferences::view_colors`, `LogElement::{prepaint, paint}`, `OptionsEditor::render_view`.
