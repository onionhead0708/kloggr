# The kloggr icon

A page outline holding log lines, one of them a match (green), in the line
style of rr-commander's icon (Lucide's file shape, ISC). Drawn for kloggr,
GPL-3.0-or-later.

- `kloggr.svg`: the icon, transparent around the page. Installed as the
  scalable icon on Linux.
- `kloggr-small.svg`: thicker lines, for 64 px and less; sharp at 24 and 48.
- `kloggr-mac.svg`: on a white tile, for macOS.

`make.sh` draws the rest from them:

- `crates/kloggr-app/assets/kloggr-128.png`: the X11 window icon and the one
  in kloggr's own title bar (Linux).
- `packaging/linux/kloggr.png`: 256 px, for the packages and the AppImage.
- `packaging/macos/kloggr-1024.png`: for the `.icns` (`scripts/package-macos.sh`).
- `packaging/windows/kloggr.ico`: in `kloggr.exe` (`crates/kloggr-app/build.rs`)
  and the installer.

Comments go inside `<svg>`: Ubuntu 24.04 does not recognise a file that starts
with them. After a change to an SVG run `./make.sh`. It needs `resvg`
(`cargo install resvg`, or `RESVG=program`) and Python's Pillow.
