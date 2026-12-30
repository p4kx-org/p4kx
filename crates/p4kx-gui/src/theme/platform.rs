// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Style;
use flieder_egui::appearance::{apply, colour};
use flieder_egui::design::{Capabilities, Mode, Palette, Rgb};

/// Desktop capabilities and overrides for the current paint pass.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Platform {
    pub(crate) capabilities: Option<Capabilities>,
    pub(crate) reduced: bool,
    pub(crate) colours: Option<ForcedColours>,
}

impl Platform {
    pub(super) fn devices(self, ui: &egui::Ui) -> Capabilities {
        self.capabilities.unwrap_or_else(|| {
            if ui.input(egui::InputState::has_touch_screen) {
                Capabilities::Touch
            } else {
                Capabilities::Precise
            }
        })
    }
}

/// Pairs supplied by a platform contrast theme.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ForcedColours {
    pub(crate) window: Rgb,
    pub(crate) text: Rgb,
    pub(crate) link: Rgb,
    pub(crate) highlight: Rgb,
    pub(crate) selected: Rgb,
}

impl ForcedColours {
    pub(super) fn mode(self) -> Mode {
        if self.window.contrast(Rgb::WHITE) > self.window.contrast(Rgb::BLACK) {
            Mode::DarkContrast
        } else {
            Mode::LightContrast
        }
    }

    pub(super) fn apply(self, style: &mut Style, palette: &mut Palette) {
        palette.canvas = self.window;
        palette.panel = self.window;
        palette.control = self.window;
        // A selected row may contain several text roles. Its marker carries the selection.
        palette.selection = self.window;
        palette.text = self.text;
        palette.secondary = self.text;
        palette.border = self.text;
        palette.warning = self.text;
        palette.error = self.text;
        palette.success = self.text;
        palette.accent = self.link;
        palette.accent_fill = self.highlight;
        palette.on_accent = self.selected;
        apply(style, palette);
        let visuals = &mut style.visuals;
        visuals.selection.bg_fill = colour(self.highlight);
        visuals.selection.stroke.color = colour(self.selected);
        let border = visuals.window_stroke;
        let focus = visuals.widgets.active.bg_stroke;
        visuals.ime_composition.active_underline_stroke = focus;
        visuals.ime_composition.inactive_underline_stroke = border;
        visuals.code.stroke = border;
        visuals.grid.stripe_fill = Some(visuals.window_fill);
        let table = &mut visuals.table;
        table.stripe_fill = Some(visuals.window_fill);
        table.hovered_row_fill = Some(visuals.window_fill);
        table.resize_stroke = Some(focus);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use flieder_egui::appearance::colour;
    use flieder_egui::design::{Density, Mode, Rgb};

    use super::{ForcedColours, Platform};
    use crate::theme::{self, Design, Profile, ink};

    #[test]
    fn platform_overrides_follow_the_current_frame_and_restore_the_profile() {
        let profile = Profile {
            design: Design::Krt,
            ..Profile::default()
        };
        let mut harness = Harness::builder()
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, platform: &mut Platform| {
                    theme::paint(ui, profile, *platform, |ui, _| {
                        if let Some(pair) = platform.colours {
                            assert!(ink::branded());
                            assert_eq!(ink::caption(), (colour(pair.window), colour(pair.text)));
                            assert_eq!(ink::accent(), colour(pair.link));
                            assert_eq!(ink::accent_fill(), colour(pair.highlight));
                            assert_eq!(ink::on_accent(), colour(pair.selected));
                            assert_eq!(ui.visuals().selection.bg_fill, colour(pair.highlight));
                            assert_eq!(ink::target(0.0), Density::Touch.target());
                            assert_eq!(ink::gap(), Density::Touch.gap());
                            assert_eq!(ui.style().animation_time, 0.0);
                        } else {
                            assert!(!ink::branded());
                            assert_eq!(ink::palette().mode, Mode::Dark);
                            assert_eq!(ink::gap(), Density::Comfortable.gap());
                            assert!(ui.style().animation_time > 0.0);
                        }
                    });
                },
                Platform::default(),
            );
        for (window, text) in [(Rgb::WHITE, Rgb::BLACK), (Rgb::BLACK, Rgb::WHITE)] {
            *harness.state_mut() = Platform {
                capabilities: Some(flieder_egui::design::Capabilities::Hybrid),
                reduced: true,
                colours: Some(ForcedColours {
                    window,
                    text,
                    link: text,
                    highlight: text,
                    selected: window,
                }),
            };
            harness.run_steps(3);
        }
        *harness.state_mut() = Platform::default();
        harness.run_steps(3);
    }

    #[test]
    fn device_changes_restore_the_saved_density_and_motion() {
        use flieder_egui::design::{Capabilities, DensityPreference};
        let profile = Profile {
            density: DensityPreference::Compact,
            design: Design::Krt,
            ..Default::default()
        };
        let mut host = Harness::builder()
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, platform: &mut Platform| {
                    theme::paint(ui, profile, *platform, |ui, _| {
                        let precise = matches!(
                            platform.capabilities,
                            Some(Capabilities::Precise | Capabilities::Hybrid)
                        );
                        let density = if precise {
                            Density::Compact
                        } else {
                            Density::Touch
                        };
                        assert_eq!(ink::density(), density);
                        assert_eq!(ui.spacing().interact_size.y, density.target());
                        assert_eq!(
                            ui.visuals().window_shadow == egui::Shadow::NONE,
                            platform.reduced
                        );
                        assert_eq!(
                            ink::glow(theme::tokens::GLOW_TOOLTIP) == egui::Shadow::NONE,
                            platform.reduced
                        );
                    });
                },
                Platform {
                    capabilities: Some(Capabilities::Unknown),
                    ..Default::default()
                },
            );
        for (device, reduced) in [
            (Capabilities::Precise, false),
            (Capabilities::Touch, true),
            (Capabilities::Hybrid, true),
            (Capabilities::Unknown, false),
            (Capabilities::Precise, false),
        ] {
            host.state_mut().capabilities = Some(device);
            host.state_mut().reduced = reduced;
            host.run_steps(3);
        }
    }

    #[test]
    fn windows_with_open_menus_keep_their_own_profile() {
        use crate::{Language, Model, ui};
        use egui_kittest::kittest::Queryable;
        let window = |design| {
            let mut model = Model::new(Language::BritishEnglish);
            model.appearance.design = design;
            let mut host = Harness::builder()
                .with_context_setup(theme::apply)
                .with_size([1280.0, 800.0])
                .build_ui_state(
                    |ui, model: &mut Model| {
                        ui::show(ui, model);
                    },
                    model,
                );
            host.run_steps(3);
            host.get_by_label("Help").click();
            host.run_steps(3);
            host
        };
        let mut brand = window(Design::Flieder);
        let mut krt = window(Design::Krt);
        for _ in 0..2 {
            brand.run_steps(2);
            krt.run_steps(2);
            brand.get_by_label("Appearance");
            krt.get_by_label("Appearance");
            let colours = |ctx: &egui::Context| ctx.style_of(egui::Theme::Dark).visuals.panel_fill;
            assert_eq!(
                colours(&brand.ctx),
                colour(flieder_egui::design::Palette::brand(Mode::Dark).canvas)
            );
            assert_ne!(colours(&brand.ctx), colours(&krt.ctx));
        }
    }
}
