# klogg issues reviewed for kloggr

kloggr follows klogg, so klogg's open issues are reviewed for problems and
missing features that kloggr shares; each one kloggr shares gets a kloggr
issue that links back to klogg's (`variar/klogg#N`).

**Reviewed: klogg's open issues up to #853, on 2026-12-27** (270 open issues).

## Next review

1. List klogg's open issues newer than the last one reviewed:
   ```bash
   gh issue list -R variar/klogg --state open --limit 1000 --json number,title \
     --jq '.[] | select(.number > 853) | "\(.number)\t\(.title)"'
   ```
2. For each, check kloggr's code and behaviour. If kloggr has the problem
   or lacks the feature, open a kloggr issue starting with
   `Upstream (klogg): variar/klogg#N`; merge duplicates into one issue.
3. Add a row per klogg issue to the table below and update the
   "Reviewed" line. Optionally revisit the *unchecked* rows.

Issues reviewed once aren't checked again, even if klogg updates them;
klogg issues closed later need nothing.

## Verdicts

| Verdict | Meaning | Count |
|---|---|---|
| filed | kloggr has it too: kloggr issue opened | 120 |
| ok | kloggr already does it, or doesn't have the bug | 34 |
| decided | kloggr differs on purpose (`docs/decisions.md`) | 6 |
| n/a | specific to klogg: Qt, Hyperscan, its build, installer or bundled libraries | 36 |
| crash | a klogg crash report with no steps to follow in kloggr | 53 |
| unchecked | couldn't be checked here (another OS, a visual or performance check) | 15 |
| other | a question, needs info, or an announcement | 6 |

| klogg | Title | Verdict | Note |
|---|---|---|---|
| [#22](https://github.com/variar/klogg/issues/22) | Add inverted matches and allow to filter main view | filed [#10](https://github.com/onionhead0708/kloggr/issues/10) |  |
| [#30](https://github.com/variar/klogg/issues/30) | Localization | filed [#78](https://github.com/onionhead0708/kloggr/issues/78) |  |
| [#34](https://github.com/variar/klogg/issues/34) | Show since how many seconds was the last update | filed [#46](https://github.com/onionhead0708/kloggr/issues/46) |  |
| [#41](https://github.com/variar/klogg/issues/41) | Search in all opened files | filed [#11](https://github.com/onionhead0708/kloggr/issues/11) |  |
| [#48](https://github.com/variar/klogg/issues/48) | Quick find search wrap | filed [#12](https://github.com/onionhead0708/kloggr/issues/12) |  |
| [#53](https://github.com/variar/klogg/issues/53) | Display encoding is not applied until indexing is complete | ok | encoding is detected before indexing and applies from the first screen |
| [#73](https://github.com/variar/klogg/issues/73) | Add hide filters | filed [#10](https://github.com/onionhead0708/kloggr/issues/10) |  |
| [#87](https://github.com/variar/klogg/issues/87) | Partial open of log files | filed [#57](https://github.com/onionhead0708/kloggr/issues/57) |  |
| [#95](https://github.com/variar/klogg/issues/95) | Quickfind results are highlighted only in one view | ok | quick find occurrences are highlighted in both views |
| [#100](https://github.com/variar/klogg/issues/100) | The file status icon on tabs is not clear | ok | tabs have one 'new data' marker and a path tooltip |
| [#116](https://github.com/variar/klogg/issues/116) | Open in editor can be confusing if `.log` files are associated with klogg itself | filed [#58](https://github.com/onionhead0708/kloggr/issues/58) |  |
| [#118](https://github.com/variar/klogg/issues/118) | Add highlighters to tabs | filed [#30](https://github.com/onionhead0708/kloggr/issues/30) |  |
| [#119](https://github.com/variar/klogg/issues/119) | Improved scratchpad (xml, json, base64 etc.) | ok | scratchpad: Base64, hex, URL decode, JSON and XML formatting |
| [#122](https://github.com/variar/klogg/issues/122) | Linux feature request: allow 'clear file' with sudo | filed [#59](https://github.com/onionhead0708/kloggr/issues/59) |  |
| [#128](https://github.com/variar/klogg/issues/128) | Show tooltips for long lines | filed [#47](https://github.com/onionhead0708/kloggr/issues/47) |  |
| [#132](https://github.com/variar/klogg/issues/132) | 'Clear file' should preserve the BOM if any | filed [#5](https://github.com/onionhead0708/kloggr/issues/5) |  |
| [#142](https://github.com/variar/klogg/issues/142) | Add per-user installation support | filed [#79](https://github.com/onionhead0708/kloggr/issues/79) |  |
| [#145](https://github.com/variar/klogg/issues/145) | Ability to colorize logs for well known frameworks/tools using Layouts | filed [#31](https://github.com/onionhead0708/kloggr/issues/31) |  |
| [#147](https://github.com/variar/klogg/issues/147) | Change long path truncation in Favorites menu | ok | favorites show 'name — folder' with the folder shortened in the middle |
| [#157](https://github.com/variar/klogg/issues/157) | Add screenshots to documentation and readme | filed [#83](https://github.com/onionhead0708/kloggr/issues/83) |  |
| [#165](https://github.com/variar/klogg/issues/165) | Docking for crawler widgets | filed [#70](https://github.com/onionhead0708/kloggr/issues/70) |  |
| [#167](https://github.com/variar/klogg/issues/167) | Feature request - insert separator | filed [#48](https://github.com/onionhead0708/kloggr/issues/48) |  |
| [#171](https://github.com/variar/klogg/issues/171) | Minor: Focus on Search results after a search | filed [#13](https://github.com/onionhead0708/kloggr/issues/13) |  |
| [#178](https://github.com/variar/klogg/issues/178) | Open Named Log Files Groups | filed [#62](https://github.com/onionhead0708/kloggr/issues/62) |  |
| [#179](https://github.com/variar/klogg/issues/179) | Marks lost on refresh | filed [#6](https://github.com/onionhead0708/kloggr/issues/6) |  |
| [#187](https://github.com/variar/klogg/issues/187) | Consider implementing some features from chipmunk | filed [#72](https://github.com/onionhead0708/kloggr/issues/72) |  |
| [#191](https://github.com/variar/klogg/issues/191) | Component based filters | filed [#18](https://github.com/onionhead0708/kloggr/issues/18) |  |
| [#200](https://github.com/variar/klogg/issues/200) | view output in browser | filed [#43](https://github.com/onionhead0708/kloggr/issues/43) |  |
| [#204](https://github.com/variar/klogg/issues/204) | Packaging Klogg for common (Linux distros') package manager repositories | filed [#81](https://github.com/onionhead0708/kloggr/issues/81) |  |
| [#210](https://github.com/variar/klogg/issues/210) | Consider redo search on manual reload | ok | with auto-refresh on, Reload runs the search again |
| [#211](https://github.com/variar/klogg/issues/211) | Consider separate "follow file" for main and matches view | filed [#49](https://github.com/onionhead0708/kloggr/issues/49) |  |
| [#214](https://github.com/variar/klogg/issues/214) | MRU tab switch | filed [#64](https://github.com/onionhead0708/kloggr/issues/64) |  |
| [#216](https://github.com/variar/klogg/issues/216) | Update documentation for next release | n/a | klogg documentation update |
| [#223](https://github.com/variar/klogg/issues/223) | Support paths as opaque byte arrays | filed [#2](https://github.com/onionhead0708/kloggr/issues/2) | fixed |
| [#224](https://github.com/variar/klogg/issues/224) | Synchronizing Highlighter Files from Centralized Repository | filed [#32](https://github.com/onionhead0708/kloggr/issues/32) |  |
| [#232](https://github.com/variar/klogg/issues/232) | [Feature request] log from stdio | filed [#71](https://github.com/onionhead0708/kloggr/issues/71) |  |
| [#237](https://github.com/variar/klogg/issues/237) | Allow creating and associating Highlighter sets | filed [#33](https://github.com/onionhead0708/kloggr/issues/33) |  |
| [#258](https://github.com/variar/klogg/issues/258) | Icon is very blurry on mac | ok | kloggr has its own icon at full resolution |
| [#259](https://github.com/variar/klogg/issues/259) | Feature request: Add a quick way to highlight words by predefined colors | ok | color labels (Ctrl+Shift+1–9, Ctrl+D) highlight the selected text |
| [#260](https://github.com/variar/klogg/issues/260) | Feature Request: Display column number and length of selected text | filed [#50](https://github.com/onionhead0708/kloggr/issues/50) |  |
| [#262](https://github.com/variar/klogg/issues/262) | add dockable feature | filed [#70](https://github.com/onionhead0708/kloggr/issues/70) |  |
| [#266](https://github.com/variar/klogg/issues/266) | Make it possible to also show lines before and after each matching line | filed [#14](https://github.com/onionhead0708/kloggr/issues/14) |  |
| [#271](https://github.com/variar/klogg/issues/271) | Allow to configure filename pattern to auto-select highlighters set | filed [#33](https://github.com/onionhead0708/kloggr/issues/33) |  |
| [#274](https://github.com/variar/klogg/issues/274) | Feature request : Allow to edit of log files | filed [#56](https://github.com/onionhead0708/kloggr/issues/56) |  |
| [#276](https://github.com/variar/klogg/issues/276) | Feature Request: Open all files in folder (including subfolders) | filed [#72](https://github.com/onionhead0708/kloggr/issues/72) |  |
| [#278](https://github.com/variar/klogg/issues/278) | Add ssh support | filed [#73](https://github.com/onionhead0708/kloggr/issues/73) |  |
| [#287](https://github.com/variar/klogg/issues/287) | [FR][UI][Windows]: make window caption dark in Dark style | unchecked | Windows title bar colour; GPUI should follow the system theme, check on Windows |
| [#296](https://github.com/variar/klogg/issues/296) | Hyperscan search crashes on 32-bit windows builds | crash | klogg crash report without steps kloggr can follow |
| [#299](https://github.com/variar/klogg/issues/299) | No output if launched from console on Windows | filed [#8](https://github.com/onionhead0708/kloggr/issues/8) | fixed |
| [#301](https://github.com/variar/klogg/issues/301) | Default of Polling Interval | filed [#75](https://github.com/onionhead0708/kloggr/issues/75) |  |
| [#326](https://github.com/variar/klogg/issues/326) | Feature request: enhance the quick find | ok | `*` `.` `/` `,` and context menu Find next/previous use the selection, escaped |
| [#328](https://github.com/variar/klogg/issues/328) | Implement fuzzy matching | filed [#15](https://github.com/onionhead0708/kloggr/issues/15) |  |
| [#332](https://github.com/variar/klogg/issues/332) | Provide separate input for exclude regex | filed [#18](https://github.com/onionhead0708/kloggr/issues/18) |  |
| [#333](https://github.com/variar/klogg/issues/333) | [Feature] Cross line regex | filed [#16](https://github.com/onionhead0708/kloggr/issues/16) |  |
| [#336](https://github.com/variar/klogg/issues/336) | Allow to use a file with filter patterns | filed [#17](https://github.com/onionhead0708/kloggr/issues/17) |  |
| [#338](https://github.com/variar/klogg/issues/338) | Support for ANSI color sequences | filed [#44](https://github.com/onionhead0708/kloggr/issues/44) |  |
| [#345](https://github.com/variar/klogg/issues/345) | Cleanup includes | n/a | C++ includes |
| [#365](https://github.com/variar/klogg/issues/365) | [Question] Advanced settings for dummies | n/a | klogg's indexing/caching options; kloggr has none to tune |
| [#367](https://github.com/variar/klogg/issues/367) | Add Windows Explorer context menu entry "Open with klogg" | filed [#80](https://github.com/onionhead0708/kloggr/issues/80) |  |
| [#370](https://github.com/variar/klogg/issues/370) | Highlight matches don't work in logical combining mode | filed [#4](https://github.com/onionhead0708/kloggr/issues/4) |  |
| [#373](https://github.com/variar/klogg/issues/373) | Allow to configure capture mode for highlighters | filed [#34](https://github.com/onionhead0708/kloggr/issues/34) |  |
| [#375](https://github.com/variar/klogg/issues/375) | Search limits are ignored if search is in auto-refresh mode | decided | search limits survive appended data (decisions 2026-11-11) |
| [#383](https://github.com/variar/klogg/issues/383) | Add an option to remove the tab close button to avoid closing files by mistake. | filed [#65](https://github.com/onionhead0708/kloggr/issues/65) |  |
| [#384](https://github.com/variar/klogg/issues/384) | Bug with recent searches: 'Don't Match Case' option applied to special (escaped) characters | ok | history and searches compare the exact text; no result cache |
| [#386](https://github.com/variar/klogg/issues/386) | Feature request: <Leader> type shortcut like Vim | filed [#77](https://github.com/onionhead0708/kloggr/issues/77) |  |
| [#387](https://github.com/variar/klogg/issues/387) | Add highlight to marked lines | filed [#35](https://github.com/onionhead0708/kloggr/issues/35) |  |
| [#391](https://github.com/variar/klogg/issues/391) | Feature Reques: Add "open in new window" for file tab | filed [#66](https://github.com/onionhead0708/kloggr/issues/66) |  |
| [#393](https://github.com/variar/klogg/issues/393) | Feature Request: Fast mouse scroll like in VSCode | decided | Alt+wheel scrolls sideways; no page-per-notch wheel (decisions 2026-11-13) |
| [#394](https://github.com/variar/klogg/issues/394) | button in dark mode is not clear to show on/off | unchecked | search option toggles in dark theme: check visually |
| [#395](https://github.com/variar/klogg/issues/395) | [Highlighters][Color Picker]: can't approve color selection by double click | n/a | Qt colour picker |
| [#397](https://github.com/variar/klogg/issues/397) | Rework boolean expressions parser so quotes are not required in simple cases | filed [#19](https://github.com/onionhead0708/kloggr/issues/19) |  |
| [#401](https://github.com/variar/klogg/issues/401) | Unfortunately I cannot build the recent klogg (21.09) with MSVC 2019 / Qt 5.15.2 | n/a | MSVC build of klogg |
| [#409](https://github.com/variar/klogg/issues/409) | Support for multiple Nested Filters | filed [#20](https://github.com/onionhead0708/kloggr/issues/20) |  |
| [#410](https://github.com/variar/klogg/issues/410) | Enhancement request: Column-select mode akin to what's available in Notepad++ | filed [#51](https://github.com/onionhead0708/kloggr/issues/51) |  |
| [#411](https://github.com/variar/klogg/issues/411) | [Feature] Scratchpad as a tab | filed [#70](https://github.com/onionhead0708/kloggr/issues/70) |  |
| [#417](https://github.com/variar/klogg/issues/417) | Incorrect display when working on a 4k monitor through the RDP | n/a | Qt high-DPI over RDP |
| [#425](https://github.com/variar/klogg/issues/425) | File window doesn't have focus when opening KLOGG from the command line with a filename | ok | the opened file's view gets the focus |
| [#432](https://github.com/variar/klogg/issues/432) | Feature request: Give a hint if some option need restart to take effect | ok | the options that apply at the next start say so |
| [#433](https://github.com/variar/klogg/issues/433) | [Feature Request] Include some base settings for common logs (ex. favorites for /var/log/syslog, as well as a highlighter for it, etc) | filed [#32](https://github.com/onionhead0708/kloggr/issues/32) |  |
| [#436](https://github.com/variar/klogg/issues/436) | Can't add lines to selection with Ctrl | filed [#52](https://github.com/onionhead0708/kloggr/issues/52) |  |
| [#438](https://github.com/variar/klogg/issues/438) | Add fix parser to scratchpad | filed [#45](https://github.com/onionhead0708/kloggr/issues/45) |  |
| [#440](https://github.com/variar/klogg/issues/440) | PAGEUP PAGEDOWN don't change cursor position | filed [#7](https://github.com/onionhead0708/kloggr/issues/7) |  |
| [#444](https://github.com/variar/klogg/issues/444) | Feature Requset : Qucik Search List Manager | ok | predefined filters are checked in the Filters drop-down and combined |
| [#449](https://github.com/variar/klogg/issues/449) | Add a warning if system is low on memory | n/a | 32-bit builds; kloggr is 64-bit only |
| [#452](https://github.com/variar/klogg/issues/452) | IP address hostname resolution | filed [#55](https://github.com/onionhead0708/kloggr/issues/55) |  |
| [#454](https://github.com/variar/klogg/issues/454) | Feature Request - Option to disable prompt when clearing a file | filed [#60](https://github.com/onionhead0708/kloggr/issues/60) |  |
| [#459](https://github.com/variar/klogg/issues/459) | Klogg crash on file with long section of null characters | crash | klogg crash report without steps kloggr can follow |
| [#463](https://github.com/variar/klogg/issues/463) | klogg couldn't monitor log file using MobaXterm with WSL2 Ubuntu | other | question about WSL file watching; kloggr has polling |
| [#464](https://github.com/variar/klogg/issues/464) | Follow file stops from time to time | unchecked | macOS follow stalls, no steps |
| [#465](https://github.com/variar/klogg/issues/465) | Auto search at startup | filed [#63](https://github.com/onionhead0708/kloggr/issues/63) |  |
| [#467](https://github.com/variar/klogg/issues/467) | Show invisible char(control char) in | filed [#45](https://github.com/onionhead0708/kloggr/issues/45) |  |
| [#468](https://github.com/variar/klogg/issues/468) | iOS support | other | iOS port |
| [#472](https://github.com/variar/klogg/issues/472) | Feature Request: Filter lines from main view | filed [#10](https://github.com/onionhead0708/kloggr/issues/10) |  |
| [#473](https://github.com/variar/klogg/issues/473) | Usability improvement in cases with insufficient access rights to open a document | ok | an unreadable file closes its tab with the error in the status line |
| [#477](https://github.com/variar/klogg/issues/477) | Feature Request: group predefined filters | filed [#22](https://github.com/onionhead0708/kloggr/issues/22) |  |
| [#482](https://github.com/variar/klogg/issues/482) | Feature request: stdin redirection | filed [#71](https://github.com/onionhead0708/kloggr/issues/71) |  |
| [#491](https://github.com/variar/klogg/issues/491) | [Highlighters]: highlighters and highlighters sets labels are being replaced on order changing | n/a | klogg's highlighters dialog list widget |
| [#492](https://github.com/variar/klogg/issues/492) | Crash in quick search | crash | klogg crash report without steps kloggr can follow |
| [#493](https://github.com/variar/klogg/issues/493) | Linux binaries for 22.06.0.1289 require popcnt support | n/a | Hyperscan CPU requirements |
| [#494](https://github.com/variar/klogg/issues/494) | Feature request: Allow user to save current configuration (highlighters, RegEx filters, etc.) to a file and re-import it later (or in another PC) | filed [#76](https://github.com/onionhead0708/kloggr/issues/76) |  |
| [#495](https://github.com/variar/klogg/issues/495) | Feature request: label UI for search patterns | filed [#21](https://github.com/onionhead0708/kloggr/issues/21) |  |
| [#496](https://github.com/variar/klogg/issues/496) | Move Selection Down/Up or Scroll Left/Right does not work in Linux | n/a | Qt key handling on Scientific Linux 7 |
| [#497](https://github.com/variar/klogg/issues/497) | Crash on opening logs | crash | klogg crash report without steps kloggr can follow |
| [#501](https://github.com/variar/klogg/issues/501) | Doesn't start on Windows 7, error message references unavailable win api method | n/a | Windows 7 |
| [#502](https://github.com/variar/klogg/issues/502) | [Highlighters]: add copy/paste functionality and some hotkeys | filed [#38](https://github.com/onionhead0708/kloggr/issues/38) |  |
| [#504](https://github.com/variar/klogg/issues/504) | A crash | crash | klogg crash report without steps kloggr can follow |
| [#505](https://github.com/variar/klogg/issues/505) | Feature request: Supports double-click highlighting for selected keywords | ok | double-click selects a word, Ctrl+D labels it |
| [#507](https://github.com/variar/klogg/issues/507) | Klogg crashed on start | crash | klogg crash report without steps kloggr can follow |
| [#508](https://github.com/variar/klogg/issues/508) | Feature request: Follow (tail) a log that is opened via URL | filed [#74](https://github.com/onionhead0708/kloggr/issues/74) |  |
| [#509](https://github.com/variar/klogg/issues/509) | [Feature request] Create a public collection of klogg Highlighters and ways to download from it | filed [#32](https://github.com/onionhead0708/kloggr/issues/32) |  |
| [#510](https://github.com/variar/klogg/issues/510) | [Feature request] Implement table mode with splitting a log line to columns | filed [#53](https://github.com/onionhead0708/kloggr/issues/53) |  |
| [#511](https://github.com/variar/klogg/issues/511) | Crash at start with error message "Unable to attach to shared memory block" | n/a | Qt SingleApplication shared memory; kloggr uses loopback TCP |
| [#512](https://github.com/variar/klogg/issues/512) | [Feature request] Convert times in loglines to other timezone | filed [#54](https://github.com/onionhead0708/kloggr/issues/54) |  |
| [#513](https://github.com/variar/klogg/issues/513) | Feature Request: Groups for Filters and Highlighters | filed [#22](https://github.com/onionhead0708/kloggr/issues/22) |  |
| [#514](https://github.com/variar/klogg/issues/514) | [Feature request] Make file tabs available in multiple rows | filed [#67](https://github.com/onionhead0708/kloggr/issues/67) |  |
| [#515](https://github.com/variar/klogg/issues/515) | [Feature Request] Add Bookmarks/Views/Session | filed [#62](https://github.com/onionhead0708/kloggr/issues/62) |  |
| [#516](https://github.com/variar/klogg/issues/516) | Missing  msvcp140_2.dll in installer pacakage | n/a | klogg installer DLLs |
| [#517](https://github.com/variar/klogg/issues/517) | No functional TLS backend was found | n/a | Qt TLS backend; kloggr uses rustls |
| [#518](https://github.com/variar/klogg/issues/518) | Issue applying regex | other | regex question, needs info |
| [#519](https://github.com/variar/klogg/issues/519) | [performance] instantly startup | ok | native binary, no runtime to load |
| [#521](https://github.com/variar/klogg/issues/521) | Copy lines with formatting | filed [#43](https://github.com/onionhead0708/kloggr/issues/43) |  |
| [#522](https://github.com/variar/klogg/issues/522) | Crash | crash | klogg crash report without steps kloggr can follow |
| [#529](https://github.com/variar/klogg/issues/529) | Follow file is not working | unchecked | Windows app holding the log locked; kloggr has polling |
| [#532](https://github.com/variar/klogg/issues/532) | Crash on close tab | crash | klogg crash report without steps kloggr can follow |
| [#534](https://github.com/variar/klogg/issues/534) | Many enabled highlighters make scrolling and cursor moving very slow and laggy | unchecked | performance with many highlighters: measure |
| [#537](https://github.com/variar/klogg/issues/537) | Windows Unknown Publisher Security Warning with ver. 22.06 Qt5/Qt6 | decided | unsigned packages (decisions 2026-11-10) |
| [#538](https://github.com/variar/klogg/issues/538) | [Feature request] Provide option to hide the text that doesn't satisfy any filtering criteria. | filed [#10](https://github.com/onionhead0708/kloggr/issues/10) |  |
| [#539](https://github.com/variar/klogg/issues/539) | Importing Regex Filter Replaces All Existing Filters | filed [#23](https://github.com/onionhead0708/kloggr/issues/23) |  |
| [#548](https://github.com/variar/klogg/issues/548) | cannot build on aarch64 ubuntu 22.04 | n/a | Hyperscan on aarch64 |
| [#549](https://github.com/variar/klogg/issues/549) | support cmd line searching and output | ok | kloggr-grep |
| [#550](https://github.com/variar/klogg/issues/550) | Cannot change background or foreground color of the main editor or search editor. | filed [#37](https://github.com/onionhead0708/kloggr/issues/37) |  |
| [#551](https://github.com/variar/klogg/issues/551) | [Highlighters]: change buttons to "flagged" buttons in sets lists | filed [#39](https://github.com/onionhead0708/kloggr/issues/39) |  |
| [#560](https://github.com/variar/klogg/issues/560) | Logs display speed depends on HDD/share speed | n/a | klogg reads lines from disk while drawing; kloggr maps or caches |
| [#571](https://github.com/variar/klogg/issues/571) | regex with quotes | ok | `\"` stands for a quote inside boolean sub-patterns; regex mode needs no escaping |
| [#574](https://github.com/variar/klogg/issues/574) | Can you support a new feature that allows users to search logs in filtered logs and make it a dependent window? | filed [#20](https://github.com/onionhead0708/kloggr/issues/20) |  |
| [#575](https://github.com/variar/klogg/issues/575) | Enhancement request - Add support for rolling log files | filed [#72](https://github.com/onionhead0708/kloggr/issues/72) |  |
| [#577](https://github.com/variar/klogg/issues/577) | [Build error] When I build this project on Ubuntu18.04LTS, it will fail | n/a | klogg build on Ubuntu 18.04 |
| [#585](https://github.com/variar/klogg/issues/585) | Scrolling and selection is slow for file with long lines after 23.06.0.1405 | ok | long lines are windowed before shaping |
| [#590](https://github.com/variar/klogg/issues/590) | Provide gpg signatures for CI packages | filed [#82](https://github.com/onionhead0708/kloggr/issues/82) |  |
| [#595](https://github.com/variar/klogg/issues/595) | open file crash | crash | klogg crash report without steps kloggr can follow |
| [#605](https://github.com/variar/klogg/issues/605) | Unable to copy any content | unchecked | Windows clipboard, no steps |
| [#607](https://github.com/variar/klogg/issues/607) | possibility to open a file by FTP | filed [#73](https://github.com/onionhead0708/kloggr/issues/73) |  |
| [#615](https://github.com/variar/klogg/issues/615) | [Feature Request] Counter for Events | filed [#29](https://github.com/onionhead0708/kloggr/issues/29) |  |
| [#624](https://github.com/variar/klogg/issues/624) | [Feature Request] Show all marks in a tab | filed [#26](https://github.com/onionhead0708/kloggr/issues/26) |  |
| [#626](https://github.com/variar/klogg/issues/626) | Check for required CPU instructions support in installer | n/a | klogg installer CPU check |
| [#636](https://github.com/variar/klogg/issues/636) | [Quick Find]: "Enter" closes find dialog instead of starting search | ok | Enter in quick find searches forward, Shift+Enter backward |
| [#641](https://github.com/variar/klogg/issues/641) | [bug] Klogg does not allow to remove a file even when tab was closed | unchecked | Windows file lock after closing a tab: kloggr reads files on Windows, check |
| [#643](https://github.com/variar/klogg/issues/643) | Klogg closed | crash | klogg crash report without steps kloggr can follow |
| [#645](https://github.com/variar/klogg/issues/645) | Better usability for side by side work | filed [#66](https://github.com/onionhead0708/kloggr/issues/66) |  |
| [#650](https://github.com/variar/klogg/issues/650) | Feature request: support set background color of main view and filtered view | filed [#37](https://github.com/onionhead0708/kloggr/issues/37) |  |
| [#654](https://github.com/variar/klogg/issues/654) | BUG: auto goto last click position after re-search is not work when polling file | unchecked | needs steps; appended data keeps the view's place |
| [#657](https://github.com/variar/klogg/issues/657) | [Highlighters]: forbid to save blank patterns or count them as "nothing" instead of "everything" | decided | an empty highlighter pattern never matches (decisions 2026-11-10) |
| [#667](https://github.com/variar/klogg/issues/667) | Crashed situations | crash | klogg crash report without steps kloggr can follow |
| [#668](https://github.com/variar/klogg/issues/668) | SendTo installation link has comma instead of period before the exe in filename [BUG] | n/a | klogg Chocolatey SendTo link |
| [#669](https://github.com/variar/klogg/issues/669) | klogg remembers regular expression between new sessions, but not the Enable Regular Expressions button [BUG] | ok | default search options are in Options > General |
| [#672](https://github.com/variar/klogg/issues/672) | Can't run klogg.exe on Windows because of missing msvcp140_2.dll | n/a | klogg installer DLLs |
| [#674](https://github.com/variar/klogg/issues/674) | Stop tail and/or bookmark on error | filed [#30](https://github.com/onionhead0708/kloggr/issues/30) |  |
| [#675](https://github.com/variar/klogg/issues/675) | All on one line when open file from SSHFS drive | unchecked | WinSSHFS mounts on Windows |
| [#677](https://github.com/variar/klogg/issues/677) | crashed upon saving search results to file | crash | klogg crash report without steps kloggr can follow |
| [#678](https://github.com/variar/klogg/issues/678) | Right scroll bar covers line ends | n/a | Qt scroll bar over text |
| [#682](https://github.com/variar/klogg/issues/682) | crash | crash | klogg crash report without steps kloggr can follow |
| [#687](https://github.com/variar/klogg/issues/687) | Ubuntu snap package? | filed [#81](https://github.com/onionhead0708/kloggr/issues/81) |  |
| [#688](https://github.com/variar/klogg/issues/688) | what? | crash | klogg crash report without steps kloggr can follow |
| [#689](https://github.com/variar/klogg/issues/689) | Wrong detect concurrency based on real CPU threads (logical cores) | n/a | klogg thread count detection |
| [#691](https://github.com/variar/klogg/issues/691) | Too many tabs to make the window bigger | ok | the tab bar scrolls; it doesn't widen the window |
| [#692](https://github.com/variar/klogg/issues/692) | Feature Request: Change the color of the Mark symbol (arrow) | filed [#36](https://github.com/onionhead0708/kloggr/issues/36) |  |
| [#693](https://github.com/variar/klogg/issues/693) | Regular matching is not highlighted | filed [#4](https://github.com/onionhead0708/kloggr/issues/4) |  |
| [#694](https://github.com/variar/klogg/issues/694) | died | crash | klogg crash report without steps kloggr can follow |
| [#695](https://github.com/variar/klogg/issues/695) | Crash when import a ~800 GB file | crash | klogg crash report without steps kloggr can follow |
| [#700](https://github.com/variar/klogg/issues/700) | Code I am trying to look at is crashing KLOGG. I have opened up this sized file on there before. Today it seems to be crashing it. 40,523KB | crash | klogg crash report without steps kloggr can follow |
| [#703](https://github.com/variar/klogg/issues/703) | Font anti-aliasing | ok | Options > View > Text smoothing |
| [#704](https://github.com/variar/klogg/issues/704) | [23.08] choose color of the currently selected line | filed [#36](https://github.com/onionhead0708/kloggr/issues/36) |  |
| [#705](https://github.com/variar/klogg/issues/705) | playing with large ~3GB file -> copy/paste and then choosing 'Send to scratchpad' leads to crash | crash | klogg crash report without steps kloggr can follow |
| [#706](https://github.com/variar/klogg/issues/706) | button difficult to discern whether to press or not | unchecked | same as #394 |
| [#708](https://github.com/variar/klogg/issues/708) | How to auto highlight the line I marked | filed [#35](https://github.com/onionhead0708/kloggr/issues/35) |  |
| [#709](https://github.com/variar/klogg/issues/709) | Feature Request - create and publish flatpak | filed [#81](https://github.com/onionhead0708/kloggr/issues/81) |  |
| [#711](https://github.com/variar/klogg/issues/711) | [feature request] add sort search result | filed [#24](https://github.com/onionhead0708/kloggr/issues/24) |  |
| [#714](https://github.com/variar/klogg/issues/714) | Clear Log deletes underlying data. | filed [#61](https://github.com/onionhead0708/kloggr/issues/61) |  |
| [#716](https://github.com/variar/klogg/issues/716) | Can I request a feature? | filed [#71](https://github.com/onionhead0708/kloggr/issues/71) |  |
| [#717](https://github.com/variar/klogg/issues/717) | Is there a way to exclude matched lines from UI? | filed [#10](https://github.com/onionhead0708/kloggr/issues/10) |  |
| [#718](https://github.com/variar/klogg/issues/718) | No response | crash | klogg crash report without steps kloggr can follow |
| [#720](https://github.com/variar/klogg/issues/720) | Support full character and size matching. | filed [#40](https://github.com/onionhead0708/kloggr/issues/40) |  |
| [#722](https://github.com/variar/klogg/issues/722) | Feature Request: Keyboard Shortcut to go forward or back to the next highlighter | filed [#41](https://github.com/onionhead0708/kloggr/issues/41) |  |
| [#723](https://github.com/variar/klogg/issues/723) | Why does klogg want to record my screen and audio? | n/a | macOS permission prompt from klogg's Qt build |
| [#731](https://github.com/variar/klogg/issues/731) | Visual indicator on the application icon when something important appears in the logs | filed [#30](https://github.com/onionhead0708/kloggr/issues/30) |  |
| [#733](https://github.com/variar/klogg/issues/733) | potentially multiple vulnerabilities  (14) | n/a | scanner report on klogg's dependencies |
| [#734](https://github.com/variar/klogg/issues/734) | startup with crash | crash | klogg crash report without steps kloggr can follow |
| [#736](https://github.com/variar/klogg/issues/736) | Crash on macOS 14.6.1 (23G93) | crash | klogg crash report without steps kloggr can follow |
| [#738](https://github.com/variar/klogg/issues/738) | KLOGG Crash with a very large file | crash | klogg crash report without steps kloggr can follow |
| [#740](https://github.com/variar/klogg/issues/740) | libssl.so.1.1 missing in appimage | n/a | klogg AppImage OpenSSL |
| [#741](https://github.com/variar/klogg/issues/741) | Feature Request - Allow usage of bold font | ok | Options > View > Bold font |
| [#745](https://github.com/variar/klogg/issues/745) | Why index file read buffer max size 99 Mib? | n/a | klogg read buffer option |
| [#746](https://github.com/variar/klogg/issues/746) | Search results tab should remember used regex | filed [#25](https://github.com/onionhead0708/kloggr/issues/25) |  |
| [#748](https://github.com/variar/klogg/issues/748) | klogg 24.11.0.1681 enable Wrap Text scroll wired in upper part log area. | decided | text wrap shows at most a screen of each line (decisions 2026-11-11) |
| [#749](https://github.com/variar/klogg/issues/749) | klogg 24.11.0.1681 enable Wrap Text scroll wired in Lower part SearchResult Area | decided | same as #748 |
| [#750](https://github.com/variar/klogg/issues/750) | klogg 24.11.0.1681 the new search result tab won't wrap line. | ok | text wrap is a global setting, new results tabs wrap too |
| [#751](https://github.com/variar/klogg/issues/751) | Little grammar pointer | n/a | klogg README |
| [#752](https://github.com/variar/klogg/issues/752) | How to set the shortcut key to close other tabs | filed [#68](https://github.com/onionhead0708/kloggr/issues/68) |  |
| [#753](https://github.com/variar/klogg/issues/753) | Like the default color scheme of VSCode's log file | filed [#37](https://github.com/onionhead0708/kloggr/issues/37) |  |
| [#754](https://github.com/variar/klogg/issues/754) | [feature request] Automatically use the last switched encoding for the same file | ok | the Encoding menu choice is remembered per file |
| [#755](https://github.com/variar/klogg/issues/755) | Feature Request: Package for Ubuntu 24.10 | n/a | klogg .deb; kloggr's needs glibc 2.35 |
| [#756](https://github.com/variar/klogg/issues/756) | Persist search tabs and marks on restart | filed [#63](https://github.com/onionhead0708/kloggr/issues/63) |  |
| [#757](https://github.com/variar/klogg/issues/757) | "Clear file" does not work | ok | Clear File works |
| [#759](https://github.com/variar/klogg/issues/759) | [Feature request] Copy with highlight format | filed [#43](https://github.com/onionhead0708/kloggr/issues/43) |  |
| [#761](https://github.com/variar/klogg/issues/761) | Dark title bar when dark themed | unchecked | same as #287 |
| [#762](https://github.com/variar/klogg/issues/762) | Compile on ARM based systems (Raspberry Pi) | n/a | klogg build on ARM |
| [#764](https://github.com/variar/klogg/issues/764) | Feature Request:  Remove the double window, add a window to show the predfined filters, allow multiple filters active at the same time | filed [#10](https://github.com/onionhead0708/kloggr/issues/10) |  |
| [#767](https://github.com/variar/klogg/issues/767) | Is there a way to scroll to column where match search keyword? | filed [#27](https://github.com/onionhead0708/kloggr/issues/27) |  |
| [#768](https://github.com/variar/klogg/issues/768) | Input field does not work correctly when using Neo 2 keyboard layout with Karabiner Elements on MacOS | unchecked | macOS Neo 2 layout; `-` resizes only in log views, not in the search box |
| [#769](https://github.com/variar/klogg/issues/769) | klogg clash | crash | klogg crash report without steps kloggr can follow |
| [#770](https://github.com/variar/klogg/issues/770) | Lines are cropped near the scroll bar | n/a | Qt text width |
| [#772](https://github.com/variar/klogg/issues/772) | crash | crash | klogg crash report without steps kloggr can follow |
| [#773](https://github.com/variar/klogg/issues/773) | Crash when searching a 5GB file | crash | klogg crash report without steps kloggr can follow |
| [#774](https://github.com/variar/klogg/issues/774) | File closing when trying to change encoding to anything other than auto. | ok | changing the encoding reopens the file in place |
| [#775](https://github.com/variar/klogg/issues/775) | Menu items appear on wrong monitor | n/a | Qt menus on multiple monitors |
| [#776](https://github.com/variar/klogg/issues/776) | No response | crash | klogg crash report without steps kloggr can follow |
| [#777](https://github.com/variar/klogg/issues/777) | Reviewing log file | crash | klogg crash report without steps kloggr can follow |
| [#778](https://github.com/variar/klogg/issues/778) | Feature request: Send selection to new (similar to Open from clipboard) | filed [#69](https://github.com/onionhead0708/kloggr/issues/69) |  |
| [#779](https://github.com/variar/klogg/issues/779) | a crash | crash | klogg crash report without steps kloggr can follow |
| [#780](https://github.com/variar/klogg/issues/780) | [Feature request] Support filtering again within the filtered results | filed [#20](https://github.com/onionhead0708/kloggr/issues/20) |  |
| [#781](https://github.com/variar/klogg/issues/781) | [Feature request] Recover the regex expression of the search input box when switch different results tab | filed [#25](https://github.com/onionhead0708/kloggr/issues/25) |  |
| [#782](https://github.com/variar/klogg/issues/782) | Klogg crashes when selecting text for copying | crash | klogg crash report without steps kloggr can follow |
| [#784](https://github.com/variar/klogg/issues/784) | Crash | crash | klogg crash report without steps kloggr can follow |
| [#785](https://github.com/variar/klogg/issues/785) | libssl v1.1.1 vulnerability reported by the scanners. CVE-2022-1292 | n/a | klogg bundled OpenSSL |
| [#786](https://github.com/variar/klogg/issues/786) | (a URL as the title) | crash | klogg crash report without steps kloggr can follow |
| [#788](https://github.com/variar/klogg/issues/788) | Crash when exit. | crash | klogg crash report without steps kloggr can follow |
| [#789](https://github.com/variar/klogg/issues/789) | Substitute functionality | filed [#28](https://github.com/onionhead0708/kloggr/issues/28) |  |
| [#790](https://github.com/variar/klogg/issues/790) | CMake version incompatibility | n/a | klogg CMake |
| [#792](https://github.com/variar/klogg/issues/792) | Regression: Premature end of line in display (issue #489 is back) | n/a | Qt text width |
| [#793](https://github.com/variar/klogg/issues/793) | Search list - Save to file - is not correctly saving UTF encoding formats | ok | Save to file copies bytes; BOM-less UTF-16 is detected on reopening |
| [#794](https://github.com/variar/klogg/issues/794) | fall back | crash | klogg crash report without steps kloggr can follow |
| [#795](https://github.com/variar/klogg/issues/795) | Highlight matches does not work for logical combining | filed [#4](https://github.com/onionhead0708/kloggr/issues/4) |  |
| [#796](https://github.com/variar/klogg/issues/796) | Klogg crashed loading a big log file | crash | klogg crash report without steps kloggr can follow |
| [#797](https://github.com/variar/klogg/issues/797) | crashed when I double clicked the .log file | crash | klogg crash report without steps kloggr can follow |
| [#798](https://github.com/variar/klogg/issues/798) | [Feature] Shift + Mouse wheel for horizontal scroll | ok | Shift+wheel scrolls sideways |
| [#799](https://github.com/variar/klogg/issues/799) | crash | crash | klogg crash report without steps kloggr can follow |
| [#800](https://github.com/variar/klogg/issues/800) | SNP | crash | klogg crash report without steps kloggr can follow |
| [#801](https://github.com/variar/klogg/issues/801) | Feature request: Ability to color multiple lines at once | filed [#42](https://github.com/onionhead0708/kloggr/issues/42) |  |
| [#802](https://github.com/variar/klogg/issues/802) | [proposal] Live HTTP Log Streaming Support (like azure kudu logstream) | filed [#74](https://github.com/onionhead0708/kloggr/issues/74) |  |
| [#803](https://github.com/variar/klogg/issues/803) | [Critical] klogg hangs deadly on opening a file with a very long line (several mb) | ok | long lines are windowed; indexing doesn't shape text |
| [#805](https://github.com/variar/klogg/issues/805) | sad | crash | klogg crash report without steps kloggr can follow |
| [#807](https://github.com/variar/klogg/issues/807) | macOS crash | crash | klogg crash report without steps kloggr can follow |
| [#808](https://github.com/variar/klogg/issues/808) | 新版的没有中文了吗 | filed [#78](https://github.com/onionhead0708/kloggr/issues/78) |  |
| [#809](https://github.com/variar/klogg/issues/809) | focus goes away from the search field | unchecked | macOS focus leaving the search box, no steps |
| [#810](https://github.com/variar/klogg/issues/810) | Error this | crash | klogg crash report without steps kloggr can follow |
| [#811](https://github.com/variar/klogg/issues/811) | Crash when selecting log lines with the mouse | crash | klogg crash report without steps kloggr can follow |
| [#814](https://github.com/variar/klogg/issues/814) | chrash | crash | klogg crash report without steps kloggr can follow |
| [#817](https://github.com/variar/klogg/issues/817) | Crashed on start | crash | klogg crash report without steps kloggr can follow |
| [#818](https://github.com/variar/klogg/issues/818) | Filter function malfunction | other | needs info |
| [#819](https://github.com/variar/klogg/issues/819) | UTF-8 encoding auto detection failed, while the same file with glogg is working | ok | valid UTF-8 is detected before chardetng runs |
| [#820](https://github.com/variar/klogg/issues/820) | crash | crash | klogg crash report without steps kloggr can follow |
| [#824](https://github.com/variar/klogg/issues/824) | `Open containing folder` menu item does not appear to work correctly | ok | Open Containing Folder |
| [#825](https://github.com/variar/klogg/issues/825) | Klogg Crash | crash | klogg crash report without steps kloggr can follow |
| [#826](https://github.com/variar/klogg/issues/826) | In Windows 11, the open files do not save to the session file | unchecked | Windows 11 session saving: the session is saved on close, check on Windows |
| [#829](https://github.com/variar/klogg/issues/829) | Follow file not displaying correctly; can only see one line at top of viewer. | unchecked | follow display, no steps |
| [#830](https://github.com/variar/klogg/issues/830) | crash when open log file. | crash | klogg crash report without steps kloggr can follow |
| [#831](https://github.com/variar/klogg/issues/831) | Crash while opening another ZIP file | crash | klogg crash report without steps kloggr can follow |
| [#833](https://github.com/variar/klogg/issues/833) | neoglogg: updated and upgraded | other | fork announcement |
| [#834](https://github.com/variar/klogg/issues/834) | Crashed | crash | klogg crash report without steps kloggr can follow |
| [#835](https://github.com/variar/klogg/issues/835) | Tag a stable release including the macOS arm64 dmg (homebrew-cask is still stuck on Rosetta) | n/a | klogg release request |
| [#838](https://github.com/variar/klogg/issues/838) | wrong | crash | klogg crash report without steps kloggr can follow |
| [#839](https://github.com/variar/klogg/issues/839) | Highlighted RTL text is mangled | filed [#9](https://github.com/onionhead0708/kloggr/issues/9) | fixed |
| [#840](https://github.com/variar/klogg/issues/840) | klogg crashed | crash | klogg crash report without steps kloggr can follow |
| [#843](https://github.com/variar/klogg/issues/843) | Useful extra information | crash | klogg crash report without steps kloggr can follow |
| [#846](https://github.com/variar/klogg/issues/846) | uplift with claude | other | fork announcement |
| [#847](https://github.com/variar/klogg/issues/847) | Auto-added quotes enclosing predefined filters break pattern | filed [#3](https://github.com/onionhead0708/kloggr/issues/3) | fixed |
| [#848](https://github.com/variar/klogg/issues/848) | Regex causes crash | crash | klogg crash report without steps kloggr can follow |
| [#851](https://github.com/variar/klogg/issues/851) | Klogg crashes, when more 15 files are opened | crash | klogg crash report without steps kloggr can follow |
| [#852](https://github.com/variar/klogg/issues/852) | [macos 24.11.01685 arm64] Unable to apply / save Preferences - buttons are disabled | n/a | klogg preferences dialog on macOS |
| [#853](https://github.com/variar/klogg/issues/853) | Cannot scroll properly in a file with longer than 4.29 billion lines | ok | line numbers and marks are 64-bit; the scroll position is f64 |
