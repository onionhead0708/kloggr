# ANSI colours: shown as text, hidden, or drawn

**klogg:** one check box, "Hide ANSI color sequences" (`view.hideAnsiColorSequences`): the codes are removed before lines are shown and searched. klogg never draws their colours (variar/klogg pull request #655 tried, kloggr #44).

**kloggr:** Options > View > ANSI colours has three choices: **As text** (the default, the codes are text), **Hide** (klogg's option), and **Show colours**. Show colours removes the codes as Hide does, then draws the colours of their SGR parameters, within each line only: a colour a line doesn't close ends with the line. Basic and bright colours (bold shows as bright), the 256-colour palette, true colour and reverse video are drawn; other attributes (underline, italic, blink) are not. The 16 basic colours come from a fixed palette, one for light and one for dark backgrounds. Highlighters and color labels are drawn over the ANSI colours, and a whole-line highlighter replaces them. With Hide and with Show colours, searching, quick find, match highlighting and copying all use the text without the codes; only As text searches them. An old `hide_ansi = true` in `options.toml` loads as Hide.

**Why:** the owner's decision on #44. Carrying a colour across lines would need a scan from the start of the file for any line shown, which a viewer of multi-GB files can't afford. Searching the shown text, not the codes, means a search for `ERROR` finds a red `ERROR`.

**Code:** `kloggr-core::ansi` (`spans`, `to_color`), `LogFile::ansi_spans`, `options::AnsiMode`, app `log_view::{colored_columns, AnsiColors}`, `options_dialog` (`ANSI_MODES`).
