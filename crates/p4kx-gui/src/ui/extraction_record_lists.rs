// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;

use super::extraction::number;
use super::report;
use super::source_origin;
use crate::theme::ink;
use crate::widgets::tooltip;
use crate::{ExtractionSummary, ExtractionText as T, RecordExportText, Texts};

/// Shows converted Record outcomes and the origin of the written count.
pub(super) fn counts(ui: &mut Ui, texts: &Texts, summary: &ExtractionSummary) {
    let Some(records) = summary.records() else {
        return;
    };
    let counts = [
        ("written", number(texts, records.written)),
        ("skipped", number(texts, records.skipped)),
        ("failed", number(texts, records.failed)),
        ("cancelled", number(texts, records.cancelled)),
        ("errors", number(texts, records.error_values)),
        ("erroneous", number(texts, records.records_with_errors)),
    ];
    let response = ui.label(texts.format(T::SummaryRecords, &counts));
    match summary.record_written_origin() {
        Some(Ok(proof)) => {
            tooltip::hover(response, |ui| {
                source_origin::row(
                    ui,
                    texts,
                    RecordExportText::SummaryWritten,
                    Some(&proof.written),
                );
            });
        }
        Some(Err(error)) => {
            let text = texts.format(
                T::SummaryRecordCountOriginFailed,
                &[("reason", error.to_string().into())],
            );
            ui.colored_label(ink::warning(), text);
        }
        None => {}
    }
}

/// Shows Record payload failures, renames and companion publication failures.
pub(super) fn show(ui: &mut Ui, texts: &Texts, summary: &ExtractionSummary) {
    report::records(
        ui,
        texts,
        (T::SummaryRecordsFailed, T::SummaryRecordFailure),
        summary.record_failures(),
        summary.records_renamed(),
    );
    report::plain(
        ui,
        texts,
        RecordExportText::SummaryOriginFailures,
        summary.record_origin_failures(),
        true,
    );
}
