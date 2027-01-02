# Table mode: export as CSV and TSV

**klogg:** no table mode (variar/klogg#510, open), so no table export. Save to file and Copy write the lines as they are.

**kloggr:** (#53, PR 4 of the table mode)
- **Export result ▾** in the status line, which table mode hid since it has no results view, gives the table's export instead:
  - Export Table as CSV…, Export Table as TSV… and Copy Table as TSV;
  - Export Selected Rows as CSV…, Export Selected Rows as TSV… and Copy Selected Rows as TSV, with the count of rows: counted up to 1,000 selected view rows, "1,000+ rows" past that, so the menu opens at once. Any selection can be exported (#52's several ranges too), in the table's order: its rows are mapped to lines on the export's thread.
  - Greyed, with a line saying why, when no format matches the file.
- **What is written is what the table shows:** a header record with the columns shown, in their order, under the format's column names (not translated, so that scripts can rely on them); then the rows the search and the filters keep, in the table's order (sorted, newest first or the file's). Hidden lines are left out.
- **Stack traces** are joined with `\n` into the format's last column (the message) when it is shown, wherever it was moved, else into the last column shown. Folding doesn't change the export: it is a view toggle.
- A selected stack trace line exports its whole row, once, however many of its lines are selected.
- **No `line` column** (the owner, 2027-01-02; `kloggr-grep -n` has one).
- **CSV** follows RFC 4180 and starts with a **UTF-8 byte order mark** (the owner, 2027-01-02), or Excel reads it in the system's code page. **TSV** escapes tabs, line feeds, carriage returns and backslashes, with no byte order mark; the clipboard gets TSV, which spreadsheets paste as cells.
- **Formula guard:** `'` before cells starting with `=`, `+`, `-`, `@`, a tab or a carriage return that aren't numbers, on by default. **Tools > Options > View > Keep formulas from running in exports** turns it off.
- It runs as Save to file does: on a worker, rows parsed again as they are written, progress in the status line, **View > Stop**, and a part file renamed when done, so a stopped or failed export leaves the target as it was. Nothing is read on the UI thread: the view's order and hidden lines are shared, and the rows are grouped as the table groups them (by the pass's stack trace lines, else by one forward walk over the file, in blocks backwards for newest first).
- The clipboard has Copy's limits, on the text built: past 64 MiB it asks before putting it on the clipboard, and it stops past 1 GiB. A copy runs beside a save, with its own progress ("copying") and Stop.
- **Text wrap** stays off in table mode; wrapping the last column is #218.

**Why:** owner's decisions on #53 (2027-01-01 and 2027-01-02): CSV/TSV export of the filtered and sorted table, with a BOM, the formula guard and no line column. Log text is untrusted, and a spreadsheet runs a cell starting with `=` ("CSV injection"). Reading the rows again on the worker keeps memory flat whatever the file's size.

**Code:** `kloggr-core::format::export` (`Rows`, `Table`, `write`, `write_file`), `format::delimited::RowWriter`, `options::View::table_formula_guard`; app `table_export` (`Export`, `Target`, `Selected`, the crawler's `table_export`, `export_table_file`, `export_table_to`, `selected_table_rows`), `log_view` (`start_table_export`, `ask_to_copy`, `RowMap`), `workspace::table_export_button`, `options_dialog`.
