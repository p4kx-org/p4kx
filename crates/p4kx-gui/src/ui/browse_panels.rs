// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use flieder_egui::responsive::Axis;

use super::details::{self, Pane};
use super::{panes, preview, record_search, regions, search, table, wrapped_actions};
use crate::theme::desktop::{
    BUTTON_HEIGHT, PREVIEW_HEIGHT, PREVIEW_MIN_HEIGHT, QUICK_FILTER_HEIGHT, ROW_HEIGHT,
};
use crate::theme::ink;
use crate::theme::model_metrics::{
    MODEL_BAR_HEIGHT, MODEL_OVERLAY_GAP, PREVIEW_MODEL_HEIGHT, PREVIEW_MODEL_MIN_HEIGHT,
};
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
    ) + extra(QUICK_FILTER_HEIGHT)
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

pub(super) const TOOLBAR: &str = "archive-toolbar-height";

fn preview_model(model: &Model) -> Option<&crate::ModelPreview> {
    model
        .browser()
        .and_then(crate::Browser::preview)
        .and_then(|preview| preview.model())
}

fn dimensions(ui: &Ui, model: &Model) -> (&'static str, f32, f32) {
    let soundbank = model.preview_tab() == PreviewTab::Audio
        && model
            .browser()
            .is_some_and(|browser| browser.soundbank().is_some());
    if soundbank {
        (
            "preview-soundbank",
            PREVIEW_SOUNDBANK_HEIGHT,
            PREVIEW_MIN_HEIGHT,
        )
    } else if let Some(preview) = preview_model(model) {
        let extra = preview.playback().map_or(0.0, |p| {
            super::model_playback::controls_height(ui, p) + MODEL_OVERLAY_GAP
        });
        let toolbar =
            flieder_egui::ControlLayout::new(ui, flieder_egui::design::ControlRole::Toolbar);
        let padding = model_padding() - MODEL_BAR_HEIGHT - MODEL_OVERLAY_GAP
            + extra
            + toolbar.minimum.y.max(ui.spacing().interact_size.y)
            + ui.spacing().item_spacing.y;
        (
            "preview-model",
            PREVIEW_MODEL_HEIGHT + padding,
            PREVIEW_MODEL_MIN_HEIGHT + padding,
        )
    } else if model.preview_tab() == PreviewTab::Image {
        (
            "preview-image",
            PREVIEW_HEIGHT + crate::theme::desktop::row_height(),
            PREVIEW_MIN_HEIGHT,
        )
    } else {
        ("preview", PREVIEW_HEIGHT, PREVIEW_MIN_HEIGHT)
    }
}

fn list_height(ui: &Ui) -> f32 {
    let header = ui
        .data(|d| d.get_temp::<f32>(Id::unique(TOOLBAR)))
        .unwrap_or_default();
    let rows = crate::theme::desktop::row_height() * 2.0;
    (header + rows + panes::INNER.total_margin().sum().y)
        .max(BROWSE_LIST_MIN_HEIGHT + extra_height(ui.ctx()))
}

pub(super) fn minimum_height(ui: &Ui, model: &Model) -> f32 {
    let (_, preferred, minimum) = dimensions(ui, model);
    // Playback controls must fit below the initial canvas even if the workspace scrolls.
    let room = if preview_model(model).is_some_and(|preview| preview.playback().is_some()) {
        preferred
    } else {
        minimum
    };
    let content = if details::narrow(ui) {
        list_height(ui).max(room) + ink::target(BUTTON_HEIGHT) + ui.spacing().item_spacing.y
    } else {
        list_height(ui) + panes::handle(ui) + room
    };
    content + frames::inset().total_margin().sum().y + frames::panel().total_margin().sum().y
}

pub(super) fn show(ui: &mut Ui, model: &mut Model) {
    if details::narrow(ui) {
        frames::panel().show(ui, |ui| {
            details::show(ui, model, "browse", selected, |ui, model, pane| {
                let area = ui.available_rect_before_wrap();
                regions::record(ui.ctx(), |regions| match pane {
                    Pane::List => regions.list = Some(area),
                    Pane::Inspector => regions.preview = Some(area),
                });
                panes::INNER.show(ui, |ui| match pane {
                    Pane::List => list(ui, model),
                    Pane::Inspector => preview::show(ui, model),
                });
            });
        });
        return;
    }
    let (salt, height, least) = dimensions(ui, model);
    let label = model.texts().get(crate::Text::ArchiveSplit);
    let split = frames::panel()
        .show(ui, |ui| {
            let first = ui.available_height() - height - panes::handle(ui);
            let minima = [list_height(ui), least];
            panes::split(
                ui,
                Id::unique(salt),
                &label,
                Axis::Vertical,
                minima,
                first,
                |upper, lower| {
                    panes::INNER.show(upper, |ui| list(ui, model));
                    panes::INNER.show(lower, |ui| preview::show(ui, model));
                },
            )
        })
        .inner;
    regions::record(ui.ctx(), |regions| {
        regions.preview = Some(split.second);
        regions.list = Some(split.first);
    });
}

fn selected(model: &Model) -> Option<Id> {
    let browser = model.browser()?;
    if browser.shows_records() {
        browser
            .selected_record()
            .map(|record| Id::unique(("record", record)))
    } else {
        browser.selected_entry().map(Id::unique)
    }
}

fn list(ui: &mut Ui, model: &mut Model) {
    if model.browser().is_some_and(crate::Browser::shows_records) {
        record_search::show(ui, model);
    } else {
        let top = ui.cursor().top();
        search::show(ui, model);
        panes::remember_height(ui, TOOLBAR, top);
        table::show(ui, model);
    }
}
