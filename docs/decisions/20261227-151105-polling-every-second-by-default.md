# Polling every second by default

**klogg:** `filewatch.pollingIntervalMs` defaults to 2000 ms (klogg issue #301).

**kloggr:** 1000 ms, for Options > File > Check files at an interval and for the fallback when native watching can't start. Values saved in `settings.toml` are kept.

**Why:** new lines on a share show up within a second, and a check is a `stat` plus reading what was added.

**Code:** `options::DEFAULT_POLL_INTERVAL_MS`, `watch::POLL_INTERVAL`.
