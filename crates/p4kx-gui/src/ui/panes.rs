// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Insets for adjacent work areas.

use egui::{Frame, Margin};

use crate::theme::window_metrics::{PANEL_GAP, PANEL_INSET};
use crate::widgets::frames;

/// The enclosing panel owns the outline and egui draws each internal divider.
pub(super) const INNER: Frame = Frame {
    inner_margin: Margin::same(frames::px(PANEL_INSET)),
    ..Frame::NONE
};

/// Room for the resize handle between independently framed panels.
pub(super) const GAP_ABOVE: Margin = Margin {
    top: frames::px(PANEL_GAP),
    ..Margin::ZERO
};

/// Reflow when a wrapped header changes the room required by the work surface.
pub(super) fn remember_height(ui: &egui::Ui, name: &'static str, top: f32) {
    let id = egui::Id::unique(name);
    let height = (ui.cursor().top() - top).ceil();
    if ui.data(|data| data.get_temp::<f32>(id)) != Some(height) {
        ui.data_mut(|data| data.insert_temp(id, height));
        ui.ctx().request_discard("work area header height changed");
    }
}
