# Hidden ANSI colour sequences: not in UTF-16, kept by Save to file

**klogg:** Options > "Hide ANSI color sequences" removes `ESC [ … m` and `ESC [ … K` from every decoded line (a prefilter), so they are neither shown nor searched. Save to file writes the decoded lines, so without them.

**kloggr:**
- Same option (View tab, now Options > View > ANSI colours > Hide, or Show colours, which also draws them: see the 2026-12-28 entry) and the same pattern; lines are shown, searched, copied and quick-found without the sequences.
- Only ASCII-compatible encodings: in UTF-16 files the sequences stay.
- Save to file copies the file's bytes (see the Save to file entry), so the sequences stay in the saved file.

**Why:** the stripping works on the raw bytes, before decoding, which keeps the fast UTF-8 search path; in UTF-16 the escape is two bytes and such logs are rare. Save to file is an exact copy by design.

**Code:** `LogFile::{text_line, text_lines, with_hide_ansi}`, `Crawler::set_hide_ansi`.
