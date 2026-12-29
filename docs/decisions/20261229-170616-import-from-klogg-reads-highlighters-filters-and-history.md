# Import from klogg reads highlighters, filters and history, not options

**klogg:** has no import of another program's settings. It exports and imports its highlighters (`.conf`) and its predefined filters, each on its own. Its settings live in two `QSettings` files: `klogg.ini` / `klogg.conf` (highlighters, filters, options) and `klogg_session.ini` / `.conf` (search history, recent files, session). On macOS they are property lists in `~/Library/Preferences` (`com.klogg.klogg.plist`).

**kloggr:** **Tools > Import from klogg…** (#133) reads klogg's settings file where klogg keeps it, or asks for one (a portable klogg keeps `klogg.conf` next to `klogg.exe`), and reads the session file next to it. Then it shows the Import Settings dialog of #76: highlighter sets with color labels, predefined filters and search history, each ticked (the history only if ticked), added to kloggr's or replacing them. The property lists are read with the `plist` crate. klogg's options and shortcuts are not imported: their keys and units differ, and a wrong mapping is worse than none.

**Why:** owner's decision on #133 (2026-12-29): someone moving from klogg shouldn't have to export each part from klogg first, and the search history has no klogg export at all.

**Code:** `kloggr-core::klogg_import` (`default_path`, `session_path`, `read_files`), `searches::klogg_filters`, `highlight::klogg_conf::import_ini`, `bundle::SettingsBundle::from_parts`; app `settings_bundle::{import_klogg, import_klogg_file}`, `BundleDialog::import_klogg`.
