# Dialog buttons follow the platform, and kloggr draws its own prompts on Linux

**klogg:** Qt's `QDialogButtonBox` orders OK, Cancel and Apply by the platform's
layout (Windows: OK, Cancel, Apply; macOS and GNOME: Cancel, Apply, OK with the
default rightmost). `QMessageBox` does the same for questions, and draws them in
the application's style on every platform. Escape is Cancel and Enter the
default button.

**kloggr** (#181, #182; owner's decisions, 2027-01-02):
- Dialog footers (Options, Highlighters, Predefined filters, Watch list, Export and
  Import settings, Open from URL, the input prompts) and gpui-component alerts
  (crash report, update check, large copy, Extract archive) put their buttons in
  the same order as Qt: OK, Cancel, Apply, right-aligned, on Windows; Cancel,
  Apply, OK with OK rightmost on macOS and Linux.
- Enter is OK and Escape is Cancel in those dialogs. gpui-component's dialog only
  closed on Enter; kloggr's OK applies the changes, as the button does. The
  dialog takes the focus when it opens from a menu, so the keys reach it.
- The Options window's height follows the window: its tabs scroll, and the
  buttons stay visible in a small window.
- On Linux (and FreeBSD) GPUI has no native alert and draws a plain unthemed
  one. kloggr sets its own prompt (`cx.set_prompt_builder`) in the light or dark
  style: the default answer is the rightmost, highlighted button (Tab and
  Shift+Tab move the highlight), Cancel is at
  the left, Enter picks the default and Escape Cancel. macOS and Windows keep the
  system's alerts, which order their buttons themselves.
- A prompt's Cancel button is marked as such (`PromptButton::cancel`), not found by
  its English text, so Escape and the system alerts also find it when the labels
  are translated. The Yes/No question about a missing file became Remove/Keep; the
  session's Replace/Cancel and the notes' Delete/Cancel mark their Cancel.

**Why:** users expect the order of their platform (klogg already follows it
through Qt); a button in the wrong place is clicked by mistake. GPUI's
fallback prompt looked broken next to the rest of the app and didn't answer
Escape.

**Code:** app `dialogs.rs` (`Role`, `footer_order`, `ordered`, `AlertButtons`,
`open_editor`, `prompt_order`, `build_prompt`), `main.rs` (`set_prompt_builder`),
the `ok` methods of `options_dialog.rs`, `highlighters_dialog.rs`,
`saved_searches.rs`, `watch_list.rs`, `settings_bundle.rs`.
