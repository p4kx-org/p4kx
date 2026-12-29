// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::responsive;

use crate::theme::ink;
use crate::widgets::frames::{MODAL_BODY_WIDTH, MODAL_WIDE_BODY_WIDTH};
use crate::widgets::placement;

pub(super) fn set_width(ui: &mut Ui) {
    let available = placement::body_width(ui);
    let spacing = ui.spacing();
    let gap = spacing.item_spacing.x + spacing.scroll.allocated_width();
    let wide = 2.0f32.mul_add(MODAL_WIDE_BODY_WIDTH, gap);
    let preferred = if ink::branded() && available >= 2.0f32.mul_add(MODAL_BODY_WIDTH, gap) {
        wide
    } else {
        MODAL_WIDE_BODY_WIDTH
    };
    placement::set_body_width(ui, preferred);
}

pub(super) fn groups<T>(
    ui: &mut Ui,
    setup: &mut T,
    mut first: impl FnMut(&mut Ui, &mut T),
    mut second: impl FnMut(&mut Ui, &mut T),
) {
    let left = ui.scope_id().with("export-options");
    let right = ui.scope_id().with("export-output");
    responsive::panes(ui, MODAL_BODY_WIDTH, &[left, right], |ui, id| {
        if id == left {
            first(ui, setup);
        } else {
            second(ui, setup);
        }
    });
}
