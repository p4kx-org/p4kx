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
                            let natural = width(ui, Size::Normal, &label);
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
