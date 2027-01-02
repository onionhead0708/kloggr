# Table mode: the table view and the Table Formats dialog

**klogg:** no table mode (variar/klogg#510, open): the main view always shows lines as text, and there is no notion of a log format.

**kloggr:** (#53, PR 2 of the table mode)
- **View > Table Mode** (Ctrl+Shift+T; klogg binds nothing there) draws the main view as a table: a header with the column names, the cells padded to their widths, a rule between the columns. It is a way of drawing the main view, not another view: the selection, marks, notes, matches, quick find and highlighters keep working on the lines, and their ranges are moved to the cells they fall in. **Copy gives the original lines**, in the file's order.
- Lines that don't split are drawn whole: across the columns when they belong to the row above (a stack trace), else in the last column.
- **Table mode shows only the table**: no results view, and the search bar leaves out the Marks and matches drop-down, Before/After, Whole records, Keep results and the separator buttons. A search highlights its matches in the cells; using it to filter the rows comes with PR 3, with the column filters.
- The strip above the table has **Format ▾** (Auto, or a chosen format, with Manage Formats…), **Columns ▾** (shown columns, Table Columns…) and **Reset**, greyed while the layout is the format's own.
- In the header, drag a column's right edge to change its width, double-click the edge to fit it, drag a column to move it, and right-click for Hide, Fit Width, Table Columns…, Edit Format… and Reset Columns. Widths start fitted to the sample lines (at most 40 characters) and grow with the rows shown, unless set by hand; a cell wider than its column is cut.
- The first table column is frozen instead of a number of characters, and text wrap is off in table mode.
- The **column layout** is kept per format (every file in that format shares it); table mode and the chosen format are kept per file in the session.
- **Tools > Table Formats…** (also Format ▾ > Manage Formats… and the header's Edit Format…) is its own dialog, not a tab of Table Columns. It lists your formats, then the built-in ones with a lock. Built-in ones are read-only, and Duplicate makes an editable copy. Its editor has the name, file patterns, the splitter (regular expression, separator with a column count, runs of spaces with a column count), the lines that don't split, and per column its type, time layout and whether it is hidden. A **live preview** splits the open file's first lines as you type.
- Errors show as you type; a format with one can't be saved (OK is greyed). A time layout that can't read some values is only a warning: those values sort last. Changes apply on OK, and Cancel drops them.
- Import and export are **TOML files only**, with no clipboard. **Export/Import Settings** carry your formats and the column layouts as a part of their own. Add keeps the formats here and the layouts you have.

**Why:** owner's decisions on #53 (2027-01-01 and 2027-01-02): only the table in table mode, copy as the original lines, Ctrl+Shift+T, the layout per format, a visible Reset, and the Table Formats dialog as proposed: a separate dialog, OK with a live preview, a warning for time layouts, TOML files only. Drawing the table over the same lines keeps every existing feature working without a second view to keep in step.

**Code:** `kloggr-core::format::table` (`TableRow`, `to_table`, `to_line`, `measure`, `header_text`), `settings::SavedTable`, `bundle` (the `formats` part); app `table` (`TableFormats`, `TableState`, the actions), `table_dialogs` (`ColumnsEditor`, `FormatsEditor`), `log_view` (table drawing and header), `crawler` (`set_table_mode`, `apply_table`, the strip), `settings_bundle`.
