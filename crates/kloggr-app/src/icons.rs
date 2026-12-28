//! The app's icons: gpui-component's default set, plus the Lucide icons
//! listed here (only those are embedded in the binary).

use std::borrow::Cow;

use gpui::prelude::FluentBuilder as _;
use gpui::{App, AssetSource, ElementId, Hsla, SharedString, Styled as _};
use gpui_component::button::Toggle;
use gpui_component::{ActiveTheme, Icon, Sizable};

gpui_kit_assets::icon_assets!(
    ExtraIcons,
    [
        Regex,
        Ampersands,
        Pin,
        ArrowDownToLine,
        Trash,
        Pencil,
        X,
        FunnelX,
        CopyPlus,
        Copy,
        ClipboardPaste
    ]
);

pub use gpui_kit_assets::IconName as Lucide;

/// The colours of a pressed [`option_toggle`]: the accent and the text.
#[derive(Clone, Copy)]
pub struct Pressed(Hsla, Hsla);

impl Pressed {
    pub fn of(cx: &App) -> Self {
        Self(cx.theme().blue, cx.theme().foreground)
    }
}

/// An option toggle with an icon (the search bars): when on it is drawn
/// pressed, with an accent border and background; `tip` names it.
pub fn option_toggle(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    tip: SharedString,
    on: bool,
    Pressed(accent, text): Pressed,
) -> Toggle {
    Toggle::new(id)
        .icon(icon)
        .tooltip(tip)
        .checked(on)
        .small()
        // The border is always there, so turning it on doesn't move anything.
        .border_1()
        .border_color(gpui::transparent_black())
        .when(on, |t| {
            t.border_color(accent)
                .bg(accent.opacity(0.18))
                .text_color(text)
        })
}

/// gpui-component's icons and [`ExtraIcons`].
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut paths = gpui_kit_assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon the app draws is in the bundle.
    #[test]
    fn icons_are_bundled() {
        for icon in [
            Lucide::Regex,
            Lucide::Ampersands,
            Lucide::Pin,
            Lucide::ArrowDownToLine,
            Lucide::Trash,
            Lucide::CaseSensitive,
            Lucide::Ban,
            Lucide::RefreshCw,
            Lucide::Plus,
            Lucide::ArrowUp,
            Lucide::ArrowDown,
            Lucide::Pencil,
            Lucide::X,
            Lucide::FunnelX,
            Lucide::CopyPlus,
            Lucide::Copy,
            Lucide::ClipboardPaste,
        ] {
            let path = icon.path();
            assert!(AppAssets.load(&path).unwrap().is_some(), "{path}");
        }
    }
}
