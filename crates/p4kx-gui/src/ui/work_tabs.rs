// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::theme::desktop::{TAB_BAR_PADDING_LEFT, WORK_TABS_TOP};
use crate::theme::ink;
use crate::theme::window_metrics::{BROWSE_LIST_MIN_HEIGHT, WORK_MIN_HEIGHT};
use crate::widgets::frames;
use crate::widgets::tab::Tabs;
use crate::{
    CharacterText, ComparisonText, ContentSearchText, EntityText, LocalizationText, Model,
    QueryText, SoundsText, TagsText, Text, UiText, WorkTab,
};
use egui::{Frame, Margin, Ui};
use flieder_egui::design::metrics;
use flieder_egui::icons::Icon;
use flieder_egui::workspace;

const WORK_TABS: [(WorkTab, Text, Icon); 10] = [
    (
        WorkTab::Archive,
        Text::Comparison(ComparisonText::TabArchive),
        Icon::Browse,
    ),
    (
        WorkTab::Comparison,
        Text::Comparison(ComparisonText::TabComparison),
        Icon::Compare,
    ),
    (WorkTab::Query, Text::Query(QueryText::Tab), Icon::Query),
    (
        WorkTab::Localization,
        Text::Localization(LocalizationText::Tab),
        Icon::Language,
    ),
    (WorkTab::Tags, Text::Tags(TagsText::Tab), Icon::Tags),
    (
        WorkTab::Search,
        Text::ContentSearch(ContentSearchText::Tab),
        Icon::Search,
    ),
    (
        WorkTab::Entities,
        Text::Entity(EntityText::Tab),
        Icon::Object,
    ),
    (WorkTab::Sounds, Text::Sounds(SoundsText::Tab), Icon::Sound),
    (
        WorkTab::Characters,
        Text::Character(CharacterText::Tab),
        Icon::Person,
    ),
    (WorkTab::Ui, Text::Ui(UiText::Tab), Icon::NewWindow),
];

pub(super) fn labels(model: &Model) -> Vec<(WorkTab, String, Icon)> {
    let file = model.is_dataforge_file();
    WORK_TABS
        .into_iter()
        .filter(|(tab, ..)| !(file && tab.needs_entries()))
        .map(|(tab, text, icon)| (tab, model.texts().get(text), icon))
        .collect()
}

pub(super) fn show(ui: &mut Ui, model: &mut Model, tabs: &Tabs<'_, WorkTab>) {
    if super::regions(ui.ctx()).tabs.is_some() {
        return;
    }
    let mut bar = Frame::NONE
        .inner_margin(Margin {
            left: frames::px(TAB_BAR_PADDING_LEFT),
            right: frames::px(TAB_BAR_PADDING_LEFT),
            top: frames::px(WORK_TABS_TOP),
            bottom: 0,
        })
        .begin(ui);
    if ink::branded() {
        bar.content_ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
    }
    let selected = tabs.workspace(&mut bar.content_ui, model.work_tab());
    // The workspace frame provides the gap below the navigation.
    let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
    let bounds = bar.end(ui).rect;
    super::regions::record(ui.ctx(), |regions| regions.tabs = Some(bounds));
    ui.spacing_mut().item_spacing.y = gap;
    if let Some(selected) = selected {
        model.set_work_tab(selected);
    }
}

pub(super) fn content<R>(
    ui: &mut Ui,
    model: &mut Model,
    minimum: f32,
    draw: impl FnOnce(&mut Ui, &mut Model) -> R,
) -> R {
    let Some((_, key, _)) = WORK_TABS.iter().find(|(tab, ..)| *tab == model.work_tab()) else {
        return frames::inset().show(ui, |ui| draw(ui, model)).inner;
    };
    if !ink::branded() || super::details::narrow(ui) {
        return frames::inset().show(ui, |ui| draw(ui, model)).inner;
    }
    let category = model.texts().get(Text::Workspace);
    let name = model.texts().get(*key);
    let size = workspace::measure_headline(ui, &category, &name, &[]);
    let protected = match model.work_tab() {
        WorkTab::Archive | WorkTab::Comparison => WORK_MIN_HEIGHT + BROWSE_LIST_MIN_HEIGHT,
        WorkTab::Sounds => {
            WORK_MIN_HEIGHT + crate::theme::window_metrics::SOUNDS_TOOLBAR_MIN_HEIGHT
        }
        _ => WORK_MIN_HEIGHT,
    };
    let fits = ui.clip_rect().height() >= minimum.max(protected) + size.height;
    if !fits && ui.available_width() <= f32::from(metrics::WORKSPACE_LIMIT) {
        return frames::inset().show(ui, |ui| draw(ui, model)).inner;
    }
    workspace::body(ui, |ui| {
        if fits {
            workspace::headline(ui, &category, &name, size.reserved, |_| {});
        }
        draw(ui, model)
    })
}
