// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::inputs::Edit;

use crate::theme::ink;
use crate::theme::tokens::{FS_XS, Weight};
use crate::widgets::field;
use crate::widgets::text::plain;
use crate::{AssemblyExportSetup, AssemblyExportText as T, Texts};

const MAX_CHARACTERS: usize = 512;

/// Validates the Loadout picks before starting an Assembly export.
pub(super) fn picks(ui: &mut Ui, texts: &Texts, setup: &mut AssemblyExportSetup) {
    let id = ui.make_persistent_id("assembly-picks");
    let label = texts.get(T::PicksHeading);
    let hint = texts.get(T::PicksHint);
    let error = setup.picks_invalid().then(|| texts.get(T::PicksInvalid));
    let edit = Edit::new(id, &label).hint(&hint).error(error.as_deref());
    if let (Some(text), _) = field::draft(ui, id, edit, setup.picks_text(), Some(MAX_CHARACTERS)) {
        setup.set_picks_text(text);
    }
    if !setup.picks_invalid() {
        let note = plain(texts.get(T::PicksNote), FS_XS, Weight::Regular);
        ui.add(egui::Label::new(note.color(ink::muted())).wrap());
    }
}
