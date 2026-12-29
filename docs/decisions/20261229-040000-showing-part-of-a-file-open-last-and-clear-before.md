# Showing part of a file: Open Last and Clear Before

**klogg:** always shows the whole file. Opening only part of a file was planned in variar/klogg#87 (2019) and never built. Edit > Clear File empties the file on disk; a "clear the view" was asked for in variar/klogg#714 and glogg#111. Search limits restrict only searching.

**kloggr:** a tab can show a part of its file, starting at a byte offset that is a line start (#57, #61):
- **File > Open Last ▸ 10 / 100 / 1024 MB…** (sizes in Options > File) and `--last-mb N` open the last N MB. The part starts at the first whole line in them. Only the part is indexed.
- **Clear before this line** (log view context menu) and **Edit > Clear All Lines So Far** (no default key) make the view start at a line, without reading the file again. The Clear File prompt also offers **Clear View Only**.
- **View > Show Whole File**, and the views' header link, is the undo.

How a part is shown:
- Line numbers count from 1 at the start of the part, not the file's line numbers.
- Both views draw a header above the lines ("⋯ 9.9 GiB skipped · Show whole file", "⋯ 2,481 lines hidden · Show whole file"). The header is not a row: it has no number, and it isn't counted, searched, selected or copied. It stays at the top while the lines scroll.
- The tab gets a suffix (`[last 100 MB]`, `[from line 2,482]`), and the status line says what is shown.

How state moves:
- On Clear Before, marks, line colours, separators and search limits move with their lines. The marks and colours above the cut are kept aside by byte offset, and Show Whole File puts them all back by byte offset. Other results tabs are closed and the current search runs again, as on Reload.
- Following adds the new lines after the part. On a truncation or rotation, Open Last applies again to the new file, and a cleared view shows the new file whole.
- The session keeps the part: Open Last as its size, applied again; a cut as its offset and a hash of the 4 KiB before it. If those bytes changed, the whole file opens, its marks and colours are dropped, and the status line says so (owner's decision, 2026-12-29).
- The encoding is still detected from the start of the file.

**Why:** the owner's decisions on #57 and #61 (2026-12-29). The line index can already start its first line at an offset (used for the byte-order mark), and every reader takes its byte spans from the index. So a part is an index whose origin is the cut, and searching, copying, saving, quick find and following need no change. Real line numbers would need counting the skipped part, which costs most of what indexing does on a huge file.

The header is drawn above the lines instead of as their first row. As a row, it would shift every row↔line mapping (selection, Go to Line, the overview, quick find, Page Up/Down, the filtered view's rows) by one, in both views. That is the "simplest alternative" the owner asked for if a row clashed with the mapping.

**Code:** `kloggr-core::file::{Start, LogFile::starting_at_line, skipped_bytes, start}`, `LineIndex::{starting_at_line, line_at_offset, origin}`, `settings::SavedPart`, `options::File::open_last_mb`; app `part` (`PartState`, `clear_before`, `open_part`, `show_whole_file`), `log_view::render_part_header`, `workspace::{open_last, tab_text}`, `main::Args::last_mb`.
