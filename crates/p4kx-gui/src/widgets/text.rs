// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use egui::{
    Align2, Color32, Galley, OpenUrl, Rect, Response, RichText, Stroke, TextStyle, TextWrapMode,
    Ui, WidgetText,
};

use crate::theme::ink;
use crate::theme::tokens::{Weight, font};

/// Formats a label with the active design’s case and tracking.
pub(crate) fn caps(text: &str, size: f32, weight: Weight, tracking: f32) -> RichText {
    if ink::branded() {
        return plain(text, size, weight);
    }
    RichText::new(text.to_uppercase())
        .font(font(size, weight))
        .extra_letter_spacing(size * tracking)
}

/// Returns `text` as it is, at `size` in `weight`: data keeps its case and gets no tracking.
pub(crate) fn plain(text: impl Into<String>, size: f32, weight: Weight) -> RichText {
    RichText::new(text).font(font(size, weight))
}

/// Lays `text` out on one line, cut with an ellipsis at `width`.
pub(crate) fn line(ui: &Ui, text: RichText, width: f32) -> Arc<Galley> {
    WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), width, TextStyle::Body)
}

/// Paints `galley` left-aligned and vertically centred in `rect` in `color`.
pub(crate) fn paint_left(ui: &Ui, rect: Rect, galley: Arc<Galley>, color: Color32) {
    let at = Align2::LEFT_CENTER
        .align_size_within_rect(galley.size(), rect)
        .min;
    ui.painter().galley(at, galley, color);
}

/// Paints `galley` right-aligned and vertically centred in `rect` in `color`.
pub(crate) fn paint_right(ui: &Ui, rect: Rect, galley: Arc<Galley>, color: Color32) {
    let at = Align2::RIGHT_CENTER
        .align_size_within_rect(galley.size(), rect)
        .min;
    ui.painter().galley(at, galley, color);
}

/// Shows a link to `url` in the theme's link colours and opens it on a click.
pub(crate) fn link(ui: &mut Ui, text: &str, url: &str) -> Response {
    let response = ui.add(flieder_egui::Action::link(ui.make_persistent_id(url), text));
    if response.clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(url));
    }
    response
}

/// Paints a hairline under `rect`.
pub(crate) fn hairline_below(ui: &Ui, rect: Rect) {
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, ink::rule()),
    );
}
