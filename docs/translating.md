# Translating kloggr

kloggr's interface is in English. A translation is a TOML file, a *catalog*,
that maps each English message to its translation. No tools are needed besides
a text editor.

## Make a catalog

1. Copy `crates/kloggr-app/locales/template.toml` to a file named after your
   language, such as `de.toml` or `zh-CN.toml`.
2. Fill in `language` (a [BCP 47](https://www.rfc-editor.org/info/bcp47) tag:
   `de`, `fr`, `zh-CN`, `zh-TW`, `pt-BR`) and `name` (the language's name in
   itself: `Deutsch`, `简体中文`).
3. Translate the messages: the text right of each `=`. An empty translation
   keeps the English text, so a catalog can be finished bit by bit.

```toml
language = "de"
name = "Deutsch"

[messages]
"Open…" = "Öffnen…"
"{count} lines" = "{count} Zeilen"
"Search in progress ({percent} %)… {matches} found so far." = "Suche läuft ({percent} %)… bisher {matches} gefunden."
```

Words in braces, like `{count}` or `{file}`, are filled in by kloggr: keep them
as they are (same names), but move them wherever your language needs them.
`\n` is a line break. Messages that start with a space or ` — ` are joined to
other text: keep that space or dash.

Some messages are Markdown (the About text): keep the links and `**bold**`
marks.

## Try it

Put the catalog in the `translations` folder of kloggr's configuration folder:

| system | folder |
|---|---|
| Linux | `~/.config/kloggr/translations/` |
| macOS | `~/Library/Application Support/kloggr/translations/` |
| Windows | `%APPDATA%\kloggr\translations\` |

Then choose it in **Tools > Options… > General > Language** and restart
kloggr. With **System** chosen, kloggr uses the catalog that matches the
system's language (`zh-TW` finds a `zh-TW` catalog, else any `zh` one).
Chinese goes by script first: `zh-HK`, `zh-MO` and `zh-Hant` find a `zh-TW`
catalog, and `zh-SG` and `zh-Hans` a `zh-CN` one, before any other `zh`
catalog.

## Chinese (drafts)

kloggr ships Simplified (`zh-CN`) and Traditional Chinese (`zh-TW`, Taiwan
usage) catalogs, in `crates/kloggr-app/locales/`. They are **drafts**: the
owner reviewed them, but isn't a professional translator, so the language
list shows them as "简体中文 (draft)" and "繁體中文 (draft)". Improvements
are welcome.

`docs/translations/zh-review.xlsx` (and `docs/translations/zh-review.md`)
lists every message with both translations and klogg's, plus the terms the
catalogs use (filter 过滤 / 篩選, follow 跟随 / 追蹤, scratchpad 暂存器 /
便條簿…): keep to them, or propose changing a term everywhere. Each entry of
the catalogs says where it comes from: `# klogg` (klogg's `zh_CN.ts` /
`zh_TW.ts`, GPL-3.0-or-later), `# klogg, edited`, or `# new`.

## Ship it with kloggr

Send the catalog as a pull request:

1. Add it to `crates/kloggr-app/locales/`.
2. Add `include_str!("../locales/<tag>.toml")` to `BUILT_IN` in
   `crates/kloggr-app/src/i18n.rs`.
3. `cargo test -p kloggr-app` checks that it parses, translates every
   message and keeps each message's placeholders.

## For developers

Every message shown to the user goes through `tr!`:

```rust
.label(tr!("Search"))
tr!("{count} matches", count = n)
```

Messages kept in constants are marked with `msg!` and translated where they are
shown with `crate::i18n::tr(label)`. After adding or changing a message,
regenerate the template:

```bash
KLOGGR_UPDATE_TEMPLATE=1 cargo test -p kloggr-app template
```

The `template_lists_every_message` test fails while the template is out of
date, and `built_in_catalogs_are_complete` while a built-in catalog lacks a
message: add it to `zh-CN.toml` and `zh-TW.toml` too (marked `# new`), or ask
for a translation in the pull request. When an English message changes, its old translations no longer match
and fall back to English until they are updated.

English style, for new messages (#187, `docs/decisions/`):

- Menu items, main and context menus alike, are in Title Case: "Close
  Others", "Save Search as Filter…" (*a*, *as*, *in*, *of*, *to*, *with* and
  the like stay lower case inside a label).
- Buttons, checkboxes, labels and tooltips are in sentence case: "Show
  records", "Use as default".
- US spelling: "color", not "colour".
- An item that opens a dialog ends with "…".

Translations follow their own language's conventions; Chinese has no case.

Not translated: key names (Ctrl, Shift, Esc), encoding names, error details
from the system, log file messages and the command line's `--help`.
