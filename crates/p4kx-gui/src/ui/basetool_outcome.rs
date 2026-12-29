// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The outcome windows of a reduced Basetool catalog.

use std::sync::Arc;

use egui::{Id, Ui};

use super::record_export_outcome::outcome_window;
use crate::theme::ink;
use crate::widgets::frames::Tone;
use crate::{BasetoolExportSummary, BasetoolText as B, CatalogText, Language, Texts, format};

const OUTCOME: &str = "catalog-outcome";

/// Shows the summary of a written Basetool catalog: what `p4kx catalog basetool --json`
/// reports, and the file; returns whether it was closed.
pub(super) fn finished_window(
    ui: &Ui,
    texts: &Texts,
    (run, summary): (u64, &BasetoolExportSummary),
) -> bool {
    let lines = Lines::get(ui, texts, (run, summary));
    outcome_window(
        ui,
        texts,
        (OUTCOME, B::SummaryTitle.into(), Tone::Normal),
        |ui| {
            for line in &lines.lines {
                ui.colored_label(ink::text(), line);
            }
        },
    )
}

/// Shows the danger window of a Basetool catalog that failed a publication check, with the
/// check's `reason`; returns whether it was closed.
pub(super) fn refused_window(ui: &Ui, texts: &Texts, reason: &str) -> bool {
    let text = texts.format(B::Refused, &[("reason", reason.into())]);
    outcome_window(
        ui,
        texts,
        (OUTCOME, B::RefusedTitle.into(), Tone::Danger),
        |ui| {
            super::warning_notice::failure(ui, "catalog-refused", &text, ink::error());
        },
    )
}

/// The lines of one summary, formatted once per catalog and language.
struct Lines {
    key: (u64, Language),
    lines: [String; 3],
}

impl Lines {
    fn get(ui: &Ui, texts: &Texts, (run, outcome): (u64, &BasetoolExportSummary)) -> Arc<Self> {
        let key = (run, texts.language());
        let id = Id::unique("p4kx-basetool-summary");
        if let Some(cached) = ui.data(|data| data.get_temp::<Arc<Self>>(id))
            && cached.key == key
        {
            return cached;
        }
        let lines = Arc::new(Self::new(key, texts, outcome));
        ui.data_mut(|data| data.insert_temp(id, Arc::clone(&lines)));
        lines
    }

    fn new(key: (u64, Language), texts: &Texts, outcome: &BasetoolExportSummary) -> Self {
        let summary = outcome.summary();
        let language = texts.language();
        Self {
            key,
            lines: [
                texts.format(
                    B::SummaryFormat,
                    &[
                        ("format", summary.format.into()),
                        ("version", summary.format_version.into()),
                    ],
                ),
                texts.format(
                    B::SummarySize,
                    &[
                        (
                            "compressed",
                            format::decimal_size(summary.compressed_bytes, language).into(),
                        ),
                        (
                            "size",
                            format::decimal_size(summary.decoded_bytes, language).into(),
                        ),
                    ],
                ),
                texts.format(
                    CatalogText::SummaryFile,
                    &[("path", outcome.file().display().to_string().into())],
                ),
            ],
        }
    }
}
