//! Keyboard shortcuts: klogg's defaults, and the user's changes from the
//! options dialog (klogg: `ShortcutAction`, `settings/src/shortcuts.cpp`).
//!
//! Each module lists its shortcuts with an id (klogg's, where klogg has the
//! action), a label, a key context and the default keys. Keys are GPUI
//! keystrokes (`ctrl-shift-f`, `secondary-o` for Ctrl, or Cmd on macOS).
//!
//! A key without Ctrl, Alt or Cmd (`n`, `shift-g`, `home`) only works in the
//! log views, whatever the shortcut's context, so it can still be typed in
//! the search box (except F1–F24).
//!
//! Each action has up to two keys, a primary and a secondary one, as in
//! klogg's options dialog.
//!
//! GPUI's Linux and macOS backends report Shift+digit with Ctrl or Alt as
//! the shifted character (Ctrl+Shift+1 is `ctrl-!`, Option+Shift+1
//! `alt-!`) and kloggr loads bindings without a layout mapping, so there a
//! key with Shift and a digit is also bound as the US layout's symbol
//! (docs/decisions.md).

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::OnceLock;

use gpui::{
    Action, App, DummyKeyboardMapper, KeyBinding, KeyBindingContextPredicate, Keystroke, NoAction,
    SharedString,
};

use crate::log_view;

/// One shortcut (klogg: a `ShortcutAction` and its default keys).
pub struct Shortcut {
    pub id: &'static str,
    pub label: &'static str,
    /// Where the keys work (`None`: anywhere in the window).
    pub context: Option<&'static str>,
    pub keys: Vec<String>,
    pub action: Box<dyn Action>,
    /// Menus show the first key, not the last (see [`Shortcut::menu_shows_first`]).
    pub menu_first: bool,
}

impl Shortcut {
    pub fn new(
        id: &'static str,
        label: &'static str,
        context: Option<&'static str>,
        keys: &[&str],
        action: impl Action,
    ) -> Self {
        Self {
            id,
            label,
            context,
            keys: keys.iter().map(|k| (*k).to_owned()).collect(),
            action: Box::new(action),
            menu_first: false,
        }
    }

    /// Menus show the first key of this shortcut (F5 for Reload, #207).
    /// GPUI's menus show the binding with the highest precedence, the last
    /// one bound, so the keys are bound in reverse order. Without it, a
    /// menu shows the last key (F10 for Follow file).
    pub fn menu_shows_first(mut self) -> Self {
        self.menu_first = true;
        self
    }

    /// The keys in effect, given the user's changes.
    pub fn keys<'a>(&'a self, overrides: &'a BTreeMap<String, Vec<String>>) -> &'a [String] {
        overrides.get(self.id).unwrap_or(&self.keys)
    }

    /// The context `key` is bound in (see the module docs).
    fn context_for(&self, key: &Keystroke) -> Option<&'static str> {
        let m = key.modifiers;
        let function_key = key
            .key
            .strip_prefix('f')
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        if m.control || m.alt || m.platform || function_key {
            self.context
        } else {
            Some(log_view::CONTEXT)
        }
    }

    /// Bindings of `key` to `action`: the key, and on Linux and macOS its
    /// US-layout alias (see the module docs). The alias comes first, so menus show
    /// the key itself.
    fn binding(&self, key: &str, action: Box<dyn Action>) -> Vec<KeyBinding> {
        let stroke = match Keystroke::parse(key) {
            Ok(stroke) => stroke,
            Err(e) => {
                tracing::warn!("shortcut {}: invalid key {key:?}: {e}", self.id);
                return Vec::new();
            }
        };
        let context = self
            .context_for(&stroke)
            .and_then(|c| KeyBindingContextPredicate::parse(c).ok())
            .map(Rc::new);
        let mut keys = Vec::new();
        if BINDS_SHIFTED_ALIASES && let Some(alias) = shifted_digit_alias(&stroke) {
            keys.push(alias);
        }
        keys.push(key.to_owned());
        keys.iter()
            .filter_map(|k| {
                KeyBinding::load(
                    k,
                    action.boxed_clone(),
                    context.clone(),
                    false,
                    None,
                    &DummyKeyboardMapper,
                )
                .inspect_err(|e| tracing::warn!("shortcut {}: {e}", self.id))
                .ok()
            })
            .collect()
    }

    /// Bindings of `keys` to the action, the key menus show last.
    fn bindings(&self, keys: &[String]) -> Vec<KeyBinding> {
        let bind = |k: &String| self.binding(k, self.action.boxed_clone());
        if self.menu_first {
            keys.iter().rev().flat_map(bind).collect()
        } else {
            keys.iter().flat_map(bind).collect()
        }
    }
}

/// Whether Shift+digit keys are also bound as the shifted symbols: on
/// Linux (X11, Wayland) and macOS, whose GPUI backends report them so.
/// macOS was checked from GPUI's source (`parse_keystroke`) and CI only.
const BINDS_SHIFTED_ALIASES: bool = cfg!(any(target_os = "linux", target_os = "macos"));

/// Shift+0 … Shift+9 on a US layout.
const US_SHIFTED_DIGITS: [char; 10] = [')', '!', '@', '#', '$', '%', '^', '&', '*', '('];

/// `ctrl-!` for `ctrl-shift-1`: what GPUI reports on Linux and macOS.
fn shifted_digit_alias(stroke: &Keystroke) -> Option<String> {
    let digit = stroke.key.parse::<usize>().ok().filter(|d| *d < 10)?;
    if !stroke.modifiers.shift || stroke.key.len() != 1 {
        return None;
    }
    let mut alias = stroke.clone();
    alias.modifiers.shift = false;
    alias.key = US_SHIFTED_DIGITS[digit].to_string();
    alias.key_char = None;
    Some(alias.unparse())
}

/// A key as klogg shows it: `Ctrl+Shift+F`, `PgDown`, `F3`; on macOS with
/// the symbols of its menus, as gpui-component's `Kbd` writes them: `⌘W`,
/// `⌃⇧1`, `⌥⌘H`.
pub fn display(key: &str) -> String {
    display_on(key, cfg!(target_os = "macos"))
}

fn display_on(key: &str, mac: bool) -> String {
    let Ok(stroke) = Keystroke::parse(key) else {
        return key.to_owned();
    };
    let m = stroke.modifiers;
    let mut parts: Vec<&str> = Vec::new();
    // macOS's order is ⌃⌥⇧⌘, as Windows' is Ctrl+Alt+Shift+Win.
    for (on, word, symbol) in [
        (m.control, "Ctrl", "⌃"),
        (m.alt, "Alt", "⌥"),
        (m.shift, "Shift", "⇧"),
        (m.platform, "Super", "⌘"),
        (m.function, "Fn", "fn"),
    ] {
        if on {
            parts.push(if mac { symbol } else { word });
        }
    }
    let name = match (stroke.key.as_str(), mac) {
        ("pageup", _) => "PgUp".to_owned(),
        ("pagedown", _) => "PgDown".to_owned(),
        ("escape", false) => "Esc".to_owned(),
        ("escape", true) => "⎋".to_owned(),
        ("enter", true) => "⏎".to_owned(),
        ("backspace" | "delete", true) => "⌫".to_owned(),
        ("backspace", false) => "Backspace".to_owned(),
        ("delete", false) => "Del".to_owned(),
        ("insert", _) => "Ins".to_owned(),
        ("left", true) => "←".to_owned(),
        ("right", true) => "→".to_owned(),
        ("up", true) => "↑".to_owned(),
        ("down", true) => "↓".to_owned(),
        (k, _) => {
            let mut chars = k.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        }
    };
    parts.push(&name);
    parts.join(if mac { "" } else { "+" })
}

/// [`display`] for a text that names a key: a letter without modifiers in
/// lowercase, so that `n` doesn't read as Shift+N.
fn hint(key: &str) -> String {
    match Keystroke::parse(key) {
        Ok(k)
            if !k.modifiers.modified()
                && k.key.len() == 1
                && k.key.chars().all(|c| c.is_ascii_alphabetic()) =>
        {
            k.key.to_ascii_lowercase()
        }
        _ => display(key),
    }
}

/// A key in one canonical spelling (`secondary-` resolved, modifiers in
/// order), to find duplicates.
pub fn normalize(key: &str) -> String {
    Keystroke::parse(key).map_or_else(|_| key.to_owned(), |k| k.unparse())
}

impl Shortcut {}

/// Whether `key` is a valid keystroke.
#[cfg(test)]
pub fn is_valid_key(key: &str) -> bool {
    let dangling = key.ends_with('-') && key != "-" && !key.ends_with("--");
    !key.is_empty()
        && !dangling
        && !key.contains(char::is_whitespace)
        && Keystroke::parse(key).is_ok_and(|k| !k.key.is_empty())
}

/// Bindings of `shortcuts` with their default keys.
#[cfg(test)]
pub fn default_bindings(shortcuts: Vec<Shortcut>) -> Vec<KeyBinding> {
    shortcuts.iter().flat_map(|s| s.bindings(&s.keys)).collect()
}

/// Every shortcut of the app, in the options dialog's order.
pub fn all() -> Vec<Shortcut> {
    let mut all = Vec::new();
    all.extend(crate::workspace::shortcuts());
    all.extend(crate::crawler::shortcuts());
    all.extend(crate::quick_find::shortcuts());
    all.extend(crate::go_to_line::shortcuts());
    all.extend(crate::follow::shortcuts());
    all.extend(crate::part::shortcuts());
    all.extend(crate::notes::shortcuts());
    all.extend(crate::log_view::shortcuts());
    all.extend(crate::highlighters::shortcuts());
    all.extend(crate::table::shortcuts());
    all
}

/// The default keys of every shortcut, by id (built once).
fn default_keys() -> &'static HashMap<&'static str, Vec<String>> {
    static KEYS: OnceLock<HashMap<&'static str, Vec<String>>> = OnceLock::new();
    KEYS.get_or_init(|| all().into_iter().map(|s| (s.id, s.keys)).collect())
}

/// The keys in effect for the shortcuts `ids`, with the user's changes, as
/// the Shortcuts tab shows them and joined with ", " ("F, F10"); `None` when
/// none has a key (#186). Texts that name a key use this, so they show Cmd
/// on macOS and follow a changed key.
pub fn keys_text(ids: &[&str], cx: &App) -> Option<String> {
    let overrides = &crate::preferences::Preferences::get(cx).shortcuts;
    let keys: Vec<String> = ids
        .iter()
        .flat_map(|id| {
            overrides
                .get(*id)
                .or_else(|| default_keys().get(id))
                .cloned()
                .unwrap_or_default()
        })
        .map(|k| hint(&k))
        .collect();
    let mut keys = keys.into_iter();
    let first = keys.next()?;
    // "F, F10"; zh writes "F、F10".
    Some(keys.fold(first, |list, key| {
        crate::tr!("{list}, {key}", list = list, key = key).to_string()
    }))
}

/// The first key in effect for the shortcut `id`, where a text has room
/// for only one. Menus show the last key, unless the shortcut is
/// [`Shortcut::menu_shows_first`] (Reload).
pub fn first_key_text(id: &str, cx: &App) -> Option<String> {
    let overrides = &crate::preferences::Preferences::get(cx).shortcuts;
    overrides
        .get(id)
        .or_else(|| default_keys().get(id))
        .and_then(|keys| keys.first())
        .map(|k| hint(k))
}

/// `text` followed by the keys of the shortcut `id` in brackets, or `text`
/// alone when it has none: "Close (Ctrl+W)".
pub fn with_keys(text: SharedString, id: &str, cx: &App) -> SharedString {
    match keys_text(&[id], cx) {
        Some(keys) => crate::tr!("{text} ({keys})", text = text, keys = keys),
        None => text,
    }
}

/// Binds every shortcut, with the user's changes (at startup).
pub fn bind_all(overrides: &BTreeMap<String, Vec<String>>, cx: &mut App) {
    let bindings: Vec<KeyBinding> = all()
        .iter()
        .flat_map(|s| s.bindings(s.keys(overrides)))
        .collect();
    bind(bindings, cx);
}

/// Applies a change of the user's shortcuts while running. GPUI's keymap
/// only grows, so keys that no longer apply are bound to [`NoAction`] in
/// the same context, which hides the earlier binding, and the new keys are
/// bound after that.
pub fn rebind(
    old: &BTreeMap<String, Vec<String>>,
    new: &BTreeMap<String, Vec<String>>,
    cx: &mut App,
) {
    let mut bindings = Vec::new();
    for s in all() {
        let (before, after) = (s.keys(old), s.keys(new));
        if before == after {
            continue;
        }
        for key in before.iter().filter(|k| !after.contains(k)) {
            bindings.extend(s.binding(key, Box::new(NoAction)));
        }
        bindings.extend(s.bindings(after));
    }
    bind(bindings, cx);
}

/// The key context of gpui-component's text inputs.
const INPUT_CONTEXT: &str = "Input";

/// Contexts whose own keys must stay ahead of the shortcuts (see [`bind`]):
/// the text inputs, and the highlighters dialog's lists (Ctrl+V pastes a
/// highlighter there, not the clipboard into a tab).
const OWN_KEYS: [&str; 2] = [INPUT_CONTEXT, crate::highlighters_dialog::LIST_CONTEXT];

/// Adds `bindings`, keeping the text inputs' own keys (Ctrl+V, Ctrl+X…)
/// ahead of them. GPUI gives a binding without a context the same rank as
/// one of the focused element, and the last one added wins: without this,
/// Ctrl+V in the search box would open the clipboard in a tab, and clearing
/// that shortcut would stop Ctrl+V from pasting. So the inputs' bindings of
/// the same keys are added again, last.
fn bind(bindings: Vec<KeyBinding>, cx: &mut App) {
    let mut inputs: Vec<KeyBinding> = Vec::new();
    for b in cx.key_bindings().borrow().bindings() {
        let of_input = b.predicate().is_some_and(|p| {
            matches!(&*p, KeyBindingContextPredicate::Identifier(name)
                if OWN_KEYS.iter().any(|own| name == own))
        });
        let same_key = |other: &KeyBinding| b.match_keystrokes(other.keystrokes()) == Some(false);
        // Earlier calls added copies: keep one of each.
        if of_input
            && bindings.iter().any(same_key)
            && !inputs
                .iter()
                .any(|i| same_key(i) && i.action().partial_eq(b.action()))
        {
            inputs.push(b.clone());
        }
    }
    cx.bind_keys(bindings);
    cx.bind_keys(inputs);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key a menu item of `action` shows: the binding with the highest
    /// precedence, the last one bound.
    fn menu_key(bindings: Vec<KeyBinding>, action: &dyn Action) -> Option<String> {
        let keymap = gpui::Keymap::new(bindings);
        let last = keymap.bindings_for_action(action).last()?;
        Some(
            last.keystrokes()
                .iter()
                .map(|k| k.inner().unparse())
                .collect::<Vec<_>>()
                .join(" "),
        )
    }

    /// View > Table Mode shows Ctrl+Shift+T (Cmd+Shift+T on macOS), the
    /// owner's choice for #53.
    #[test]
    fn table_mode_menu_shows_ctrl_shift_t() {
        let key = Keystroke::parse("secondary-shift-t").unwrap().unparse();
        assert_eq!(
            menu_key(default_bindings(all()), &crate::table::ToggleTableMode),
            Some(key)
        );
    }

    /// View > Reload shows F5, as the guide and klogg say, and Ctrl+R still
    /// reloads (#207); with keys of the user's, it shows their first.
    #[test]
    fn reload_menu_shows_f5() {
        let reload = crate::follow::Reload;
        assert_eq!(
            menu_key(default_bindings(all()), &reload).as_deref(),
            Some("f5")
        );
        let keys: Vec<String> = default_bindings(all())
            .iter()
            .filter(|b| b.action().partial_eq(&reload))
            .map(|b| b.keystrokes()[0].inner().unparse())
            .collect();
        let ctrl_r = Keystroke::parse("secondary-r").unwrap().unparse();
        assert!(
            keys.contains(&"f5".to_owned()) && keys.contains(&ctrl_r),
            "{keys:?}"
        );
        let s = all()
            .into_iter()
            .find(|s| s.id == "mainwindow.reload")
            .unwrap();
        let mine = vec!["ctrl-shift-r".to_owned(), "f6".to_owned()];
        assert_eq!(
            menu_key(s.bindings(&mine), &reload).as_deref(),
            Some("ctrl-shift-r")
        );
        // Others keep GPUI's order: Follow file shows F10.
        assert_eq!(
            menu_key(default_bindings(all()), &crate::follow::ToggleFollow).as_deref(),
            Some("f10")
        );
    }

    /// Every shortcut a text names (`keys_text`, `with_keys`,
    /// `first_key_text` in the sources) exists: a wrong id shows no key.
    #[test]
    fn key_texts_name_real_shortcuts() {
        let ids: std::collections::HashSet<&str> = all().iter().map(|s| s.id).collect();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut named = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for call in ["keys_text(", "with_keys(", "first_key_text("] {
                for (at, _) in text.match_indices(call) {
                    let rest = &text[at + call.len()..];
                    // The call's arguments, up to its closing bracket.
                    let mut depth = 1;
                    let end = rest
                        .char_indices()
                        .find(|&(_, c)| {
                            depth += match c {
                                '(' => 1,
                                ')' => -1,
                                _ => 0,
                            };
                            depth == 0
                        })
                        .map_or(rest.len(), |(i, _)| i);
                    // Its quoted ids: "area.name".
                    for quoted in rest[..end].split('"').skip(1).step_by(2) {
                        let id_like = quoted.split_once('.').is_some_and(|(a, b)| {
                            !a.is_empty()
                                && !b.is_empty()
                                && quoted.chars().all(|c| {
                                    c.is_ascii_lowercase() || c.is_ascii_digit() || "._".contains(c)
                                })
                        });
                        if id_like {
                            assert!(
                                ids.contains(quoted),
                                "{}: no shortcut {quoted}",
                                path.display()
                            );
                            named += 1;
                        }
                    }
                }
            }
        }
        assert!(named >= 10, "found only {named} ids");
    }

    #[gpui::test]
    fn key_texts_follow_the_keymap(cx: &mut gpui::TestAppContext) {
        use crate::preferences::Preferences;
        cx.update(|cx| {
            gpui_component::init(cx);
            Preferences::init(None, cx);
        });
        let close = display("secondary-w");
        let find_next = display("secondary-g");
        cx.update(|cx| {
            assert_eq!(
                with_keys("Close".into(), "mainwindow.close_file", cx),
                format!("Close ({close})")
            );
            assert_eq!(
                keys_text(&["mainwindow.follow_file"], cx).as_deref(),
                Some("f, F10")
            );
            assert_eq!(
                keys_text(&["logview.qf_next", "qf.find_next"], cx),
                Some(format!("n, F3, {find_next}"))
            );
            // No key: the text alone.
            assert_eq!(keys_text(&["mainwindow.close_all"], cx), None);
            assert_eq!(
                with_keys("Close all".into(), "mainwindow.close_all", cx),
                "Close all"
            );
        });
        // A changed key, and a removed one.
        cx.update(|cx| {
            let mut o = Preferences::get(cx).clone();
            o.shortcuts
                .insert("mainwindow.close_file".into(), vec!["alt-w".into()]);
            o.shortcuts
                .insert("mainwindow.follow_file".into(), Vec::new());
            Preferences::set(o, None, cx);
        });
        cx.update(|cx| {
            assert_eq!(
                with_keys("Close".into(), "mainwindow.close_file", cx),
                format!("Close ({})", display("alt-w"))
            );
            assert_eq!(keys_text(&["mainwindow.follow_file"], cx), None);
        });
    }

    #[test]
    fn ids_are_unique_and_defaults_valid() {
        let all = all();
        let mut ids = std::collections::HashSet::new();
        for s in &all {
            assert!(ids.insert(s.id), "duplicate id {}", s.id);
            for k in &s.keys {
                assert!(is_valid_key(k), "{}: {k}", s.id);
            }
        }
        assert!(!is_valid_key("ctrl-"));
        assert!(!is_valid_key("ctrl a"));
        assert!(is_valid_key("ctrl-shift-f"));
        assert!(is_valid_key("ctrl--") && is_valid_key("-"));
        assert!(!is_valid_key(""));
    }

    #[test]
    fn at_most_two_keys_and_no_duplicates() {
        let mut seen = std::collections::HashMap::new();
        for s in all() {
            assert!(s.keys.len() <= 2, "{}: {:?}", s.id, s.keys);
            for k in &s.keys {
                if let Some(other) = seen.insert(normalize(k), s.id) {
                    panic!("{k} is bound to {other} and {}", s.id);
                }
            }
        }
    }

    #[test]
    fn display_and_aliases() {
        let pc = |k: &str| display_on(k, false);
        assert_eq!(pc("ctrl-shift-f"), "Ctrl+Shift+F");
        assert_eq!(pc("pagedown"), "PgDown");
        assert_eq!(pc("f3"), "F3");
        assert_eq!(pc("shift-g"), "Shift+G");
        assert_eq!(pc("'"), "'");
        // macOS: its menus' symbols, in its order.
        let mac = |k: &str| display_on(k, true);
        assert_eq!(mac("cmd-w"), "⌘W");
        assert_eq!(mac("alt-cmd-h"), "⌥⌘H");
        assert_eq!(mac("ctrl-shift-1"), "⌃⇧1");
        assert_eq!(mac("cmd-shift-enter"), "⇧⌘⏎");
        assert_eq!(mac("f10"), "F10");
        // Texts: a plain letter in lowercase.
        assert_eq!(hint("n"), "n");
        assert_eq!(hint("shift-n"), display("shift-n"));
        assert_eq!(normalize("shift-ctrl-a"), normalize("ctrl-shift-a"));
        let alias = |k: &str| shifted_digit_alias(&Keystroke::parse(k).unwrap());
        assert_eq!(alias("ctrl-shift-1").as_deref(), Some("ctrl-!"));
        assert_eq!(alias("ctrl-shift-0").as_deref(), Some("ctrl-)"));
        assert_eq!(alias("ctrl-1"), None);
        assert_eq!(alias("ctrl-shift-a"), None);
        assert_eq!(alias("alt-shift-1").as_deref(), Some("alt-!"));
        assert_eq!(alias("alt-shift-0").as_deref(), Some("alt-)"));
    }

    /// The color label and Color Lines keys are also bound as the shifted
    /// symbols where GPUI reports those (Linux and macOS).
    #[test]
    fn shifted_digit_keys_get_aliases() {
        let s = Shortcut::new("t", "t", Some(log_view::CONTEXT), &[], NoAction);
        for key in ["ctrl-shift-1", "alt-shift-1", "alt-shift-0"] {
            let bindings = s.binding(key, Box::new(NoAction));
            let expected = if cfg!(any(target_os = "linux", target_os = "macos")) {
                2
            } else {
                1
            };
            assert_eq!(bindings.len(), expected, "{key}");
        }
        assert!(BINDS_SHIFTED_ALIASES == cfg!(any(target_os = "linux", target_os = "macos")));
    }

    #[test]
    fn bare_keys_only_work_in_log_views() {
        let s = Shortcut::new("t", "t", Some("Crawler"), &[], NoAction);
        let ctx = |k: &str| s.context_for(&Keystroke::parse(k).unwrap());
        assert_eq!(ctx("n"), Some(log_view::CONTEXT));
        assert_eq!(ctx("shift-n"), Some(log_view::CONTEXT));
        assert_eq!(ctx("home"), Some(log_view::CONTEXT));
        assert_eq!(ctx("f3"), Some("Crawler"));
        assert_eq!(ctx("ctrl-g"), Some("Crawler"));
        assert_eq!(ctx("alt-1"), Some("Crawler"));
    }
}
