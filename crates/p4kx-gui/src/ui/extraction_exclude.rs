// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::inputs::Edit;
use p4kx_extraction::MAX_FILTER_LEN;

use super::filter_text::problem_text;
use crate::theme::desktop::MODAL_GROUP_GAP;
use crate::widgets::field;
use crate::{ExtractionSetup, ExtractionText as T, Texts};

const MIN_ROWS: usize = 2;
const CHAR_CAP: usize = 4 * MAX_FILTER_LEN;

/// Accepts one exclusion Filter per line in the scrolling dialog.
pub(super) fn show(ui: &mut Ui, texts: &Texts, setup: &mut ExtractionSetup) -> bool {
    ui.add_space(MODAL_GROUP_GAP);
    let id = ui.make_persistent_id("exclude-patterns");
    let label = texts.get(T::ExcludeHeading);
    let hint = texts.get(T::ExcludeHint);
    let problem = setup.exclusion().err();
    let error = problem
        .as_ref()
        .map(|error| problem_text(texts, error))
        .or_else(|| {
            setup
                .leaves_nothing()
                .then(|| texts.get(T::ExcludeNothingLeft))
        });
    let edit = Edit::new(id, &label)
        .multiline(MIN_ROWS)
        .hint(&hint)
        .error(error.as_deref());
    if let (Some(text), _) = field::draft(ui, id, edit, setup.exclude(), Some(CHAR_CAP)) {
        setup.set_exclude(text);
        return setup.exclusion().is_ok();
    }
    problem.is_none()
}
