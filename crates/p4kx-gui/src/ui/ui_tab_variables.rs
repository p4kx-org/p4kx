// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::i18n::FluentValue;
use flieder_egui::inputs::Edit;

use crate::widgets::field;
use crate::{Model, UiText};

/// Previews variable edits immediately and requests storage once on commit.
pub(super) fn show(ui: &mut Ui, model: &mut Model) -> bool {
    let texts = model.texts();
    let label = texts.get(UiText::VariablesLabel);
    let hint = texts.get(UiText::VariablesHint);
    let invalid = model.ui().invalid_variables();
    let warning = (!invalid.is_empty()).then(|| {
        texts.format(
            UiText::VariablesInvalid,
            &[("settings", FluentValue::from(invalid.join(", ")))],
        )
    });
    let id = ui.make_persistent_id("ui-variables");
    let edit = Edit::new(id, &label).hint(&hint).error(warning.as_deref());
    let (change, commit) = field::draft(ui, id, edit, model.ui().variables_text(), None);
    if let Some(text) = change {
        model.ui_mut().set_variables_text(&text);
    }
    commit
}
