// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::f32::consts::TAU;

use egui::load::SizedTexture;
use egui::{
    Color32, Id, Rect, Sense, Stroke, TextureHandle, TextureOptions, Ui, UiBuilder, pos2, vec2,
};

use crate::theme::desktop::{
    BRAND_GAP, BRAND_HEIGHT, BRAND_MARK, SPINNER_INLINE, SPINNER_PERIOD, SPINNER_RING,
    SPINNER_TRACK, WORDMARK_SIZE, row_height,
};
use crate::theme::tokens::{SPACE_2, TRACKING_DISPLAY, Weight};
use crate::theme::{ink, logo};

use super::text::{caps, line, paint_left};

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
    let texture = mark(ui);
    ui.painter().image(
        texture.id,
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

#[must_use]
pub(crate) fn mark(ui: &Ui) -> SizedTexture {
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
    SizedTexture::new(texture.id(), vec2(BRAND_MARK, BRAND_MARK))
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
