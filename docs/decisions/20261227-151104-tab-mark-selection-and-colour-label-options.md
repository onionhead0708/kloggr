# Tab, mark, selection and colour label options; position in the status line

**klogg:** every tab has a close button (klogg issue #383); Ctrl+Tab cycles left to right (#214); mark bullets are a fixed blue and marked lines have no background (#387, #692, #708); the selection uses the palette's highlight (#704); a color label colours every occurrence of its text (#720); the status bar has no column or selection length (#260) and no age of the last change (#34).

**kloggr:** new options, all off or as klogg by default: **Options > View** > *Close buttons on the tabs* (on), *Ctrl+Tab: most recently used first* (off; while Ctrl is held, Tab goes further back, as in editors), *Mark colour* (the theme's blue), *Colour the background of marked lines* (off; the mark colour at 15 % so highlighters still show) and *Selection colour* (the theme's). Each color label has *Whole words* in the highlighters dialog (off): a word boundary is required where the text starts or ends with a word character. It is kept in `highlighters.toml` only; klogg's `.conf` has no such key, so import leaves it off and export drops it. The status line shows, on the right, the line and clicked column, the number of characters or lines selected, and "changed N s/min/h ago" for up to a day, updated every second.

**Why:** small, asked-for options that leave klogg's look unless turned on. The column is only shown after a click because a keyboard move has no column.

**Code:** `options::View::{tab_close_buttons, mark_color, mark_lines, selection_color}`, `General::tabs_mru`, `Workspace::{cycle_tab, end_mru_cycle, file_age}`, `ColorLabelStyle::whole_words`, `Highlighter::whole_word_match`, `LogView::position_status`.
