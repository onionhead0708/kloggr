# `[number] g` in the filtered view goes to a file line, not a row

**klogg:** `LogViewJumpToLineNumber` selects *row* `number - 1` of whichever view has focus. In the filtered view, that row usually holds a different file line than the one typed.

**kloggr:** the number is always a file line, as shown in the line-number gutter. In the filtered view, kloggr selects the row that shows that line, or the closest row before it. Ctrl+L uses the same rule, and klogg's `goToLine` does too (`getLineIndexNumber`).

**Why:** the filtered view shows file line numbers, so a number typed there should mean the same thing as the number shown.

**Code:** `LogView::jump_to_line_number`.
