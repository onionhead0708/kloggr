# Settings exported and imported in one file

**klogg:** the highlighters can be exported to and imported from a `.conf` file, and so can the predefined filters, each on its own (klogg issue #494 asked for all settings at once; the maintainer said the settings files can be copied by hand).

**kloggr:** **Tools > Export Settings…** writes one TOML file holding the options with the shortcuts, the highlighters (with the color label and Color Lines styles) and the predefined filters; the search history only when checked (off by default). The session (open, recent and favorite files, windows) is never included. **Tools > Import Settings…** shows the parts the file holds, each with a check box: the options and shortcuts are replaced; the highlighters, filters and history are either added to (sets with a known id or name, and filters with a known pattern, are skipped, as the existing imports do) or replaced. Each part keeps its file's own format and version: a part written by a newer kloggr is skipped, unknown fields are ignored, and values out of range are dropped as when loading. The changes take effect at once.

**Why:** issue #76, owner's decision of 2026-12-29: moving kloggr to another computer shouldn't mean finding three files. The history is personal and the session names this computer's files.

**Code:** `kloggr-core::bundle` (`SettingsBundle`, `Parts`, `Merge`), app `settings_bundle`, `Highlighters::sets`.
