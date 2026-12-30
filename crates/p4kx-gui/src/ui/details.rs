// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use flieder_egui::design::Viewport;
use flieder_egui::workspace::Details;

pub(super) use flieder_egui::workspace::Pane;

use crate::{Model, Text};

#[derive(Clone, Default)]
struct Route {
    view: Details,
    selected: Option<Id>,
    visible: Pane,
}

impl Route {
    fn sync(&mut self, current: Option<Id>) -> bool {
        if self.selected == current {
            return false;
        }
        self.selected = current;
        self.view.select(if current.is_some() {
            Pane::Inspector
        } else {
            Pane::List
        });
        true
    }
}

pub(super) fn narrow(ui: &Ui) -> bool {
    matches!(
        Viewport::from_width(ui.available_width()),
        Viewport::Compact | Viewport::Medium
    )
}

/// Keeps product selections and editor drafts independent of the visible pane.
pub(super) fn show(
    ui: &mut Ui,
    model: &mut Model,
    key: &'static str,
    selection: impl Fn(&Model) -> Option<Id>,
    mut draw: impl FnMut(&mut Ui, &mut Model, Pane),
) {
    let id = ui.make_persistent_id(("details", key));
    let mut route = ui
        .data_mut(|d| d.remove_temp::<Route>(id))
        .unwrap_or_default();
    route.sync(selection(model));
    let details = model.texts().get(Text::ShowDetails);
    let back = model.texts().get(Text::BackToList);
    let top = ui.next_widget_position();
    let mut visible = Pane::List;
    route.view.show(ui, id, &details, &back, |ui, pane| {
        visible = pane;
        draw(ui, model, pane);
    });
    if route.visible != visible {
        route.visible = visible;
        ui.scroll_to_rect(
            egui::Rect::from_min_size(top, egui::Vec2::ZERO),
            Some(egui::Align::Min),
        );
    }
    if route.sync(selection(model)) {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(id, route));
}
