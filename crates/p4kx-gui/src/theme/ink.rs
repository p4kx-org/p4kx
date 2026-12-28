// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Semantic colours shared by a window's immediate-mode painters.

use std::cell::Cell;

use egui::{Color32, Shadow};
use flieder_egui::appearance::colour;
use flieder_egui::design::{Density, Mode, Palette, Rgb, Surfaces, Theme};

use super::palette as base;

pub(super) fn resolve(mode: Mode, theme: Theme) -> Palette {
    let profile = theme.profile(Density::Comfortable);
    if mode != Mode::Dark {
        return profile.palette(mode);
    }
    let mut surfaces = Surfaces::for_mode(mode);
    surfaces.canvas = rgb(base::CANVAS);
    surfaces.panel = rgb(base::SURFACE_PANEL);
    surfaces.control = rgb(base::CONTROL_BG);
    surfaces.selection = Some(rgb(base::SURFACE_CARD_HOVER));
    let mut palette = match profile.palette_with_surfaces(mode, surfaces) {
        Ok(palette) => palette,
        Err(error) => {
            log::error!("Invalid desktop surfaces: {error}");
            return profile.palette(mode);
        }
    };
    palette.text = rgb(base::GRAY_1);
    palette.secondary = rgb(base::GRAY_2_TEXT);
    palette.border = rgb(base::CONTROL_BORDER);
    palette.warning = rgb(base::WARNING);
    palette.error = rgb(base::DANGER_TEXT);
    palette.success = rgb(base::SUCCESS_TEXT);
    palette
}

const fn rgb(value: Color32) -> Rgb {
    Rgb::new(value.r(), value.g(), value.b())
}

thread_local! {
    static FRAME: Cell<Palette> = Cell::new(resolve(Mode::Dark, Theme::Orange));
}

/// Bounds access to the synchronous paint pass, including nested windows and unwinding.
pub(super) fn scoped<T>(palette: Palette, paint: impl FnOnce() -> T) -> T {
    struct Restore(Palette);
    impl Drop for Restore {
        fn drop(&mut self) {
            FRAME.set(self.0);
        }
    }
    let _restore = Restore(FRAME.replace(palette));
    paint()
}

pub(crate) fn palette() -> Palette {
    FRAME.get()
}

/// Distinguishes cached text with embedded colours across scale and profile changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct LayoutKey {
    scale: u32,
    mode: Mode,
    accent: Color32,
}

pub(crate) fn layout_key(ui: &egui::Ui) -> LayoutKey {
    LayoutKey {
        scale: ui.ctx().pixels_per_point().to_bits(),
        mode: palette().mode,
        accent: accent(),
    }
}

pub(crate) fn accent() -> Color32 {
    colour(palette().accent)
}

pub(crate) fn accent_fill() -> Color32 {
    colour(palette().accent_fill)
}

pub(crate) fn on_accent() -> Color32 {
    colour(palette().on_accent)
}

pub(crate) fn accent_hover() -> Color32 {
    accent().lerp_to_gamma(text(), 0.3)
}

pub(crate) fn fill_highlight(strength: f32) -> Color32 {
    let endpoint = if palette().on_accent == Rgb::BLACK {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    accent_fill().lerp_to_gamma(endpoint, strength)
}

pub(crate) fn text() -> Color32 {
    colour(palette().text)
}

pub(crate) fn strong() -> Color32 {
    product(base::WHITE, text())
}

pub(crate) fn title() -> Color32 {
    product(base::TITLE, text())
}

pub(crate) fn muted() -> Color32 {
    colour(palette().secondary)
}

pub(crate) fn border() -> Color32 {
    colour(palette().border)
}

pub(crate) fn rule() -> Color32 {
    product(base::GRAY_3, border())
}

pub(crate) fn canvas() -> Color32 {
    colour(palette().canvas)
}

pub(crate) fn panel() -> Color32 {
    colour(palette().panel)
}

pub(crate) fn bar() -> Color32 {
    product(base::SURFACE_BAR, canvas())
}

pub(crate) fn card() -> Color32 {
    product(base::SURFACE_CARD, control())
}

pub(crate) fn control() -> Color32 {
    colour(palette().control)
}

pub(crate) fn selected() -> Color32 {
    colour(palette().selection)
}

pub(crate) fn hover() -> Color32 {
    control().lerp_to_gamma(panel(), 0.25)
}

pub(crate) fn stripe() -> Color32 {
    product(base::TABLE_STRIPE_BG, panel().lerp_to_gamma(control(), 0.5))
}

pub(crate) fn error() -> Color32 {
    colour(palette().error)
}

pub(crate) const fn danger_fill() -> Color32 {
    base::DANGER
}

pub(crate) fn danger_hover() -> Color32 {
    if palette().mode.is_contrast() {
        base::DANGER
    } else {
        base::DANGER_HOVER
    }
}

pub(crate) fn success() -> Color32 {
    colour(palette().success)
}

pub(crate) fn warning() -> Color32 {
    colour(palette().warning)
}

pub(crate) fn info() -> Color32 {
    product(base::INFO_TEXT, text())
}

fn product(dark: Color32, other: Color32) -> Color32 {
    if palette().mode == Mode::Dark {
        dark
    } else {
        other
    }
}

pub(crate) fn row_hover(source: Color32) -> Color32 {
    if palette().mode.is_contrast() {
        control()
    } else {
        tint(source, text())
    }
}

pub(crate) fn status_fill(source: Color32, ink: Color32) -> Color32 {
    if palette().mode.is_contrast() {
        return panel();
    }
    panel().lerp_to_gamma(ink, f32::from(source.a()) / f32::from(u8::MAX))
}

pub(crate) fn tint(source: Color32, ink: Color32) -> Color32 {
    if palette().mode.is_contrast() {
        return Color32::TRANSPARENT;
    }
    Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), source.a())
}

pub(crate) fn glow(shadow: Shadow) -> Shadow {
    if palette().mode.is_contrast() {
        return Shadow::NONE;
    }
    let ink = if shadow == super::tokens::GLOW_DANGER_LG {
        error()
    } else {
        accent_fill()
    };
    Shadow {
        color: tint(shadow.color, ink),
        ..shadow
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Color32, Mode, Rgb, Shadow, Theme, accent, accent_fill, bar, border, card, control,
        danger_hover, error, fill_highlight, glow, hover, info, muted, on_accent, palette, panel,
        resolve, rgb, scoped, selected, status_fill, stripe, strong, success, text, warning,
    };
    use crate::theme::{desktop, tokens};

    fn assert_readable(ink: Color32, surface: Color32, mode: Mode) {
        let ratio = rgb(ink).contrast(rgb(surface));
        assert!(
            ratio >= mode.text_minimum(),
            "{mode:?} {ink:?} on {surface:?}: {ratio}"
        );
    }

    fn check_status(mode: Mode) {
        for (ink, tint) in [
            (warning(), desktop::ALERT_WARNING_FILL),
            (error(), desktop::ALERT_DANGER_FILL),
            (success(), desktop::CHIP_SUCCESS_FILL),
            (info(), desktop::CHIP_INFO_FILL),
        ] {
            let surface = status_fill(tint, ink);
            assert_readable(ink, surface, mode);
            assert_readable(text(), surface, mode);
        }
    }

    #[test]
    fn custom_paint_preserves_contrast_and_restores_the_parent_palette() {
        let parent = palette();
        let custom = [Rgb::BLACK, Rgb::WHITE, Rgb::new(120, 110, 125)];
        for mode in Mode::ALL {
            for theme in Theme::BUILT_INS
                .into_iter()
                .chain(custom.map(Theme::Custom))
            {
                let resolved = resolve(mode, theme);
                assert_eq!(resolved.validate(), Ok(()), "{theme:?} {mode:?}");
                scoped(resolved, || {
                    check_status(mode);
                    for surface in [
                        bar(),
                        card(),
                        stripe(),
                        hover(),
                        selected(),
                        control(),
                        panel(),
                    ] {
                        assert_readable(accent(), surface, mode);
                        assert_readable(muted(), surface, mode);
                        assert_readable(strong(), surface, mode);
                        assert!(
                            rgb(border()).contrast(rgb(surface)) >= 3.0,
                            "boundary {mode:?}"
                        );
                    }
                    assert_readable(on_accent(), accent_fill(), mode);
                    assert_readable(on_accent(), fill_highlight(0.25), mode);
                    assert_readable(Color32::WHITE, danger_hover(), mode);
                    if mode.is_contrast() {
                        assert_eq!(glow(tokens::GLOW_PRIMARY), Shadow::NONE, "contrast");
                    }
                    scoped(parent, || assert_eq!(palette(), parent, "nested window"));
                    assert_eq!(palette(), resolved, "outer window");
                });
                assert_eq!(palette(), parent, "paint pass ends");
            }
        }
    }
}
