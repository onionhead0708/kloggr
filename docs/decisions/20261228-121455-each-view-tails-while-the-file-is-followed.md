# Each view tails on its own while the file is followed

**klogg:** Follow File is one state for both views (as in glogg). Scrolling either view up, or jumping to a line (also a click on a match in the filtered view, `jumpToMatchingLine`), turns it off for both; Shift+G at the end, or scrolling down there, turns it on again (variar/klogg#211, open for discussion).

**kloggr:**
- Follow (`f`, F10, the Follow button, View > Follow File) says whether the **file** is followed. Only those turn it on or off.
- While it is, each view follows the end on its own. Scrolling a view up, or moving it to another line (Ctrl+L, a click on a match, quick find), leaves that view where it is: new lines don't move it, and the other view goes on showing them. Scrolling it back to the end, or Shift+G, makes it follow again (Shift+G at once, not twice).
- When the file isn't followed, klogg's rules start it: Shift+G at the end, or scrolling down at the end with "follow on scroll".

**Why:** the case asked for upstream: search for errors, keep the matches coming in at the bottom, and read the older lines around one of them in the main view without losing the stream. A view that jumped to the end on each new line while being read would be unusable (owner's decision on #49).

**Code:** `LogView::{check_follow, show_line, set_following}` (`following`, `file_following`), `Crawler::view_follow_changed` (`follow.rs`), `Results::new` (`results.rs`).
