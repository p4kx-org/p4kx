// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;

use super::record_list::{self, RecordAction};
use crate::widgets::{frames, tab};
use crate::{
    ComparisonList, ComparisonText, ComparisonView, Model, RecordChangeView, SchemaText,
    SchemaView, Text, format,
};

/// Keeps the result switcher accessible while the narrow workspace scrolls.
pub(super) fn pin(ui: &mut Ui, model: &mut Model) -> bool {
    if !super::details::narrow(ui)
        || model
            .comparison()
            .view()
            .and_then(ComparisonView::records)
            .is_none()
    {
        return false;
    }
    let mut inset = frames::inset();
    inset.inner_margin.bottom = 0;
    inset.show(ui, |ui| tabs(ui, model));
    true
}

/// The optional schema and the visible counts belong to the current Comparison.
pub(super) fn tabs(ui: &mut Ui, model: &mut Model) {
    let Some(view) = model.comparison().view() else {
        return;
    };
    let Some(records) = view.records() else {
        return;
    };
    let texts = model.texts();
    let count = |size| Some(u64::try_from(size).unwrap_or(u64::MAX));
    let counted = |key, text: Text, amount: Option<u64>| {
        let label = texts.get(text);
        let Some(amount) = amount else {
            return (key, label);
        };
        let caption = texts.format(
            Text::CountedTab,
            &[
                ("label", label.into()),
                ("number", format::number(amount, texts.language()).into()),
            ],
        );
        (key, caption)
    };
    let mut labels = vec![
        counted(
            ComparisonList::Entries,
            ComparisonText::LevelEntries.into(),
            count(view.shown().len()),
        ),
        counted(
            ComparisonList::Records,
            ComparisonText::LevelRecords.into(),
            count(records.shown().len()),
        ),
    ];
    if let Some(schema) = view.schema() {
        labels.push(counted(
            ComparisonList::Schema,
            SchemaText::Tab.into(),
            schema.ok().map(SchemaView::changed),
        ));
    }
    let id = ui.make_persistent_id("comparison-lists");
    let title = texts.get(ComparisonText::TabComparison);
    if let Some(list) = tab::Tabs::new(id, title, &labels).panel(ui, view.list())
        && let Some(view) = model.comparison_mut().view_mut()
    {
        view.show_list(list);
    }
}

/// Returns whether the Record list is shown.
pub(super) fn records_shown(view: &ComparisonView) -> bool {
    view.list() == ComparisonList::Records && view.records().is_some()
}

/// Returns whether the schema list is shown.
pub(super) fn schema_shown(view: &ComparisonView) -> bool {
    view.list() == ComparisonList::Schema && view.schema().is_some()
}

/// Shows the Record list and applies what the user did in it.
pub(super) fn records(ui: &mut Ui, model: &mut Model) {
    let reveal = model
        .comparison_mut()
        .view_mut()
        .and_then(ComparisonView::records_mut)
        .and_then(RecordChangeView::take_reveal);
    let texts = model.texts();
    let Some(view) = model.comparison().view() else {
        return;
    };
    let Some(records) = view.records() else {
        return;
    };
    let filtered = !view.filter_text().is_empty();
    let action = record_list::show(ui, texts, (records, view.generation()), (filtered, reveal));
    let Some(records) = model
        .comparison_mut()
        .view_mut()
        .and_then(ComparisonView::records_mut)
    else {
        return;
    };
    match action {
        Some(RecordAction::Sort(column)) => records.sort_by(column),
        Some(RecordAction::Select(id)) => {
            records.select(id);
            model.request_details();
        }
        None => {}
    }
}
