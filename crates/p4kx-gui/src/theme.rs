// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The P4KX desktop profile with shared Noto Sans typography.

pub mod assembly_metrics;
mod brand_metrics;
pub(crate) mod ink;
mod platform;
pub(crate) use platform::ForcedColours;
pub(crate) use platform::Platform;
mod profile;
pub(crate) use profile::{Design, Profile};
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
pub(crate) mod profile_tests;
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
use flieder_egui::design::{Capabilities, Density, Mode, Palette, Theme as Accent};
use flieder_egui::{Motion, ViewTheme, appearance, system::Settings, typography};

use self::desktop as d;
use self::tokens::{SPACE_1, SPACE_2};

/// The licence shown in the Help menu.
pub const FONT_LICENCE: &str = typography::LICENCE;
pub(crate) const DESKTOP_DENSITY: Density = Density::Comfortable;
const TOOLTIP_DELAY: f32 = 0.5;

/// Installs the shared fonts, focus provider and initial product style.
pub fn apply(ctx: &Context) {
    ctx.set_fonts(fonts());
    appearance::install(ctx);
    let theme = ctx.system_theme().unwrap_or(Theme::Dark);
    ctx.set_theme(theme);
    let mode = Profile::default().resolve(ctx);
    let (style, _) = styled(
        Design::Flieder,
        mode,
        DESKTOP_DENSITY,
        false,
        Settings::default(),
    );
    ctx.set_style_of(theme, style);
}

/// Installs the shared faces while preserving script and fixed-width fallbacks.
#[must_use]
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    typography::install(&mut fonts);
    fonts
}

/// Returns the dark fallback style for hosts without a system signal.
#[must_use]
pub fn style() -> Style {
    styled(
        Design::Flieder,
        Mode::Dark,
        DESKTOP_DENSITY,
        false,
        Settings::default(),
    )
    .0
}

fn styled(
    design: Design,
    mode: Mode,
    density: Density,
    reduced: bool,
    system: Settings,
) -> (Style, ViewTheme) {
    let motion = if reduced {
        Motion::Reduced
    } else {
        Motion::Standard
    };
    let mut style = Style {
        visuals: if mode.is_dark() {
            Visuals::dark()
        } else {
            Visuals::light()
        },
        spacing: spacing(),
        ..Style::default()
    };
    typography::apply(&mut style);
    let palette = match design {
        Design::Flieder => Palette::brand(mode),
        Design::Krt => ink::resolve(Mode::Dark, Accent::Orange),
        Design::Personal(theme) => ink::resolve(mode, theme),
    };
    let view = system.resolve(ViewTheme::new(palette, density, motion));
    view.apply(&mut style);
    if design != Design::Flieder {
        desktop_style(&mut style, view);
    }
    // Virtual rows include their own padding in the measured scroll stride.
    let table = &mut style.visuals.table;
    table.cell_margin = Margin::ZERO;
    table.row_stroke = egui::Stroke::NONE;
    table.column_stroke = egui::Stroke::NONE;
    table.header_stroke = egui::Stroke::NONE;
    table.outer_stroke = egui::Stroke::NONE;
    style.interaction.tooltip_delay = TOOLTIP_DELAY;
    // Cached galleys reference glyph positions in the same atlas across profile switches.
    style.visuals.text_options.color_transfer_function =
        egui::epaint::FontColorTransferFunction::DARK_MODE_DEFAULT;
    (style, view)
}

/// Uses the product dimensions only for full-size desktop actions.
pub(crate) fn desktop_action<T>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> T) -> T {
    if ink::branded() || ink::density() != Density::Comfortable {
        return draw(ui);
    }
    let spacing = ui.spacing_mut();
    let padding = spacing.button_padding;
    let height = spacing.interact_size.y;
    spacing.button_padding = vec2(d::BUTTON_PADDING_X, SPACE_2);
    spacing.interact_size.y = d::BUTTON_HEIGHT;
    let result = draw(ui);
    let spacing = ui.spacing_mut();
    spacing.button_padding = padding;
    spacing.interact_size.y = height;
    result
}

fn desktop_style(style: &mut Style, view: ViewTheme) {
    let visuals = &mut style.visuals;
    visuals.window_corner_radius = tokens::CORNER_BOX;
    visuals.menu_corner_radius = tokens::CORNER_TILE;
    visuals.window_shadow = ink::scoped(view, false, None, || ink::glow(tokens::GLOW_PRIMARY_LG));
    visuals.popup_shadow = if view.palette.mode.is_contrast() || view.motion == Motion::Reduced {
        egui::Shadow::NONE
    } else {
        tokens::SHADOW_DROPDOWN
    };
    visuals.text_cursor.stroke.width = d::FOCUS_WIDTH;
    visuals.image_loading_spinners = view.motion == Motion::Standard;
}

#[derive(Clone, Copy)]
struct FrameStyle {
    viewport: egui::ViewportId,
    profile: Profile,
    platform: Platform,
    devices: Capabilities,
    view: ViewTheme,
}

pub(crate) fn paint<T>(
    ui: &mut Ui,
    profile: Profile,
    platform: Platform,
    draw: impl FnOnce(&mut Ui, bool) -> T,
) -> T {
    let ctx = ui.ctx();
    let id = Id::unique("desktop-profile");
    let viewport = ctx.viewport_id();
    let mode = platform
        .colours
        .map_or_else(|| profile.resolve(ctx), ForcedColours::mode);
    let design = if platform.colours.is_some() {
        Design::Flieder
    } else {
        profile.design
    };
    let previous = ctx.data(|data| data.get_temp::<FrameStyle>(id));
    let devices = platform.devices(ui);
    let density = profile.density.resolve(devices, DESKTOP_DENSITY);
    let cached = previous.filter(|frame| {
        frame.viewport == viewport
            && frame.profile == profile
            && frame.platform == platform
            && frame.view.palette.mode == mode
            && frame.devices == devices
            && frame.view.density == density
    });
    let view = cached.map_or_else(
        || {
            let view = install_view(ui, profile, platform, design, mode, density);
            ui.data_mut(|data| {
                data.insert_temp(
                    id,
                    FrameStyle {
                        viewport,
                        profile,
                        platform,
                        devices,
                        view,
                    },
                )
            });
            view
        },
        |frame| frame.view,
    );
    ink::scoped(
        view,
        design == Design::Flieder,
        ui.visuals().table.hovered_row_fill,
        || draw(ui, cached.is_none()),
    )
}

fn install_view(
    ui: &mut Ui,
    profile: Profile,
    platform: Platform,
    design: Design,
    mode: Mode,
    density: Density,
) -> ViewTheme {
    let motion = if platform.reduced {
        Motion::Reduced
    } else {
        Motion::Standard
    };
    let (mut style, mut view) = styled(
        design,
        mode,
        density,
        profile.reduce_motion,
        Settings::default().with_motion(motion),
    );
    if let Some(colours) = platform.colours {
        colours.apply(&mut style, &mut view.palette);
    }
    let theme = if mode.is_dark() {
        Theme::Dark
    } else {
        Theme::Light
    };
    let ctx = ui.ctx();
    ctx.set_theme(theme);
    ctx.set_style_of(theme, style);
    ui.set_style(ctx.style_of(theme));
    view
}

pub(crate) fn capabilities(ctx: &Context) -> Capabilities {
    ctx.data(|data| data.get_temp::<FrameStyle>(Id::unique("desktop-profile")))
        .map_or(Capabilities::Unknown, |frame| frame.devices)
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
