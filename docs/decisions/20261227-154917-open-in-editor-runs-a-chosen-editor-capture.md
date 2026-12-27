# Open in Editor runs a chosen editor; capture groups per highlighter; per-user Windows installer

**klogg:** Open in Editor opens the system's default application, which does nothing visible when that application is klogg (variar/klogg#116). In "highlight only match" mode, a highlighter pattern with capture groups always colours only the groups (#373). Windows has only a per-machine installer, which needs administrator rights (#142).

**kloggr:**
- **Options > File > External editor**: a command line with `{file}` and `{line}` (the selected line) placeholders, the path appended when `{file}` is missing, `"…"` / `'…'` quoting without backslash escapes (Windows paths). Empty: the system's default application, as klogg. When that sends the file straight back to kloggr (it arrives from another launch within 5 s), kloggr explains that it is the default application and offers to open the options, instead of silently showing the tab.
- Each highlighter has **Capture groups only**, on by default (klogg's behaviour); off, the whole match is coloured. Written to klogg `.conf` exports as `capture_groups`, which klogg ignores.
- A second Windows installer, `kloggr-<version>-x64-user.msi` (`packaging/windows/kloggr-user.wxs`), installs for the current user into `%LOCALAPPDATA%\Programs\kloggr`, without administrator rights. It is a separate product (own UpgradeCode): per-user and per-machine installs can't upgrade each other. The per-machine `.msi` is unchanged. The Release workflow installs and uninstalls it as a smoke test.

**Why:** associating `.log` files with kloggr is common, and then Open in Editor looked broken; an editor command also lets it open at the selected line. Patterns copied from searches often have groups for other reasons, and `(?:…)` is little known. Locked-down machines can't run a per-machine installer, and the portable .zip has no Start menu entry or uninstaller. A single dual-purpose (`perUserOrMachine`) MSI was rejected: without an installer UI it defaults to per-user, so updating would leave the existing per-machine installs behind as a second copy.

**Code:** `kloggr_core::editor`, `Workspace::open_in_editor`, `Workspace::came_back`; `Highlighter::capture_groups`; `packaging/windows/kloggr-user.wxs`, `scripts/package-windows.sh`, `.github/workflows/release.yml`.
