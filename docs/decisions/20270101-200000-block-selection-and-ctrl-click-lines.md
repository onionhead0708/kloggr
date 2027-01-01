# Block selection and Ctrl+click lines

**klogg:** a selection is one line, one range of lines, or part of one line (`Selection`). There's no way to select lines that aren't next to each other, or a column over several lines (variar/klogg issues; kloggr #51, #52).

**kloggr:** two new kinds of selection, built together (owner's decision, 2027-01-01).

**Several ranges of lines (#52):**
- Ctrl+click adds a line or takes it off if it's already selected; Ctrl+Shift+click adds the lines from the last one clicked.
- On macOS the keys are Cmd+click and Cmd+Shift+click. GPUI turns Ctrl+left click into a right click there (the owner's point), which opens the menu.
- The selection is kept as sorted ranges, so Select All and then Ctrl+click on one line is two ranges, not a list of every line. Ranges that touch are joined again.
- Copy, Send to scratchpad, Mark, Color lines, Save selected to file and Open selection in new tab take every range, in order. The size checks count every range.
- Items that need a single range use the span from the first to the last line: Set search start/end, Find next, the arrow keys, and Open in Editor. Add note uses the first range. Color labels and Add/Exclude/Replace search need a single line, as before.

**Block, or column, selection (#51):** the gestures follow Sublime Text (owner's decision).
- macOS: Option + left button, or the middle button.
- Windows: Shift + right button, or the middle button.
- Linux: Shift + right button. The middle button is left out because it pastes the primary selection.
- A Shift + right click without a drag still opens the context menu. The press is held until it's released, and then passed on as a plain right click.
- A block is display columns `left..=right` of lines `top..=bottom`, drawn like a portion on each line.
- First step (owner's decision): only Copy and Send to scratchpad take the block's columns, one line each. Every other item uses its whole lines. Dragging a block in notes mode makes no note.

Nothing is stored per line, and drawing checks the visible rows only.

**Why:** the owner approved both, in one selection change (#51, #52).

**Code:** `kloggr-core::selection` (`Selection::{Lines, Block}`, `toggled`, `extended_with`, `ranges`, `line_count`, `block`, `Drag::start_block`); app `log_view` (`block_with_left`, `block_with_right`, `BLOCK_WITH_MIDDLE`, `MouseGrab::PendingBlock`, `on_mouse_down`, `on_right_mouse_down`, `on_mouse_up`, `lines_to_save`, `selected_file_lines`).
