# kloggr user guide

kloggr is a fast log viewer for very large files. It is a Rust rewrite of
[klogg](https://github.com/variar/klogg), and this guide is adapted from
klogg's documentation.

## Getting started

Start kloggr from the desktop menu, or from a terminal with the file to open:

```
kloggr /var/log/syslog
```

On macOS, files can also be opened from Finder with **Open With > kloggr**.

On macOS the **kloggr** menu has About kloggr, Settings… (the Options, ⌘,), Services,
Hide kloggr (⌘H), Hide Others (⌥⌘H), Show All and Quit kloggr (⌘Q), as in other Mac apps; elsewhere, Options… is in the Tools menu and the File
menu ends with **Exit** (Windows) or **Quit** (Linux).

Several files can be given; `-f` (`--follow`) follows them. If kloggr is
already running, the files open in its last active window instead, and the
new launch exits; `kloggr -m` (`--multi`) starts a separate kloggr.
`kloggr --last-mb 100 big.log` opens only the last 100 MB of the files given
(in a new kloggr, as with `-m`; see **Showing part of a file**).
`kloggr --help` lists the options.

`kloggr -` reads the output of a command, as it comes:

```
kubectl logs -f deploy/orders | kloggr -
adb logcat | kloggr - --name "phone log"
```

The output opens in a followed tab named *stdin*, or the name given with
`--name`; the tab can be renamed later (right-click it) and keeps following.
kloggr keeps the output in a temporary file while the tab is open, and
deletes it when the tab closes. Closing the tab also ends the input: the
command stops the next time it writes (as with `command | head`). If kloggr
is already running, the tab opens there and the new launch only passes the
output on until then. kloggr never runs the command itself: your shell does.

Started without files, kloggr reopens the files that were open when it was
last closed, with their marks, search and view settings, search limits and
results tabs. Each results tab gets its search back: the current tab's search
runs once the file is indexed, and another tab's when it is first shown (turn
off **Options > General > Run the restored searches** to only bring back the
tabs and their patterns, for very large files). Files given on the
command line start a new session instead; `-s` reopens the last one as well,
and `-n` never does. With no file open, the window has an **Open File…**
button and lists the recent files and the favorites: click one to open it.

**File > Sessions** keeps sets of files under a name, for the logs of one
project or one system. **Save Session As…** saves the window's tabs, with
the same state as the last session (marks, searches, results tabs, search
limits), under a name; a name already used asks before replacing it. Each
saved session is listed in the menu with its number of files: choosing it
opens its files in a new window. **Remove Session…** deletes one.
`kloggr --session NAME` opens a saved session at startup instead of the last
one, or in a new window of the kloggr already running. The sessions are files
in the `sessions` folder of the settings folder.

**Help > Documentation** shows this guide, with its contents on the left
(click a heading to show it at the top) and Ctrl+F to find text in it (Enter and
Shift+Enter, or F3 and Shift+F3, go to the next and previous match).

The window has two views. The top one, the *main view*, shows the file. The
bottom one, the *filtered view*, shows the result of the search typed in the
bar between them. Lines that match are listed in file order and get a bullet
in the margin of both views.

![The main window: the file at the top, the lines matching ERROR|WARN below, and the overview bar on the right](screenshots/main-window.png)

The status line at the bottom shows the file's name (hover over it for the
full path), size, modification time, number of lines and encoding, or the progress of indexing, searching and
saving. On the right it shows where the selection is (the line, and the
column you clicked; for part of a line, how many characters are selected;
for several lines, how many) and how long ago the file last changed
("changed 12 s ago", for up to a day). Then come the search's count
("259 matches found", or its progress) and **Export result ▾**, which gets
the search results out:

- **Export to Clipboard** and **Export to File…** take every row of the
  results view.
- **Export Selection to Clipboard** and **Export Selection to File…** take
  only the selected lines; their labels say how many ("(7 lines)"). They are
  greyed while nothing is selected.
- **HTML with the colors:** in the save dialog of either *to file* item,
  give the file a name ending in `.html` (or `.htm`). kloggr then writes a
  web page with the colors you see: highlighters, color labels, line
  colors and ANSI colors, on the view's text and background colors. It
  has no line numbers. Open it in a browser or attach it to a ticket. Any
  other name saves the lines as text. The next save suggests the type you
  chose last. The same works for **Save to File…** in the main view's
  right-click menu. Lines longer than 256 KiB are written without colors,
  as the view shows them.

A pattern with an error turns the search box's border red, and the status
line says what is wrong (hover over it for the whole message).

## Opening files

- **File > Open…** (Ctrl+O), or **File > Open Recent**.
- Drop files from the file manager on the window.
- Give the file on the command line.
- **File > Open from Clipboard** (Ctrl+V in a log view) opens the text on the
  clipboard as a temporary file.
- **File > Open from URL…** downloads a file over http or https (the URL on
  the clipboard is offered; **Open** stays disabled until the text is a URL)
  and opens it. The status line shows the
  progress; Esc cancels. Compressed downloads are extracted like local ones.
  See **Files from URLs** below for following a URL and downloading only its
  end.

- **File > Open Last ▸ Last 10 MB… / 100 MB… / 1024 MB…** opens only the
  end of a file (see below). The sizes are set in **Options > File > Open
  Last sizes**.

Temporary files (from the clipboard, standard input, downloaded, or
extracted from archives) are removed when kloggr closes, and are not
remembered in the session or the recent files.

Each file opens in its own tab; drag a tab to move it. Ctrl+1 to Ctrl+8
show the first eight tabs,
Ctrl+9 the last one, and Ctrl+Tab / Ctrl+Shift+Tab cycle through them.
With **Options > View > Ctrl+Tab: most recently used first**, Ctrl+Tab goes
to the tab used before instead; keep Ctrl held and press Tab again to go
further back. Middle-click closes a tab; **Options > View > Close buttons on
the tabs** hides the × buttons, against closing files by mistake.
**View > Opened Files** lists the open files; its **Switch to File…**
(Ctrl+Shift+O) shows each tab's name in bold with its folder after it, and
filters them on both as you type (`*` and `?` are wildcards). The
tab's context menu renames the tab, copies the file's path, opens its folder
and closes tabs. Its **Move to New Window** and **Move to Window ▸** take the
tab to another kloggr window with everything it had: its marks and notes, its
search and results tabs, context lines, Whole records, Keep results, the
Exclude field, search limits, line colors, color labels, follow mode, name,
current line and scroll position. The file isn't read again; the searches run
again in the new window. If that window already shows the file, its tab is shown instead and
gets the moved tab's marks and notes; its own search, line colors and color
labels stay. **File > Close Others** closes every tab but the current one;
it, **Close to the Left** and **Close to the Right** can be given keys in
**Tools > Options… > Shortcuts**.

### Showing part of a file

For very large files, or to start afresh on a log that keeps growing, a tab
can show only part of its file. The lines are numbered from 1 where the part
starts. A muted header at the top of both views says what is left out, for
example `⋯ 9.9 GiB skipped · Show whole file` or `⋯ 2,481 earlier lines
not shown · Show whole file`. The header is not a line: it has no number, and it isn't
searched, selected or copied. The tab's name gets a suffix (`app.log [last
100 MB]`, `deploy.log [from line 2,482]`), and the status line says what is
shown.

- **File > Open Last** opens the last N MB of a file. The part starts at the
  first whole line in them, so no line is cut. Only that part is indexed, so a
  file of hundreds of GB opens in seconds. A file no larger than N MB opens
  whole. Used on a file that is already open, it shows that file's end.
- **Clear Before This Line** (right-click a line) hides the lines above it.
  **Edit > Clear All Lines So Far** hides every line shown, so that only the
  lines written next appear: the usual case while following a log. Nothing
  is read again, and the file is not changed. Marks, line colors, separators
  and search limits move with their lines. The search runs again on the lines
  left, and other results tabs are closed.
- **View > Show Whole File** (or the header's **Show whole file**) indexes
  the whole file again. The marks and line colors come back on their lines,
  also those that were hidden.

Following works as usual: new lines are added after the part. If the file
is truncated or rotated, Open Last shows the end of the new file, and a
cleared view shows the new file whole. The part is kept in the session.
After a restart, a cleared view is used again only if the file still has the
same bytes before the cut; otherwise the whole file opens, and the status
line says so.

**File > New Window** opens another window, with its own tabs. kloggr
reopens every window that was open when it closed, at the same size and
place; closing one window while others stay open forgets its tabs.
**View > Full Screen** (F11) toggles full screen; maximizing and minimizing
can be given keys in **Tools > Options… > Shortcuts**.

### Favorites

**Favorites > Add to Favorites** keeps the current file in the Favorites
menu, for files you open often that drop out of the recent files.
**Remove from Favorites…** asks which one to remove.

### Archives and compressed files

kloggr opens compressed files (gzip, bzip2, xz, lzma) and archives (zip, 7z,
tar, also compressed) by extracting them to a temporary folder. When an
archive holds several files, a list lets you choose which ones to open. The
extracted files are removed when kloggr closes. **Options > File** sets
whether kloggr extracts them, and whether it asks first.

### Files from URLs

**File > Open from URL…** asks for the URL, and:

- **Follow (keep fetching new data)** keeps the file up to date after it is
  downloaded. Every few seconds (**Options > File > Files from URLs: check
  every**, 5 s by default) kloggr asks the server only for what was added,
  and the new lines appear as in a followed local file. If the file on the
  server was truncated, rewritten or rotated, kloggr downloads it again; the
  marks and search results go, as when a local file is rotated. A server
  that can't send parts of files (most can) would need the whole file each
  time: kloggr stops following it instead, and says so in the status line.
  A URL that keeps sending, such as a live log stream (Azure App Service's
  `logstream`, for example), opens at once and grows as the lines arrive.
- **Download: Whole file / Last 10 MB / …** downloads only the end of a large
  file (the sizes of **File > Open Last**), from its first whole line. A
  server that can't send parts sends the whole file, and the status line
  says so.

The status line says where the file came from and what kloggr is doing:
`app.log — 6.1 MB — … — following https://logs.example.com/app.log,
checked at 10:21:05`. **View > Reload** (F5) downloads a followed file again,
or connects to a stream again (also while it still arrives), starting a new
copy. **Edit > Clear File** empties the copy; following goes on with only
the lines added after it. Closing the tab stops following.

A user name and password in the URL (`https://user:password@host/…`) are
sent to the server, and a token in it (`?sig=…`) is kept. The URL is never
saved: the tab is temporary, like any download, and the status line,
tooltips and log file show it without the user name, password and the part
after `?`. Sites that need other headers or a login page aren't supported:
read them with `curl … | kloggr -` (see **Getting started**).

### Remote files

kloggr opens local files, standard input and http(s) URLs. It has no SSH,
SFTP or FTP client of its own: your own tools reach the server, with your
SSH configuration, keys, agent, jump hosts and host-key checks, and kloggr
shows what they give it.

**Over SSH, followed:** run `tail` on the server and read its output with
`kloggr -` (see **Getting started**):

```
ssh web1 tail -F -n +1 /var/log/nginx/access.log | kloggr - --name "access.log @ web1"
```

`-n +1` starts at the first line; `-F` keeps following the file when it is
rotated on the server. For a very large file, take only its end:
`tail -F -c 100M` (or `-c 104857600` where `tail` has no size suffixes).
Closing the tab ends `ssh`. The copy is a temporary file, deleted when the
tab closes.

**Over SSH, as a folder:** mount the server's folder with sshfs (Linux;
macOS with macFUSE; SSHFS-Win on Windows) and open the files in it:

```
sshfs web1:/var/log ~/mnt/web1 -o reconnect
kloggr -f ~/mnt/web1/nginx/access.log
```

Mounts don't send change notifications, so turn on **Options > File >
Check files at an interval** to follow files there.

**Over FTP:** `curl -s ftp://ftp.example.com/logs/access.log | kloggr -`
(add `-u user` to be asked for the password, or put the login in
`~/.netrc`). FTP
sends the password and the file unencrypted; prefer SSH where the server
has it.

### Encodings

kloggr detects the encoding of a file (UTF-8, UTF-16, and the common legacy
encodings). If the guess is wrong, pick the encoding from the **Encoding**
menu; **Auto** goes back to the detected one. The choice is remembered for
the file. **Options > File > Encoding of new files** sets the encoding
of files opened for the first time instead of detecting it.

Right-to-left text (Hebrew, Arabic) reads right to left within each line,
which itself reads left to right. Selecting and highlighting follow the
characters where they are drawn.

## Searching

Type a pattern in the search bar and press Enter. From left to right, as in
klogg, the bar has: the menu of the lines shown below (see Marks), the
context lines and **Whole records** (see below), the option buttons, **Filters**, the search box joined to its **✕** (clear the search box; the results
stay) and its **▾** (recent searches, in a list as wide as the box), **Search** with its drop-down
arrow (Stop while a search runs) and **Pin**; then kloggr's **Exclude** button, **Follow** and the
three separator buttons (see Live files). The buttons are icons; each one's
tooltip names it. The
option buttons choose how the pattern is read; a button that is on has a
blue frame and background:

| Button | Meaning | Key |
|---|---|---|
| Aa | Case sensitive | Alt+4 |
| .\* | Regular expression (otherwise plain text) | Alt+5 |
| ≠ | Inverse: show the lines that do *not* match | Alt+6 |
| && | Boolean combinations (see below) | Alt+7 |
| Circular arrow with clock hands | Auto-refresh: search new lines as the file grows | Alt+8 |
| Pin | Keep results: the next search opens a new results tab | Alt+9 |
| Funnel with a cross | Exclude: shows a second field under the search box | |

With **Exclude** on, a second field appears under the search box: lines
that match it are left out of the results. For example, search `ERROR` and
exclude `timeout|token` to see the errors that are neither timeouts nor
token problems. The Exclude field follows the Aa and .\* buttons, is never
a boolean expression, and works with any search (regular expression, plain
text, boolean, Inverse). Enter in either field searches. Turning Exclude off
hides the field and excludes nothing; its text stays for the next time.
A results tab remembers its exclusion.

### Search in all open files

The arrow on the right half of the **Search** button opens a menu with
two more ways to search. **Search in All Open Files** runs the search in
the search bar, with its options and exclusion, in every open tab of the
window. The tab you are in searches as Search does. Each other tab shows
its match count after its name (*…* while it searches), so you can see
which files have it; the count goes when you show the tab. By default each
other tab that has searched before keeps its search and gets a new results
tab for this one. Turn off **Options > General > Search in All Open Files
opens new results tabs** to replace each tab's current search instead. The
command is greyed while one file is open or the search box is empty, and
has no shortcut: Ctrl+Shift+F focuses the search box, as in klogg.

### Search within results

The same menu has **Search Within Results**: it searches the current results tab's matches
for the text in the search box, and shows what it finds in a new tab, like
`grep Timeout | grep orders`. For example, search `Timeout`, then type
`orders` and choose Search within results: the new tab, *Find "orders" in
"Timeout"*, lists the timeouts that mention orders, with their line numbers
in the file. A click on one shows it in the main view, as for any result.
Search within results again from that tab to narrow it further.

The new tab is a snapshot. It doesn't change when the first tab's search
changes, and auto-refresh doesn't add the lines appended to the file.
Searching again in it (Enter) replaces its own search and still searches
within the earlier ones. The session keeps it, with the searches it was
made from. The command searches the matches only, not the context lines or
marks, and is greyed while a search runs, when the tab has no matches, or
when the search box is empty. It has no shortcut; one can be set in
**Options > Shortcuts**.

### Context lines

The **↑** (before) and **↓** (after) fields after the lines-shown menu show
that many lines before and after each match in the filtered view, like
`grep -B` and `-A`. Context lines are drawn dimmed, without a bullet
(highlighters still color them), and a thin line separates groups that
aren't next to each other in the file. They change the view at once, also
while following a file; the match count and the overview bar count only the
matches. With **Marks** shown alone there is no context. Lines hidden
from the main view (**Hide matching lines**, below) don't count: After 3
shows the next three shown lines. Empty is 0; a value that isn't a number
from 0 to 99 gets a red border and the last good one stays in use. The
fields start from **Options > General > Context lines**, apply to every
results tab of the file, and are not saved with the file or the session.

### Whole records

Many logs write one event over several lines: a line starting with a date,
then lines without one, such as a stack trace. Click the **Whole records**
button (a bracket around lines, before Aa in the search bar) and each match
shows its whole *record* in the filtered view: from the line starting with a
date to the next such line.

The first click opens a small window under the button:

```
 Record start (regex)         [^\d{4}-\d\d-\d\d[ T]\d\d:\d\d    ]
 Longest record (lines)       [1000 ]
 ☐ Use as default                        [Cancel] [Show records]
```

**Show records** (or Enter) turns it on and searches again; **Cancel** (or
Esc) changes nothing. A pattern that isn't a valid regular expression, or a
count out of range, gets a red border and Show records can't be clicked.
While it is on, the button's tooltip shows the record start in use; a click
turns it off at once, and a right-click opens the window again to change the
values.

```
2026-12-30 11:02:44,120 ERROR [worker-2] Order 4471 failed      ● the match
java.lang.IllegalStateException: stock is negative for item 88    dimmed
    at com.example.orders.Stock.take(Stock.java:52)               dimmed
Caused by: java.sql.SQLException: deadlock detected               dimmed
2026-12-30 11:02:44,301 INFO  [worker-2] Order 4472 placed       next record
```

It works both ways: searching `deadlock` shows the same record from its
first line. The other lines of a record are drawn dimmed, like context lines,
and the status bar adds how many lines the results show ("1 match found
(4 lines)"); the match count counts the matching lines only. While following
a file, new lines that continue the last record are added to it.

- **Record start (regex)** is the regular expression a record's first line
  matches. The window starts from the values used last in this run, or from
  **Options > General**, with the same two fields, which keep
  the defaults; tick **Use as default** to save the values there. The
  default, `^\d{4}-\d\d-\d\d[ T]\d\d:\d\d`, is
  a line starting with a date such as `2026-12-30 11:02` or
  `2026-12-30T11:02`. For other logs, for example: `^\[\d{4}-\d\d-\d\d`
  for `[2026-12-30 …]`, `^[A-Z][a-z]{2} [ \d]\d \d\d:` for syslog's
  `Dec 30 11:02:44`, `^\d\d-\d\d \d\d:\d\d` for Android logcat.
- **Longest record (lines)** (1,000 by default) cuts a record there.
- A line with no record start in the 1,000 lines before it, or past the
  cut, is shown alone; in a file where no line matches the record start,
  Whole records changes nothing.
- The search pattern still matches one line at a time: `Exception.*deadlock`
  doesn't match across the lines of a record (search either word), and
  highlighters color line by line.
- The button applies to every results tab of the file and starts from
  **Options > General > Whole records**, off by default; like the context
  fields, it and its values are not saved with the file.

The search pattern's matches are highlighted in light blue in both views
(quick find's in yellow); **Options > General > Match highlight color**
changes it.

Clicking a results tab shows its results again and puts its pattern and
options back in the search bar. Selecting a result shows its line in the
main view, scrolled sideways to the first match on it.
**Options > General > Focus the results after a search** moves the focus to
the filtered view after Enter, so the arrow keys go through the results.

Regular expressions use the syntax of Rust's
[regex](https://docs.rs/regex/latest/regex/#syntax) crate, which is close to
Perl's but has no look-around and no back-references. Alternation is the
most useful feature for logs:

```
Entering (Open|Close)Connection
```

lists the opening and closing calls together, so an open without a close
stands out.

While you type, earlier searches that start with the same text are offered
under the search box: Down and Up choose one, Enter or a click searches for
it, Esc closes the list. The arrow at the end of the search box lists all
earlier searches. **Filters**
lists the predefined filters, and **Save Search as Filter…** in it saves the
current search as one.

### Boolean combinations

With &| on, the pattern is a combination of sub-patterns:

| Operator | Meaning |
|---|---|
| `"x" and "y"`, `"x" & "y"` | both match |
| `"x" or "y"`, `"x" \| "y"` | either matches |
| `not("x")`, `!"x"` | does not match |
| `xor`, `nand`, `nor`, `xnor` | as in logic |

Each sub-pattern follows the other buttons (regular expression or plain
text, case). Inside a sub-pattern, `\"` stands for a quote. The matches of
the sub-patterns are highlighted in the text, except those under `not`
(or `nand`, `nor`), which only reject lines.

A sub-pattern that is one word needs no quotes: `error and not timeout` is
the same as `"error" and not "timeout"`. A word is anything without spaces
and without `"`, `(`, `)`, `&`, `|` or `!`, so regex pieces such as `\d+s`,
`^WARN` or `db:` work too. Quote a sub-pattern that has a space or one of
those characters (`"connection refused" and not "retry 2"`, `"token!"`), or
that is one of the words `and`, `or`, `not`, `nand`, `nor`, `xor`, `xnor`.
`ERROR|WARN` means `"ERROR" or "WARN"`.

### Marks

Click the margin in front of a line, or select lines and press `m`, to mark
them. Marks show in the filtered view with the matches. `[` and `]` jump to
the previous and next mark. **Options > View** chooses the color of the
marks, can color the background of marked lines too, and chooses the
color of the selection. Marks belong to the file: every results tab shows
the same marks, and a mark set or removed in one tab is set or removed in
all of them.

The menu at the left of the search bar (or `v`, Alt+1, Alt+2, Alt+3) chooses
what the filtered view shows: marks and matches, only marks, or only
matches.

### Search limits

Right-click a line and choose **Search Limits > Set Search Start** or **Set
Search End** to search only part of the file. Lines outside the limits are shown dimmed.
**Clear Search Limits** searches the whole file again.

### Quick find

Ctrl+F opens a find bar that looks for the next occurrence in the current
view without changing the search. In the log views, `'` and `"` start a quick
find forward or backward, `n` and `N` (or F3 and Shift+F3) repeat it, and
`*` / `.` and `/` / `,` look for the next or previous occurrence of the
selected text. At the end (or start) of the file it stops, unless
**Options > General > Quick find > Wrap around** is on: then it goes on
from the other end and says so. The bar shows which occurrence is selected
and how many there are ("3 of 1016"; they are counted in the background, so
a large file shows "3 of …" for a moment), and marks the pattern in red when
it isn't found. Counting stops at 10000 occurrences ("3 of 10000+"); change
the limit in **Options > General > Quick find > Count up to**, or
run a search to see them all.

![Quick find for "timeout", at the second of 80 occurrences](screenshots/quick-find.png)

### The overview bar

The bar at the right of the main view shows where the matches (red) and marks
(blue) are in the whole file. Click or drag in it to scroll there. Hovering
over a line's margin in the filtered view flashes its place in the overview.

### Predefined filters

**Tools > Predefined Filters…** edits filters you use often. Each has a name,
an optional group, a pattern, and whether the pattern is a regular expression;
**Add** adds a row and puts the cursor in its name. The arrow buttons move a
filter up or down, the bin removes it, and **Sort by group** puts the filters
of each group together. **Import…** and
**Export…** read and write klogg's filter files (`.conf`). With groups,
**Export…** offers all the filters or a single group, to share a "Network"
group with your team, say. A filter's group is saved in the file too: kloggr
reads it back, and klogg ignores it. When the list
isn't empty, an import asks whether to **add** the imported filters to it
(those whose pattern is already there are skipped) or to **replace** it; OK
keeps the result. Checking filters
in the **Filters** drop-down builds the search from them; several checked
filters are combined with "or". Filters without a group come first, then a
submenu for each group with its filters. **All of "Network"**, at the top of a
group's submenu, checks all its filters, or unchecks them when they are all
checked; the submenu's title shows how many are checked, such as
**Network (2/3)**. With **Boolean** on, a filter whose pattern is
itself a boolean combination, such as `"error" and not("timeout")`, is used as
it is, in parentheses; other filters are put in quotes.

## Moving around

The keys follow *vi* and *less*. All shortcuts can be changed in
**Tools > Options… > Shortcuts**. In a text box, such as the search or quick
find box, Ctrl+C, Ctrl+X and Ctrl+V copy, cut and paste its text.

| Keys | Action |
|---|---|
| arrows, `j` `k` `h` `l` | move the selection, scroll left or right |
| \[number\] `j` / `k` | move the selection that many lines |
| PageUp / PageDown | scroll a page, moving the selected line with it |
| `^` / `$`, Home | start or end of the selected line |
| \[number\] `g` | go to that line, or the first one |
| Ctrl+Home, Ctrl+End, Shift+G | first or last line |
| Ctrl+L | go to line… |
| `f`, F10 | follow the end of the file (like `tail -f`) |
| `m`, `[`, `]` | mark, previous mark, next mark |
| Ctrl+Enter, `{`, `}` | insert a separator, previous separator, next separator |
| `+` / `-` | make the main view bigger or smaller |
| `w` | text wrap |
| Ctrl+H | hide the matching lines, or show them all (see View menu; Ctrl+H on macOS too) |
| Space | switch between the main and filtered views |
| Ctrl+S | focus the search box |
| F5 | reload the file |
| Esc | stop the search, or the loading |

Shift or Alt + mouse wheel scrolls horizontally. The horizontal scrollbar
appears only when a line is wider than the view (never with text wrap), and
the views show only whole rows.
Ctrl + mouse wheel (Cmd on macOS)
makes the font bigger or smaller, one point per notch; the size is kept in
**Options > View**.

## Live files

kloggr watches the open files with the system's change notifications. On
network shares and some mounts these don't arrive, and macOS sends them only
when the program writing the file closes it: turn on **Check files at
an interval** in **Options > File** (on by default on Windows and macOS).
Standard input and files from URLs are always checked, at least every second.
When a file grows, the new lines appear;
with auto-refresh on, they are searched too. When a file is truncated,
rewritten or rotated, kloggr indexes it again and drops the marks and
search results. Checking at an interval looks at the file every second by default.

You can tell what changed in a file you aren't looking at:

- A tab in the background gets a blue dot when its file grows, and a **red
  dot** when its auto-refreshed search finds new matches. Showing the tab
  removes the dot.
- The status bar says **● 3 new matches** (in red) when an auto-refresh finds
  matches you haven't seen yet: in another tab, or while the results view is
  scrolled away from its end. Click it to show the first of them in both
  views. Matches that arrive while the results view shows its end, in the
  active window, are counted as seen. A new search clears the count.
- While the window is in the background, new matches put a **●** before
  its title (shown in the taskbar and Alt+Tab), and the window asks for
  attention once: the taskbar entry flashes, or the Dock icon bounces on
  macOS. Both stop when the window is active again. Turn them off with
  **Mark the window title** and **Flash the taskbar** in **Options >
  General > New matches in the background**. Some Wayland desktops ignore
  the request for attention.

`f` (or the **Follow** button) follows the end of the file as it grows; the
button shows whether the file is followed. While it is, each view stays at
the end and shows the new lines. Scrolling one view up, or moving it to
another line (a click on a match moves the main view), leaves that view
where it is while the other one goes on showing the new lines; scrolling it
back to the end, or Shift+G, makes it follow again. `f` again stops
following the file. When the file isn't followed, scrolling down at the end,
or Shift+G at the end, starts following (**Options > File** can turn off the
scrolling part).

A **separator** marks a moment while following: **Ctrl+Enter** (Cmd+Enter
on macOS), the separator button in the search bar or **View > Insert
Separator** draws a green line under the current last line, in both views
and on the overview bar, so the lines written after it stand out. `}` and `{`
(or the arrow buttons next to it) go to the line after the next or previous
separator. Separators are only on screen: the file isn't changed, and they
go when the tab is closed, with **View > Clear Separators**, or when the file
is replaced.

**View > Reload** (F5) indexes the file again, keeping the marks on lines
the file still has and running the last search again. **View > Stop** (Esc)
stops a search; while a file is loading, it closes the tab.

### Watch list

**Tools > Watch List…** keeps patterns that kloggr checks in the lines
added to the open files, whether they are followed or not, and what to do
when one matches. Each row has:

| Column | Meaning |
|---|---|
| On | The watch is checked |
| Pattern, Regex, Aa | The text to find: plain text unless Regex is ticked; Aa is case sensitive |
| Files | Which files it applies to: empty for all, or globs separated by `;`, such as `*payments*.log`. A glob without `/` is matched against the file name, one with `/` against the whole path |
| Stop follow | Follow stops, with the first matching line selected in the main view |
| Mark line | The matching lines get a mark (at most 10,000 per file until kloggr restarts) |
| Mark tab | The red tab dot, the **● N new matches** badge and the title mark, as for new search matches above |
| Notify | A desktop notification with the file, the watch and the line. The next match of the same watch in the same file replaces it, with "+N more". Clicking it shows the line in its tab |

When a watch matches, the status bar also says *Watch "ERROR" matched line
9912*; click it to show the line. Only new lines are checked, never a file
as it is opened, and not again on **View > Reload**. A file that is
rotated or rewritten is new content: it is checked once from its start
after it is indexed again. A last line still without its line feed is
checked when it is complete.

The list is the same for every file and window, saved in `watch.toml` in
the configuration folder; **Import…** adds the watches of a file written
by **Export…** that aren't in the list yet. To pause it for one file,
untick **Watch This File** in the tab's right-click menu; the lines added
while it is paused are not checked later. The session remembers it.

On macOS, the first notification asks for permission, and notifications
only appear for the installed app, not `cargo run`. On Linux they need a
notification service, which the usual desktops have.

## Selecting and copying

Click and drag to select text, Shift+click to extend, double-click to select
a word. Ctrl+C copies, Ctrl+Shift+C copies with line numbers. Copying more
than 64 MiB asks first, and more than 1 GiB is refused.

**Lines that aren't next to each other:** Ctrl+click (Cmd+click on macOS) a
line to add it to the selection, or to take it off if it is already
selected. Ctrl+Shift+click (Cmd+Shift+click) adds the lines from the last
one clicked. Copy, Send to Scratchpad, Mark, Color Lines, Save Selected to
File and Open Selection in New Tab take every selected line, in order.
The status line counts them ("5 lines selected"). A plain click selects one
line again.

**A block of columns** (as in Sublime Text):
- Linux and Windows: drag with Shift and the right mouse button.
- macOS: drag with Option (⌥) and the left mouse button.
- Windows and macOS: drag with the middle mouse button.

The block is the columns between where the drag started and where it is,
on each of those lines. Copy and Send to scratchpad take only those columns,
one line each (a shorter line gives what it has). The other items, such as
Mark or Save selected, use the block's whole lines. The status line shows
its size ("3 lines × 12 columns selected"). A Shift + right click without a
drag still opens the menu.

Right-click a line for more. A right click outside the selection selects the
clicked line first; inside the selection it is kept.

- **Save > Save to File…** (main view) writes the visible lines to a new file;
  **Save Selected to File…** only the selected ones. In the results view, use
  **Export result** in the status line.
- **Add to Search**, **Exclude from Search** and **Replace Search** change
  the search pattern with the selected text.
- **Send to Scratchpad** and **Replace Scratchpad** copy the selection to the
  scratchpad.
- **Open Selection in New Tab** opens the selected lines in a new,
  temporary tab, without the clipboard's size limit. The tab is named after
  the lines (`app lines 1200-1203.log`, or `app 12 filtered lines.log` from
  the filtered view), its lines are numbered from 1, and it isn't reopened
  at the next start. It has no default key; one can be set in
  Options > Shortcuts.
- **Selection > Set Selection Start** and **Set Selection End** select a range
  of lines that is too long to drag.

To copy lines that aren't next to each other, mark them (`m`, or a click in
the margin), show only the marks in the filtered view (Alt+2, or the menu at
the left of the search bar), select them there with Ctrl+A and copy with
Ctrl+C.

## Edit menu

- **Copy**, **Select All**, **Find…** and **Go to Line…**, as above.
- **Copy Path** and **Open Containing Folder** for the current file.
- **Open in Editor** opens the file in the editor set in **Options > File >
  External editor**, or else in the system's default application. The editor
  is a command line: `{file}` is replaced by the file's path and `{line}` by
  the selected line's number; without `{file}` the path is added at the end.
  Quote words that contain spaces with `"…"` or `'…'`. Examples:
  `code -g {file}:{line}`, `notepad++ -n{line} {file}`,
  `"C:\Program Files\Notepad++\notepad++.exe" -n{line} {file}`,
  `gnome-text-editor`, `open -a TextEdit` (macOS). If no editor is set and
  the system's default application for the file is kloggr itself, kloggr
  says so and offers to open the options.
- **Clear File…** (Ctrl+X) empties the file on disk after asking. This
  can't be undone. A byte-order mark at the start of the file (UTF-8,
  UTF-16) is kept, so what is written next is read in the same encoding.
  The prompt also offers **Clear View Only**, which only hides the lines, like
  **Clear All Lines So Far**.
- **Clear All Lines So Far** hides the lines shown so far and keeps the file
  (see **Showing part of a file**). It has no key;
  one can be set in **Tools > Options… > Shortcuts**.

## View menu

Turns the overview, line numbers in each view, and text wrap on or off.
**Freeze Columns** keeps the start of each line in place while scrolling
horizontally; drag the separator to choose how many columns. Text wrap
shows long lines over several rows (at most one screen per line).

### Hide matching lines

**View > Hide Matching Lines…** opens a bar above the main view: type a
pattern, such as `DEBUG|heartbeat`, and press Enter. The main view leaves
out every line that matches, so the rest of the log reads in order without
the noise.

```
 Hide lines matching: [DEBUG|heartbeat   ] Aa .*  ☐ Search hidden lines  [Hide]  1,402 lines hidden  ✕
 1202  2026-12-30 10:02:11.120 INFO  [http-7] GET /api/orders 200 12ms
 ─────────────────────────────────────────────────────── 1 hidden line ──
 1204  2026-12-30 10:02:11.502 WARN  [http-9] slow query: 1840ms orders.find
```

- A thin line, labelled "1 hidden line" or "N hidden lines" at the right,
  shows where lines are left out, and the line numbers jump.
- **Ctrl+H** (Ctrl+H on macOS too, where Cmd+H hides the application), or
  the bar's **Hide** button, shows every line again and hides them again,
  without searching anew. **✕** shows every line and closes the bar; the
  pattern stays for Ctrl+H.
- **Aa** and **.\*** are the pattern's case and regular expression options,
  as in the search bar.
- **The search skips hidden lines**: the results list only the lines
  shown, and the status bar says how many matches it left out, for example
  "0 matches found (1,402 in hidden lines)". Tick **Search hidden lines** to
  find them too; opening such a result shows its line in the main view.
  With **Whole records**, a record leaves out its hidden lines too, in the
  results and in the "(N lines)" count; with Search hidden lines ticked,
  records are shown whole. Context lines are the lines shown too: After 3
  shows the three shown lines after each match, skipping the hidden ones.
- Quick find, Go to Line and copying work on the lines shown; Go to Line on
  a hidden line selects the next one shown.
- While following a file, new lines are checked as they arrive.
- The pattern, Hide and Search hidden lines are kept per file in the
  session.

"Hidden" is used only for these lines. The header of a tab showing part of
a file says "earlier lines not shown" instead (see Showing part of a file).

## Table mode

**View > Table Mode** (**Ctrl+Shift+T**, Cmd+Shift+T on macOS) shows the
main view as a table: each line's time, level, logger and message in
columns under a header. kloggr picks the format from the file's lines (or
from a format's file patterns), and the strip above the table says which,
next to the search bar:

```
 Format: [Auto: logback / log4j ▾]  [Columns ▾]  [Reset]  [search bar   ]
 258 of 5216 rows · 1 filter · Clear Filters             [ ] Fold stack traces
        time                     level ⏷ logger                message
        [Filter              ]  [ERROR|INFO] [Filter      ]  [Filter        ]
   1202 2026-12-30 10:02:11.120  INFO   c.e.api.OrderController GET /api/orders 200 12ms
   1203 2026-12-30 10:02:11.502  ERROR  c.e.db.Pool            Timeout after 30000 ms
   1204 java.lang.IllegalStateException: pool exhausted
   1205     at c.e.db.Pool.take(Pool.java:88)
```

![Table mode: the sample log in time, level and message columns, the search "ERROR|WARN" keeping 408 of 19,600 rows, the filter boxes under the header, a stack trace across the columns under its row, and quick find's "timeout" highlighted in a cell](screenshots/table-mode.png)

- **Lines that don't split**, such as a stack trace, belong to the row
  above and are drawn whole, across the columns. **Fold stack traces**, at
  the right of the strip, shows each row's first line only, with "+3 lines"
  at its right; the lines come back when it is off.
- **Format ▾** chooses another format, or **Auto**. **Manage Formats…**
  opens the Table Formats dialog (below).
- **Columns ▾** shows or hides columns. **Table Columns…** (also in the
  Tools menu) sets their order and widths. **Reset** gives back the
  format's own columns.
- In the header, drag a column's right edge to change its width, and
  double-click the edge to fit it to the values. Drag a column name to move
  the column. Right-click the header to sort, list the column's values,
  hide a column, fit its width, edit its format or reset the columns.
- The columns, their order and widths are kept per format, for every file
  in that format. Table mode and the format chosen are kept per file in the
  session.
- Table mode has no results view: **Export result ▾** in the status line
  exports the table instead (below). The search bar moves
  into the strip, and a search **keeps the rows** with a match in any of
  their lines (a stack trace line too), together with the column filters
  below. Clearing the search box (its ×) shows every row again. Quick find
  (Ctrl+F) goes from match to match, and marks, highlighters and notes work
  on the table as on the lines. When you turn table mode off, the results
  view has your search's matches. Selecting and copying give the original
  lines, in the table's order.
- The time column stays in place when it comes first, as the line
  numbers do; **Frozen Columns** keeps whichever column is first. Text wrap
  is off in table mode.
- A format chosen for a file that was deleted since goes back to Auto.

kloggr comes with formats for logback and log4j, Python's logging, Android
logcat, HTTP access logs, syslog and journalctl, and lines starting with
an ISO 8601 time. `kloggr-grep --csv` and `--tsv` print the same columns
from the command line.

### Filters and sorting

Under the header, each column has a **filter box**. What you type applies
after a short pause (or at once with Enter), and only the rows that pass
every filter and the search are shown:

| Type in a text column | Keeps the rows whose cell |
|---|---|
| `order` | contains "order" |
| `=ERROR` | is exactly "ERROR" (spaces around the cell aside) |
| `!health` | doesn't contain "health" |
| `ERROR\|WARN` | contains either (`=ERROR\|=WARN`: is either) |
| `/time.?out/` | matches the regular expression |

Number columns also take `>500`, `<=10`, `500..2000` and `=200`; time
columns take `>=10:05`, `10:05..10:10` or a full date and time (a time
with no date compares the time of day; `10:05` covers the whole minute).
In those columns, text and `=text` filter the cell's text, as in a text
column. A box grows while you type in it, when its column is narrow.
Match case follows the search bar's **Aa**. A filter that can't be used
has a red border, with the reason in its tooltip, and is left out.

- **Values…** in the header's right-click menu lists the column's values
  with how many rows have them (up to 500 values, from the first million
  lines): tick the ones to keep.
- **Show Filter Row** in the same menu hides or shows the filter boxes;
  the filters stay.
- The line above the table says what is shown: "258 of 5216 rows · 2
  filters · Clear Filters" (past a million, "258 of 10.8 M rows").
- The rows left out aren't marked in the table, unlike the lines hidden
  by **Hide Matching Lines** in lines mode (no gap marker).

**Click a column's name** to sort by it: ascending, then descending, then
back to the file's order. The header shows ↑ or ↓, and ⏷ on a filtered
column. Empty cells and values that can't be read as the column's type go
last either way; rows with the same value keep the file's order; text
sorts by its bytes, with capitals first.

- The **time column** switches between **Newest first** and the file's
  order (Oldest first), at once on any file: it reads the rows backwards.
- Another column's sort reads the whole file once, with its progress in
  the strip (**View > Stop**, Esc, ends it). Up to
  **100,000** rows it sorts them all; past that it shows the top 100,000
  ("Top 100,000 of 2,351,022 rows by ms ↓"). Change the number in
  **Tools > Options > View > Sort up to** (1,000 to 10,000,000).
- **File Order**, in the strip or the menu, goes back to the file's
  order.
- In a sorted table, `]` and `[` go to the next and previous marked row
  as shown; marks on rows that aren't shown (past the top rows, filtered
  out or folded) are skipped.
- **View > Stop** during a sort or a filter keeps the rows shown before,
  with their sort and filters.
- While the file is followed, new rows are filtered and sorted into place.
  A line still being written joins the table once it ends. With a search,
  new rows appear once the search has read them: turn on the search bar's
  **Auto-refresh**, or they wait for the next search, as the results do in
  lines mode.

The filters, the sort and the fold are kept per file in the session.

### Exporting the table

**Export result ▾** at the end of the status line writes the table as CSV
or TSV, for a spreadsheet:

- **Export Table as CSV…** and **Export Table as TSV…** ask for a file;
  **Copy Table as TSV** puts the table on the clipboard, ready to paste
  into a spreadsheet.
- **Export Selected Rows as CSV…**, **Export Selected Rows as TSV…** and
  **Copy Selected Rows as TSV** do the same for the rows selected (also
  several ranges, picked with Ctrl+click), in the table's order. The menu
  counts them up to 1,000 rows ("1,000+ rows" past that).
- With no format for the file, the items are greyed.

What is written is what the table shows: a header line with the columns
shown, in their order, then the rows the search and the filters keep, in
the table's order (sorted, newest first or the file's). A row's stack
trace lines go into its message column with line breaks, folded or not.
Hidden lines are left out.

- **CSV** follows RFC 4180 (quotes around cells with commas, quotes or
  line breaks) and starts with a UTF-8 byte order mark, so that Excel
  reads the text right. **TSV** writes tabs, line breaks, carriage returns
  and backslashes in a cell as `\t`, `\n`, `\r` and `\\`, so each row
  stays on one line.
- A log's text is untrusted: a cell starting with `=`, `+`, `-`, `@`, a
  tab or a carriage return could run as a formula in a spreadsheet.
  kloggr writes `'` before such cells, unless they are numbers. **Tools > Options > View > Keep formulas
  from running in exports** turns this off.
- The export runs in the background, with its progress in the status line
  ("saving" or "copying"; **View > Stop** ends it, leaving the file as it
  was). A copy of more than 64 MiB asks first, and more than 1 GiB isn't
  copied: export to a file instead.

### Table formats

**Tools > Table Formats…** lists your formats first, then kloggr's. You
can't change kloggr's formats (they show a lock), but **Duplicate** makes
an editable copy. **Add** starts a new format, and **Delete** removes one
of yours.

- **Files**: glob patterns such as `**/orders*.log`. A file that matches
  always gets this format; other files are detected from their lines.
- **Columns from**:
  - **Regular expression**: each named group is a column, as in
    `^(?P<time>\S+ \S+) (?P<level>\w+) (?P<message>.*)$`.
  - **Separator**: a text such as `|` or `\t` (a tab) between the columns.
  - **Runs of spaces**: spaces and tabs between the columns.

  With a separator or spaces, give the number of columns: the last one
  keeps the rest of the line. A format has at most 64 columns.
- **Lines that don't split** belong to the row above, or are rows of their
  own.
- Each column has a type. **Time** columns take a layout such as
  `yyyy-MM-dd HH:mm:ss.SSS` or `epoch-ms`; with none, the usual layouts are
  recognized. **Hidden** columns aren't shown until you show them.
- The preview below shows how the open file's first lines split, as you
  type. An error, such as a regular expression without named groups, is
  shown in red, and OK stays greyed until it is fixed. A time layout that
  can't read some of the values is only a warning, shown in yellow.
- **Import…** adds the formats of a TOML file. **Export…** saves this
  format or all of yours.

![The Table Formats dialog on the built-in ISO 8601 format, with its columns and a preview of the file's lines](screenshots/table-formats.png)

Changes apply on OK. The formats are saved in `formats.toml` in the
settings folder.

## Notes

A note is a text you attach to lines of a file, or to part of a line.

**View > Notes** turns on notes mode: a panel on the right of the views lists
the notes of the current file (drag its edge to resize it). In notes mode:

- Select text with the mouse to make a note on it. The note appears in the
  panel, scrolled into view and ready for typing. A note left empty is
  dropped, so a selection made only to copy leaves nothing.
- The panel's **+** button, or **Add Note** in a log view's right-click menu
  (which also turns notes mode on), makes a note on the selected lines with
  the keyboard's selection.
- Click noted text to select its note; click a note in the panel to show
  its lines. **×** deletes a note.
- **Clear All…** deletes every note of the current file, after asking
  (greyed when there are none). On a temporary tab it clears the notes kept
  in memory. Other files' notes are left alone.

The list of notes scrolls, with a scroll bar, when it is longer than the
panel.

Noted text has a yellow background in both views, in notes mode or not.
Outside notes mode, hovering it shows the note in a tooltip, and a
double-click on it turns notes mode on and opens its note for typing
(with several notes on the text, the one that starts first). A
double-click elsewhere still selects a word.

Notes assume a log only grows at its end: they stay on their lines while
the file grows, and with **Open Last** and **Clear Before This Line** (a note
above the part shown is listed as *Before the part shown*). When the file is
rewritten or edited and a note's line is no longer where it was, the note is
greyed with *Log changed: this note's line can't be found*. kloggr doesn't
look for the line elsewhere; the note can still be read, exported or
deleted.

Notes are saved in the configuration folder (`notes/`) a moment after each
change, so they are there the next time the file is opened. Every tab and
window showing the same file shows a note as soon as it is typed, changed or
deleted in another. Two kloggr running at once (`kloggr -m`) keep each
other's notes, and see them when the file is opened again. The notes of
files not opened for 30 days are deleted; set the number of days, or 0 to
keep them, in **Options > File**.

The notes of a file opened from an archive (`.zip`, `.tar.gz`, `.7z`…) or a
compressed file (`.gz`, `.xz`…) are kept with the archive and the file's
name in it: open the same archive and pick the same file, and they are back.
On temporary tabs (from the clipboard, a URL, or Open Selection in New Tab),
notes are kept in memory only: the panel says so, and each note shows **Not
saved** (hover it for why). Use **Export…** to keep them.

**Export…** writes the notes as JSON: for each note, its line number and
the byte offset of its line in the file, the columns for part of a line,
the noted text and the note.

## Highlighters, color labels and color lines

*Highlighters* color lines that match a pattern, to draw attention to errors
or to tell kinds of events apart. They are grouped in *sets*. The check box
before each set in **Tools > Highlighters…** turns it on for every file
(Space toggles the selected set). Several sets can be on.

![The Highlighters dialog with the built-in "Log levels" set](screenshots/highlighters.png)

**Tools > Highlighter Sets** and the **Highlighter Sets** submenu of the log view's
context menu choose the sets of the current file only: check or uncheck
sets there, **None** turns them all off for this file, and **Default** goes
back to the sets that are on for every file and those chosen by file name
(below). A file's choice is saved with it in the session. In the context
menu, a click on a set keeps the menu open, to choose several; Enter
toggles the selected set and closes it (the menu bar's menus always close).

**Tools > Highlighters…** edits the sets; the + , bin and arrow buttons
under each list add, remove and move sets and highlighters. Each highlighter has a pattern
(regular expression or plain text, case sensitive or not), foreground and
background colors, and colors either the whole line or only the matching
text. When only the matching text is colored and the pattern has capture
groups, only the groups are colored; turn off **Capture groups only** to
color the whole match instead (the color variance then also depends on the
whole match). A new highlighter has no pattern yet and a light yellow
background; the pattern field turns red while it isn't a valid regular
expression, and the list shows each highlighter in its colors. *Color variance* gives different
matching strings slightly different colors. Highlighters lower in a set win
over the ones above. Sets can be exported to and imported from klogg's
`.conf` files.

The buttons under each list also **duplicate** the selected set or
highlighter, and **copy** and **paste** it. A copy is text on the clipboard,
so it can be pasted into another set, another window, or sent to someone
else; pasting highlighters into the highlighters list adds them to the
selected set, pasting a set into the sets list adds a new set. Click a list
to use its keys: Insert adds, Delete removes, Ctrl+D duplicates, Alt+Up and
Alt+Down move, Ctrl+C and Ctrl+V copy and paste, Up and Down select.

**Add built-in set** adds a copy of one of the sets that come with kloggr:
*Log levels* (levels, timestamps, ids and quoted text, in the spirit of VS
Code's log coloring), *syslog*, *HTTP access log* and *Stack traces* (Java
and Python). Four more color each field of a common application log: the
time, the thread or process, the level (by its value) and the logger or tag:

- *logback / log4j*: `2026-12-31 10:00:01.120 [main] INFO  c.e.App - text`,
  or log4j 2's default without the date;
- *Python logging*: `2026-12-31 10:00:01,120 - app.db - ERROR - text`, or
  the `WARNING:root:text` of `logging.basicConfig()`;
- *Android logcat* (`threadtime`): `12-31 10:00:01.120  412  413 I Tag: text`;
- *journalctl* (`short`, `short-precise` or `short-iso`):
  `Dec 31 10:00:01 host systemd[1]: Started nginx.service.`, with systemd's
  job results and the `-- Boot … --` lines.

Turn them on in **Tools > Highlighter Sets** once added; *Android logcat* also
turns on by itself for files named `logcat…`. The copy is yours to change. **Import from URL…** downloads a
file of sets (a klogg `.conf` export, kloggr's `highlighters.toml`, or copied
sets) and adds the sets it holds; **Import…** reads the same formats from a
file.

A set can also be chosen **by file name**: its **Files** field takes glob
patterns on the file's full path, separated by `;`, such as
`**/nginx/*.log; /var/log/syslog*`. A file whose path matches gets the set's
colors even when the set is off in the menu, on top of the active sets;
other files are not affected. `*` and `?` stay within a folder and `**`
crosses folders, so a pattern on the name alone starts with `**/`. The
built-in *syslog*, *HTTP access log* and *Android logcat* sets come with such
patterns. In
**Tools > Highlighter Sets**, these sets are marked "(by file name)" and are
checked for matching files. Files
extracted from an archive are matched by their path in the temporary folder,
so only `**/`-patterns match them. klogg's `.conf` files have no file
patterns: export leaves them out.

*Color labels* are quick highlights of selected text, for this tab only:
Ctrl+Shift+1 to Ctrl+Shift+9 apply a label, Ctrl+D the next one, and
Ctrl+Shift+0 removes them all. Their colors are set in the highlighters
dialog, whose *Sample* column shows how a labelled word looks, and where
**Whole words** makes a label color its text only where it
isn't part of a longer word (a label on `error` then leaves `errors` alone).

*Color lines* color whole lines you choose, such as the lines of one
request: select lines and press Alt+Shift+1 to Alt+Shift+9 (Option+Shift on
macOS), or use **Color Lines** in the log view's context menu. Pressing the
key of the color the lines already have removes it; Alt+Shift+D gives them
the next color, and Alt+Shift+0 removes their color. **Clear All** in the
menu removes every line color of the tab, and the menu checks the color
of the selected line. At most 100,000 lines are colored at once. Line colors belong to the tab,
show in the main and the filtered views, and are saved in the session; they
stay on their lines when the file grows or is reloaded (F5), and are removed
when the file is replaced. Their names and colors, and which ones
Alt+Shift+D cycles through, are set in the **Color Lines** tab of the
highlighters dialog. A line color gives the line its background, over a
highlighter's; a highlighter's text color still shows.

## Scratchpad

**Tools > Scratchpad** opens a window for pieces of text: paste or send text
there (the empty text area says how) to convert from or to Base64 or hex,
decode URLs, or format JSON, XML or FIX with the buttons above it. **Format
FIX** writes each FIX message of the text (fields separated by the SOH
character, `|`, `^A` or `␁`) one field a line, with the tag's name and the
meaning of common values, such as `35 MsgType = D (NewOrderSingle)`. The fields on the
right are computed from the text or the selection in it. Ctrl+Z sends the
selection from a log view, Ctrl+Shift+Z replaces the scratchpad's text with
it. Ctrl+N adds a tab; the text of the current tab has the keyboard focus.

## Options

**Tools > Options…** (on macOS **kloggr > Settings…**, ⌘,) has four tabs:

- **General**: reopen the last session and run its searches, follow new files, the language (from
  the next start; see below), check for new
  versions once a week, write a log file (and how detailed), the default search options, match highlighting and
  its color, search history size, the context lines before and after each
  match for new files (empty is 0), Whole records with its record start and
  longest record (see Searching), and quick find options.
- **View**: font (family, chosen from the installed fonts with the
  monospaced ones first; size; bold), text smoothing (the system's
  choice, subpixel or grayscale, for every window), overview bar, line
  numbers, ANSI colors and control characters (below); the tabs'
  close buttons and Ctrl+Tab order; the colors of marks and of the
  selection. **Background** and **Text color** set the colors of both
  log views (the gutter and its border follow the background); they are one
  pair whatever the style, so a set background doesn't change when you
  switch between light and dark. Highlighters still color the lines on top
  of it.

  **ANSI colors** are the codes (`ESC[31m`) that some programs write to
  color their output in a terminal. **As text** shows them as text
  (`␛[31m`), **Hide** removes them, and **Show colors** removes them and
  colors the text as a terminal would, within each line: a color that a
  line doesn't close ends with it. With **Hide** and **Show colors**, the
  lines are searched, quick-found, highlighted and copied without the codes:
  `ERROR` finds `ESC[31mERROR`, and a search for `[31m` finds nothing. Only
  **As text** searches the codes. Highlighters and color labels are drawn
  over the ANSI colors, and a highlighter that colors the whole line
  replaces them. Save to File… still copies the file's bytes, codes
  included (saved as HTML, the page has the colors shown instead). UTF-16 files keep their codes.

  **Control characters** other than tabs, such as the SOH that separates
  the fields of FIX messages, are drawn as `␁` (a Unicode control
  picture), as `^A` (caret notation, two columns), or as `|`. This only
  changes how they look: searching and copying use the real characters.
  NUL shows as a space.
- **File**: follow on scrolling past the end, archive extraction, the
  number of recent files, the encoding of new files, the external editor of
  **Edit > Open in Editor**, and how files are watched for changes
  (notifications, checking at an interval, or both).
- **Shortcuts**: a primary and a secondary key for every action. Type in the
  box at the top to show only the actions whose name or key contains the
  text; the pencil changes a key, the × clears it. The tooltips and hints
  that name a key (the follow button, Alt+4 to Alt+9, the hide bar…) show
  the key in effect, and "Reload" or the action's name when it has none. On
  macOS keys are written with the menus' symbols: ⌘W, ⇧⌘F, ⌃⇧1.

**OK** applies the changes and closes the window, **Apply** applies them and
keeps it open, and **Cancel** (or Escape) closes it without applying; Enter is
OK. The buttons are in the order of the system: OK, Cancel, Apply on Windows,
and Cancel, Apply, OK on macOS and Linux. The same goes for the other dialogs
(highlighters, predefined filters, the watch list) and for questions such as
Edit > Clear File, where Escape answers Cancel and Enter the highlighted button.

Each color option shows the color in use; **Default** goes back to the
style's own color. Settings that only apply when another is on (the log
levels, extracting without asking, the watch interval) are greyed out while
it is off.

**Options > View > Style** chooses light or dark colors, or **System** to
follow the desktop's appearance:

![The dark style, with the boolean search "PaymentClient" and not "authorized"](screenshots/dark-style.png)

kloggr's interface is in English, Simplified Chinese or Traditional Chinese,
chosen under **Options > General > Language** (from the next start). The
Chinese translations are drafts, shown as "简体中文 (draft)" and
"繁體中文 (draft)": improvements are welcome (`docs/translating.md` in the
source). Other languages can be added as catalogs in the configuration
folder's `translations` folder. With
**System** chosen, a Chinese system finds the catalog of its script: Hong
Kong, Macau and `zh-Hant` use Traditional Chinese, Singapore and `zh-Hans`
Simplified Chinese. Chinese text needs a CJK font: on Linux, install
`fonts-noto-cjk` (the `.deb` package recommends it).

Settings are kept in `settings.toml` in kloggr's configuration folder
(`~/.config/kloggr` on Linux, `%APPDATA%\kloggr\config` on Windows,
`~/Library/Application Support/kloggr` on macOS, or the folder named by the
`KLOGGR_CONFIG_DIR` environment variable), next to `highlighters.toml`
(highlighters and color labels), `searches.toml` (predefined filters and the
search history) and `session.toml` (open and recent files, favorites,
windows).

### Moving settings to another computer

**Tools > Export Settings…** saves the options with the shortcuts, the
highlighters with the color label and Color Lines styles, the
predefined filters, and the table formats with their column layouts in one
file (`kloggr-settings.toml`). Uncheck the parts
to leave out; the search history can be added, and is left out unless
checked. The session is never included: it names this computer's files.

**Tools > Import Settings…** reads such a file and shows what it holds, with
a check box per part (the search history is unchecked unless you check it).
The options and shortcuts are replaced. For
highlighters, filters, the history and table formats, choose **Add the new
ones** (a set whose name or id is already there, a filter with the same
pattern, or a format already there, is skipped) or **Replace them**. The settings take effect at once.

### Moving from klogg

**Tools > Import from klogg…** brings klogg's highlighter sets and color
labels, predefined filters and search history into kloggr, from klogg's own
settings files:

| system | klogg's settings |
|---|---|
| Windows | `%APPDATA%\klogg\klogg.ini` and `klogg_session.ini` |
| Linux | `~/.config/klogg/klogg.conf` and `klogg_session.conf` |
| macOS | `~/Library/Preferences/com.klogg.klogg.plist` and `com.klogg.klogg_session.plist` |

When klogg's file is there, kloggr reads it at once; otherwise (a portable
klogg keeps `klogg.conf` next to `klogg.exe`) it asks for the file. The
session file next to it, where klogg keeps the search history, is read too.
The dialog is the one of **Import Settings…**: tick what to import (the
search history is unticked unless you tick it), then choose to add to what
kloggr has or replace it. klogg's options and shortcuts are not imported:
kloggr's are different, so set them in **Tools > Options…**.

## When something goes wrong

`kloggr -l` writes a log file in the temporary folder (`-d`, `-dd`, `-ddd`
for more detail), as does **Options > General > Write a log file** from the
next start; **Help > About** (on macOS **kloggr > About kloggr**) shows where it is.

kloggr is under the GPL (version 3 or later), in the `LICENSE` file. The
libraries it is built with keep their own licences, listed with their texts in
`THIRD-PARTY-LICENSES`, next to it:

- Linux: `share/doc/kloggr/` in the tarball and the AppImage,
  `/usr/share/doc/kloggr/` from the .deb.
- Windows: `THIRD-PARTY-LICENSES.txt` in the zip's folder, or in the folder
  the installer chose (`C:\Program Files\kloggr`, or
  `%LOCALAPPDATA%\Programs\kloggr` for the current user).
- macOS: `THIRD-PARTY-LICENSES.txt` in `kloggr.app/Contents/Resources/`
  (right-click the app > Show Package Contents), and in the dmg.

If kloggr crashes, it saves a report and shows it at the next start, with a
button that opens a GitHub issue with the report. **Help > Report Issue**
opens a new issue with the version and system already filled in.
