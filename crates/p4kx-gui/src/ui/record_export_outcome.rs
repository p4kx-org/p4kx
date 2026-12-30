// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use egui::{Id, ScrollArea, Ui};

use super::extraction::number;
use super::extraction_outcome::{decorate, list_row};
use super::report;
use super::source_origin;
use super::task::Status;
use crate::theme::desktop::{MODAL_WIDE_WIDTH, MODAL_WIDTH, SECTION_LIST_HEIGHT, row_height};
use crate::theme::ink;
use crate::theme::tokens::SPACE_2;
use crate::widgets::button::Kind;
use crate::widgets::frames::{self, Tone};
use crate::widgets::placement;
use crate::widgets::rows::section_header;
use crate::widgets::tooltip;
use crate::{
    ExtractionText, Language, Model, RecordExportProgress, RecordExportStage, RecordExportStatus,
    RecordExportSummary, RecordExportText as T, Text, Texts,
};

#[path = "record_export_origin_lists.rs"]
mod origin_lists;

const REFRESH: Duration = Duration::from_millis(100);
const WINDOW: &str = "record-export-run";
const OUTCOME: &str = "record-export-outcome";

/// Shows the progress of a running Record export, or the summary once it ended.
pub(super) fn show(ui: &Ui, model: &mut Model) {
    let Some(run) = model.record_export() else {
        return;
    };
    let texts = model.texts();
    let mut cancel = false;
    let mut close = false;
    match run.status() {
        RecordExportStatus::Running(progress) => {
            let cancelling = run.is_cancelled();
            let title = texts.get(T::RunningTitle);
            let shown = placement::window(ui.ctx(), &title, Tone::Normal)
                .id(Id::unique(WINDOW))
                .collapsible(false)
                .resizable(false)
                .default_width(MODAL_WIDTH)
                .show(ui.ctx(), |ui| {
                    frames::head(ui, (&title, Tone::Normal), false, None);
                    cancel = running(texts, progress).window(ui, texts, &title, cancelling);
                });
            decorate(ui, shown, Tone::Normal);
            ui.ctx().request_repaint_after(REFRESH);
        }
        RecordExportStatus::Finished(summary) => {
            let laid = Laid::get(ui, texts, (run.id(), summary));
            let title = if summary.was_cancelled() {
                T::SummaryCancelledTitle
            } else {
                T::SummaryTitle
            };
            close = outcome_window(ui, texts, (OUTCOME, title.into(), Tone::Normal), |ui| {
                ui.push_id(run.id(), |ui| finished(ui, texts, &laid, summary));
            });
        }
        RecordExportStatus::Failed(reason) => {
            let path = ("path", run.folder().display().to_string().into());
            let text = match reason {
                Some(reason) => {
                    texts.format(T::Failed, &[path, ("reason", reason.to_owned().into())])
                }
                None => texts.format(T::Stopped, &[path]),
            };
            close = outcome_window(
                ui,
                texts,
                (OUTCOME, T::FailedTitle.into(), Tone::Danger),
                |ui| {
                    super::warning_notice::failure(ui, "record-export-failed", &text, ink::error());
                },
            );
        }
    }
    if cancel {
        model.cancel_record_export();
    }
    if close {
        model.close_record_export();
    }
}

/// Shows the non-modal outcome window `id` titled `title` with `body` and a Close CTA; returns
/// whether it was closed.
pub(super) fn outcome_window(
    ui: &Ui,
    texts: &Texts,
    (id, title, tone): (&'static str, Text, Tone),
    body: impl FnOnce(&mut Ui),
) -> bool {
    let mut close = false;
    let title = texts.get(title);
    let close_dialog = texts.get(Text::CloseDialog);
    let shown = placement::window(ui.ctx(), &title, tone)
        .id(Id::unique(id))
        .collapsible(false)
        .default_width(MODAL_WIDE_WIDTH)
        .show(ui.ctx(), |ui| {
            let closed = frames::head(ui, (&title, tone), false, Some(&close_dialog));
            let room = placement::body_room(ui);
            frames::scrolling_body_in(ui, (id, room), body);
            frames::foot_rule(ui);
            let pressed = frames::foot_action(ui, &texts.get(ExtractionText::Close), Kind::Cta);
            close = pressed || closed;
        });
    decorate(ui, shown, tone);
    close
}

fn running(texts: &Texts, progress: RecordExportProgress) -> Status {
    match progress.stage {
        RecordExportStage::Reading => Status::waiting(texts.get(T::Reading)),
        RecordExportStage::Selecting => Status::waiting(texts.get(T::Selecting)),
        RecordExportStage::Writing => Status::records(
            texts,
            T::Progress,
            progress.done,
            progress.total,
            T::RunningTitle,
        ),
    }
}

/// The texts of one summary, formatted once per export and language.
struct Laid {
    key: (u64, Language),
    notes: Vec<Note>,
    layout: ink::LayoutKey,
}

impl Laid {
    fn get(ui: &Ui, texts: &Texts, (run, summary): (u64, &RecordExportSummary)) -> Arc<Self> {
        let key = (run, texts.language());
        let id = Id::unique("p4kx-record-export-summary");
        if let Some(cached) = ui.data(|data| data.get_temp::<Arc<Self>>(id))
            && cached.key == key
            && cached.layout == ink::layout_key(ui)
        {
            return cached;
        }
        let laid = Arc::new(Self {
            key,
            notes: notes(texts, summary),
            layout: ink::layout_key(ui),
        });
        ui.data_mut(|data| data.insert_temp(id, Arc::clone(&laid)));
        laid
    }
}

enum Note {
    Counts(String),
    Message(String, egui::Color32),
}

fn notes(texts: &Texts, summary: &RecordExportSummary) -> Vec<Note> {
    let mut notes = Vec::new();
    if summary.was_cancelled() {
        notes.push(Note::Message(
            texts.get(T::SummaryCancelled),
            ink::warning(),
        ));
    } else if summary.selected() == 0 {
        notes.push(Note::Message(texts.get(T::SummaryNoMatch), ink::muted()));
    }
    let counts = [
        ("written", number(texts, summary.written())),
        ("skipped", number(texts, summary.skipped().len())),
        ("failed", number(texts, summary.failures().len())),
        ("cancelled", number(texts, summary.cancelled())),
    ];
    notes.push(Note::Counts(texts.format(T::SummaryCounts, &counts)));
    let errors = [
        ("erroneous", number(texts, summary.records_with_errors())),
        ("errors", number(texts, summary.error_values())),
    ];
    notes.push(Note::Message(
        texts.format(T::SummaryErrors, &errors),
        ink::text(),
    ));
    let Some(target) = summary
        .file()
        .or_else(|| summary.target().map(Path::to_path_buf))
        .map(|target| target.display().to_string())
    else {
        return notes;
    };
    if let Some(reason) = summary.error() {
        let args = [
            ("path", target.clone().into()),
            ("reason", reason.to_owned().into()),
        ];
        notes.push(Note::Message(
            texts.format(T::SummaryFileFailed, &args),
            ink::error(),
        ));
    }
    notes.push(Note::Message(
        texts.format(T::SummaryTarget, &[("path", target.into())]),
        ink::text(),
    ));
    notes
}

fn finished(ui: &mut Ui, texts: &Texts, laid: &Laid, summary: &RecordExportSummary) {
    for note in &laid.notes {
        match note {
            Note::Counts(note) => {
                let response = ui.colored_label(ink::text(), note);
                if summary.written() != 0 {
                    let proof = summary.provenance().and_then(Result::ok);
                    tooltip::hover(response, |ui| {
                        source_origin::row(ui, texts, T::SummaryWritten, proof.map(|p| &p.written));
                    });
                }
            }
            Note::Message(note, colour) => {
                ui.colored_label(*colour, note);
            }
        }
    }
    report::records(
        ui,
        texts,
        (T::SummaryFailed, T::SummaryFailure),
        summary.failures(),
        summary.renamed(),
    );
    report::plain(ui, texts, T::SummarySkipped, summary.skipped(), false);
    origin_lists::show(ui, texts, summary);
}

/// Renders only the visible rows with the existing list widgets and desktop metrics.
pub(super) fn list_rows(
    ui: &mut Ui,
    (heading, salt): (&str, &str),
    count: usize,
    open: bool,
    mut row: impl FnMut(&mut Ui, usize),
) {
    if count == 0 {
        return;
    }
    ui.add_space(SPACE_2);
    let id = ui.scope_id().with(salt);
    if !section_header(ui, id, heading, open) {
        return;
    }
    ScrollArea::vertical()
        .id_salt(salt)
        .max_height(SECTION_LIST_HEIGHT)
        .show_rows(ui, row_height(), count, |ui, rows| {
            for index in rows {
                row(ui, index);
            }
        });
}
