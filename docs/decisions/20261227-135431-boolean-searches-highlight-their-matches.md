# Boolean searches highlight their matches

**klogg:** with logical combining on, the matches aren't highlighted in the text (klogg issues #370, #693, #795).

**kloggr:** the matches of each sub-pattern are highlighted, except sub-patterns under an odd number of negations (`not`, `nand`, `nor`), which only reject lines. The operands of `xor` and `xnor` count as positive. As for a single pattern, only the lines the search selects are highlighted.

**Why:** the matcher already knows each sub-pattern, and it is the most asked-for gap in klogg's search highlighting. Highlighting a sub-pattern under `not` would mark text the search is avoiding.

**Code:** `Expr::positive_patterns` in `kloggr_core::search::boolean`, `Matcher::match_ranges`, `Crawler::run_from`.
