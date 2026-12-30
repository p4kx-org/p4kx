// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Layout, Ui};
use flieder_egui::feedback::{Phase, Surface};

use super::{Dialog, Requests};
use crate::theme::desktop::{EMPTY_ICON, EMPTY_PADDING};
use crate::{Model, Text};

pub(super) fn show(ui: &mut Ui, model: &Model, dragging: bool, requests: &mut Requests) {
    let texts = model.texts();
    let (phase, title) = if dragging {
        (Phase::Ready, Text::DropRelease)
    } else {
        (Phase::Idle, Text::EmptyTitle)
    };
    let title = texts.get(title);
    let hint = texts.get(Text::DropHint);
    let open = texts.get(Text::ActionOpen);
    let surface =
        Surface::new(ui.make_persistent_id("open-archive"), phase, &title, &hint).action(&open);
    if centred(ui, surface) {
        requests.dialog = Some(Dialog::OpenArchive);
    }
}

pub(super) fn notice(ui: &mut Ui, title: &str, hint: &str) {
    let surface = Surface::new(
        ui.make_persistent_id("empty-view"),
        Phase::Empty,
        title,
        hint,
    );
    centred(ui, surface);
}

fn centred(ui: &mut Ui, surface: Surface<'_>) -> bool {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space((ui.available_height() / 2.0 - EMPTY_ICON).max(EMPTY_PADDING));
        surface.show(ui)
    })
    .inner
}
