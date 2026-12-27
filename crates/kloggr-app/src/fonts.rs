//! The installed fonts, for Options > View > Font family (issue #105):
//! monospace ones first, measured once per run on a worker thread.

use std::sync::Arc;

use gpui::{App, Context, Global, SharedString, TextSystem, px};
use gpui_component::select::{SearchableVec, SelectGroup, SelectItem};

use crate::tr;

/// The installed font families, split by whether they are monospaced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontList {
    pub monospace: Vec<String>,
    pub other: Vec<String>,
}

/// Whether `family` draws `i` as wide as `M` (and as `0`).
pub fn is_monospace(text_system: &TextSystem, family: &str) -> bool {
    let id = text_system.resolve_font(&gpui::font(family.to_owned()));
    let width = |ch| text_system.advance(id, px(16.), ch).map(|s| s.width);
    match (width('i'), width('M'), width('0')) {
        (Ok(i), Ok(m), Ok(zero)) => (i - m).abs() < px(0.01) && (i - zero).abs() < px(0.01),
        _ => false,
    }
}

/// Sorts `names` into monospace and other fonts.
pub fn classify(text_system: &TextSystem, names: Vec<String>) -> FontList {
    let mut list = FontList::default();
    for name in names {
        if is_monospace(text_system, &name) {
            list.monospace.push(name);
        } else {
            list.other.push(name);
        }
    }
    list
}

struct Fonts(Arc<FontList>);

impl Global for Fonts {}

/// The fonts measured earlier in this run, if any.
pub fn cached(cx: &App) -> Option<Arc<FontList>> {
    cx.try_global::<Fonts>().map(|f| f.0.clone())
}

/// Measures the installed fonts on a worker (once per run), then calls
/// `done` with them.
pub fn load<T: 'static>(
    cx: &mut Context<T>,
    done: impl FnOnce(&mut T, Arc<FontList>, &mut gpui::Window, &mut Context<T>) + 'static,
    window: &mut gpui::Window,
) {
    if let Some(list) = cached(cx) {
        done_later(list, done, window, cx);
        return;
    }
    let text_system = cx.text_system().clone();
    let (tx, rx) = futures_channel();
    crate::background::spawn_blocking(
        "kloggr-fonts",
        move || {
            let names = text_system.all_font_names();
            tx.send_blocking(classify(&text_system, names)).ok();
        },
        cx,
    );
    cx.spawn_in(window, async move |this, cx| {
        let Ok(list) = rx.recv().await else { return };
        let list = Arc::new(list);
        this.update_in(cx, |this, window, cx| {
            cx.set_global(Fonts(list.clone()));
            done(this, list, window, cx);
        })
        .ok();
    })
    .detach();
}

fn done_later<T: 'static>(
    list: Arc<FontList>,
    done: impl FnOnce(&mut T, Arc<FontList>, &mut gpui::Window, &mut Context<T>) + 'static,
    window: &mut gpui::Window,
    cx: &mut Context<T>,
) {
    cx.spawn_in(window, async move |this, cx| {
        this.update_in(cx, |this, window, cx| done(this, list, window, cx))
            .ok();
    })
    .detach();
}

fn futures_channel() -> (
    async_channel::Sender<FontList>,
    async_channel::Receiver<FontList>,
) {
    async_channel::bounded(1)
}

/// A row of the font drop-down: a family, or the default (empty value).
#[derive(Debug, Clone, PartialEq)]
pub struct FontItem {
    title: SharedString,
    value: String,
}

impl SelectItem for FontItem {
    type Value = String;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &String {
        &self.value
    }
}

pub type FontItems = SearchableVec<SelectGroup<FontItem>>;

/// The drop-down's rows: "Default (theme font)", then the monospace fonts,
/// then the others. `current`, if not installed, is listed too so it stays
/// chosen.
pub fn items(list: &FontList, default: &str, current: Option<&str>) -> FontItems {
    let item = |name: &str| FontItem {
        title: name.to_owned().into(),
        value: name.to_owned(),
    };
    let mut first = SelectGroup::new(tr!("Default")).item(FontItem {
        title: tr!("Default ({font})", font = default),
        value: String::new(),
    });
    if let Some(current) = current
        .filter(|c| !c.is_empty() && !list.monospace.iter().chain(&list.other).any(|n| n == c))
    {
        first = first.item(FontItem {
            title: tr!("{font} (not installed)", font = current),
            value: current.to_owned(),
        });
    }
    let mut groups = vec![first];
    if !list.monospace.is_empty() {
        groups
            .push(SelectGroup::new(tr!("Monospace")).items(list.monospace.iter().map(|n| item(n))));
    }
    if !list.other.is_empty() {
        groups.push(SelectGroup::new(tr!("Other fonts")).items(list.other.iter().map(|n| item(n))));
    }
    SearchableVec::new(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_component::select::SelectDelegate;

    #[gpui::test]
    fn items_put_the_default_and_monospace_first(cx: &mut gpui::TestAppContext) {
        let list = FontList {
            monospace: vec!["Mono A".into(), "Mono B".into()],
            other: vec!["Sans".into()],
        };
        cx.update(|_| {
            let items = items(&list, "Theme Mono", Some("Gone"));
            assert_eq!(
                items.position(&String::new()).map(|p| (p.section, p.row)),
                Some((0, 0))
            );
            assert_eq!(
                items
                    .position(&"Gone".to_owned())
                    .map(|p| (p.section, p.row)),
                Some((0, 1))
            );
            assert_eq!(
                items
                    .position(&"Mono B".to_owned())
                    .map(|p| (p.section, p.row)),
                Some((1, 1))
            );
            assert_eq!(
                items
                    .position(&"Sans".to_owned())
                    .map(|p| (p.section, p.row)),
                Some((2, 0))
            );
            // An installed current font isn't listed twice.
            let items = super::items(&list, "Theme Mono", Some("Sans"));
            assert_eq!(
                items
                    .position(&"Sans".to_owned())
                    .map(|p| (p.section, p.row)),
                Some((2, 0))
            );
            assert_eq!(
                items
                    .position(&"Mono A".to_owned())
                    .map(|p| (p.section, p.row)),
                Some((1, 0))
            );
        });
    }
}
