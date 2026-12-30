// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;

use super::{list_row, list_rows, number, report};
use crate::{ExtractionText, RecordExportSummary, RecordExportText, Texts};

pub(super) fn show(ui: &mut Ui, texts: &Texts, summary: &RecordExportSummary) {
    let receipts = summary.origin_receipts();
    if !receipts.is_empty() {
        let label = texts.format(
            ExtractionText::SummaryFileOriginReceipts,
            &[("number", number(texts, receipts.len()))],
        );
        list_rows(
            ui,
            (&label, "record origin receipts"),
            receipts.len(),
            false,
            |ui, index| {
                if let Some(path) = receipts.get(index) {
                    let relative = summary
                        .target()
                        .and_then(|target| path.strip_prefix(target).ok())
                        .unwrap_or(path);
                    list_row(ui, &relative.to_string_lossy(), None);
                }
            },
        );
    }
    report::plain(
        ui,
        texts,
        RecordExportText::SummaryOriginFailures,
        summary.origin_failures(),
        true,
    );
}
