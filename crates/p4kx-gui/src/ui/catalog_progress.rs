// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The progress window of a running catalog.

use std::time::Duration;

use egui::{Id, Ui};
use flieder_egui::i18n::FluentValue;

use super::catalog_wording::Wording;
use super::extraction::number;
use super::extraction_outcome::{decorate, ratio};
use crate::theme::desktop::{MODAL_WIDTH, SPINNER_INLINE};
use crate::theme::tokens::SPACE_3;
use crate::widgets::button::Kind;
use crate::widgets::frames::{self, Tone};
use crate::widgets::indicator;
use crate::widgets::placement;
use crate::{
    CatalogExport, CatalogExportProgress, CatalogExportStage, CatalogText as T, ExtractionText,
    Texts,
};

const REFRESH: Duration = Duration::from_millis(100);
const WINDOW: &str = "catalog-run";

/// Shows the non-modal progress window; returns whether Cancel was pressed.
pub(super) fn running_window(
    ui: &Ui,
    texts: &Texts,
    run: &CatalogExport,
    progress: CatalogExportProgress,
) -> bool {
    let mut cancel = false;
    let cancelling = run.is_cancelled();
    let wording = Wording::of(run.profile());
    let title = texts.get(wording.running);
    let path = run.shown_file();
    let shown = placement::window(ui.ctx(), &title, Tone::Normal)
        .id(Id::unique(WINDOW))
        .collapsible(false)
        .resizable(false)
        .default_width(MODAL_WIDTH)
        .show(ui.ctx(), |ui| {
            frames::head(ui, (&title, Tone::Normal), false, None);
            cancel = running(ui, texts, (progress, path, wording), cancelling);
        });
    decorate(ui, shown, Tone::Normal);
    ui.ctx().request_repaint_after(REFRESH);
    cancel
}

fn running(
    ui: &mut Ui,
    texts: &Texts,
    (progress, path, wording): (CatalogExportProgress, &str, Wording),
    cancelling: bool,
) -> bool {
    let step = match (progress.stage, wording.building) {
        (CatalogExportStage::Reading, _) => Some(texts.get(T::Reading)),
        (CatalogExportStage::Writing, _) => {
            Some(texts.format(T::Writing, &[("path", path.into())]))
        }
        (CatalogExportStage::Building, Some(building)) => Some(texts.get(building)),
        (CatalogExportStage::Building, None) if progress.total == 0 => Some(texts.get(T::Reading)),
        (CatalogExportStage::Building, None) => None,
    };
    match step {
        Some(step) => {
            waiting(ui, &step);
            ui.add_space(SPACE_3);
        }
        None => records(ui, texts, progress, cancelling),
    }
    frames::foot_rule(ui);
    if cancelling {
        waiting(ui, &texts.get(ExtractionText::Cancelling));
        false
    } else {
        frames::foot_action(ui, &texts.get(ExtractionText::Cancel), Kind::Ghost)
    }
}

/// Shows the Records checked so far and the bar of their share.
fn records(ui: &mut Ui, texts: &Texts, progress: CatalogExportProgress, cancelling: bool) {
    let fraction = ratio(progress.done as u64, progress.total as u64);
    let percent = (fraction * 100.0).floor();
    let line = if progress.crafting {
        T::CraftingProgress
    } else {
        T::Progress
    };
    ui.label(texts.format(
        line,
        &[
            ("done", number(texts, progress.done.min(progress.total))),
            ("total", number(texts, progress.total)),
            ("percent", FluentValue::from(f64::from(percent))),
        ],
    ));
    ui.add_space(SPACE_3);
    let width = ui.available_width().max(frames::MODAL_BODY_WIDTH);
    indicator::progress(ui, fraction, cancelling, width);
}

fn waiting(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        indicator::spinner(ui, SPINNER_INLINE);
        ui.label(text);
    });
}
