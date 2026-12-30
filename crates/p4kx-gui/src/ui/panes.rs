// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Insets for adjacent work areas.

use egui::{Frame, Id, Margin, Ui};
use flieder_egui::responsive::{Axis, Panes, Split};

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
pub(super) fn remember_height(ui: &Ui, name: &'static str, top: f32) {
    let id = Id::unique(name);
    let height = (ui.cursor().top() - top).ceil();
    if ui.data(|data| data.get_temp::<f32>(id)) != Some(height) {
        ui.data_mut(|data| data.insert_temp(id, height));
        ui.ctx().request_discard("work area header height changed");
    }
}

/// Keeps a user-selected ratio while recomputing both minima for the current layout.
pub(super) fn split<R>(
    ui: &mut Ui,
    id: Id,
    label: &str,
    axis: Axis,
    minima: [f32; 2],
    first: f32,
    draw: impl FnOnce(&mut Ui, &mut Ui) -> R,
) -> Panes<R> {
    let rect = ui.available_rect_before_wrap();
    let span = (rect.size()[usize::from(axis == Axis::Vertical)] - handle(ui)).max(1.0);
    let key = id.with("share");
    let share = ui
        .data_mut(|d| d.get_persisted::<f32>(key))
        .unwrap_or(first / span);
    let panes = Split::new(id, label, axis)
        .minimum(minima[0], minima[1])
        .show(ui, rect, share, draw);
    if panes.handle.dragged()
        || panes.handle.has_focus() && (panes.share - share).abs() > f32::EPSILON
    {
        ui.data_mut(|d| d.insert_persisted(key, panes.share));
    }
    panes
}

pub(super) fn handle(ui: &Ui) -> f32 {
    ui.spacing().interact_size.y * 0.5
}

/// Gives the toolbar one target row to start with and reserves its measured extent.
pub(super) fn toolbar<R>(
    ui: &mut Ui,
    id: Id,
    draw: impl FnOnce(&mut flieder_egui::responsive::Toolbar<'_>) -> R,
) -> R {
    let mut bounds = ui.available_rect_before_wrap();
    bounds.set_height(ui.spacing().interact_size.y);
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
    let mut toolbar = flieder_egui::responsive::Toolbar::new(&mut row, id);
    let result = draw(&mut toolbar);
    let layout = toolbar.finish();
    ui.advance_cursor_after_rect(layout.bounds);
    result
}
