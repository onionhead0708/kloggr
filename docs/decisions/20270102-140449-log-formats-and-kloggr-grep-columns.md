# Log formats, and kloggr-grep's columns

**klogg:** has no notion of a log format: lines are text, and `klogg_grep` prints them as they are. A table mode splitting lines into columns is requested (variar/klogg#510, open) and not built.

**kloggr:** (#53, PR 1 of the table mode)
- A **log format** splits a line into columns. It has a name, file patterns (as highlighter sets have), and one splitter: a regular expression whose named groups are the columns, a separator (`|`, `;`, a tab), or runs of spaces, the last two with a column count whose last column keeps the rest of the line.
- Each column is Text, Number (its leading number: `12ms` is 12) or Time. Times are read in the usual layouts (ISO 8601 / RFC 3339, syslog, logcat, access logs, a time of day, epoch s/ms/µs), or in a given Java/logback layout such as `dd/MMM/yyyy:HH:mm:ss Z`. A time without a zone is taken as written, one without a year goes in 1970: keys then order the lines of a file, which is their use.
- Lines that don't split belong to the row above (stack traces), or are rows of their own (the access log).
- **Built-in formats:** logback / log4j, Python logging (two layouts), Android logcat, HTTP access log, syslog / journalctl, ISO 8601. Noisy id columns are hidden by default: logback's `thread`, logcat's `pid` and `tid`, and the access log's `ident`.
- A file's format is the first whose file patterns match its path, else the one matching the most of a sample of its lines (200 from the start and 200 from the middle): at least half of them, or a fifth when its first line matches, so that logs full of stack traces are still recognized. On a tie, the earlier format wins, and the general ISO 8601 format comes last.
- Your own formats go in `formats.toml` in the settings folder. A format of yours with a built-in format's name replaces it.
- **`kloggr-grep --csv` / `--tsv` / `--format NAME`** prints the matching lines split into columns, with a header row. With `-H` and `-n`, the file and the line number come first. A line that doesn't split goes whole in the last column. `--columns` picks and orders the columns, and `--list-formats` lists the formats.
- **CSV** follows RFC 4180 (quotes, CRLF). **TSV** escapes tabs, line feeds, carriage returns and backslashes. The **formula guard** puts `'` before cells starting with `=`, `+`, `-` or `@` that aren't numbers, because a log's text is untrusted and a spreadsheet may run it. It is on by default, and `--no-formula-guard` turns it off. `--bom` starts CSV with a UTF-8 byte order mark for Excel. It is off by default in `kloggr-grep`, whose output usually goes to a pipe; the app's export will have it on, as the owner decided.

**Why:** owner's decisions on #53 (2027-01-01 and 2027-01-02): a table mode with columns from a parser, sorting, per-column filters and CSV/TSV export, built as four pull requests starting with the format engine. `kloggr-grep --csv` makes the engine usable, and testable, on its own before the table view exists.

**Code:** `kloggr-core::format` (`Format`, `Parser`, `detect`, `for_file`, `Formats`, `builtin/`), `format::time` (`parse_auto`, `TimeLayout`, `parse_number`), `format::delimited` (`RowWriter`, `needs_guard`); `kloggr-grep` (`Table`, `--csv`, `--tsv`, `--format`, `--columns`, `--list-formats`).
