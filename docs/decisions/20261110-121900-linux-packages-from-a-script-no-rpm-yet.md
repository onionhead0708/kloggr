# Linux packages from a script, no RPM yet

**klogg:** CMake's CPack builds .deb and .rpm (dependencies found with shlibdeps), and linuxdeployqt builds an AppImage that bundles Qt and other libraries.

**kloggr:**
- `scripts/package-linux.sh` builds a tarball (a `bin/` + `share/` tree to extract into `~/.local` or `/usr/local`) and a .deb with `dpkg-deb`. The .deb's dependencies come from `dpkg-shlibdeps`, plus `libvulkan1` and `libwayland-client0`, which GPUI loads at run time.
- An AppImage is built only when `appimagetool` is installed. It bundles nothing besides the binary: kloggr links only libc, libxcb and libxkbcommon, which desktops have.
- No .rpm yet.
- The icon is kloggr's own (`packaging/icon/kloggr.svg`), not klogg's. Windows use app id `kloggr`, matching `kloggr.desktop`.

**Why:** a Rust binary has few shared-library dependencies, so plain tools are enough and no extra cargo tools are needed. Using klogg's icon would make the two apps look the same.
