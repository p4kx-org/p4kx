// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The P4KX desktop profile with shared Noto Sans typography.

pub mod assembly_metrics;
mod brand_metrics;
pub(crate) mod ink;
mod profile;
pub(crate) use profile::Profile;
pub mod categorical;
pub mod character_metrics;
pub mod desktop;
pub mod logo;
pub mod model_metrics;
pub mod palette;
mod query_metrics;
mod row_tints;
pub mod sound_metrics;
pub mod tags_metrics;
pub mod tokens;
mod tooltip_metrics;
pub mod ui_metrics;
pub mod window_metrics;

#[cfg(test)]
mod assembly_tests;
#[cfg(test)]
mod audio_tests;
#[cfg(test)]
mod character_tests;
#[cfg(test)]
mod comparison_tests;
#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod localization_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod profile_tests;
#[cfg(test)]
mod query_tests;
#[cfg(test)]
mod sound_columns_tests;
#[cfg(test)]
mod tags_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod token_tests;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
mod xml_tests;

use egui::style::{ScrollStyle, Spacing};
use egui::{Context, FontDefinitions, Id, Margin, Style, Theme, Ui, Visuals, vec2};
use flieder_egui::design::{Density, Mode, Palette};
use flieder_egui::{Motion, appearance, typography};

use self::desktop as d;
use self::tokens::{SPACE_1, SPACE_2};

/// The licence shown in the Help menu.
pub const FONT_LICENCE: &str = typography::LICENCE;
const TOOLTIP_DELAY: f32 = 0.5;

/// Installs the shared fonts, focus provider and initial product style.
pub fn apply(ctx: &Context) {
    ctx.set_fonts(fonts());
    appearance::install(ctx);
    ctx.set_theme(Theme::Dark);
    ctx.set_style_of(Theme::Dark, style());
}

/// Installs the shared faces while preserving script and fixed-width fallbacks.
#[must_use]
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    typography::install(&mut fonts);
    fonts
}

/// Returns the egui style of the P4KX design.
#[must_use]
pub fn style() -> Style {
    styled(
        ink::resolve(Mode::Dark, flieder_egui::design::Theme::Orange),
        false,
    )
}

fn styled(palette: Palette, reduced: bool) -> Style {
    let motion = if reduced {
        Motion::Reduced
    } else {
        Motion::Standard
    };
    let mut style = Style {
        visuals: if palette.mode.is_dark() {
            Visuals::dark()
        } else {
            Visuals::light()
        },
        ..Style::default()
    };
    typography::apply(&mut style);
    appearance::apply(&mut style, &palette);
    appearance::layout(&mut style, Density::Comfortable, motion);
    style.spacing = spacing();
    style.interaction.tooltip_delay = TOOLTIP_DELAY;
    let visuals = &mut style.visuals;
    // Cached galleys reference glyph positions in the same atlas across profile switches.
    visuals.text_options.color_transfer_function =
        egui::epaint::FontColorTransferFunction::DARK_MODE_DEFAULT;
    visuals.window_corner_radius = tokens::CORNER_BOX;
    visuals.menu_corner_radius = tokens::CORNER_TILE;
    visuals.window_shadow = ink::scoped(palette, || ink::glow(tokens::GLOW_PRIMARY_LG));
    visuals.popup_shadow = if palette.mode.is_contrast() {
        egui::Shadow::NONE
    } else {
        tokens::SHADOW_DROPDOWN
    };
    visuals.table.cell_margin = Margin::ZERO;
    visuals.text_cursor.stroke.width = d::FOCUS_WIDTH;
    style
}

#[derive(Clone, Copy)]
struct FrameStyle {
    profile: Profile,
    mode: Mode,
    palette: Palette,
}

pub(crate) fn paint<T>(ui: &mut Ui, profile: Profile, draw: impl FnOnce(&mut Ui, bool) -> T) -> T {
    let id = Id::unique("desktop-profile");
    let ctx = ui.ctx();
    let mode = profile.resolve(ctx);
    let cached = ctx
        .data(|data| data.get_temp::<FrameStyle>(id))
        .filter(|frame| frame.profile == profile && frame.mode == mode);
    let palette = cached.map_or_else(
        || {
            let ctx = ui.ctx();
            let palette = ink::resolve(mode, profile.theme);
            let theme = if mode.is_dark() {
                Theme::Dark
            } else {
                Theme::Light
            };
            ctx.set_theme(theme);
            ctx.set_style_of(theme, styled(palette, profile.reduce_motion));
            ctx.data_mut(|data| {
                data.insert_temp(
                    id,
                    FrameStyle {
                        profile,
                        mode,
                        palette,
                    },
                )
            });
            ui.set_style(ctx.style_of(theme));
            palette
        },
        |frame| frame.palette,
    );
    ink::scoped(palette, || draw(ui, cached.is_none()))
}

fn spacing() -> Spacing {
    Spacing {
        item_spacing: vec2(SPACE_2, SPACE_1),
        button_padding: vec2(d::MENU_LINK_PADDING_X, SPACE_1),
        menu_margin: Margin::from(SPACE_1),
        interact_size: vec2(d::ROW_HEIGHT, d::ROW_HEIGHT),
        icon_width: d::TOGGLE_SIZE,
        icon_width_inner: d::RADIO_DOT,
        icon_spacing: d::TOGGLE_GAP,
        menu_width: d::DROPDOWN_MIN_WIDTH,
        tooltip_width: d::TOOLTIP_MAX_WIDTH,
        scroll: ScrollStyle {
            floating: false,
            bar_width: d::SCROLLBAR,
            handle_min_length: d::SCROLL_THUMB_MIN,
            bar_inner_margin: 0.0,
            bar_outer_margin: 0.0,
            foreground_color: true,
            ..ScrollStyle::solid()
        },
        ..Spacing::default()
    }
}
