# Reload (F5) keeps the marks and searches again

**klogg:** View > Reload drops the marks and the search results, as for a file that was replaced (klogg issue #179; glogg kept them).

**kloggr:** Reload keeps the marks on lines the file still has and runs the last search again, with or without auto-refresh. A file that is truncated, rewritten or rotated on disk still drops both, as in klogg: its lines are not the same lines any more.

**Why:** F5 is usually pressed on the same file (e.g. after a missed change on a share), where losing the marks is the surprise.

**Code:** `Crawler::reload_file`, `apply_replaced(keep)` in `follow.rs`.
