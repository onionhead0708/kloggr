# Follow mode starts again from a simple scroll at the bottom

**klogg:** while you're at the bottom, follow mode starts again after you "pull" the view past the end by a set distance (`followElasticHook_`, `HookThreshold`), and the view draws the pull.

**kloggr:** any wheel scroll down while already at the bottom starts follow mode again, as does Shift+G at the bottom (also in klogg). Scrolling up, Page Up, a jump (marks, `g`, Ctrl+L, quick find) or selecting a row in the filtered view stops it.

**Why:** this is simpler, and it doesn't need the elastic animation. Revisit it if starting follow by accident turns out to be annoying.
