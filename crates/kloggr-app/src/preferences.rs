//! The user's options in the app (klogg: `Configuration::get()`), and
//! applying them: style, font, shortcuts, and the views that read them on
//! each frame.

use std::path::PathBuf;

use gpui::{App, Global, Hsla, Window, px};
use gpui_component::{ActiveTheme as _, Theme, ThemeMode};
use kloggr_core::options::{Options, Style, TextRendering};

use crate::highlighters::hsla;
use crate::shortcuts;

pub struct Preferences {
    pub options: Options,
    config_dir: Option<PathBuf>,
    /// The theme's own monospace font, used when the options name none.
    default_font: Option<(gpui::SharedString, gpui::Pixels)>,
}

impl Global for Preferences {}

/// Opacity of the mark colour behind marked lines: light enough not to look
/// like the selection, and to let highlighters show through.
pub const MARKED_LINE_OPACITY: f32 = 0.15;

/// Opacity of the default quick-find occurrence colour (on the theme's yellow).
pub const QUICKFIND_OPACITY: f32 = 0.45;

/// Opacity of the default search-match highlight (on the theme's cyan).
pub const SEARCH_HIGHLIGHT_OPACITY: f32 = 0.35;

/// The shade over the window behind a modal dialog.
pub fn dialog_overlay(dark: bool) -> Hsla {
    gpui::hsla(0., 0., 0., if dark { 0.5 } else { 0.3 })
}

impl Preferences {
    /// Loads the options, binds the shortcuts and installs the global.
    pub fn init(config_dir: Option<PathBuf>, cx: &mut App) {
        let options = config_dir.as_deref().map(Options::load).unwrap_or_default();
        shortcuts::bind_all(&options.shortcuts, cx);
        cx.set_global(Self {
            options,
            config_dir,
            default_font: None,
        });
    }

    /// kloggr's configuration folder, if there is one.
    pub fn config_dir(cx: &App) -> Option<PathBuf> {
        cx.try_global::<Self>().and_then(|p| p.config_dir.clone())
    }

    /// The options; the defaults if the global isn't installed (tests).
    pub fn get(cx: &App) -> &Options {
        static DEFAULT: std::sync::OnceLock<Options> = std::sync::OnceLock::new();
        cx.try_global::<Self>()
            .map(|p| &p.options)
            .unwrap_or_else(|| DEFAULT.get_or_init(Options::default))
    }

    /// Replaces the options: saves them, rebinds changed shortcuts and
    /// applies the style and font (klogg: `OptionsDialog::updateConfigFromDialog`).
    pub fn set(options: Options, window: Option<&mut Window>, cx: &mut App) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self {
                options: Options::default(),
                config_dir: None,
                default_font: None,
            });
        }
        let old = std::mem::replace(&mut cx.global_mut::<Self>().options, options);
        let this = cx.global::<Self>();
        if old.shortcuts != this.options.shortcuts {
            let new = this.options.shortcuts.clone();
            shortcuts::rebind(&old.shortcuts, &new, cx);
        }
        if let Some(dir) = &cx.global::<Self>().config_dir
            && let Err(e) = cx.global::<Self>().options.save(dir)
        {
            tracing::warn!("cannot save options: {e}");
        }
        Self::apply_style(window, cx);
        cx.refresh_windows();
    }

    /// Applies the style and font to the theme.
    pub fn apply_style(window: Option<&mut Window>, cx: &mut App) {
        let view = Self::get(cx).view.clone();
        let mode = match view.style {
            Style::Light => Some(ThemeMode::Light),
            Style::Dark => Some(ThemeMode::Dark),
            Style::System => None,
        };
        match mode {
            Some(mode) => Theme::change(mode, window, cx),
            None => Theme::sync_system_appearance(window, cx),
        }
        // Remember the theme's font the first time, to go back to it.
        if cx.has_global::<Self>() && cx.global::<Self>().default_font.is_none() {
            let theme = Theme::global(cx);
            let font = (theme.mono_font_family.clone(), theme.mono_font_size);
            cx.global_mut::<Self>().default_font = Some(font);
        }
        // Options > View > Control characters (#45), for every log view.
        kloggr_core::text::set_control_chars(view.control_chars);
        cx.set_text_rendering_mode(match view.text_rendering {
            TextRendering::System => gpui::TextRenderingMode::PlatformDefault,
            TextRendering::Subpixel => gpui::TextRenderingMode::Subpixel,
            TextRendering::Grayscale => gpui::TextRenderingMode::Grayscale,
        });
        let default = cx.try_global::<Self>().and_then(|p| p.default_font.clone());
        let theme = Theme::global_mut(cx);
        // Every modal dialog dims the window behind it the same, clearly
        // (the theme's own overlay is barely visible; issue #102).
        theme.overlay = dialog_overlay(theme.is_dark());
        if let Some((family, size)) = default {
            theme.mono_font_family = view.font_family.map_or(family, Into::into);
            theme.mono_font_size = view.font_size.map_or(size, px);
        }
    }

    /// Background of the search pattern's matches: the option's colour,
    /// else a translucent `cyan`, which stands out in light and dark styles
    /// and differs from quick find's yellow (klogg: light gray).
    pub fn search_highlight(cyan: Hsla, cx: &App) -> Hsla {
        Self::get(cx)
            .search
            .highlight_color
            .map_or(cyan.opacity(SEARCH_HIGHLIGHT_OPACITY), hsla)
    }

    /// Mark bullets and ticks: the option's colour, else `blue` (klogg).
    pub fn mark_color(blue: Hsla, cx: &App) -> Hsla {
        Self::get(cx).view.mark_color.map_or(blue, hsla)
    }

    /// Background of marked lines, when Options > View colours them: the
    /// mark colour, translucent so that highlighters still show.
    pub fn marked_line(blue: Hsla, cx: &App) -> Option<Hsla> {
        Self::get(cx)
            .view
            .mark_lines
            .then(|| Self::mark_color(blue, cx).opacity(MARKED_LINE_OPACITY))
    }

    /// Background of the selection: the option's colour, else the theme's.
    pub fn selection(theme: Hsla, cx: &App) -> Hsla {
        Self::get(cx).view.selection_color.map_or(theme, hsla)
    }

    /// The log views' background, gutter, border, text and line-number
    /// colours: the options' (Options > View), else the theme's. A set
    /// background gets a gutter and border a little darker (or lighter,
    /// when dark) than itself.
    pub fn view_colors(cx: &App) -> ViewColors {
        let theme = cx.theme();
        let view = &Self::get(cx).view;
        let background = view.view_background.map(hsla);
        let foreground = view.view_foreground.map(hsla);
        let shade = |bg: Hsla, by: f32| Hsla {
            l: (bg.l + if bg.l > 0.5 { -by } else { by }).clamp(0., 1.),
            ..bg
        };
        ViewColors {
            background: background.unwrap_or(theme.background),
            gutter: background.map_or(theme.muted, |bg| shade(bg, GUTTER_STEP)),
            border: background.map_or(theme.border, |bg| shade(bg, BORDER_STEP)),
            text: foreground.unwrap_or(theme.foreground),
            muted: foreground.map_or(theme.muted_foreground, |fg| fg.opacity(0.6)),
        }
    }

    /// Background of quick-find occurrences (klogg: yellow).
    pub fn quickfind_highlight(yellow: Hsla, cx: &App) -> Hsla {
        Self::get(cx)
            .search
            .quickfind_color
            .map_or(yellow.opacity(QUICKFIND_OPACITY), hsla)
    }
}

/// How much lighter or darker than a set view background the gutter is.
const GUTTER_STEP: f32 = 0.05;
/// The same for the gutter's border lines.
const BORDER_STEP: f32 = 0.15;

/// The log views' colours ([`Preferences::view_colors`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewColors {
    pub background: Hsla,
    pub gutter: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    /// Line numbers.
    pub muted: Hsla,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dialogs dim the window clearly, and matches have a visible default
    /// colour, in both styles (issues #102, #97).
    #[gpui::test]
    fn style_defaults(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            Preferences::init(None, cx);
            for style in [Style::Light, Style::Dark] {
                let mut o = Preferences::get(cx).clone();
                o.view.style = style;
                Preferences::set(o, None, cx);
                let (overlay, dark, cyan) =
                    (cx.theme().overlay, cx.theme().is_dark(), cx.theme().cyan);
                assert_eq!(dark, style == Style::Dark);
                assert_eq!(overlay, dialog_overlay(dark));
                assert_eq!(
                    Preferences::search_highlight(cyan, cx),
                    cyan.opacity(SEARCH_HIGHLIGHT_OPACITY)
                );
            }
        });
    }
}
