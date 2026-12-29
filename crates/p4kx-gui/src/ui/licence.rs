// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use egui::{Galley, Id, Label, Response, Ui};

use crate::theme::ink;
use crate::theme::tokens::{FS_SM, Weight, font};
use crate::{Model, theme};

pub(super) fn show(ui: &Ui, opener: &Response, model: &mut Model, open: bool, title: &str) {
    let dismiss = model.texts().shared(flieder_egui::design::Message::Close);
    let keep_open = flieder_egui::dialog::preview(ui, opener, open, title, dismiss, |ui| {
        ui.add(Label::new(licence_text(ui)));
    });
    if keep_open != model.licence_shown() {
        model.set_licence_shown(keep_open);
    }
}

/// Returns the licence laid out once per width and scale, so it is not copied every frame.
fn licence_text(ui: &Ui) -> Arc<Galley> {
    let width = ui.available_width();
    let key = (width.to_bits(), ink::layout_key(ui));
    let id = Id::unique("p4kx-font-licence");
    if let Some((cached, galley)) =
        ui.data(|data| data.get_temp::<((u32, ink::LayoutKey), Arc<Galley>)>(id))
        && cached == key
    {
        return galley;
    }
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout(
            theme::FONT_LICENCE.to_owned(),
            font(FS_SM, Weight::Regular),
            ink::text(),
            width,
        )
    });
    ui.data_mut(|data| data.insert_temp(id, (key, Arc::clone(&galley))));
    galley
}
