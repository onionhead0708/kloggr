# Groups of predefined filters

**klogg:** predefined filters are one flat list in the Filters drop-down and the Predefined Filters dialog. Grouping them was asked for (variar/klogg#477, #513) and not done. Its `.conf` export has `name`, `filter` and `regex` per filter.

**kloggr:** a filter can have a group (#22), one level deep. The Filters drop-down lists the filters without a group, then a submenu per group, in the order the group first comes in the list; **All of "Group"** at the top of a submenu checks all its filters, or unchecks them when they are all checked, and checked filters combine with "or" as single filters do. The dialog has a Group column, **Sort by group**, and **Export…** offers all the filters or one group. The group is written as an extra `filters\N\group` key in the `.conf` file: klogg reads such a file and ignores the key, kloggr reads the group back. Highlighters get no groups: highlighter sets already group them.

The drop-down also shows a filter whose pattern has a `|` in it, such as `ERROR|FATAL`, as checked when the whole search is made of filters; klogg splits the search at every `|` and never checks such a filter, which would make **All of** check a group again instead of unchecking it.

**Why:** owner's decision on #22 (2026-12-31): do it, one level of groups, a group adds its filters to the search as single filters do, no highlighter groups.

**Code:** `kloggr-core::searches` (`PredefinedFilter::group`, `filter_groups`, `toggle_group`, `checked_filters`, `klogg_filters`, `export_klogg_filters`); app `crawler` (`filters_button`, `TogglePredefinedFilterGroup`, `toggle_filter_group`), `saved_searches::FiltersEditor` (`sort_by_group`, `export_to`, `export_button`).
