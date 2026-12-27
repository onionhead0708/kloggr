# Windows reads files instead of keeping them mapped

**klogg:** `FileHolder` keeps the file open for reading; Qt maps or reads it as needed.

**kloggr:** the file is mapped to be indexed (also when appended data is indexed), and the mapping is dropped right after. On Windows, the lines are then read at an offset from a handle opened with full sharing (`Access::Read`); Linux and macOS keep the mapping (`Access::Map`), and `KLOGGR_READ_FILES=1` switches them to reading too. A file truncated under a reading snapshot gives short or empty lines until it is indexed again, never a crash.

**Why:** Windows refuses to truncate a file while any process has it mapped, so a kept mapping made the program writing the log fail to truncate it (`copytruncate` rotation), and kloggr's own Clear File and tests failed the same way. Reading costs some speed, measured on Linux with 256 MiB in the page cache: search 7–32% slower, quick find about 40%, a screen of lines 8 µs instead of 5. That is why the other platforms keep the mapping, where it can't block anyone; there a truncated file can still raise SIGBUS (the risk klogg accepts too).

**Code:** `kloggr_core::file::{Access, Source, TextBlock}`.
