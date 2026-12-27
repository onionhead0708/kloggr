# Right-to-left text in visual order, in a left-to-right line

**klogg:** draws each line with Qt, chunk by chunk; highlighted right-to-left text comes out mangled (variar/klogg#839).

**kloggr:** each visible line is laid out with the Unicode bidirectional algorithm, with the paragraph direction always left to right: a Hebrew or Arabic run reads right to left, numbers in it left to right, and the line stays left-aligned with its timestamp first. Columns stay logical for selection, search matches, quick find and highlighters, and are mapped to where the characters are drawn (a logical range over mixed text can become several drawn ranges). The frozen columns and the rest of the line are laid out separately. Each right-to-left run is shaped as one piece, so Arabic letters join.

**Why:** log lines are left-to-right records even when a message is in a right-to-left language; detecting the direction per line would move timestamps and line layout around from line to line.

**Code:** `kloggr_core::text::VisualLine`, used by the log view's paint and hit testing.
