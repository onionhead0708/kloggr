# Text wrap shows at most a screen of each line

**klogg:** View > Text Wrap (`W`) wraps every line at the view's width; scrolling stays by whole lines and the end of the file is adjusted so the last lines fit. Frozen columns are off while wrapping.

**kloggr:** the same, with one limit: a line wraps to at most one screen of rows. The rest of a longer line is not shown while wrapping; turn wrap off to scroll through it. `W` works in the log views only, so it can still be typed in the search box.

**Why:** a multi-megabyte line would wrap to thousands of rows, all decoded and measured on each frame. Scrolling is by whole lines, so rows past one screen could never be reached anyway.

**Code:** `Viewport::wrapped`, `LogView` prepaint (`ScreenRow`, `wrap_width`).
