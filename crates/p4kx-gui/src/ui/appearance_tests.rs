// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Key, Theme};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use flieder_egui::design::{Preference, Rgb, Theme as Accent};

use crate::theme::Design;
use crate::{Language, Model, theme, ui};

fn opened(language: Language, help: &str, dialog: &str) -> Harness<'static, (Model, bool)> {
    let mut harness = Harness::builder()
        .with_context_setup(theme::apply)
        .with_size([640.0, 400.0])
        .build_ui_state(
            |ui, state: &mut (Model, bool)| {
                state.1 |= ui::show(ui, &mut state.0).settings_changed;
            },
            (Model::new(language), false),
        );
    harness.run_steps(3);
    harness.get_by_label(help).click();
    harness.run_steps(3);
    harness.get_by_label(dialog).click();
    harness.run_steps(4);
    harness
}

#[test]
fn the_size_picker_preserves_saved_choices_during_device_changes() {
    use egui::accesskit::Role;
    use flieder_egui::design::{Capabilities, Density, DensityPreference as Choice, Message};

    for language in [Language::German, Language::BritishEnglish] {
        let mut model = Model::new(language);
        model.set_appearance_shown(true);
        let label = model.texts().shared(Message::Touch);
        let mut host = Harness::builder()
            .with_context_setup(theme::apply)
            .with_size([1280.0, 800.0])
            .build_ui_state(
                |ui, (model, platform): &mut (Model, theme::Platform)| {
                    theme::paint(ui, model.appearance, *platform, |ui, _| {
                        super::show(ui, model, &mut ui::Requests::default());
                    });
                },
                (model, theme::Platform::default()),
            );
        for design in [
            Design::Flieder,
            Design::Krt,
            Design::Personal(Accent::Orange),
        ] {
            host.state_mut().0.appearance.design = design;
            for (saved, desktop, hybrid) in [
                (Choice::Automatic, Density::Comfortable, Density::Touch),
                (Choice::Touch, Density::Comfortable, Density::Touch),
                (Choice::Compact, Density::Compact, Density::Compact),
                (
                    Choice::Comfortable,
                    Density::Comfortable,
                    Density::Comfortable,
                ),
            ] {
                host.state_mut().0.appearance.density = saved;
                for (report, expected, enabled) in [
                    (None, desktop, false),
                    (Some(Capabilities::Unknown), desktop, false),
                    (Some(Capabilities::Hybrid), hybrid, true),
                    (Some(Capabilities::Precise), desktop, false),
                    (Some(Capabilities::Touch), Density::Touch, true),
                    (Some(Capabilities::Unknown), desktop, false),
                ] {
                    host.state_mut().1.capabilities = report;
                    host.run_steps(3);
                    let touch = host.get_by_role_and_label(Role::RadioButton, label);
                    let style = host.ctx.style_of(host.ctx.theme());
                    assert_eq!(
                        style.spacing.interact_size.y,
                        expected.target(),
                        "{design:?} {saved:?} {report:?}"
                    );
                    assert_eq!(touch.accesskit_node().is_disabled(), !enabled, "{report:?}");
                    assert_eq!(host.state().0.appearance.density, saved, "{report:?}");
                }
            }
        }
    }
}

#[test]
fn compact_control_size_survives_profile_switches_until_reset() {
    use flieder_egui::design::DensityPreference;

    let mut harness = opened(Language::German, "Hilfe", "Darstellung");
    harness.get_by_label("Kompakt").click_accesskit();
    harness.run_steps(4);
    for design in ["KRT", "Flieder"] {
        harness.get_by_label(design).click_accesskit();
        harness.run_steps(4);
        assert_eq!(
            harness.state().0.appearance.density,
            DensityPreference::Compact
        );
        assert_eq!(
            harness
                .ctx
                .style_of(harness.ctx.theme())
                .spacing
                .interact_size
                .y,
            flieder_egui::Density::Compact.target()
        );
    }
    harness.get_by_label("Zurücksetzen").click_accesskit();
    harness.run_steps(4);
    assert_eq!(
        harness.state().0.appearance.density,
        DensityPreference::Automatic
    );
}

#[test]
fn help_and_appearance_remain_reachable_after_zooming() {
    let mut harness = Harness::builder()
        .with_context_setup(theme::apply)
        .with_size([320.0, 400.0])
        .with_pixels_per_point(2.0)
        .build_ui_state(
            |ui, model: &mut Model| {
                ui::show(ui, model);
            },
            Model::new(Language::German),
        );
    harness.run_steps(4);
    harness.get_by_label("Hilfe").scroll_to_me();
    harness.run_steps(20);
    harness.get_by_label("Hilfe").click();
    harness.run_steps(4);
    harness.get_by_label("Darstellung").click();
    harness.run_steps(4);
    assert!(harness.state().appearance_shown(), "open at 200 percent");
    harness.get_by_label("KRT").click();
    harness.run_steps(4);
    assert_eq!(harness.state().appearance.design, Design::Krt);
}

#[test]
fn touch_controls_fit_the_narrow_dialog_at_double_scale() {
    let mut model = Model::new(Language::German);
    model.set_appearance_shown(true);
    let mut harness = Harness::builder()
        .with_context_setup(theme::apply)
        .with_size([320.0, 400.0])
        .with_pixels_per_point(2.0)
        .build_ui_state(
            |ui, model: &mut Model| {
                let platform = theme::Platform {
                    capabilities: Some(flieder_egui::design::Capabilities::Hybrid),
                    ..Default::default()
                };
                theme::paint(ui, model.appearance, platform, |ui, _| {
                    super::show(ui, model, &mut ui::Requests::default());
                });
            },
            model,
        );
    harness.run_steps(4);
    for label in [
        "Flieder",
        "KRT",
        "Eigene Farben",
        "Zurücksetzen",
        "Schließen",
    ] {
        let rect = harness.get_by_label(label).rect();
        assert!(
            rect.width() >= 48.0 && rect.height() >= 48.0,
            "{label} {rect:?}"
        );
        assert!(
            rect.left() >= 0.0 && rect.right() <= 320.0,
            "{label} {rect:?}"
        );
        assert!(
            rect.top() >= 0.0 && rect.bottom() <= 400.0,
            "{label} {rect:?}"
        );
    }
    harness.get_by_label("Schließen").click();
    harness.run_steps(3);
    assert!(!harness.state().appearance_shown(), "dismissed");
}

#[test]
fn editing_channels_preserves_the_original_srgb_after_switching_presets() {
    let mut harness = opened(Language::German, "Hilfe", "Darstellung");
    harness.get_by_label("Eigene Farben").click_accesskit();
    harness.run_steps(3);
    harness.get_by_label("Benutzerdefiniert").click_accesskit();
    harness.run_steps(3);
    let seed = Rgb::new(1, 23, 45);
    for (name, value) in [("Rot", seed.red), ("Grün", seed.green), ("Blau", seed.blue)] {
        harness
            .get_by_role_and_label(egui::accesskit::Role::SpinButton, name)
            .set_value_accesskit(f64::from(value));
        harness.run_steps(3);
    }
    let custom = Design::Personal(Accent::Custom(seed));
    assert_eq!(harness.state().0.appearance.design, custom, "edited");
    for choice in ["Hell mit hohem Kontrast", "Petrol", "Benutzerdefiniert"] {
        harness.get_by_label(choice).click_accesskit();
        harness.run_steps(3);
    }
    assert_eq!(harness.state().0.appearance.design, custom, "restored");
    assert_eq!(
        harness.state().0.appearance.custom,
        Some(seed),
        "unadjusted"
    );
    assert!(!harness.state().1, "no writes between channel changes");
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(harness.state().1, "save on dismissal");
    assert!(harness.get_by_label("Hilfe").accesskit_node().is_focused());
}

fn fixed_dark_on_light_desktop() -> Harness<'static, (Model, bool)> {
    let mut harness = opened(Language::BritishEnglish, "Help", "Appearance");
    harness.input_mut().system_theme = Some(Theme::Light);
    harness.run_steps(4);
    assert_eq!(harness.ctx.theme(), Theme::Light, "initial desktop");
    harness.get_by_label("Dark").click_accesskit();
    harness.run_steps(3);
    assert_eq!(harness.ctx.theme(), Theme::Dark, "fixed choice");
    harness
}

#[test]
fn preferences_follow_the_desktop_and_reset_without_restarting() {
    let mut harness = fixed_dark_on_light_desktop();
    harness.get_by_label("Follow system").focus();
    harness.key_press(Key::Space);
    harness.run_steps(4);
    assert!(!harness.state().1, "defer writes while editing");
    assert_eq!(
        harness.state().0.appearance.mode,
        Preference::System,
        "system"
    );
    assert_eq!(harness.ctx.theme(), Theme::Light, "light desktop");
    harness.get_by_label("KRT").click_accesskit();
    harness.run_steps(3);
    assert_eq!(harness.ctx.theme(), Theme::Dark);
    assert_eq!(harness.state().0.appearance.mode, Preference::System);
    harness.get_by_label("Personal colours").click_accesskit();
    harness.run_steps(3);
    assert_eq!(harness.ctx.theme(), Theme::Light);
    harness.get_by_label("Custom").click_accesskit();
    harness.run_steps(3);
    assert_eq!(
        harness.state().0.appearance.design,
        Design::Personal(Accent::Custom(Rgb::ORANGE)),
        "original seed"
    );
    harness.get_by_label("Reduce motion").click_accesskit();
    harness.input_mut().system_theme = Some(Theme::Dark);
    harness.run_steps(4);
    assert_eq!(harness.ctx.theme(), Theme::Dark, "updated desktop");
    assert!(
        harness.ctx.style_of(Theme::Dark).animation_time.abs() < f32::EPSILON,
        "no animation"
    );

    harness.get_by_label("Teal").click_accesskit();
    harness.run_steps(3);
    assert_eq!(
        harness.state().0.appearance.custom,
        Some(Rgb::ORANGE),
        "custom seed survives"
    );
    harness.input_mut().system_theme = Some(Theme::Light);
    harness.run_steps(3);
    let reset = harness.get_by_label("Reset");
    assert_eq!(reset.rect().height(), theme::DESKTOP_DENSITY.target());
    reset.click_accesskit();
    harness.run_steps(3);
    assert_eq!(
        harness.state().0.appearance,
        theme::Profile::default(),
        "reset"
    );
    assert_eq!(harness.ctx.theme(), Theme::Light, "desktop after reset");
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(!harness.state().0.appearance_shown(), "closed");
}
