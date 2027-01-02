// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Layout, Pos2, Rect, Ui, UiBuilder, pos2};
use flieder_egui::feedback::{Badge, Tone as Emphasis};

use crate::theme::desktop::{CELL_PADDING_X, CHANGE_COLUMN};
use crate::theme::tokens::SPACE_2;

/// Status of a comparison or loadout item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Success,
    Danger,
    Warning,
    Info,
    Muted,
}

pub(crate) const fn badge(label: &str, tone: Tone) -> Badge<'_> {
    let emphasis = match tone {
        Tone::Success | Tone::Info => Emphasis::Strong,
        Tone::Danger => Emphasis::Error,
        Tone::Warning => Emphasis::Warning,
        Tone::Muted => Emphasis::Normal,
    };
    Badge::new(label, emphasis)
}

/// Reserves the widest translated status including any contrast marker.
pub(crate) fn change_width<T, const N: usize>(
    ui: &Ui,
    labels: &[String; N],
    kinds: &[(T, Tone); N],
) -> f32 {
    labels
        .iter()
        .zip(kinds)
        .fold(CHANGE_COLUMN, |width, (label, (_, tone))| {
            width.max(2.0f32.mul_add(CELL_PADDING_X, badge(label, *tone).width(ui)))
        })
}

/// Leaves room for the status after the path.
pub(crate) fn path_width(ui: &Ui, available: f32, label: &str, tone: Tone) -> f32 {
    (available - badge(label, tone).width(ui) - SPACE_2).max(0.0)
}

/// Fits the passive status into a host-owned cell.
pub(crate) fn paint(ui: &mut Ui, at: Pos2, label: &str, tone: Tone) {
    let bounds = ui.max_rect();
    let cell = Rect::from_min_max(
        pos2(at.x, at.y - crate::theme::desktop::row_height() / 2.0),
        pos2(
            bounds.right(),
            at.y + crate::theme::desktop::row_height() / 2.0,
        ),
    );
    show(ui, cell, label, tone);
}

pub(crate) fn show(ui: &mut Ui, cell: Rect, label: &str, tone: Tone) {
    if !ui.is_rect_visible(cell) || !cell.is_positive() {
        return;
    }
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(cell)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.shrink_clip_rect(cell);
    badge(label, tone).show(&mut row, cell.width());
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use flieder_egui::appearance;
    use flieder_egui::design::{Mode, Preference, Rgb, Theme};

    use super::{CELL_PADDING_X, SPACE_2, Tone};
    use crate::theme::{self, Design, Platform, Profile, ink};
    use crate::{ComparisonText, Language, Texts};

    #[test]
    fn removed_entries_keep_the_error_marker_beside_a_long_path() {
        let profile = Profile {
            design: Design::Personal(Theme::Sky),
            mode: Preference::Fixed(Mode::LightContrast),
            ..Profile::default()
        };
        for language in Language::ALL {
            let label = Texts::new(language).get(ComparisonText::Removed);
            for scale in [1.0, 1.5, 2.0] {
                let harness = Harness::builder()
                    .with_context_setup(theme::apply)
                    .with_size([640.0, 400.0])
                    .with_pixels_per_point(scale)
                    .build_ui(|ui| {
                        theme::paint(ui, profile, Platform::default(), |ui, _| {
                            let palette = ink::palette();
                            let marker = palette.error_marker().expect("neutral marker");
                            assert_eq!(marker.fill, Rgb::BLACK);
                            assert!(marker.ink.contrast(marker.fill) >= 7.0);
                            assert_eq!(ink::error(), appearance::colour(palette.error));
                            let width = super::badge(&label, Tone::Danger).width(ui);
                            assert!(width > super::badge(&label, Tone::Muted).width(ui));
                            let column = super::change_width(
                                ui,
                                std::array::from_ref(&label),
                                &[(ComparisonText::Removed, Tone::Danger)],
                            );
                            assert!(column >= 2.0f32.mul_add(CELL_PADDING_X, width));
                            let row = ui.available_rect_before_wrap();
                            let path = super::path_width(ui, row.width(), &label, Tone::Danger);
                            let cell = row.with_min_x(row.left() + path + SPACE_2);
                            super::show(ui, cell, &label, Tone::Danger);
                        });
                    });
                harness.get_by_label(label.as_str());
                assert!(harness.output().shapes.iter().any(|clipped| {
                    matches!(&clipped.shape, egui::Shape::Text(text)
                        if text.galley.text() == label && !text.galley.elided)
                }));
            }
        }
    }
}
