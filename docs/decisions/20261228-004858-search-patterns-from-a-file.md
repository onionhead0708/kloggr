# Search patterns from a file

**klogg:** patterns are typed or come from predefined filters; using a file of patterns is an open request (variar/klogg#336). `klogg_grep` takes one pattern.

**kloggr:** a pattern file has one pattern per line; blank lines and lines starting with `#` are skipped (grep keeps both, and an empty line matches everything). `kloggr-grep -f FILE` searches for any of them, as regular expressions or, with `-F`, as plain text; `-e` adds one more; `-b` can't be combined with `-f`. In the app, **Tools > Predefined Filters… > Add from file…** asks whether the lines are plain text or regular expressions and copies them once into an ordinary filter named after the file (plain lines escaped, all joined with `|`, so the filter is a regular expression). The filter remembers the file (`file` in `searches.toml`; not in klogg's `.conf` export), shows its path, and **Reload from file** reads it again; until then the search doesn't change when the file does (option A, the owner's choice on #17).

**Why:** the search box keeps showing what is searched, and every existing feature (history, Filters check marks, Add to search, results tabs) works with such a filter unchanged; a shared file still stays the source of the patterns. Skipping `#` lines lets the files carry comments.

**Code:** `kloggr_core::searches::{PatternFile, pattern_lines, any_of, filter_from_file}`, `kloggr-grep` `Args::pattern`, `FiltersEditor::{ask_add_from_file, add_from_file, reload}`.
