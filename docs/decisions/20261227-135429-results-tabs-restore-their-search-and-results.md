# Results tabs restore their search, and results scroll to their match

**klogg:** switching between Keep Results tabs leaves the search box as it was (klogg issues #746, #781). Selecting a result shows its line in the main view without scrolling sideways (#767).

**kloggr:** a results tab that has searched puts its pattern and its options (case, regex, inverse, boolean) back in the search bar when it is selected; a tab that hasn't searched yet leaves the bar alone. Selecting a result also scrolls the main view sideways to the first match on its line, as quick find does (not with text wrap, nor on lines too long to highlight).

**Why:** without the pattern there is no telling which search a tab came from, and on wide lines the match is often off screen.

**Code:** `Crawler::show_results`, `LogView::show_line_match`.
