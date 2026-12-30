// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Label, Ui};
use p4kx_settings::{NameProblem, SavedQueries};

use super::super::Requests;
use crate::theme::ink;
use crate::theme::tokens::{FS_SM, SPACE_3, Weight};
use crate::widgets::text::plain;
use crate::{Model, NameNote, QueryText, SavedDialog, Texts, format};
use flieder_egui::dialog::{self, Choice, FormAnchor, Outcome};
use flieder_egui::inputs::Edit;

/// Records the persistent control to focus when the sheet closes.
pub(super) fn opener(ui: &Ui, id: Id) {
    ui.data_mut(|data| data.insert_temp(Id::unique("saved-query-return"), Some(id)));
}

pub(in crate::ui) fn show(ui: &Ui, model: &mut Model, requests: &mut Requests) {
    let open = model.query().saved_dialog();
    let return_id = Id::unique("saved-query-return");
    let Some(target) = ui
        .data_mut(|data| {
            if open.is_some() {
                data.get_temp::<Option<Id>>(return_id).flatten()
            } else {
                data.remove_temp::<Option<Id>>(return_id).flatten()
            }
        })
        .or_else(|| open.map(|_| crate::ui::query_editor::editor_id()))
    else {
        return;
    };
    let anchor = FormAnchor::new(Id::unique("p4kx-saved-dialog"), target);
    let Some(saved) = open else {
        let _ = dialog::form_at::<bool>(ui, anchor, false, "", &[], |_| false);
        return;
    };
    let texts = model.texts();
    let (title, action) = parts(saved);
    let action = texts.get(action);
    let palette = ink::palette();
    let confirm = if matches!(saved, SavedDialog::Delete { .. }) {
        Choice::destructive(true, &action)
    } else {
        Choice::primary(true, &action, &palette)
    };
    let cancel = texts.get(QueryText::Cancel);
    let choices = [Choice::cancel(false, &cancel), confirm];
    let mut name = match saved {
        SavedDialog::Save { name } | SavedDialog::Rename { name, .. } => name.clone(),
        SavedDialog::Delete { .. } => String::new(),
    };
    let result = dialog::form_at(ui, anchor, true, &texts.get(title), &choices, |ui| {
        content(ui, model, saved, &mut name)
    });
    if let Some(slot) = model
        .query_mut()
        .saved_dialog_mut()
        .and_then(SavedDialog::name_mut)
        && *slot != name
    {
        *slot = name;
    }
    match result {
        Outcome::Chosen(true) => {
            requests.settings_changed |= model.query_mut().submit_saved_dialog();
            if model.query().saved().is_empty() {
                opener(ui, crate::ui::query_editor::editor_id());
            }
        }
        Outcome::Chosen(false) | Outcome::Dismissed => model.query_mut().close_saved_dialog(),
        Outcome::Pending => {}
    }
}

const fn parts(saved: &SavedDialog) -> (QueryText, QueryText) {
    match saved {
        SavedDialog::Save { .. } => (QueryText::SaveTitle, QueryText::SaveAction),
        SavedDialog::Rename { .. } => (QueryText::RenameTitle, QueryText::RenameAction),
        SavedDialog::Delete { .. } => (QueryText::DeleteTitle, QueryText::DeleteAction),
    }
}

fn content(ui: &mut Ui, model: &Model, saved: &SavedDialog, name: &mut String) -> bool {
    let texts = model.texts();
    let original = match saved {
        SavedDialog::Save { .. } => "",
        SavedDialog::Rename { index, .. } | SavedDialog::Delete { index } => {
            let Some(query) = model.query().saved().get(*index) else {
                return false;
            };
            query.name()
        }
    };
    if matches!(saved, SavedDialog::Delete { .. }) {
        ui.label(texts.format(
            QueryText::DeleteQuestion,
            &[("name", original.to_owned().into())],
        ));
        return true;
    }
    let note = model.query().name_note();
    let label = texts.get(QueryText::NameLabel);
    let hint = texts.get(QueryText::NameHint);
    let message = note_text(texts, note);
    let error = message.as_deref().filter(|_| note != NameNote::Replaces);
    let _ = Edit::new(Id::unique("query-name"), &label)
        .hint(&hint)
        .error(error)
        .show_response(ui, name, original);
    if note == NameNote::Replaces
        && let Some(message) = message
    {
        ui.add_space(SPACE_3);
        ui.add(Label::new(
            plain(message, FS_SM, Weight::Regular).color(ink::muted()),
        ));
    }
    matches!(note, NameNote::Free | NameNote::Replaces)
}

fn note_text(texts: &Texts, note: NameNote) -> Option<String> {
    let max = |limit: usize| [("max", u64::try_from(limit).unwrap_or(u64::MAX).into())];
    Some(match note {
        NameNote::Free => return None,
        NameNote::Replaces => texts.get(QueryText::NameReplaces),
        NameNote::Problem(NameProblem::Empty) => texts.get(QueryText::NameEmpty),
        NameNote::Problem(NameProblem::TooLong) => {
            texts.format(QueryText::NameTooLong, &max(SavedQueries::MAX_NAME_LEN))
        }
        NameNote::Problem(NameProblem::Taken) => texts.get(QueryText::NameTaken),
        NameNote::Problem(NameProblem::Control) => texts.get(QueryText::NameControl),
        NameNote::Problem(NameProblem::Full) => {
            let size = u64::try_from(SavedQueries::MAX_TOTAL_LEN).unwrap_or(u64::MAX);
            let [limit] = max(SavedQueries::LIMIT);
            texts.format(
                QueryText::NameFull,
                &[limit, ("size", format::size(size, texts.language()).into())],
            )
        }
        NameNote::Problem(NameProblem::BadText) => texts.get(QueryText::NameBadText),
    })
}
