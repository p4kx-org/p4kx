// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use flieder_egui::design::{Message, Viewport};
use flieder_egui::workspace::{Details, InspectorPlacement};

pub(super) use flieder_egui::workspace::Pane;

use crate::{Model, WorkTab};

#[derive(Clone, Default)]
struct Route {
    view: Details,
    selected: Option<Id>,
}

impl Route {
    fn sync(&mut self, current: Option<Id>, activated: bool) -> bool {
        self.view.set_inspector_enabled(current.is_some());
        if self.selected == current && !activated {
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

pub(super) fn action_height(ui: &Ui) -> f32 {
    crate::theme::ink::target(crate::theme::desktop::BUTTON_HEIGHT) + ui.spacing().item_spacing.y
}

/// Draws the list or inspector with the workspace's opening placement.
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
    let placement = if model.work_tab() == WorkTab::Entities {
        InspectorPlacement::Top
    } else {
        InspectorPlacement::Reveal
    };
    route.view.set_inspector_placement(placement);
    route.sync(selection(model), model.take_details_request());
    let details = model.texts().shared(Message::ShowDetails);
    let back = model.texts().shared(Message::BackToList);
    route
        .view
        .show(ui, id, details, back, |ui, pane| draw(ui, model, pane));
    if route.sync(selection(model), model.take_details_request()) {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(id, route));
}
