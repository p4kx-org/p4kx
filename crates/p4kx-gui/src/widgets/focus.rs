// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Color32, CornerRadius, Rect, Stroke, StrokeKind, Ui};

use crate::theme::desktop::FOCUS_WIDTH;
use crate::theme::tokens::RADIUS_CONTROL_POINTS;

/// Paints the 2 point focus ring `offset` outside `rect`, following the `radius-control` corner of
/// the control; a negative offset draws it inside.
pub(crate) fn focus_ring(ui: &Ui, rect: Rect, colour: Color32, offset: f32) {
    focus_ring_rounded(ui, rect, colour, offset, RADIUS_CONTROL_POINTS);
}

/// Paints the 2 point focus ring like [`focus_ring`] with square corners, for rows, tabs, links
/// and other parts without a radius.
pub(crate) fn focus_ring_square(ui: &Ui, rect: Rect, colour: Color32, offset: f32) {
    focus_ring_rounded(ui, rect, colour, offset, 0);
}

pub(super) fn focus_ring_rounded(ui: &Ui, rect: Rect, colour: Color32, offset: f32, radius: u8) {
    let offset = if crate::theme::ink::branded() && offset > 0.0 {
        f32::from(flieder_egui::design::metrics::FOCUS_GAP)
    } else {
        offset
    };
    ui.painter().rect_stroke(
        rect.expand(offset),
        CornerRadius::same(ring_radius(radius, offset)),
        Stroke::new(FOCUS_WIDTH, colour),
        StrokeKind::Outside,
    );
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the corner is clamped to the u8 range first"
)]
fn ring_radius(radius: u8, offset: f32) -> u8 {
    if radius == 0 {
        0
    } else {
        (f32::from(radius) + offset)
            .clamp(0.0, f32::from(u8::MAX))
            .round() as u8
    }
}

#[cfg(test)]
mod tests {
    use egui::{Shape, Vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::ring_radius;
    use crate::theme::Design;
    use crate::theme::desktop::{CHECKBOX_RADIUS, FOCUS_OFFSET, FOCUS_WIDTH};
    use crate::theme::ink;
    use crate::theme::tokens::RADIUS_CONTROL_POINTS;
    use crate::widgets::text::link;
    use crate::widgets::toggle::{checkbox, radio};

    #[test]
    fn a_ring_corner_grows_by_the_offset_and_a_square_corner_stays_square() {
        assert_eq!(ring_radius(CHECKBOX_RADIUS, FOCUS_OFFSET), 4, "checkbox");
        assert_eq!(
            ring_radius(RADIUS_CONTROL_POINTS, FOCUS_OFFSET),
            8,
            "control focus ring follows its radius"
        );
        assert_eq!(ring_radius(0, FOCUS_OFFSET), 0, "square");
        assert_eq!(ring_radius(3, -3.0), 0, "inside ring cannot go negative");
    }

    fn is_ring(stroke: egui::Stroke) -> bool {
        stroke.color == ink::accent() && (stroke.width - FOCUS_WIDTH).abs() < f32::EPSILON
    }

    fn rings(harness: &Harness<'_, ()>) -> Vec<Shape> {
        harness
            .output()
            .shapes
            .iter()
            .map(|clipped| clipped.shape.clone())
            .filter(|shape| match shape {
                Shape::Rect(rect) => {
                    rect.stroke_kind == egui::StrokeKind::Outside && is_ring(rect.stroke)
                }
                _ => false,
            })
            .collect()
    }

    fn focused(label: &str, show: impl FnMut(&mut egui::Ui) + 'static) -> Vec<Shape> {
        let mut harness = Harness::builder()
            .with_context_setup(crate::theme::apply)
            .with_size(Vec2::new(200.0, 100.0))
            .build_ui(show);
        harness.run();
        harness.get_by_label(label).focus();
        harness.run();
        rings(&harness)
    }

    fn blooms(mut show: impl FnMut(&mut egui::Ui) + 'static, label: &str, design: Design) -> usize {
        let mut harness = Harness::builder()
            .with_context_setup(crate::theme::apply)
            .with_size(Vec2::new(200.0, 100.0))
            .build_ui(move |ui| {
                let profile = crate::theme::Profile {
                    design,
                    ..Default::default()
                };
                crate::theme::paint(ui, profile, crate::theme::Platform::default(), |ui, _| {
                    show(ui);
                });
            });
        harness.run();
        harness.get_by_label(label).focus();
        harness.run();
        harness
            .output()
            .shapes
            .iter()
            .filter(|clipped| matches!(&clipped.shape, Shape::Rect(rect) if rect.blur_width > 0.0))
            .count()
    }

    #[test]
    fn shared_checkboxes_and_radios_draw_one_focus_indicator() {
        let mut checked = false;
        let shapes = focused("Option", move |ui| {
            checkbox(ui, &mut checked, "Option");
        });
        assert_eq!(shapes.len(), 1, "checkbox focus");
        let shapes = focused("Choice", |ui| {
            radio(
                ui,
                "choice",
                "Group",
                false,
                &[(false, "Choice".into(), true)],
            );
        });
        assert_eq!(shapes.len(), 1, "radio focus");

        for (design, expected) in [(Design::Flieder, 0), (Design::Krt, 0)] {
            let mut checked = false;
            let on_checkbox = blooms(
                move |ui| {
                    checkbox(ui, &mut checked, "Option");
                },
                "Option",
                design,
            );
            let on_radio = blooms(
                |ui| {
                    radio(
                        ui,
                        "choice",
                        "Group",
                        false,
                        &[(false, "Choice".into(), true)],
                    );
                },
                "Choice",
                design,
            );
            assert_eq!(on_checkbox, expected, "checkbox bloom");
            assert_eq!(on_radio, expected, "radio bloom");
        }
    }

    #[test]
    fn a_focused_link_uses_the_shared_control_radius() {
        let shapes = focused("Docs", |ui| {
            link(ui, "Docs", "https://example.invalid");
        });

        let corner = shapes.iter().find_map(|shape| match shape {
            Shape::Rect(rect) => Some(rect.corner_radius),
            _ => None,
        });
        assert_eq!(
            corner.map(|corner| (corner.nw, corner.ne, corner.sw, corner.se)),
            Some((
                RADIUS_CONTROL_POINTS,
                RADIUS_CONTROL_POINTS,
                RADIUS_CONTROL_POINTS,
                RADIUS_CONTROL_POINTS
            )),
            "corner"
        );
    }
}
