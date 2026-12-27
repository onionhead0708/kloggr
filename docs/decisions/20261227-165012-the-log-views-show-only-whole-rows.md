# The log views show only whole rows

**klogg:** when the view's height isn't a whole number of rows, the last row is drawn cut off at the bottom of the view, just above the horizontal scroll bar.

**kloggr:** only whole rows are drawn; the rest, less than a row, stays blank above the scroll bar (or the bottom of the view). Scrolling to the end shows the last line whole, as before. The horizontal scroll bar itself is shown only when a line is wider than the view, as Qt's are.

**Why:** a row cut by the scroll bar looked hidden by it (issue #93); the owner chose whole rows.

**Code:** `text_bounds` and `needs_hscrollbar` in `LogViewElement::prepaint` (`log_view.rs`).
