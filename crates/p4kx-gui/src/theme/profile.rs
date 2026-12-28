// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Context;
use flieder_egui::design::{Mode, Preference, Rgb, Theme};
use p4kx_settings::{Accent, Appearance, DisplayMode};

/// Unresolved preferences for one desktop window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Profile {
    pub(crate) mode: Preference,
    pub(crate) theme: Theme,
    pub(crate) custom: Option<Rgb>,
    pub(crate) reduce_motion: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Appearance::default().into()
    }
}

impl Profile {
    pub(super) fn resolve(self, ctx: &Context) -> Mode {
        let system = ctx.system_theme().map(|theme| match theme {
            egui::Theme::Dark => Mode::Dark,
            egui::Theme::Light => Mode::Light,
        });
        self.mode.resolve(system, Mode::Dark)
    }
}

const fn rgb([red, green, blue]: [u8; 3]) -> Rgb {
    Rgb::new(red, green, blue)
}

const fn channels(rgb: Rgb) -> [u8; 3] {
    [rgb.red, rgb.green, rgb.blue]
}

impl From<Appearance> for Profile {
    fn from(value: Appearance) -> Self {
        let mode = match value.mode {
            DisplayMode::System => Preference::System,
            DisplayMode::Dark => Preference::Fixed(Mode::Dark),
            DisplayMode::Light => Preference::Fixed(Mode::Light),
            DisplayMode::DarkContrast => Preference::Fixed(Mode::DarkContrast),
            DisplayMode::LightContrast => Preference::Fixed(Mode::LightContrast),
        };
        let custom = value.custom.map(rgb);
        let theme = match value.accent {
            Accent::Product => Theme::Orange,
            Accent::Custom => Theme::Custom(custom.unwrap_or(Rgb::ORANGE)),
            Accent::Preset(seed) => {
                let colour = rgb(seed);
                Theme::BUILT_INS
                    .into_iter()
                    .find(|theme| theme.accent() == colour)
                    .unwrap_or(Theme::Custom(colour))
            }
        };
        Self {
            mode,
            theme,
            custom,
            reduce_motion: value.reduce_motion,
        }
    }
}

impl From<Profile> for Appearance {
    fn from(profile: Profile) -> Self {
        let mode = match profile.mode {
            Preference::System => DisplayMode::System,
            Preference::Fixed(Mode::Dark) => DisplayMode::Dark,
            Preference::Fixed(Mode::Light) => DisplayMode::Light,
            Preference::Fixed(Mode::DarkContrast) => DisplayMode::DarkContrast,
            Preference::Fixed(Mode::LightContrast) => DisplayMode::LightContrast,
        };
        let (accent, custom) = match profile.theme {
            Theme::Orange => (Accent::Product, profile.custom),
            Theme::Custom(seed) => (Accent::Custom, Some(seed)),
            theme => (Accent::Preset(channels(theme.accent())), profile.custom),
        };
        Self {
            mode,
            accent,
            custom: custom.map(channels),
            reduce_motion: profile.reduce_motion,
        }
    }
}
