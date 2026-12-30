// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Key, accesskit::Role, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use flieder_egui::{Density, Motion, appearance, design::Mode};

use super::button::{Kind, Size, button, width};
use crate::{ExtractionText, Language, Texts};

#[test]
fn action_measurement_and_activation_follow_the_profile() {
    for mode in Mode::ALL {
        for density in [Density::Compact, Density::Comfortable, Density::Touch] {
            for (window, scale) in [(640.0, 1.5), (640.0, 2.0), (1280.0, 1.0)] {
                let texts = Texts::new(Language::German);
                let label = texts.get(ExtractionText::Cancel);
                let mut host = Harness::builder()
                    .with_size(vec2(window, window * 0.625))
                    .with_pixels_per_point(scale)
                    .build_ui_state(
                        |ui, clicks: &mut usize| {
                            let _palette =
                                appearance::brand(ui.style_mut(), mode, density, Motion::Reduced);
                            let natural = width(ui, Kind::Ghost, &label);
                            let active = button(ui, Kind::Ghost, Size::Normal, &label, true);
                            let disabled = button(ui, Kind::Ghost, Size::Normal, &label, false);
                            assert_eq!(disabled.rect.size(), active.rect.size());
                            assert!((active.rect.width() - natural).abs() < 1.1);
                            assert!(active.rect.height() >= density.target() - 0.7);
                            *clicks +=
                                usize::from(active.clicked()) + usize::from(disabled.clicked());
                        },
                        0,
                    );
                let target = |n| {
                    host.get_all_by_role_and_label(Role::Button, &label)
                        .nth(n)
                        .unwrap()
                };
                target(1).click();
                host.run();
                assert_eq!(*host.state(), 0);
                host.get_all_by_label(&label).next().unwrap().click();
                host.run();
                assert_eq!(*host.state(), 1);
                host.get_all_by_label(&label).next().unwrap().focus();
                host.run();
                host.key_press(Key::Enter);
                host.run();
                assert_eq!(*host.state(), 2);
                host.get_all_by_label(&label)
                    .next()
                    .unwrap()
                    .click_accesskit();
                host.run();
                assert_eq!(*host.state(), 3);
            }
        }
    }
}

#[test]
fn desktop_actions_reserve_product_padding_without_resizing_the_toolbar() {
    use crate::theme::{self, Design, Platform, Profile, desktop};
    use flieder_egui::design::Theme;

    let texts = Texts::new(Language::German);
    let label = texts.get(ExtractionText::Cancel);
    for design in [Design::Krt, Design::Personal(Theme::Orange)] {
        let profile = Profile {
            design,
            ..Profile::default()
        };
        let mut host = Harness::builder()
            .with_context_setup(theme::apply)
            .with_size(vec2(640.0, 400.0))
            .with_pixels_per_point(1.5)
            .build_ui(|ui| {
                theme::paint(ui, profile, Platform::default(), |ui, _| {
                    let before = super::button::toolbar_width(ui, &label);
                    for kind in [Kind::Ghost, Kind::Outline, Kind::Cta, Kind::QuietDanger] {
                        let natural = width(ui, kind, &label);
                        let response = button(ui, kind, Size::Normal, &label, true);
                        assert!(
                            (response.rect.width() - natural).abs() < 1.1,
                            "{kind:?} {natural} {:?}",
                            response.rect
                        );
                        assert!(
                            (response.rect.height() - desktop::BUTTON_HEIGHT).abs() < 0.7,
                            "{kind:?} {:?}",
                            response.rect
                        );
                    }
                    assert_eq!(super::button::toolbar_width(ui, &label), before);
                });
            });
        host.run();
    }
}
