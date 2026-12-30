// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::Duration;

use egui::{Id, Ui};
use p4kx_extraction::Progress;

use super::extraction::number;
use super::extraction_outcome::{decorate, lists, outcome_window};
use super::task::Status;
use crate::theme::desktop::MODAL_WIDTH;
use crate::theme::ink;
use crate::widgets::frames::{self, Tone};
use crate::widgets::placement;
use crate::{
    ExtractionStatus, ExtractionSummary, ExtractionText, FolderConversionText as T, Model, Texts,
};

const REFRESH: Duration = Duration::from_millis(100);
const WINDOW: &str = "folder-conversion-run";

/// Shows the progress of the conversion of a folder, or its outcome once it ended.
pub(super) fn show(ui: &Ui, model: &mut Model) {
    let Some(run) = model.extraction() else {
        return;
    };
    let texts = model.texts();
    let input = run.folder().display().to_string();
    let mut cancel = false;
    let mut open = true;
    match run.status() {
        ExtractionStatus::Running(progress) => {
            cancel = running_window(ui, texts, progress, run.is_cancelled());
        }
        ExtractionStatus::Finished(summary) => {
            let title = if summary.cancelled().is_empty() {
                T::SummaryTitle
            } else {
                T::SummaryCancelledTitle
            };
            outcome_window(ui, texts, (title, Tone::Normal), &mut open, |ui| {
                ui.push_id(run.id(), |ui| finished(ui, texts, summary, &input));
            });
        }
        ExtractionStatus::Failed(reason) => {
            let text = match reason {
                Some(reason) => texts.format(
                    T::Failed,
                    &[("path", input.into()), ("reason", reason.to_owned().into())],
                ),
                None => texts.format(T::Stopped, &[("path", input.into())]),
            };
            outcome_window(ui, texts, (T::FailedTitle, Tone::Danger), &mut open, |ui| {
                super::warning_notice::failure(ui, "conversion-failed", &text, ink::error());
            });
        }
    }
    if cancel {
        model.cancel_extraction();
    }
    if !open {
        model.close_extraction();
    }
}

fn running_window(ui: &Ui, texts: &Texts, progress: Progress, cancelling: bool) -> bool {
    let mut cancel = false;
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
    cancel
}

fn running(texts: &Texts, progress: Progress) -> Status {
    if progress.entries_total == 0 {
        return Status::waiting(texts.get(T::Scanning));
    }
    Status::entries(
        texts,
        T::Progress,
        (progress.entries_done, progress.entries_total),
        flieder_egui::progress::Count::new(progress.bytes_done, progress.bytes_total),
        T::Scanning,
    )
}

fn finished(ui: &mut Ui, texts: &Texts, summary: &ExtractionSummary, input: &str) {
    let counts = [
        ("extracted", number(texts, summary.extracted())),
        (
            "converted",
            number(texts, summary.converted().unwrap_or_default()),
        ),
        ("skipped", number(texts, summary.skipped().len())),
        ("failed", number(texts, summary.failures().len())),
        ("cancelled", number(texts, summary.cancelled().len())),
        ("left", number(texts, summary.not_converted())),
    ];
    ui.label(texts.format(T::SummaryCounts, &counts));
    super::extraction_record_lists::counts(ui, texts, summary);
    ui.label(texts.format(T::SummaryInput, &[("path", input.to_owned().into())]));
    let target = summary.target().display().to_string();
    ui.label(texts.format(ExtractionText::SummaryTarget, &[("path", target.into())]));
    lists(ui, texts, summary);
}
