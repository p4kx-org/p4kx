// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Id, Label, Layout, Ui};

use crate::theme::desktop::MODAL_GROUP_GAP;
use crate::theme::ink;
use crate::theme::tokens::{FS_SM, SPACE_3, Weight};
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::frames::{self, Tone};
use crate::widgets::text::plain;
use crate::widgets::{field, toggle};
use crate::{ArchiveKeyText, KeyProblem, KeyReason, Model, Text, Texts};
use flieder_egui::inputs::{Edit, EditEvent, EditResponse};

/// The most characters the key field takes: a key of 32 digits with room for what a paste brings
/// along.
const MAX_CHARACTERS: usize = 64;

/// What the user did in the dialog.
#[derive(Debug, Default, Clone, Copy)]
struct Done {
    submit: bool,
    cancel: bool,
    remove: bool,
}

/// Shows the Archive key dialog while it is open: the key field, a note about the key in use and
/// the stored key, and the actions.
pub(super) fn show(ui: &Ui, model: &mut Model) {
    let shown_id = Id::unique("p4kx-archive-key-dialog-shown");
    let Some(dialog) = model.key_dialog() else {
        ui.data_mut(|data| data.remove::<bool>(shown_id));
        return;
    };
    let first = !ui.data_mut(|data| data.get_temp::<bool>(shown_id).unwrap_or(false));
    ui.data_mut(|data| data.insert_temp(shown_id, true));
    let texts = model.texts();
    let title = texts.get(ArchiveKeyText::Title);
    let close_dialog = texts.get(Text::CloseDialog);
    let stored = model.stored_key_masked().map(str::to_owned);
    let mut text = dialog.text().to_owned();
    let mut revealed = dialog.revealed();
    let ready = !text.trim().is_empty() && !dialog.pending();
    let notices = Notices {
        variable_invalid: model.key_variable_invalid(),
        store_problem: model.key_store_problem(),
    };
    let shown =
        frames::modal(frames::modal_id("archive-key-dialog"), Tone::Normal).show(ui.ctx(), |ui| {
            crate::widgets::placement::set_body_width(ui, frames::MODAL_BODY_WIDTH);
            let closed = frames::head(ui, (&title, Tone::Normal), true, Some(&close_dialog));
            let (input, removed) = frames::scrolling_body(ui, "archive-key-body", |ui| {
                body(
                    ui,
                    texts,
                    dialog,
                    (&mut text, &mut revealed),
                    (stored.as_deref(), first),
                    notices,
                )
            });
            let mut done = foot(ui, texts, ready);
            done.submit |= input.submitted && ready;
            done.cancel |= closed || input.event == Some(EditEvent::Revert);
            done.remove |= removed;
            done
        });
    frames::modal_decoration(
        ui.ctx(),
        shown.response.layer_id,
        shown.response.rect,
        Tone::Normal,
    );
    let mut done = shown.inner;
    done.cancel |= shown.should_close();
    apply(ui, model, text, revealed, done);
}

fn apply(ui: &Ui, model: &mut Model, text: String, revealed: bool, done: Done) {
    let rejected = field::exceeds_limit(&text, MAX_CHARACTERS);
    if let Some(open) = model.key_dialog_mut() {
        if rejected {
            ui.ctx().request_repaint();
        } else {
            open.set_text(text);
        }
        open.set_revealed(revealed);
    }
    if done.remove {
        model.remove_stored_key();
    } else if done.submit && !rejected {
        let ctx = ui.ctx().clone();
        model.submit_key_dialog(move || ctx.request_repaint());
    } else if done.cancel {
        model.close_key_dialog();
    }
}

/// Shows why the dialog is open, the key field, the note about the key typed and the stored key;
/// returns whether Enter was pressed in the field and whether removing the stored key was asked.
fn body(
    ui: &mut Ui,
    texts: &Texts,
    dialog: &crate::KeyDialog,
    (text, revealed): (&mut String, &mut bool),
    (stored, first): (Option<&str>, bool),
    notices: Notices<'_>,
) -> (EditResponse, bool) {
    let reason = match dialog.reason() {
        KeyReason::Menu => ArchiveKeyText::Intro,
        KeyReason::Needed => ArchiveKeyText::Needed,
        KeyReason::Rejected => ArchiveKeyText::Rejected,
    };
    ui.add(Label::new(plain(texts.get(reason), FS_SM, Weight::Regular)));
    ui.add_space(MODAL_GROUP_GAP - SPACE_3);
    let invalid = matches!(
        dialog.problem(),
        Some(KeyProblem::Length(_) | KeyProblem::Character(_) | KeyProblem::Wrong)
    );
    let issue = dialog.problem().map(|problem| problem_text(texts, problem));
    let correction = issue.as_deref().filter(|_| invalid);
    let entered = key_field(ui, texts, text, (!*revealed, correction), first);
    if let Some(message) = issue.filter(|_| !invalid) {
        field::error_note(ui, &message);
    }
    ui.add_space(SPACE_3);
    toggle::checkbox(ui, revealed, &texts.get(ArchiveKeyText::Show));
    if dialog.pending() {
        ui.add_space(SPACE_3);
        ui.add(Label::new(
            plain(texts.get(ArchiveKeyText::Checking), FS_SM, Weight::Regular).color(ink::muted()),
        ));
    }
    notes(ui, texts, notices);
    ui.add_space(MODAL_GROUP_GAP - SPACE_3);
    let removed = stored_row(ui, texts, stored);
    (entered, removed)
}

/// What the window found wrong with the key it started with.
#[derive(Debug, Default, Clone, Copy)]
struct Notices<'a> {
    variable_invalid: bool,
    store_problem: Option<&'a str>,
}

/// Says in `color-warning` which source of the key was ignored, so that a malformed variable or
/// stored key does not go unnoticed.
fn notes(ui: &mut Ui, texts: &Texts, notices: Notices<'_>) {
    if notices.variable_invalid {
        ui.add_space(SPACE_3);
        ui.add(Label::new(
            plain(
                texts.get(ArchiveKeyText::NoteVariable),
                FS_SM,
                Weight::Regular,
            )
            .color(ink::warning()),
        ));
    }
    if let Some(reason) = notices.store_problem {
        ui.add_space(SPACE_3);
        let note = texts.format(
            ArchiveKeyText::NoteStore,
            &[("reason", reason.to_owned().into())],
        );
        ui.add(Label::new(
            plain(note, FS_SM, Weight::Regular).color(ink::warning()),
        ));
    }
}

fn key_field(
    ui: &mut Ui,
    texts: &Texts,
    text: &mut String,
    (hidden, correction): (bool, Option<&str>),
    first: bool,
) -> EditResponse {
    let id = Id::unique("archive-key-entry");
    let label = texts.get(ArchiveKeyText::Label);
    let hint = texts.get(ArchiveKeyText::Hint);
    let editor = Edit::new(id, &label).hint(&hint).error(correction);
    if first {
        ui.memory_mut(|memory| memory.request_focus(field::editor_id(id)));
    }
    if hidden {
        editor.masked(ui, text)
    } else {
        editor.show_response(ui, text, "")
    }
}

/// Shows whether a key is stored, with the action that removes it; returns whether that was
/// asked.
fn stored_row(ui: &mut Ui, texts: &Texts, stored: Option<&str>) -> bool {
    let Some(masked) = stored else {
        ui.add(Label::new(
            plain(texts.get(ArchiveKeyText::NotStored), FS_SM, Weight::Regular).color(ink::muted()),
        ));
        return false;
    };
    let note = texts.format(
        ArchiveKeyText::Stored,
        &[("masked", masked.to_owned().into())],
    );
    ui.add(Label::new(
        plain(note, FS_SM, Weight::Regular).color(ink::muted()),
    ));
    ui.add_space(SPACE_3);
    let remove = texts.get(ArchiveKeyText::Remove);
    button::button(ui, Kind::QuietDanger, Size::Compact, &remove, true).clicked()
}

fn problem_text(texts: &Texts, problem: &KeyProblem) -> String {
    let number = |value: usize| u64::try_from(value).unwrap_or(u64::MAX);
    match problem {
        KeyProblem::Length(digits) => texts.format(
            ArchiveKeyText::ErrorLength,
            &[("digits", number(*digits).into())],
        ),
        KeyProblem::Character(position) => texts.format(
            ArchiveKeyText::ErrorCharacter,
            &[("position", number(*position).into())],
        ),
        KeyProblem::Wrong => texts.get(ArchiveKeyText::ErrorWrong),
        KeyProblem::Check(reason) => texts.format(
            ArchiveKeyText::ErrorCheck,
            &[("reason", reason.clone().into())],
        ),
        KeyProblem::Store(reason) => texts.format(
            ArchiveKeyText::ErrorStore,
            &[("reason", reason.clone().into())],
        ),
        KeyProblem::Remove(reason) => texts.format(
            ArchiveKeyText::ErrorRemove,
            &[("reason", reason.clone().into())],
        ),
    }
}

/// Shows the foot: the ghost Cancel and, right of it, Save as the CTA.
fn foot(ui: &mut Ui, texts: &Texts, ready: bool) -> Done {
    ui.add_space(MODAL_GROUP_GAP - SPACE_3);
    frames::foot_rule(ui);
    let mut done = Done::default();
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let save = texts.get(ArchiveKeyText::Save);
        done.submit = button::button(ui, Kind::Cta, Size::Normal, &save, ready).clicked();
        let cancel = texts.get(ArchiveKeyText::Cancel);
        done.cancel = button::button(ui, Kind::Ghost, Size::Normal, &cancel, true).clicked();
    });
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;
    use egui::Key;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn masked_field_keeps_its_value_private_and_submits_once() {
        let texts = Texts::new(Language::BritishEnglish);
        let label = texts.get(ArchiveKeyText::Label);
        let sample = "synthetic-input";
        let mut host = Harness::builder().build_ui_state(
            |ui, state: &mut (String, usize, usize)| {
                let result = key_field(ui, &texts, &mut state.0, (true, None), false);
                state.1 += usize::from(result.submitted);
                state.2 += usize::from(result.event == Some(EditEvent::Revert));
            },
            (sample.to_owned(), 0, 0),
        );
        host.get_by_label(&label).focus();
        host.run();
        assert!(
            !host
                .get_by_label(&label)
                .value()
                .unwrap_or_default()
                .contains(sample)
        );
        host.key_press(Key::Enter);
        host.run();
        host.key_press(Key::Escape);
        host.run();
        assert_eq!((host.state().1, host.state().2), (1, 1));
    }
}
