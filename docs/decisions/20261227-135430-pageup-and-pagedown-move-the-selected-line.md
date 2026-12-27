# PageUp and PageDown move the selected line

**klogg:** PageUp/PageDown only scroll; the next arrow key goes on from the selected line, possibly pages away (klogg issue #440).

**kloggr:** they scroll a page and move the selected line by a page with it (as editors and `less` do), so the arrows go on from there. In the filtered view this also moves the main view, as the arrows do. Without a selection they only scroll.

**Why:** the klogg behaviour makes the arrow keys jump back after paging, which surprises everyone who uses both.

**Code:** `LogView::page`.
