// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The progress window of a running catalog.

use std::time::Duration;

use egui::{Id, Ui};

use super::catalog_wording::Wording;
use super::extraction_outcome::decorate;
use super::task::Status;
use crate::theme::desktop::MODAL_WIDTH;
use crate::widgets::frames::{self, Tone};
use crate::widgets::placement;
use crate::{CatalogExport, CatalogExportProgress, CatalogExportStage, CatalogText as T, Texts};

const REFRESH: Duration = Duration::from_millis(100);
const WINDOW: &str = "catalog-run";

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
            cancel =
                running(texts, (progress, path, wording)).window(ui, texts, &title, cancelling);
        });
    decorate(ui, shown, Tone::Normal);
    ui.ctx().request_repaint_after(REFRESH);
    cancel
}

fn running(
    texts: &Texts,
    (progress, path, wording): (CatalogExportProgress, &str, Wording),
) -> Status {
    let step = match (progress.stage, wording.building) {
        (CatalogExportStage::Reading, _) => Some(texts.get(T::Reading)),
        (CatalogExportStage::Writing, _) => {
            Some(texts.format(T::Writing, &[("path", path.into())]))
        }
        (CatalogExportStage::Building, Some(building)) => Some(texts.get(building)),
        (CatalogExportStage::Building, None) if progress.total == 0 => Some(texts.get(T::Reading)),
        (CatalogExportStage::Building, None) => None,
    };
    if let Some(step) = step {
        return Status::waiting(step);
    }
    let line = if progress.crafting {
        T::CraftingProgress
    } else {
        T::Progress
    };
    Status::records(texts, line, progress.done, progress.total, T::Reading)
}
