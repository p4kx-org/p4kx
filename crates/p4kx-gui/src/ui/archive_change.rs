// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Frame, Panel, Rect, Ui, vec2};
use p4kx_extraction::DEFAULT_WATCH_INTERVAL;

use crate::theme::desktop::NOTICE_ICON;
use crate::theme::ink;
use crate::theme::tokens::SPACE_3;
use crate::widgets::frames;
use crate::widgets::indicator::warning_icon;
use crate::{Extraction, Model, Text};
use flieder_egui::inputs::Choice;

fn archive_path(model: &Model) -> String {
    model
        .browser()
        .map_or_default(|browser| browser.archive_index().path().display().to_string())
}

/// Compares the open Archive with the disk when due, keeps the window repainting so that this
/// happens while it is idle, and shows the warning notice with the reload action once it changed.
pub(super) fn show(ui: &mut Ui, model: &mut Model) {
    if model.browser().is_none() {
        return;
    }
    model.check_archive_when_due();
    ui.ctx().request_repaint_after(DEFAULT_WATCH_INTERVAL);
    if !model.archive_changed() || model.opening_path().is_some() {
        return;
    }
    let running = model.extraction().is_some_and(Extraction::is_running);
    let mut reload = false;
    Panel::top("archive-changed")
        .frame(Frame::NONE.fill(ink::panel()))
        .show_separator_line(false)
        .show(ui, |ui| {
            frames::warning_alert(ui, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_3;
                ui.horizontal(|ui| {
                    let (icon, _) = ui
                        .allocate_exact_size(vec2(NOTICE_ICON, NOTICE_ICON), egui::Sense::hover());
                    warning_icon(
                        ui,
                        Rect::from_min_size(icon.min, icon.size()),
                        ink::warning(),
                    );
                    let path = archive_path(model);
                    let texts = model.texts();
                    let stopped = if model.change_stopped_extraction() {
                        "yes"
                    } else {
                        "no"
                    };
                    let notice = texts.format(
                        Text::ArchiveChanged,
                        &[("path", path.into()), ("stopped", stopped.into())],
                    );
                    let label = texts.get(Text::ActionReload);
                    let action = Choice::new((), &label);
                    let choices = [if running { action.disabled() } else { action }];
                    reload = super::warning_notice::message(
                        egui::Id::unique("changed"),
                        &notice,
                        flieder_egui::Severity::Warning,
                        ink::text(),
                    )
                    .show_actions(ui, &texts.get(Text::MenuArchive), &choices)
                    .is_some();
                });
            });
        });
    if reload {
        let ctx = ui.ctx().clone();
        model.reload(move || ctx.request_repaint());
    }
}
