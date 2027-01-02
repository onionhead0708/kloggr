//! The app's icons: gpui-component's default set, the Lucide icons listed
//! here (only those are embedded in the binary), and kloggr's own icons
//! ([`KloggrIcon`], `assets/icons/kloggr/`).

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
        BetweenHorizontalEnd,
        SquareStop,
        Trash,
        Pencil,
        X,
        FunnelX,
        CopyPlus,
        Copy,
        ClipboardPaste,
        Lock
    ]
);

/// Icons drawn for kloggr (the search bar's, like klogg's but not its
/// images), in `assets/icons/kloggr/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KloggrIcon {
    Search,
    Follow,
    MatchCase,
    Regex,
    Inverse,
    AutoRefresh,
    /// Previous and next separator (#48): a rule with a chevron, unlike
    /// Follow's arrow.
    SeparatorPrevious,
    SeparatorNext,
    /// Whole records (#16): a bracket around a line and its continuation
    /// lines.
    WholeRecords,
}

impl KloggrIcon {
    pub const ALL: [Self; 9] = [
        Self::Search,
        Self::Follow,
        Self::MatchCase,
        Self::Regex,
        Self::Inverse,
        Self::AutoRefresh,
        Self::SeparatorPrevious,
        Self::SeparatorNext,
        Self::WholeRecords,
    ];

    fn file(self) -> (&'static str, &'static [u8]) {
        macro_rules! svg {
            ($name:literal) => {
                (
                    concat!("icons/kloggr/", $name, ".svg"),
                    include_bytes!(concat!("../assets/icons/kloggr/", $name, ".svg")),
                )
            };
        }
        match self {
            Self::Search => svg!("search"),
            Self::Follow => svg!("follow"),
            Self::MatchCase => svg!("match-case"),
            Self::Regex => svg!("regex"),
            Self::Inverse => svg!("inverse"),
            Self::AutoRefresh => svg!("auto-refresh"),
            Self::WholeRecords => svg!("whole-records"),
            Self::SeparatorPrevious => svg!("separator-previous"),
            Self::SeparatorNext => svg!("separator-next"),
        }
    }
}

impl gpui_component::IconNamed for KloggrIcon {
    fn path(self) -> SharedString {
        self.file().0.into()
    }
}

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
        if let Some(icon) = KloggrIcon::ALL.iter().find(|i| i.file().0 == path) {
            return Ok(Some(Cow::Borrowed(icon.file().1)));
        }
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut paths = gpui_kit_assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.extend(
            KloggrIcon::ALL
                .iter()
                .map(|i| i.file().0)
                .filter(|p| p.starts_with(path))
                .map(SharedString::from),
        );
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
            Lucide::BetweenHorizontalEnd,
            Lucide::SquareStop,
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
            Lucide::Lock,
        ] {
            let path = icon.path();
            assert!(AppAssets.load(&path).unwrap().is_some(), "{path}");
        }
        for icon in KloggrIcon::ALL {
            use gpui_component::IconNamed as _;
            let path = icon.path();
            let svg = AppAssets.load(&path).unwrap().expect(&path);
            assert!(
                std::str::from_utf8(&svg).unwrap().contains("<svg"),
                "{path}"
            );
        }
    }
}
