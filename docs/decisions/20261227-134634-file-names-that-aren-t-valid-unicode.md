# File names that aren't valid Unicode

**klogg:** stores paths as Qt strings, which can't hold such names (variar/klogg#223).

**kloggr:** a path that is valid Unicode is written as a string in `session.toml`, as before; any other path is written as an array of its raw units (bytes on Unix, UTF-16 units on Windows), and the single-instance message sends it as `%` and the units in hexadecimal. Such files can be opened, remembered and handed to the running kloggr.

**Why:** TOML strings must be Unicode, so one such open file used to make saving the whole session fail. Arrays keep old session files readable and Unicode paths readable by hand.

**Code:** `kloggr_core::raw_path`.
