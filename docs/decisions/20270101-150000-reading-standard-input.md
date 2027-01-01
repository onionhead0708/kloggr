# Reading standard input (`command | kloggr -`)

**klogg:** reads files only; it maps them and reads them again on every search, so the input must be seekable. Running a command or reading a pipe was asked for in variar/klogg#232, #482, #716 and #187 and is still open; the maintainer suggested copying the output to a temporary file and following it.

**kloggr:**
- `kloggr -` copies standard input, as it arrives, to a temporary file (`kloggr-stdin-<pid>-<n>/stdin.log` in the system's temporary folder) and opens it in a followed tab named *stdin*; `--name NAME` names the tab instead (the tab can still be renamed, and keeps following). `-` with a terminal as standard input is refused with a message; after `--`, `-` is a file named `-`.
- With kloggr already running, the new launch sends the capture to it (a `\0stdin PATH` line, with an optional `\0name NAME`, in the single-instance message; only capture paths are accepted), then only copies its input until the input ends or the tab is closed.
- Closing the tab deletes the capture and ends the input: the copy stops at its next chunk, which closes the pipe, so the command gets a broken pipe when it next writes. A launch that handed its capture to the running kloggr also exits as soon as the capture is gone. On Windows, a kloggr reading its own standard input can't close it before it exits.
- Captures are temporary tabs: not in the session, recent files or favorites, notes kept in memory, and deleted when kloggr quits.
- **kloggr never runs a command itself** (owner's decision, 2027-01-01): the user's shell does. Open Command Output… is held. If a command dialog is ever built, it runs without a shell by default, a command is never re-run from a session, and never comes from an imported settings bundle.

**Why:** reading a pipe is the common need of the klogg issues, a temporary file keeps the engine's mapped files, and leaving commands to the shell adds no new way to run programs (the owner rejected #59 on security grounds).

**Code:** `kloggr_core::stdin::{create_capture, is_capture, pump, remove, open}`, `kloggr_core::instance::{Capture, Message::stdin}`, `main.rs` `start_stdin`, `copy_stdin`, `copy_stdin_for_another`, `workspace::{open_stdin, Workspace::open_capture}`, `Workspace::close_tab`.
