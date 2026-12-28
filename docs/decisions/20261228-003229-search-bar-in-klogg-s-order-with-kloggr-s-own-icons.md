# Search bar in klogg's order, with kloggr's own icons

**klogg:** the search bar is, left to right: the visibility combo box, match case, regex, inverse, boolean, auto-refresh, predefined filters, the search box, clear, search/stop, keep results, the match count (`crawlerwidget.cpp`). Follow is in the main toolbar. Its icons are klogg's own images.

**kloggr:** the same order, then two things klogg doesn't have there: the Exclude toggle (see the Exclude field decision) and Follow, kept in the bar as kloggr has no toolbar. The visibility drop-down has a fixed width, that of its longest label in the current language, so nothing moves when it changes. The Clear button (✕) is greyed out when the box is empty, empties the box and focuses it; the results stay. The match count stays on the line under the bar. Search, Follow, Match case, Regex (`.*`), Inverse (`≠`) and Auto-refresh (a circular arrow with clock hands) use icons drawn for kloggr in klogg's spirit, not klogg's images; Boolean (`&&`), Pin and Exclude keep their Lucide icons.

**Why:** kloggr used to put the toggles after the search box. That was never written down; git history starts at the rename (2026-11-10). The likely reason is that the visibility button sized to its label, so buttons to its right would move. The fixed width removes that, and klogg users find the controls where they expect them (issue #122). New icons avoid copying klogg's artwork while staying recognisable.

**Code:** `Crawler::{render_search_bar, visibility_width, clear_search_text}`, `icons::KloggrIcon`, `crates/kloggr-app/assets/icons/kloggr/`.
