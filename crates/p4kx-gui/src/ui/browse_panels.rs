// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Margin, Panel, Ui};

use super::{RESIZE_GAP, preview, record_search, regions, search, table, wrapped_actions};
use crate::theme::desktop::{
    BUTTON_HEIGHT, PREVIEW_HEIGHT, PREVIEW_MIN_HEIGHT, ROW_HEIGHT, SEGMENT_HEIGHT,
};
use crate::theme::ink;
use crate::theme::model_metrics::{PREVIEW_MODEL_HEIGHT, PREVIEW_MODEL_MIN_HEIGHT};
use crate::theme::sound_metrics::PREVIEW_SOUNDBANK_HEIGHT;
use crate::theme::window_metrics::BROWSE_LIST_MIN_HEIGHT;
use crate::widgets::frames;
use crate::{Model, PreviewTab};

/// Extra room for the toolbar, table header and first row at the active density.
pub(super) fn extra_height(ctx: &egui::Context) -> f32 {
    let extra = |size| ink::target(size) - size;
    let gap = if ink::branded() || extra(ROW_HEIGHT) > 0.0 {
        ink::gap()
    } else {
        0.0
    };
    2.0f32.mul_add(
        extra(BUTTON_HEIGHT) + extra(ROW_HEIGHT),
        wrapped_actions::extra_height(ctx),
    ) + extra(SEGMENT_HEIGHT)
        + gap
}

/// Allow for the spaces between the tabs, path, facts and viewport.
fn model_padding() -> f32 {
    let extra_gap = ink::gap() - crate::theme::tokens::SPACE_1;
    let bar = ink::target(ROW_HEIGHT) - ROW_HEIGHT;
    if ink::branded() || bar > 0.0 {
        3.0f32.mul_add(extra_gap, bar)
    } else {
        0.0
    }
}

/// Shows the Browse tab of an open Archive: the preview below, capped so that the Entry list
/// above keeps [`BROWSE_LIST_MIN_HEIGHT`], and the list with its toolbar.
pub(super) fn show(ui: &mut Ui, model: &mut Model) {
    let soundbank = model.preview_tab() == PreviewTab::Audio
        && model
            .browser()
            .is_some_and(|browser| browser.soundbank().is_some());
    let (salt, height, least) = if soundbank {
        (
            "preview-soundbank",
            PREVIEW_SOUNDBANK_HEIGHT,
            PREVIEW_MIN_HEIGHT,
        )
    } else if model
        .browser()
        .and_then(crate::Browser::preview)
        .is_some_and(|preview| preview.model().is_some())
    {
        (
            "preview-model",
            PREVIEW_MODEL_HEIGHT + model_padding(),
            PREVIEW_MODEL_MIN_HEIGHT + model_padding(),
        )
    } else {
        ("preview", PREVIEW_HEIGHT, PREVIEW_MIN_HEIGHT)
    };
    let list_least = BROWSE_LIST_MIN_HEIGHT + extra_height(ui.ctx());
    let room = ui.available_height() - f32::from(RESIZE_GAP) - list_least;
    let least = least.min(room.max(PREVIEW_MIN_HEIGHT));
    let preview = Panel::bottom(salt)
        .frame(frames::panel().outer_margin(Margin {
            top: RESIZE_GAP,
            ..Margin::ZERO
        }))
        .resizable(true)
        .default_size(height)
        .size_range(least..=room.max(least))
        .show(ui, |ui| {
            preview::show(ui, model);
            ui.min_rect()
        });
    let preview_rect = preview.response.rect.union(preview.inner);
    let list = frames::panel().show(ui, |ui| {
        if model.browser().is_some_and(crate::Browser::shows_records) {
            record_search::show(ui, model);
        } else {
            search::show(ui, model);
            table::show(ui, model);
        }
    });
    regions::record(ui.ctx(), |regions| {
        regions.preview = Some(preview_rect);
        regions.list = Some(list.response.rect);
    });
}
