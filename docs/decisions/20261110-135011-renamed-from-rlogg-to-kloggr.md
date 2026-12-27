# Renamed from rlogg to kloggr

**Before:** the project, crates, binary and config folder were called rlogg.

**Now:** kloggr (crates `kloggr-core`, `kloggr-app`, binary `kloggr`, `~/.config/kloggr`, `KLOGGR_*` variables). On first start, settings in `~/.config/rlogg` move to `~/.config/kloggr`. Older entries in this file were updated to the new name.

**Why:** github.com/jmichaelsturm/rlogg is another Rust viewer for very large text files. The new name keeps the link to klogg and avoids confusing the two.
