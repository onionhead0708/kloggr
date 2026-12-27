# Search matches are highlighted in the text by default

**klogg:** the main search pattern's matches can be highlighted in both views. This option ("main search highlight", `enableMainSearchHighlight_`) is **off** by default, and its colour is light gray. Excluding and boolean patterns are never highlighted.

**kloggr:** highlighting is **on**, with a translucent gray (the theme's text colour at 18 %) so it works in both light and dark themes. Like klogg, kloggr highlights nothing for excluding patterns. (Boolean patterns were not highlighted either until 2026-12-27; see that entry.) Quick-find occurrences (yellow) and the selection are drawn on top of it.

**Why:** the user asked for it as the Phase 2 follow-up. There is no options dialog yet; when Phase 3 adds settings, this becomes a setting that defaults to on, with a colour chooser for the highlight that applies while it is on (klogg: `mainSearchBackColor`).

**Code:** `Crawler::set_search_highlight`, `LogView::search_highlight`.
