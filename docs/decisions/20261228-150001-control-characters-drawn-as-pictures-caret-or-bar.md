# Control characters drawn as pictures, in caret notation or as a bar

**klogg:** draws nothing for C0 control characters other than tabs (Qt gives them no glyph), so FIX messages separated by SOH run together: `8=FIX.4.435=D49=CLIENT`.

**kloggr:** control characters are always visible. Options > View > Control characters chooses how: `␁` (Unicode control pictures, the default), `^A` (caret notation, two columns; DEL is `^?`), or `|` (DEL stays `␡`). NUL is a space and tabs expand, as in klogg. This is display only: search, quick find, copy and Save to file use the real characters, and match columns follow the two-column `^A`. Tools > Scratchpad has **Format FIX**, which writes a FIX message one field a line with tag names and the meaning of common values.

**Why:** #45: FIX logs are unreadable without visible separators; some people read `^A` or `|` faster than the control pictures. Control pictures also keep the shaper from seeing control characters.

**Code:** `kloggr-core::text::{display, set_control_chars}`, `options::ControlChars`, `kloggr-core::scratch::format_fix`, app `preferences::apply_style`, `scratchpad::TRANSFORMS`.
