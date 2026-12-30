// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::theme::desktop::{TAB_BAR_PADDING_LEFT, WORK_TABS_TOP};
use crate::theme::ink;
use crate::theme::window_metrics::{
    BROWSE_LIST_MIN_HEIGHT, SOUNDS_TOOLBAR_MIN_HEIGHT, WORK_MIN_HEIGHT,
};
use crate::widgets::frames;
use crate::widgets::tab::Tabs;
use crate::{
    CharacterText, ComparisonText, ContentSearchText, EntityText, LocalizationText, Model,
    QueryText, SoundsText, TagsText, Text, UiText, WorkTab,
};
use egui::{Frame, Id, Margin, Ui};
use flieder_egui::design::metrics;
use flieder_egui::icons::Icon;
use flieder_egui::workspace::{self, HeadlineSize};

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

type Label = (WorkTab, String, Icon);

#[must_use]
pub(super) struct Navigation<'a> {
    pub(super) tabs: Tabs<'a, WorkTab>,
    labels: &'a [Label],
}

impl<'a> Navigation<'a> {
    pub(super) fn new(model: &Model, labels: &'a [Label]) -> Self {
        let tabs = Tabs::with_icons(
            Id::unique("work-tabs"),
            model.texts().get(Text::Workspace),
            labels,
        );
        Self { tabs, labels }
    }

    fn heading(&self, ui: &Ui, current: WorkTab, minimum: f32) -> Option<(&str, HeadlineSize)> {
        if !ink::branded() || super::details::narrow(ui) {
            return None;
        }
        let (_, name, _) = self.labels.iter().find(|(tab, ..)| *tab == current)?;
        let size = workspace::measure_headline(ui, &self.tabs.name, name, &[]);
        let protected = match current {
            WorkTab::Archive | WorkTab::Comparison => WORK_MIN_HEIGHT + BROWSE_LIST_MIN_HEIGHT,
            WorkTab::Sounds => WORK_MIN_HEIGHT + SOUNDS_TOOLBAR_MIN_HEIGHT,
            _ => WORK_MIN_HEIGHT,
        };
        let fits = ui.clip_rect().height() >= minimum.max(protected) + size.height;
        fits.then_some((name, size))
    }
}

fn roles(file: bool) -> impl Iterator<Item = (WorkTab, Text, Icon)> {
    WORK_TABS
        .into_iter()
        .filter(move |(tab, ..)| !(file && tab.needs_entries()))
}

#[must_use]
pub(super) fn labels(model: &Model) -> Vec<Label> {
    roles(model.is_dataforge_file())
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
    navigation: &Navigation<'_>,
    minimum: f32,
    draw: impl FnOnce(&mut Ui, &mut Model) -> R,
) -> R {
    let heading = navigation.heading(ui, model.work_tab(), minimum);
    let constrain = ink::branded() && ui.available_width() > f32::from(metrics::WORKSPACE_LIMIT);
    if heading.is_none() && !constrain {
        return frames::inset().show(ui, |ui| draw(ui, model)).inner;
    }
    workspace::body(ui, |ui| {
        if let Some((name, size)) = heading {
            workspace::headline(ui, &navigation.tabs.name, name, size.reserved, |_| {});
        }
        draw(ui, model)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::roles;

    #[test]
    fn icons_follow_workspace_keys_when_a_dataforge_file_filters_the_tabs() {
        let spec: Value = serde_json::from_str(include_str!(
            "../../../../docs/design/p4kx-desktop-spec.json"
        ))
        .unwrap_or_else(|error| panic!("desktop metrics: {error}"));
        let keys = &spec["workTabs"]["tabs"];
        let icons = &spec["workTabs"]["icons"];
        for file in [false, true] {
            let actual: Vec<_> = roles(file)
                .map(|(tab, _, icon)| {
                    (format!("{tab:?}").to_ascii_lowercase(), format!("{icon:?}"))
                })
                .collect();
            let expected = if file { 4 } else { 10 };
            assert_eq!(actual.len(), expected, "visible workspaces");
            for (key, role) in actual {
                let position = keys
                    .as_array()
                    .and_then(|tabs| tabs.iter().position(|tab| tab == key.as_str()))
                    .unwrap_or_else(|| panic!("missing workspace {key}"));
                assert_eq!(icons[position], role, "symbol for {key}");
            }
        }
    }
}
