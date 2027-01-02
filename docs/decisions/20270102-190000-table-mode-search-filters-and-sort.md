# Table mode: the search, column filters, sorting and folded stack traces

**klogg:** no table mode (variar/klogg#510, open), so no column filters or sorting. Its search makes a filtered view of the matching lines.

**kloggr:** (#53, PR 3 of the table mode)
- **The search filters the rows** (the owner's choice A): a row is kept when any of its lines matches (a stack trace line too), ANDed with the column filters. Search isn't greyed any more. Table mode still has no results view: Keep results, Search within results and Search in all open files stay hidden, and matches, Before/After and Whole records don't apply. Quick find keeps highlighting and going next/previous. Clearing the search box (its ×) clears the search in table mode and shows every row, where in lines mode it only empties the box. Turning table mode off shows the search's matches in the results view.
- **A filter row** under the header, one box per column, applied after a 300 ms pause or on Enter. **Show Filter Row** in the header menu hides it (the filters stay). The syntax:
  - text: `order` (contains), `=ERROR` (equals), `!health` (doesn't contain), `ERROR|WARN` (any of), `/re/` (regex);
  - numbers: `>500`, `<=10`, `500..2000`, `=200`;
  - times: `>=10:05`, `10:05..10:10`, a full date and time. A value covers its precision (a date the day, HH:MM the minute), and a time with no date compares the time of day.
  - A number or time column takes text forms too. Match case follows the search bar's **Aa**. A filter that can't be used gets a red border and its reason in a tooltip, and is left out.
- **Values…** (header menu) counts the column's values in the first 1,000,000 lines, at most 500 of them, and writes the ones ticked as `=a|=b`.
- **Filters as hidden lines:** the rows left out become hidden lines of the main view, with those of Hide Matching Lines (#10), so the view, quick find, marks and copy need nothing new.
- **Sorting:**
  - A click on a column's name: ascending, descending, then the file's order. The time column's header (the format's first time column) toggles **Newest first** / Oldest first instead. Newest first reads the rows backwards without a pass, so it is free on any size; it assumes the file is in time order, as logs are.
  - Other columns: one pass over the file (on a worker, with progress and Stop). Up to the limit (Options > View > **Sort up to**, default 100,000, range 1,000–10,000,000) all kept rows are sorted; past it the top N are kept, and the strip says "Top 100,000 of N rows by ms ↓". There is no prompt for huge files.
  - Empty or unreadable cells sort last both ways, ties keep the file's order, and text sorts case-sensitively by bytes (the first 64 bytes of a cell).
- **While following, new rows slot in:** the pass reads on from where it stopped (the last row reopened, as new lines may join it), and new rows are filtered and sorted into place. The owner's later decision on #53 replaced the "N new rows · Sort again" badge with this.
- **Fold stack traces** (a checkbox in the strip, and in the header menu for formats whose lines join the row above) hides each row's continuation lines and shows "+N lines" at the row's right.
- **Strip notes:** "258 of 5216 rows · 2 filters · Clear Filters", "Sorted by ms ↓ · File Order", "Top … of … rows by …", and the pass's progress.
- **Copy** gives the original lines in the table's order. With a sort, **Save to file** writes the rows' lines in the file's order.
- The sort, the filters (by column name), the fold and whether the filter row is shown are kept per file in the session. The column layout is still kept per format.

**Why:** owner's decisions on #53 (2027-01-02): search choice A, the filter row with Values…, free newest first plus a limited sort with a note instead of a prompt, slot-in while following, filters as hidden lines, folded stack traces. Hidden lines and a row order on top of them reuse the view's existing mapping, so every feature working on lines keeps working.

**Code:** `kloggr-core::format::filter` (`ColumnFilter`, `RowFilter`), `format::rows` (`TableRows`, `SortedRows`, `reversed_line`, `column_values`), `file::LogFile::text_line_head`, `settings::{SavedSort, SavedFilter}`, `options::View::table_sort_limit`; app `table_rows` (the pass, the strip notes), `table::RowOrder`, `log_view` (row order, filter row, header marks, fold badge), `table_dialogs::ValuesEditor`, `options_dialog` (Sort up to).
