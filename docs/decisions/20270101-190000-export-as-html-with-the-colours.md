# Export as HTML with the colours

**klogg:** copying and saving write plain text; the colours shown are lost (variar/klogg#521, #759, #200, all open).

**kloggr:** Export result's **Export to file…** and **Export selection to file…** (#147), and the main view's Save to file, write an HTML page with the colours shown when the chosen name ends in `.html` or `.htm` (#43):
- The colours are what the view draws: highlighters, ANSI colours (for the current theme, #44), color labels over them, and line colours (#42). The page uses the view's text and background colours.
- The view and the export share the colour code (`highlight::color_line`, `ansi::colored_span`), so they agree.
- Each line is a `div`, each coloured run a `span` with an inline style. The page is self-contained and monospaced, with 8-column tabs. It has no line numbers (owner's decision).
- Search-match and quick-find highlights, the selection, marks and dimmed context lines aren't exported: they are transient, not the log's colours. Lines longer than 256 KiB get no colours, as in the view.
- The page is written on the save's worker thread, with its progress and Stop, into a temporary file renamed when complete.
- The type follows the name, because GPUI 0.3.9's save dialog has no file-type list. The next dialog suggests the type chosen last, in this run.

Not done (owner's decision, 2027-01-01): coloured copy to the clipboard, since GPUI's clipboard has no HTML entry and adding `arboard` was declined for now; and a live HTML view in a browser (klogg#200).

**Why:** the owner's decision on #43: sharing what you see, in a ticket or an e-mail, is what all three klogg requests ask for. Chosen as a file type, not a separate menu item.

**Code:** `kloggr-core::html_export` (`Coloring`, `write_html`, `line_html`, `is_html`), `highlight::color_line`, `ansi::colored_span`; app `log_view` (`save_to_file`, `html_coloring`, `start_save_as`, `LAST_SAVE_HTML`).
