// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Launch action shared by the package export summaries.

use std::path::Path;

use egui::Ui;

use crate::theme::palette;
use crate::widgets::button::{self, Kind, Size};
use crate::{AssemblyExportText as T, Texts, blender_launch};

pub(super) fn show(ui: &mut Ui, texts: &Texts, folder: &Path) {
    let id = ui.make_persistent_id(("blender-launch", folder));
    let label = texts.get(T::OpenBlender);
    if button::button(ui, Kind::Outline, Size::Compact, &label, true).clicked() {
        let error = blender_launch::open(folder)
            .err()
            .map(|error| error.to_string());
        ui.data_mut(|data| data.insert_temp(id, error));
    }
    ui.colored_label(palette::GRAY_1, texts.get(T::BlenderHint));
    if let Some(Some(reason)) = ui.data(|data| data.get_temp::<Option<String>>(id)) {
        ui.colored_label(
            palette::DANGER_TEXT,
            texts.format(T::BlenderFailed, &[("reason", reason.into())]),
        );
    }
}
