// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::theme::desktop::{TAB_BAR_PADDING_LEFT, WORK_TABS_TOP};
use crate::widgets::{frames, tab};
use crate::{
    CharacterText, ComparisonText, ContentSearchText, EntityText, LocalizationText, Model,
    QueryText, SoundsText, TagsText, Text, UiText, WorkTab,
};
use egui::{Frame, Margin, Ui};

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
    let id = ui.make_persistent_id("work-tabs");
    let mut bar = Frame::NONE
        .inner_margin(Margin {
            left: frames::px(TAB_BAR_PADDING_LEFT),
            right: frames::px(TAB_BAR_PADDING_LEFT),
            top: frames::px(WORK_TABS_TOP),
            bottom: 0,
        })
        .begin(ui);
    let selected = tab::tabs(&mut bar.content_ui, id, name, model.work_tab(), &labels);
    // The workspace frame provides the gap below the navigation.
    let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
    bar.end(ui);
    ui.spacing_mut().item_spacing.y = gap;
    if let Some(selected) = selected {
        model.set_work_tab(selected);
    }
}
