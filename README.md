# kloggr

A fast viewer for very large log files (multi-GB), written in Rust with a
[GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) interface.
kloggr is a rewrite of [klogg](https://github.com/variar/klogg) and follows its
behaviour and keyboard commands closely.

> Status: early. Linux is the main platform. Windows and macOS builds are
> made by CI but tested less, and they are not code-signed (see below).

![kloggr showing a log with highlighted log levels, the lines matching ERROR|WARN in the filtered view, and the overview bar](docs/screenshots/main-window.png)

## Why kloggr?

I've been a big fan of [glogg](https://github.com/nickbnf/glogg) and later
[klogg](https://github.com/variar/klogg) for years. They were my main tools
for troubleshooting through huge log files. klogg hasn't had a release since
v22.06 in June 2022, though, and there were features I wanted that it doesn't
have. One example is **frozen columns**: keeping the start of each line (a
timestamp, say) in place while you scroll sideways. In kloggr that's
*View → Freeze Columns in Main View* and *Freeze Columns in Filtered View*.

So I rebuilt klogg in Rust. That's where the name comes from: **kloggr**,
*klogg in Rust*.

- **Speed.** Rust compiles to fast native code and makes it safe to use every
  CPU core. Measured for v0.7.0 on a 4-core VM ([benchmarks](docs/benchmarks.md)):
  - a 1 GiB log already in memory is indexed 3–4.5× faster than by klogg
    (typical lines: 0.17 s against 0.66 s), a 10 GiB one about 3× faster;
  - a search with kloggr-grep is 2.7–9× faster than with klogg_grep on 1 GiB,
    and 4–8× on 10 GiB (more with very short lines);
  - read from the disk, both are limited by the drive: on 10 GiB files klogg
    is 10–25% ahead on typical and UTF-16 lines, kloggr 2.7× on short lines;
  - kloggr's own memory while indexing is small (14 MiB for 1 GiB, klogg's
    118 MiB). It maps the file, so the file's pages count in its RSS too:
    they are the system's file cache, freed first when memory runs short.
- **Built with AI.** I'm not familiar with the glogg or klogg code, or with
  Rust. So I used [Claude Code](https://claude.com/claude-code) to rebuild the
  whole project: Claude read klogg's source as the reference and rewrote it in
  Rust, feature by feature. Where kloggr deliberately behaves differently from
  klogg, the reason is recorded in [`docs/decisions.md`](docs/decisions.md).
- **Open to everyone.** The code is public under the GPL, like klogg. You're
  welcome to fork it, open issues and send pull requests.
- **Please be patient.** I work on kloggr with a personal Claude Pro
  subscription, which has usage limits. Fixes and new features may take a
  while, so pull requests are especially appreciated.

## Features

- Opens multi-GB files quickly: memory-mapped, indexed in parallel, with
  progress. Detects UTF-8, UTF-16 and legacy encodings.
- Search with regular expressions, plain text or case-insensitive text, and
  klogg's boolean combinations (`"error" and not "timeout"`). Matching lines
  appear in a filtered view under the file.
- Quick find (`/`, `n`, `N`), marks, jump to line, an overview bar of matches.
- Follow mode for growing files, with rotation and truncation detection.
- Highlighters, highlighter sets and color labels; klogg `.conf` import and
  export.
- Tabs and sessions, frozen columns, wide (CJK) characters.
- Hide the lines matching a pattern, show each match's whole multi-line
  record (a stack trace, say), context lines around matches, search within
  results and in all open files.
- Predefined filters (in groups), search history, a watch list that alerts
  on new matching lines, notes on lines, scratchpad with encoders and
  decoders.
- Opens gzip, bzip2, xz, zip, 7z and tar files directly, files from URLs
  (followed as they grow), and standard input (`command | kloggr -`).
- Block (column) selection, Ctrl+click lines, export to HTML with the
  colors, tabs movable between windows.
- `kloggr-grep`, a command-line search with the same engine, like klogg's
  `klogg_grep` (not in the packages yet: `cargo build --release -p kloggr-grep`).
  With `--csv` or `--tsv` it splits the matching lines into columns by their
  log format (logback, Python, logcat, syslog, access logs, or your own).
- The interface can be translated with a text file, no build needed. It's in
  English, with draft Simplified and Traditional Chinese: translations are
  welcome ([`docs/translating.md`](docs/translating.md)).

Differences from klogg are listed in [`docs/decisions.md`](docs/decisions.md).

| Quick find | Dark style and boolean search |
|---|---|
| ![Quick find for "timeout", at the second of 80 occurrences](docs/screenshots/quick-find.png) | ![The dark style, with the boolean search "PaymentClient" and not "authorized"](docs/screenshots/dark-style.png) |

![The Highlighters dialog with the built-in "Log levels" set](docs/screenshots/highlighters.png)

The [user guide](docs/user-guide.md) describes every feature; it is also in
the app, under **Help > Documentation**. The screenshots are taken with
`scripts/screenshots.sh`.

## Install

Download a package from the
[releases page](https://github.com/onionhead0708/kloggr/releases).
Each release has a `SHA256SUMS` file with the packages' checksums; in the
folder of the downloads, `sha256sum -c SHA256SUMS --ignore-missing` checks
them (`shasum -a 256 -c` on macOS, `Get-FileHash` in PowerShell).

### Linux

- **AppImage**: `chmod +x kloggr-*.AppImage` and run it.
- **Debian / Ubuntu**: `sudo apt install ./kloggr_*.deb`
- **Tarball**: extract it and copy `bin/` and `share/` into `~/.local` or
  `/usr/local`.

kloggr draws with Vulkan, so it needs a Vulkan driver (`mesa-vulkan-drivers`
on most Linux systems).

### Windows (10 and 11, x64)

- **Installer**: run `kloggr-*-x64.msi` to install for all users (asks for
  administrator rights), or `kloggr-*-x64-user.msi` to install for yourself
  only, into `%LOCALAPPDATA%\Programs\kloggr`, without administrator rights.
  kloggr appears in the Start menu and can be uninstalled from Settings >
  Apps. The two are separate installations; use one of them.
- **Portable**: unzip `kloggr-*-windows-x64.zip` anywhere and run
  `kloggr.exe`.

The packages are not code-signed, so SmartScreen may show *"Windows protected
your PC"* the first time. Click **More info**, then **Run anyway**.

Known issue: while a log is open in kloggr, Windows doesn't let other programs
truncate it (appending works). A program that clears or rewrites its log in
place may get an error until you close the file in kloggr.

### macOS (11 or later, Apple Silicon and Intel)

Open `kloggr-*-macos-universal.dmg` and drag **kloggr** to **Applications**.
The dmg's `README.txt` explains the steps below too.

The app is not signed with an Apple Developer ID or notarized, so macOS blocks
the first start (*"kloggr" can't be opened* or *Apple could not verify…*).
To allow it:

1. Try to open kloggr once and close the message.
2. Open **System Settings > Privacy & Security**, scroll down and click
   **Open Anyway** next to the message about kloggr, then confirm.

Or, in Terminal: `xattr -dr com.apple.quarantine /Applications/kloggr.app`
(also when macOS says kloggr *is damaged*, which has no Open Anyway button).

## Build from source

Install Rust through [rustup](https://rustup.rs); the version is pinned in
`rust-toolchain.toml`.

- **Linux** (Ubuntu): `build-essential pkg-config cmake libfontconfig-dev
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libdbus-1-dev
  libvulkan-dev mesa-vulkan-drivers`
- **Windows**: Visual Studio Build Tools with the C++ workload.
- **macOS**: Xcode (the full app, for the Metal shader compiler).

```bash
cargo run --release -p kloggr-app -- path/to/file.log
cargo test
```

Packages go to `target/package/`:

```bash
scripts/package-linux.sh     # AppImage (with appimagetool), .deb, tarball
scripts/package-windows.sh   # .zip, and .msi with WiX 5 (Git Bash on Windows)
scripts/package-macos.sh     # universal .dmg (on a Mac)
```

Pushing a tag like `v0.2.0` makes GitHub Actions build all of them and
publish a release.

## License

GPL-3.0-or-later, the same as klogg. See [`LICENSE`](LICENSE). kloggr
reproduces klogg's behaviour and ports parts of its code; klogg is
Copyright (C) its authors (Nicolas Bonnefon, Anton Filimonov and contributors).

The packages also ship `THIRD-PARTY-LICENSES` (`THIRD-PARTY-LICENSES.txt` on
Windows and macOS), next to `LICENSE`: the licences of the Rust crates linked
into kloggr, with their texts. It is written by
`scripts/third-party-licenses.sh` ([cargo-about](https://github.com/EmbarkStudios/cargo-about)).
