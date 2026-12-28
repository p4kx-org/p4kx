// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use egui::{Id, Ui};
use p4kx_export::{
    CatalogPublicationMode, CatalogSummary, DECOMPRESSED_LIMIT, ExportHealth, SizeWarning,
    UPLOAD_LIMIT,
};

use super::basetool_outcome;
use super::catalog_health;
use super::catalog_lines::{Notice, failure_line, kinds, languages, notices, playability, sizes};
use super::catalog_progress::running_window;
use super::catalog_wording::Wording;
use super::extraction::{group_label, number};
use super::extraction_outcome::list_row;
use super::record_export_outcome::{list_rows, outcome_window};
use crate::theme::desktop::MODAL_GROUP_GAP;
use crate::theme::ink;
use crate::theme::tokens::SPACE_3;
use crate::widgets::frames::{self, Tone};
use crate::{
    BasetoolText, CatalogExport, CatalogExportStatus, CatalogExportSummary, CatalogText as T,
    Language, Model, Text, Texts, format,
};

const OUTCOME: &str = "catalog-outcome";

/// Shows the progress of a running catalog, or its outcome once it ended.
pub(super) fn show(ui: &Ui, model: &mut Model) {
    let Some(run) = model.catalog() else {
        return;
    };
    let texts = model.texts();
    let wording = Wording::of(run.profile());
    let path = || ("path", run.shown_file().into());
    let failure = |text: Text| failure_window(ui, texts, wording, &texts.format(text, &[path()]));
    let mut cancel = false;
    let mut close = false;
    match run.status() {
        CatalogExportStatus::Running(progress) => {
            cancel = running_window(ui, texts, run, progress);
        }
        CatalogExportStatus::Finished(summary) => {
            close = finished_window(ui, texts, run, summary);
        }
        CatalogExportStatus::BasetoolFinished(summary) => {
            close = basetool_outcome::finished_window(ui, texts, (run.id(), summary));
        }
        CatalogExportStatus::Cancelled => {
            close = outcome_window(
                ui,
                texts,
                (OUTCOME, wording.cancelled_title, Tone::Normal),
                |ui| {
                    ui.colored_label(ink::warning(), texts.get(wording.cancelled));
                },
            );
        }
        CatalogExportStatus::IsArchive => close = failure(wording.is_archive),
        CatalogExportStatus::GzipNotSupported => close = failure(T::GzipNotSupported.into()),
        CatalogExportStatus::NotJsonZst => close = failure(BasetoolText::NotJsonZst.into()),
        CatalogExportStatus::Incomplete(health) => {
            close = incomplete_window(ui, texts, health);
        }
        CatalogExportStatus::Refused(reason) => {
            close = basetool_outcome::refused_window(ui, texts, reason);
        }
        CatalogExportStatus::Failed(Some(reason)) => {
            let text = texts.format(wording.failed, &[path(), ("reason", reason.into())]);
            close = failure_window(ui, texts, wording, &text);
        }
        CatalogExportStatus::Failed(None) => close = failure(wording.stopped),
    }
    if cancel {
        model.cancel_catalog();
    }
    if close {
        model.close_catalog();
    }
}

fn finished_window(
    ui: &Ui,
    texts: &Texts,
    run: &CatalogExport,
    summary: &CatalogExportSummary,
) -> bool {
    let diagnostic = run.publication_mode() == CatalogPublicationMode::DiagnosticPartial;
    let title = if diagnostic {
        T::DiagnosticSummaryTitle
    } else {
        T::SummaryTitle
    };
    let laid = Laid::get(ui, texts, (run.id(), summary));
    outcome_window(ui, texts, (OUTCOME, title.into(), Tone::Normal), |ui| {
        if diagnostic {
            ui.colored_label(ink::warning(), texts.get(T::DiagnosticNotice));
            ui.add_space(SPACE_3);
        }
        if summary.summary().export_health().is_complete() {
            ui.label(texts.get(T::HealthComplete));
        } else {
            ui.colored_label(ink::warning(), texts.get(T::HealthIncomplete));
        }
        ui.add_space(SPACE_3);
        catalog_health::show_entry_diagnostics(ui, texts, summary.summary().export_health());
        finished(ui, &laid, texts, summary.summary());
    })
}

fn incomplete_window(ui: &Ui, texts: &Texts, health: &ExportHealth) -> bool {
    outcome_window(
        ui,
        texts,
        (OUTCOME, T::FailedTitle.into(), Tone::Danger),
        |ui| {
            super::warning_notice::failure(
                ui,
                "catalog-incomplete",
                &texts.get(T::Incomplete),
                ink::error(),
            );
            catalog_health::show_entry_diagnostics(ui, texts, health);
        },
    )
}

/// Shows the danger window of a catalog that wrote nothing, saying why; returns whether it was
/// closed.
fn failure_window(ui: &Ui, texts: &Texts, wording: Wording, text: &str) -> bool {
    outcome_window(
        ui,
        texts,
        (OUTCOME, wording.failed_title, Tone::Danger),
        |ui| {
            super::warning_notice::failure(ui, "catalog-failed", text, ink::error());
        },
    )
}

/// Returns the texts of the near and over warning of the upload size; a plain JSON catalog also
/// advises `.json.zst`.
const fn size_texts(compressed: bool) -> [T; 2] {
    if compressed {
        [T::NearLimit, T::OverLimit]
    } else {
        [T::NearLimitPlain, T::OverLimitPlain]
    }
}

/// Returns the sentence of every size warning of `summary`, with the level it has.
fn size_warnings(
    texts: &Texts,
    summary: &CatalogSummary,
    limit: &str,
) -> Vec<(String, SizeWarning)> {
    let decompressed = format::decimal_size(DECOMPRESSED_LIMIT, texts.language());
    [
        (
            summary.size_warning(),
            size_texts(summary.compressed_size().is_some()),
            limit,
        ),
        (
            summary.decompressed_warning(),
            [T::DecompressedNearLimit, T::DecompressedOverLimit],
            decompressed.as_str(),
        ),
    ]
    .into_iter()
    .filter_map(|(warning, [near, over], shown)| {
        let warning = warning?;
        let text = match warning {
            SizeWarning::NearLimit => near,
            SizeWarning::OverLimit => over,
        };
        Some((texts.format(text, &[("limit", shown.into())]), warning))
    })
    .collect()
}

/// The texts of one summary, formatted once per catalog and language.
struct Laid {
    key: (u64, Language),
    kinds_heading: String,
    playability_heading: String,
    texts_heading: String,
    warnings: Vec<(String, SizeWarning)>,
    notices: Vec<Notice>,
    kinds: Vec<String>,
    skipped: String,
    playability: Vec<String>,
    failed_heading: String,
    texts: Vec<String>,
    missing: String,
    size: String,
    file: String,
}

impl Laid {
    fn get(ui: &Ui, texts: &Texts, (run, summary): (u64, &CatalogExportSummary)) -> Arc<Self> {
        let key = (run, texts.language());
        let id = Id::unique("p4kx-catalog-summary");
        if let Some(cached) = ui.data(|data| data.get_temp::<Arc<Self>>(id))
            && cached.key == key
        {
            return cached;
        }
        let laid = Arc::new(Self::new(key, texts, summary));
        ui.data_mut(|data| data.insert_temp(id, Arc::clone(&laid)));
        laid
    }

    fn new(key: (u64, Language), texts: &Texts, outcome: &CatalogExportSummary) -> Self {
        let summary = outcome.summary();
        let limit = format::decimal_size(UPLOAD_LIMIT, texts.language());
        let warnings = size_warnings(texts, summary, &limit);
        Self {
            key,
            kinds_heading: texts.get(T::KindsHeading),
            playability_heading: texts.get(T::PlayabilityHeading),
            texts_heading: texts.get(T::TextsHeading),
            warnings,
            notices: notices(texts, summary),
            kinds: kinds(texts, summary),
            skipped: texts.format(
                T::SummarySkipped,
                &[("number", number(texts, summary.skipped()))],
            ),
            failed_heading: texts.format(
                T::SummaryFailed,
                &[("number", number(texts, summary.failures().len()))],
            ),
            playability: playability(texts, summary),
            texts: languages(texts, summary),
            missing: texts.format(
                T::SummaryMissing,
                &[("number", number(texts, summary.unresolved()))],
            ),
            size: sizes(texts, summary, limit),
            file: texts.format(
                T::SummaryFile,
                &[("path", outcome.file().display().to_string().into())],
            ),
        }
    }
}

fn finished(ui: &mut Ui, laid: &Laid, texts: &Texts, summary: &CatalogSummary) {
    for (warning, level) in &laid.warnings {
        let body = |ui: &mut Ui| {
            ui.colored_label(ink::text(), warning);
        };
        match level {
            SizeWarning::NearLimit => frames::warning_alert(ui, body),
            SizeWarning::OverLimit => frames::danger_alert(ui, body),
        }
        ui.add_space(MODAL_GROUP_GAP);
    }
    for notice in &laid.notices {
        frames::warning_alert(ui, |ui| {
            ui.colored_label(ink::text(), &notice.text);
            for detail in &notice.details {
                ui.colored_label(ink::muted(), detail);
            }
        });
        ui.add_space(MODAL_GROUP_GAP);
    }
    group_label(ui, &laid.kinds_heading);
    lines(ui, &laid.kinds);
    note(ui, &laid.skipped);
    ui.add_space(MODAL_GROUP_GAP);
    group_label(ui, &laid.playability_heading);
    lines(ui, &laid.playability);
    let failures = summary.failures();
    list_rows(
        ui,
        (&laid.failed_heading, "catalog-failed"),
        failures.len(),
        true,
        |ui, index| {
            if let Some(failure) = failures.get(index) {
                let (line, reason) = failure_line(texts, failure);
                list_row(ui, &line, Some(reason));
            }
        },
    );
    ui.add_space(MODAL_GROUP_GAP);
    group_label(ui, &laid.texts_heading);
    lines(ui, &laid.texts);
    note(ui, &laid.missing);
    ui.add_space(MODAL_GROUP_GAP);
    note(ui, &laid.size);
    note(ui, &laid.file);
}

fn lines(ui: &mut Ui, lines: &[String]) {
    for line in lines {
        note(ui, line);
    }
}

fn note(ui: &mut Ui, text: &str) {
    ui.colored_label(ink::text(), text);
}
