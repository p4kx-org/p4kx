// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Frame, Id, InnerResponse, Panel, Ui};
use flieder_egui::Action;
use flieder_egui::design::{ControlRole, Viewport};
use flieder_egui::navigation::Event;
use flieder_egui::workspace::NavigationHeader;

use super::{regions, status};
use crate::theme::desktop::{BRAND_GAP, BRAND_PADDING_RIGHT, HEADER_HEIGHT};
use crate::theme::ink;
use crate::theme::tokens::TOUCH_TARGET;
use crate::widgets::frames;
use crate::widgets::indicator;
use crate::widgets::tab::Tabs;
use crate::{Model, WorkTab};

fn command_reservation(
    ui: &Ui,
    tabs: &Tabs<'_, WorkTab>,
    current: WorkTab,
    headings: &[String],
) -> Option<f32> {
    if !ink::branded() || (ui.spacing().item_spacing.x - BRAND_GAP).abs() > f32::EPSILON {
        return None;
    }
    let remaining = ui.available_width() - tabs.width(ui, current);
    if remaining <= 0.0 {
        return None;
    }
    let reserved = commands_width(ui, headings);
    (reserved <= remaining).then_some(reserved)
}

#[must_use]
fn commands_width(ui: &Ui, headings: &[String]) -> f32 {
    let gap = ink::density().size(ControlRole::Toolbar).gap;
    headings
        .iter()
        .map(|name| Action::toolbar(Id::NULL, name).width(ui).ceil())
        .reduce(|row, width| row + gap + width)
        .unwrap_or_default()
}

#[must_use]
fn height(ui: &Ui) -> f32 {
    let mut height = HEADER_HEIGHT + (ink::target(TOUCH_TARGET) - TOUCH_TARGET);
    if Viewport::from_width(ui.ctx().content_rect().width()) == Viewport::Compact {
        height += ui.spacing().scroll.allocated_width();
    }
    height
}

pub(super) fn show<R>(
    ui: &mut Ui,
    model: &mut Model,
    title: &str,
    headings: &[String],
    tabs: &Tabs<'_, WorkTab>,
    commands: impl FnOnce(&mut Ui, &Model) -> R,
) -> InnerResponse<R> {
    let panel = Panel::top("menu").show_separator_line(false);
    let current = model.work_tab();
    let header = if let Some(reserved) = command_reservation(ui, tabs, current, headings) {
        let build = model
            .browser()
            .filter(|_| !model.is_dataforge_file())
            .map_or_else(String::new, |browser| {
                status::build_label(model.texts(), browser.archive_index().build_of_archive())
            });
        let content = NavigationHeader::new(title, &build).mark(indicator::mark(ui));
        let result = panel.frame(Frame::NONE).show(ui, |ui| {
            let (event, action) =
                content.show(ui, tabs.bar(), current, reserved, |ui| commands(ui, model));
            if let Some(Event::Select(next)) = event {
                model.set_work_tab(next);
            }
            action
        });
        let bounds = ui
            .ctx()
            .read_response(tabs.id)
            .map(|response| response.rect);
        regions::record(ui.ctx(), |regions| {
            regions.header_build = !build.is_empty();
            regions.tabs = bounds;
        });
        result
    } else {
        panel
            .frame(frames::header())
            .exact_size(height(ui))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    indicator::brand(ui, title);
                    ui.add_space(BRAND_PADDING_RIGHT);
                    commands(ui, model)
                })
                .inner
            })
    };
    frames::header_rule(ui, header.response.rect);
    regions::record(ui.ctx(), |regions| {
        regions.header = Some(header.response.rect);
    });
    header
}
