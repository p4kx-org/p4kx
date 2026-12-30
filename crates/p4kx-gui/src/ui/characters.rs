// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Margin, Panel, ScrollArea, Ui};

use super::{
    Requests, character_choices, character_chooser, character_report, character_toolbar,
    character_view, empty,
};
use crate::theme::assembly_metrics::ASSEMBLY_PANEL_MIN_HEIGHT;
use crate::theme::character_metrics::CHARACTER_REPORT_HEIGHT;
use crate::theme::desktop::{SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SIDEBAR_WIDTH, TOOLBAR_PADDING};
use crate::theme::window_metrics::WORK_MIN_HEIGHT;
use crate::widgets::frames::{self, px};
use crate::{CharacterText, EntityText, Model};

/// Shows the Characters tab: the choices of the Character and its 3D view with the report of what
/// could not be fitted, side by side.
pub(super) fn show(ui: &mut Ui, model: &mut Model, requests: &mut Requests) {
    if model.browser().is_none() {
        let texts = model.texts();
        let title = texts.get(EntityText::EmptyTitle);
        let hint = texts.get(CharacterText::EmptyHint);
        empty::notice(ui, &title, &hint);
        return;
    }
    if !model.characters().is_started() {
        let ctx = ui.ctx().clone();
        model.start_characters(move || ctx.request_repaint());
    }
    tick(ui, model);
    let short = ui.clip_rect().height() < WORK_MIN_HEIGHT;
    if !short {
        frames::panel()
            .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
            .show(ui, |ui| character_toolbar::show(ui, model));
    }
    frames::panel().show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        side_by_side(ui, model, requests, short);
    });
    character_chooser::show(ui, model);
}

fn tick(ui: &Ui, model: &mut Model) {
    if model
        .characters()
        .scene()
        .is_some_and(|scene| model.viewer_support().can_pose(scene.serial()))
        && let Some(playback) = model.characters_mut().playback_mut()
    {
        let seconds = ui.input(|input| input.stable_dt);
        if playback.tick(seconds) {
            ui.ctx().request_repaint();
        }
    }
}

fn side_by_side(ui: &mut Ui, model: &mut Model, requests: &mut Requests, short: bool) {
    Panel::left("characters-choices")
        .frame(super::panes::INNER)
        .resizable(true)
        .default_size(SIDEBAR_WIDTH)
        .size_range(SIDEBAR_MIN_WIDTH..=SIDEBAR_MAX_WIDTH)
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("characters-choices-scroll")
                .auto_shrink(false)
                .show(ui, |ui| {
                    if short {
                        egui::Frame::NONE
                            .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
                            .show(ui, |ui| character_toolbar::show(ui, model));
                    }
                    character_choices::show(ui, model, requests);
                });
        });
    Panel::bottom("characters-report")
        .frame(super::panes::INNER)
        .exact_size(CHARACTER_REPORT_HEIGHT)
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("characters-report-scroll")
                .auto_shrink(false)
                .show(ui, |ui| character_report::show(ui, model));
        });
    super::panes::INNER.show(ui, |ui| {
        ui.set_min_height(ASSEMBLY_PANEL_MIN_HEIGHT);
        character_view::show(ui, model);
    });
}
