# Checking files at an interval on macOS, and always for piped input

**klogg:** `filewatch.usePolling` is on by default on Windows only.

**kloggr:** Options > File > Check files at an interval is on by default on macOS too. Values saved in `settings.toml` are kept. Standard input (`command | kloggr -`) and files from URLs are checked at least every second on every system, whatever the option says.

**Why:** macOS's notifications (FSEvents) come when the writer closes the file. A log that a program keeps open, and the temporary file of a pipe or an endless URL, showed no new lines until the program ended (#212).

**Code:** `options::File::default`, app `follow::check_interval`, `remote::is_from_url`.
