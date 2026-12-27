# Auto-refresh searches the incomplete last line again

**klogg:** `updateSearch` continues from the number of lines already processed.

**kloggr:** continues from the last searched line, so a line that was still being written during the last search is searched again once it's complete. Duplicate matches are dropped. Auto-refresh is off by default, as in klogg.

**Why:** logs are often read while a line is half written. Without this, such a line would never match.
