// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::widgets::tab;
use crate::{
    CharacterText, ComparisonText, ContentSearchText, EntityText, LocalizationText, Model,
    QueryText, SoundsText, TagsText, Text, UiText, WorkTab,
};
use egui::Ui;

const WORK_TABS: [(WorkTab, Text); 10] = [
    (
        WorkTab::Archive,
        Text::Comparison(ComparisonText::TabArchive),
    ),
    (
        WorkTab::Comparison,
        Text::Comparison(ComparisonText::TabComparison),
    ),
    (WorkTab::Query, Text::Query(QueryText::Tab)),
    (
        WorkTab::Localization,
        Text::Localization(LocalizationText::Tab),
    ),
    (WorkTab::Tags, Text::Tags(TagsText::Tab)),
    (WorkTab::Search, Text::ContentSearch(ContentSearchText::Tab)),
    (WorkTab::Entities, Text::Entity(EntityText::Tab)),
    (WorkTab::Sounds, Text::Sounds(SoundsText::Tab)),
    (WorkTab::Characters, Text::Character(CharacterText::Tab)),
    (WorkTab::Ui, Text::Ui(UiText::Tab)),
];

pub(super) fn show(ui: &mut Ui, model: &mut Model, name: &str) {
    let file = model.is_dataforge_file();
    let labels: Vec<_> = WORK_TABS
        .into_iter()
        .filter(|(tab, _)| !(file && tab.needs_entries()))
        .map(|(tab, text)| (tab, model.texts().get(text)))
        .collect();
    if let Some(selected) = tab::tabs(
        ui,
        ui.make_persistent_id("work-tabs"),
        name,
        model.work_tab(),
        &labels,
    ) {
        model.set_work_tab(selected);
    }
}
