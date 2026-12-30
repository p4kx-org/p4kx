// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::time::Duration;

use egui::{Id, Ui};
use flieder_egui::i18n::FluentValue;
use p4kx_assembly::audio::ExportReport;

use super::extraction::number;
use super::extraction_outcome::decorate;
use super::record_export_outcome::outcome_window;
use super::report;
use super::task::Status;
use crate::theme::desktop::MODAL_WIDTH;
use crate::theme::ink;
use crate::widgets::frames::{self, Tone};
use crate::widgets::placement;
use crate::{Model, SoundsExport, SoundsExportStatus, SoundsText as T, Text, Texts};

const REFRESH: Duration = Duration::from_millis(100);

/// Shows the progress of a running sound export, or its summary once it ended.
#[expect(clippy::too_many_lines, reason = "one arm per state of the export")]
pub(super) fn show(ui: &Ui, model: &mut Model) {
    let Some(export) = model.sounds().export() else {
        return;
    };
    let texts = model.texts();
    let mut cancel = false;
    let mut close = false;
    match export.status() {
        SoundsExportStatus::Running {
            done,
            total,
            cancelling,
        } => {
            let title = texts.get(T::ExportRunning);
            let shown = placement::window(ui.ctx(), &title, Tone::Normal)
                .id(Id::unique("sounds-export-run"))
                .collapsible(false)
                .resizable(false)
                .default_width(MODAL_WIDTH)
                .show(ui.ctx(), |ui| {
                    frames::head(ui, (&title, Tone::Normal), false, None);
                    cancel = running(texts, (done, total)).window(ui, texts, &title, cancelling);
                });
            decorate(ui, shown, Tone::Normal);
            ui.ctx().request_repaint_after(REFRESH);
        }
        SoundsExportStatus::Finished {
            report,
            undefined,
            cancelled,
        } => {
            let title = if cancelled {
                T::SummaryCancelledTitle
            } else {
                T::SummaryTitle
            };
            close = outcome_window(
                ui,
                texts,
                ("sounds-export-outcome", Text::Sounds(title), Tone::Normal),
                |ui| finished(ui, texts, export, (report, undefined, cancelled)),
            );
        }
        SoundsExportStatus::Failed(reason) => {
            let path = ("path", export.folder().display().to_string().into());
            let text = match reason {
                Some(reason) => texts.format(
                    T::ExportFailed,
                    &[path, ("reason", reason.to_owned().into())],
                ),
                None => texts.format(T::ExportStopped, &[path]),
            };
            close = outcome_window(
                ui,
                texts,
                ("sounds-export-outcome", T::FailedTitle.into(), Tone::Danger),
                |ui| {
                    super::warning_notice::failure(ui, "sound-export-failed", &text, ink::error());
                },
            );
        }
    }
    if cancel {
        model.sounds().cancel_export();
    }
    if close {
        model.sounds_mut().close_export();
    }
}

fn running(texts: &Texts, (done, total): (usize, usize)) -> Status {
    Status::records(texts, T::ExportProgress, done, total, T::ExportPlanning)
}

#[expect(clippy::too_many_lines, reason = "one list per kind of outcome")]
fn finished(
    ui: &mut Ui,
    texts: &Texts,
    export: &SoundsExport,
    (report, undefined, cancelled): (&ExportReport, &[String], bool),
) {
    if cancelled {
        ui.colored_label(ink::warning(), texts.get(T::SummaryCancelled));
    }
    ui.label(texts.format(
        T::SummaryCounts,
        &[
            ("written", number(texts, report.written_count())),
            ("skipped", number(texts, report.kept_count())),
            (
                "failed",
                number(texts, report.failures.len() + undefined.len()),
            ),
        ],
    ));
    ui.label(texts.format(
        T::SummaryTarget,
        &[("path", export.folder().display().to_string().into())],
    ));
    let reason = texts.get(T::Undefined);
    let mut failures: Vec<String> = report
        .failures
        .iter()
        .map(|failure| {
            let mut args = vec![
                ("name", failure.trigger.clone().into()),
                ("reason", failure.reason.clone().into()),
            ];
            let text = failure.wem_id.map_or(T::SummaryFailurePlain, |id| {
                args.push(("id", id.to_string().into()));
                T::SummaryFailure
            });
            texts.format(text, &args)
        })
        .collect();
    failures.extend(undefined.iter().map(|name| {
        texts.format(
            T::SummaryFailurePlain,
            &[
                ("name", name.clone().into()),
                ("reason", reason.clone().into()),
            ],
        )
    }));
    let file_note = |path: &Path, reason: &str| {
        let name = path.file_name()?.to_string_lossy().into_owned();
        Some(texts.format(
            T::SummaryFile,
            &[("name", name.into()), ("reason", reason.to_owned().into())],
        ))
    };
    let unconverted: Vec<_> = report
        .sounds
        .iter()
        .filter_map(|sound| file_note(&sound.path, sound.unconverted.as_deref()?))
        .collect();
    let receipt_failures: Vec<_> = report
        .sounds
        .iter()
        .filter_map(|sound| file_note(&sound.path, sound.origin_receipt_failure.as_deref()?))
        .collect();
    let heading = |text: T, len: usize| {
        texts.format(
            text,
            &[
                (
                    "count",
                    FluentValue::from(u64::try_from(len).unwrap_or(u64::MAX)),
                ),
                ("number", number(texts, len)),
            ],
        )
    };
    report::formatted(
        ui,
        texts,
        (&heading(T::SummaryFailed, failures.len()), "sounds-failed"),
        &failures,
        true,
    );
    report::formatted(
        ui,
        texts,
        (
            &heading(T::SummaryReceiptFailed, receipt_failures.len()),
            "sounds-receipts-failed",
        ),
        &receipt_failures,
        true,
    );
    report::formatted(
        ui,
        texts,
        (
            &heading(T::SummaryUnconverted, unconverted.len()),
            "sounds-unconverted",
        ),
        &unconverted,
        false,
    );
}
