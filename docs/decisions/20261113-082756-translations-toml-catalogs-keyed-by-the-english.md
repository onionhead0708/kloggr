# Translations: TOML catalogs keyed by the English text; Chinese ships as drafts

**klogg:** Qt Linguist `.ts` files compiled into the app; Simplified and Traditional Chinese ship. Options > General > Language, applied after a restart.

**kloggr:** every message goes through `tr!` with its English text as the key, looked up in a TOML catalog (`docs/translating.md`). Catalogs are built in or read from the configuration folder's `translations` folder; the language is chosen in Options > General > Language (default: the system's) and applies from the next start, as in klogg. `crates/kloggr-app/locales/template.toml` lists every message and a test keeps it current. Simplified and Traditional Chinese ship built in (#78), as klogg's do, but named as drafts in the language list ("简体中文 (draft)", "繁體中文 (draft)"): partly from klogg's catalogs, reviewed by the owner, who isn't a professional translator. klogg builds only zh_CN into its releases. A Chinese system is matched by script (`zh-HK`, `zh-Hant` → zh-TW).

**Why:** TOML needs no Qt tools to edit, and a catalog in the configuration folder can be tried without building kloggr. Translations written without a reader of the language reviewing them would be worse than English: the Chinese ones were reviewed by the owner, and are called drafts so that users know they can be improved. Key names, encoding names, system error details and the command line stay English.

**Code:** `kloggr_core::i18n`, `crates/kloggr-app/src/i18n.rs`.
