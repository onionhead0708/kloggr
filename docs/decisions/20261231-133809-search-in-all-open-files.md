# Search in all open files

**klogg:** not implemented (klogg issue #41, open since 2018). Each tab searches its own file only.

**kloggr:** (#11)
- The Search button's drop-down has **Search in all open files**. It runs the search bar's text, options and exclusion in every tab of the window. The current tab searches as Search does; each other tab searches on its own worker.
- By default, each other tab that has searched before gets a new results tab for it, so its own search stays. Options > General > "Search in all open files opens new results tabs" off replaces each tab's current search instead (and drops what it searched within, #20).
- Each other tab shows its match count after its name ("…" while it searches) until it is shown.
- No shortcut. Ctrl+Shift+F keeps focusing the search box, as in klogg.
- The merged view of the results of several files is not done here: it belongs to #72.

**Why:** owner's decision on #11 (2026-12-31): the first step, with the option for new tabs (default) or replacing; the split button design approved, with no shortcut.

**Code:** app `crawler` (`search_all_files`, `run_all_files_search`, `AllFilesSearch`, `other_files`, the drop-down item), `workspace` (`search_all_files`, `update_other_files`, `all_files_count`); core `options::Search::all_files_new_tab`; `options_dialog` (Search tab).
