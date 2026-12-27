# macOS Open With also offers kloggr for compressed logs

**klogg:** its `Info.plist` declares `public.text` as a Viewer document type, so Finder offers klogg in Open With for text files; files arrive through `QFileOpenEvent`.

**kloggr:** `public.text`, `public.plain-text` and `public.log`, plus gzip, bzip2, xz, zip, 7z and tar archives, all with rank Alternate (offered, never the default app). The files arrive as `file://` URLs through GPUI's `on_open_urls`, at launch or while running, and open in the last active window like files from a second launch.

**Why:** kloggr opens compressed logs and archives itself, so Open With should offer it for them too. Alternate keeps kloggr from taking over any file type.

**Code:** `scripts/package-macos.sh`, `on_open_urls` in `main.rs`, `kloggr_core::instance::path_from_file_url`.
