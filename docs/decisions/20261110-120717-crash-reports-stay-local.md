# Crash reports stay local

**klogg:** Crashpad writes a minidump on a crash. At the next start klogg asks whether to send it to Sentry, and on an exception it offers to open a pre-filled GitHub issue.

**kloggr:**
- A panic hook writes a plain-text report (message, place, thread, version, OS, backtrace) to `<config dir>/crashes/new/`. It covers panics on any thread; native crashes (signals) aren't caught.
- At the next start a dialog shows the first line and where the report is, with a "Copy report" button. The report then moves to `crashes/`, which keeps the last 10.
- Nothing is sent automatically. "Report issue" copies the report and opens a new GitHub issue on github.com/onionhead0708/kloggr with the start of the report filled in (klogg's `IssueReporter` does the same for exceptions).

**Why:** there is no crash server. A text report is enough for a bug report and needs no extra dependencies.

**Code:** `kloggr_core::crash`, `crate::crash_report`.
