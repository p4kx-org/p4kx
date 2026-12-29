// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::f32::consts::TAU;

use egui::{
    Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui,
    UiBuilder, pos2, vec2,
};

use crate::theme::desktop::{
    BRAND_GAP, BRAND_HEIGHT, BRAND_MARK, PROGRESS_HEIGHT, PROGRESS_SWEEP_SHARE, SPINNER_INLINE,
    SPINNER_PERIOD, SPINNER_RING, SPINNER_TRACK, WORDMARK_SIZE, row_height,
};
use crate::theme::tokens::{SPACE_2, TRACKING_DISPLAY, Weight};
use crate::theme::{ink, logo};

use super::text::{caps, line, paint_left};

/// Marks an unavailable action without reducing contrast.
pub(super) fn unavailable(ui: &Ui, rect: Rect) {
    if ink::branded() || ink::palette().mode.is_contrast() {
        let inset = rect.shrink(4.0);
        ui.painter().extend(egui::Shape::dashed_line(
            &[inset.left_top(), inset.right_top()],
            Stroke::new(ink::edge(), ink::text()),
            4.0,
            3.0,
        ));
    }
}

fn motion_time(ui: &Ui) -> f64 {
    if ui.style().animation_time == 0.0 {
        return SPINNER_PERIOD / 2.0;
    }
    ui.ctx().request_repaint();
    ui.input(|input| input.time)
}

const ARC_SEGMENTS: u8 = 12;
const ARC_SPAN: f32 = TAU / 4.0;

/// Draws a quarter arc when motion is enabled.
pub(crate) fn spinner(ui: &mut Ui, size: f32) {
    if ui.style().animation_time == 0.0 {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let radius = (size - SPINNER_RING) / 2.0;
    let centre = rect.center();
    let painter = ui.painter();
    painter.circle_stroke(
        centre,
        radius,
        Stroke::new(SPINNER_RING, ink::tint(SPINNER_TRACK, ink::accent())),
    );
    let time = motion_time(ui);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the phase of one turn needs no more than f32 precision"
    )]
    let start = ((time / SPINNER_PERIOD).fract() as f32) * TAU;
    let stroke = Stroke::new(SPINNER_RING, ink::accent());
    let point = |angle: f32| centre + radius * vec2(angle.cos(), angle.sin());
    for step in 0..ARC_SEGMENTS {
        let from = start + ARC_SPAN * f32::from(step) / f32::from(ARC_SEGMENTS);
        let to = start + ARC_SPAN * f32::from(step + 1) / f32::from(ARC_SEGMENTS);
        painter.line_segment([point(from), point(to)], stroke);
    }
}

/// Returns the part of the note cell `rect` of a tree row that is left for the text, after the
/// inline spinner while `spinning`.
pub(crate) fn note_text_rect(rect: Rect, spinning: bool) -> Rect {
    if spinning {
        rect.with_min_x(rect.left() + SPINNER_INLINE + SPACE_2)
    } else {
        rect
    }
}

/// Shows the inline spinner at the start of the note cell `rect` of a tree row, centred in the
/// row.
pub(crate) fn row_spinner(ui: &mut Ui, rect: Rect) {
    let spot = Rect::from_min_size(rect.min, vec2(SPINNER_INLINE, rect.height()));
    ui.scope_builder(
        UiBuilder::new().max_rect(spot.shrink2(vec2(0.0, (row_height() - SPINNER_INLINE) / 2.0))),
        |ui| spinner(ui, SPINNER_INLINE),
    );
}

/// Announces a task or cancellation in its owning window.
pub(crate) fn waiting(ui: &mut Ui, cancelling: bool, label: &str) {
    if ink::branded() || ui.style().animation_time == 0.0 {
        let id = ui.layer_id().id.with(("activity", cancelling));
        flieder_egui::status::show(ui, id, label);
    } else {
        ui.horizontal(|ui| {
            spinner(ui, SPINNER_INLINE);
            ui.label(label);
        });
    }
}

/// Pairs the progress of a background operation with its translated description.
pub(crate) fn task(ui: &mut Ui, label: &str, fraction: Option<f32>, cancelling: bool) {
    if ink::branded() {
        if let Some(value) = fraction {
            flieder_egui::progress::show(ui, value, label);
        } else {
            waiting(ui, false, label);
        }
        return;
    }
    let width = ui.available_width().max(super::frames::MODAL_BODY_WIDTH);
    if let Some(value) = fraction {
        ui.label(label);
        ui.add_space(crate::theme::tokens::SPACE_3);
        progress(ui, value, cancelling, width);
    } else {
        waiting(ui, false, label);
        if ui.style().animation_time > 0.0 {
            ui.add_space(crate::theme::tokens::SPACE_3);
            indeterminate(ui, cancelling, width);
        }
    }
}

/// Shows the `.attendance-meter` progress bar at `fraction`, grey while `cancelling`.
pub(crate) fn progress(ui: &mut Ui, fraction: f32, cancelling: bool, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, PROGRESS_HEIGHT), Sense::hover());
    let fill = if cancelling {
        ink::border()
    } else {
        ink::accent()
    };
    track(ui, rect, fraction, fill);
}

/// Shows the `.attendance-meter` progress bar of a step without a measure: a block of
/// [`PROGRESS_SWEEP_SHARE`] of the track sweeps along it once per [`SPINNER_PERIOD`], grey while
/// `cancelling`.
fn indeterminate(ui: &mut Ui, cancelling: bool, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, PROGRESS_HEIGHT), Sense::hover());
    let fill = if cancelling {
        ink::border()
    } else {
        ink::accent()
    };
    track(ui, rect, 0.0, fill);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the phase of one sweep needs no more than f32 precision"
    )]
    let phase = (motion_time(ui) / SPINNER_PERIOD).fract() as f32;
    let inner = rect.shrink(1.0);
    let (from, to) = sweep_span(inner.width(), phase);
    let block = Rect::from_min_max(
        pos2(inner.left() + from, inner.top()),
        pos2(inner.left() + to, inner.bottom()),
    );
    ui.painter().rect_filled(block, CornerRadius::ZERO, fill);
}

/// Returns where the sweeping block lies in a track `width` wide at `phase` of one sweep, from `0.0`
/// to `1.0`: it enters at the start, crosses the track and leaves at the end, cut to the track.
fn sweep_span(width: f32, phase: f32) -> (f32, f32) {
    let block = width * PROGRESS_SWEEP_SHARE;
    let start = (width + block).mul_add(phase.clamp(0.0, 1.0), -block);
    (start.max(0.0), (start + block).min(width))
}

/// Paints the `.attendance-meter` track over `rect`, filled with `fill` up to `fraction`.
pub(crate) fn track(ui: &Ui, rect: Rect, fraction: f32, fill: Color32) {
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::ZERO,
        ink::bar(),
        Stroke::new(1.0, ink::rule()),
        StrokeKind::Inside,
    );
    let done = Rect::from_min_size(
        rect.min,
        vec2(rect.width() * fraction.clamp(0.0, 1.0), rect.height()),
    );
    painter.rect_filled(done.shrink(1.0), CornerRadius::ZERO, fill);
}

/// Shows the logo mark and the upper-case `name` in the accent colour.
pub(crate) fn brand(ui: &mut Ui, name: &str) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = BRAND_GAP;
        logo_mark(ui);
        let galley = line(
            ui,
            caps(name, WORDMARK_SIZE, Weight::Bold, TRACKING_DISPLAY),
            f32::INFINITY,
        );
        let (rect, response) =
            ui.allocate_exact_size(vec2(galley.size().x, BRAND_HEIGHT), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
        paint_left(ui, rect, galley, ink::accent());
    });
}

fn logo_mark(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(BRAND_MARK, BRAND_MARK), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let context = ui.ctx();
    let pixels = (BRAND_MARK * context.pixels_per_point()).round().max(1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the size is a small positive whole number"
    )]
    let size = pixels as u32;
    let dark = ink::palette().mode.is_dark();
    let variant = if dark {
        logo::Variant::Mark
    } else {
        logo::Variant::Tile
    };
    let id = Id::unique("p4kx-logo-mark").with((size, dark));
    let texture = context
        .data(|data| data.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let texture = context.load_texture(
                "logo-mark",
                logo::image(variant, size),
                TextureOptions::LINEAR,
            );
            context.data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// Paints a warning triangle of `size` with its top-left at `rect.min`.
pub(crate) fn warning_icon(ui: &Ui, rect: Rect, colour: Color32) {
    let stroke = Stroke::new(2.0, colour);
    let at = |x: f32, y: f32| {
        pos2(
            x.mul_add(rect.width(), rect.left()),
            y.mul_add(rect.height(), rect.top()),
        )
    };
    let painter = ui.painter();
    painter.line_segment([at(0.5, 0.1), at(0.95, 0.88)], stroke);
    painter.line_segment([at(0.95, 0.88), at(0.05, 0.88)], stroke);
    painter.line_segment([at(0.05, 0.88), at(0.5, 0.1)], stroke);
    painter.line_segment([at(0.5, 0.38), at(0.5, 0.6)], stroke);
    painter.circle_filled(at(0.5, 0.74), 1.2, colour);
}

/// Paints a search glass of `size` centred in `rect`.
pub(crate) fn search_icon(ui: &Ui, rect: Rect, colour: Color32) {
    let stroke = Stroke::new(2.0, colour);
    let at = |x: f32, y: f32| {
        pos2(
            x.mul_add(rect.width(), rect.left()),
            y.mul_add(rect.height(), rect.top()),
        )
    };
    let painter = ui.painter();
    painter.circle_stroke(at(0.45, 0.45), rect.width() * 0.3, stroke);
    painter.line_segment([at(0.68, 0.68), at(0.9, 0.9)], stroke);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_enters_crosses_and_leaves_the_track() {
        assert_eq!(sweep_span(100.0, 0.0), (0.0, 0.0), "not yet in");
        let (from, to) = sweep_span(100.0, 0.5);
        assert!(from > 0.0 && to < 100.0, "inside: {from} to {to}");
        let block = 100.0_f32 * PROGRESS_SWEEP_SHARE;
        assert!((to - from - block).abs() < 1e-3, "the whole block");
        assert_eq!(sweep_span(100.0, 1.0), (100.0, 100.0), "gone");
    }

    #[test]
    fn the_block_never_leaves_the_track_and_only_moves_on() {
        let mut last = f32::MIN;
        for step in 0..=100_u8 {
            let (from, to) = sweep_span(80.0, f32::from(step) / 100.0);
            assert!((0.0..=80.0).contains(&from) && (0.0..=80.0).contains(&to));
            assert!(from >= last, "moves on: {last} then {from}");
            last = from;
        }
    }
}
