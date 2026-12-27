# Predefined filters that are boolean expressions

**klogg:** in boolean mode, checking a predefined filter puts its pattern in quotes, which breaks a filter that is itself a boolean expression such as `("a") and not("b")` (variar/klogg#847).

**kloggr:** a filter whose pattern parses as a boolean search is used as it is, in parentheses, so that it combines with `or`; other filters are quoted as in klogg. The Filters drop-down still shows which filters the search is made of.

**Why:** a filter is saved to be reused as written.

**Code:** `kloggr_core::searches::filter_piece`.
