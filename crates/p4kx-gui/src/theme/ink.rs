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

#[derive(Clone, Copy)]
struct Frame {
    palette: Palette,
    branded: bool,
    density: Density,
}

thread_local! {
    static FRAME: Cell<Frame> = Cell::new(Frame {
        palette: Palette::brand(Mode::Dark),
        branded: true,
        density: Density::Comfortable,
    });
}

/// Bounds access to the synchronous paint pass, including nested windows and unwinding.
pub(super) fn scoped<T>(
    palette: Palette,
    branded: bool,
    density: Density,
    paint: impl FnOnce() -> T,
) -> T {
    struct Restore(Frame);
    impl Drop for Restore {
        fn drop(&mut self) {
            FRAME.set(self.0);
        }
    }
    let _restore = Restore(FRAME.replace(Frame {
        palette,
        branded,
        density,
    }));
    paint()
}

pub(crate) fn palette() -> Palette {
    FRAME.get().palette
}

pub(crate) fn branded() -> bool {
    FRAME.get().branded
}

pub(crate) fn shared_actions() -> bool {
    branded() || density() != Density::Comfortable
}

pub(crate) fn target(minimum: f32) -> f32 {
    let density = FRAME.get().density;
    if shared_actions() {
        minimum.max(density.target())
    } else {
        minimum
    }
}

pub(crate) fn density() -> Density {
    FRAME.get().density
}

pub(crate) fn gap() -> f32 {
    FRAME.get().density.gap()
}

pub(crate) fn disabled(colour: Color32, opacity: f32) -> Color32 {
    if branded() || palette().mode.is_contrast() {
        colour
    } else {
        colour.gamma_multiply(opacity)
    }
}

pub(crate) fn edge() -> f32 {
    if palette().mode.is_contrast() {
        2.0
    } else {
        1.0
    }
}

/// Distinguishes cached text with embedded colours across scale and profile changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct LayoutKey {
    scale: u32,
    mode: Mode,
    accent: Color32,
    text: Color32,
    panel: Color32,
    branded: bool,
    density: flieder_egui::design::DensityPreference,
}

pub(crate) fn layout_key(ui: &egui::Ui) -> LayoutKey {
    LayoutKey {
        scale: ui.ctx().pixels_per_point().to_bits(),
        mode: palette().mode,
        accent: accent(),
        text: text(),
        panel: panel(),
        branded: branded(),
        density: flieder_egui::design::DensityPreference::fixed(FRAME.get().density),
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
    product(base::TEXT_STRONG, text())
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

#[cfg(any(windows, test))]
pub(crate) fn caption() -> (Color32, Color32) {
    if branded() && !palette().mode.is_contrast() {
        (colour(Rgb::AUBERGINE), colour(Rgb::WHITE))
    } else {
        (bar(), text())
    }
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
    product(base::TABLE_ROW_HOVER, control())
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
    if !branded() && palette().mode == Mode::Dark {
        dark
    } else {
        other
    }
}

pub(crate) fn row_hover(source: Color32) -> Color32 {
    if branded() || palette().mode.is_contrast() {
        control()
    } else {
        tint(source, text())
    }
}

pub(crate) fn status_fill(source: Color32, ink: Color32) -> Color32 {
    if branded() || palette().mode.is_contrast() {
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
    if branded() || palette().mode.is_contrast() {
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
mod tests;
