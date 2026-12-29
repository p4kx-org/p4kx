// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use crate::{Model, Text};
use egui::Ui;
use p4kx_extraction::Archive;

fn notice_text(ui: &Ui, model: &Model, count: usize) -> Arc<str> {
    let id = ui
        .scope_id()
        .with(("archive-issues", model.texts().language(), count));
    if let Some(cached) = ui.data(|data| data.get_temp::<Arc<str>>(id)) {
        return cached;
    }
    let kind = if count == 1 { "one" } else { "other" };
    let text: Arc<str> = model
        .texts()
        .format(
            Text::ArchiveIssues,
            &[("count", count.into()), ("kind", kind.into())],
        )
        .into();
    ui.data_mut(|data| data.insert_temp(id, Arc::clone(&text)));
    text
}

/// Shows the warning notice that the directory of the open Archive has defects in its Entries,
/// with their number.
pub(super) fn show(ui: &mut Ui, model: &Model) {
    let count = model
        .browser()
        .and_then(|browser| browser.index().archive())
        .map_or(0, Archive::issue_count);
    if count == 0 || model.opening_path().is_some() {
        return;
    }
    let notice = notice_text(ui, model, count);
    super::warning_notice::show(ui, "archive-issues", &notice, None);
}
