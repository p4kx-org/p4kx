// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::theme::desktop::{TAB_BAR_PADDING_LEFT, WORK_TABS_TOP};
use crate::theme::ink;
use crate::theme::window_metrics::{BROWSE_LIST_MIN_HEIGHT, WORK_MIN_HEIGHT};
use crate::widgets::{frames, tab};
use crate::{
    CharacterText, ComparisonText, ContentSearchText, EntityText, LocalizationText, Model,
    QueryText, SoundsText, TagsText, Text, UiText, WorkTab,
};
use egui::{Frame, Id, Margin, Ui};
use flieder_egui::design::{Viewport, metrics};
use flieder_egui::navigation::{Bar, Event, Item};
use flieder_egui::workspace;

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

fn labels(model: &Model) -> Vec<(WorkTab, String)> {
    let file = model.is_dataforge_file();
    WORK_TABS
        .into_iter()
        .filter(|(tab, _)| !(file && tab.needs_entries()))
        .map(|(tab, text)| (tab, model.texts().get(text)))
        .collect()
}

pub(super) fn header(ui: &mut Ui, model: &mut Model) {
    if !ink::branded() || ui.available_width() <= 0.0 {
        return;
    }
    let build = model
        .browser()
        .filter(|_| !model.is_dataforge_file())
        .map(|browser| {
            super::status::build_label(model.texts(), browser.archive_index().build_of_archive())
        });
    let reserved = build.as_ref().map_or(0.0, |text| {
        ui.painter()
            .layout_no_wrap(
                text.clone(),
                egui::TextStyle::Body.resolve(ui.style()),
                ink::muted(),
            )
            .size()
            .x
            + ui.spacing().item_spacing.x
    });
    let width = ui.available_width() - reserved;
    if width < 0.0 {
        return;
    }
    if matches!(
        Viewport::from_width(width),
        Viewport::Expanded | Viewport::Large | Viewport::Wide
    ) {
        inline(ui, model, width);
    }
    if let Some(text) = build {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(text).color(ink::muted()));
        });
        super::regions::record(ui.ctx(), |regions| regions.header_build = true);
    }
}

fn inline(ui: &mut Ui, model: &mut Model, width: f32) {
    let labels = labels(model);
    let tabs: Vec<_> = labels
        .iter()
        .map(|(key, label)| Item::tab(*key, label))
        .collect();
    let name = model.texts().get(Text::Workspace);
    let bar = Bar::new(Id::unique("work-tabs"), &name, &tabs);
    let selected = model.work_tab();
    let needed = bar.tabs_width(ui, selected);
    if needed <= width {
        let row = ui.allocate_ui(egui::vec2(needed, ui.available_height()), |ui| {
            bar.tabs(ui, selected)
        });
        super::regions::record(ui.ctx(), |regions| regions.tabs = Some(row.response.rect));
        if let Some(Event::Select(tab)) = row.inner {
            model.set_work_tab(tab);
        }
    }
}

pub(super) fn show(ui: &mut Ui, model: &mut Model, name: &str) {
    if super::regions(ui.ctx()).tabs.is_some() {
        return;
    }
    let labels = labels(model);
    let id = Id::unique("work-tabs");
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
    let selected = tab::tabs(
        &mut bar.content_ui,
        id,
        tab::Placement::Workspace,
        name,
        model.work_tab(),
        &labels,
    );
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
    let gap = f32::from(metrics::WORKSPACE_GAP);
    let text = ui.text_style_height(&egui::TextStyle::Body)
        * f32::from(metrics::WORKSPACE_TITLE + metrics::SUPPORT)
        / f32::from(metrics::BODY);
    let extra = gap.mul_add(2.0, text) + ui.spacing().item_spacing.y;
    let protected = match model.work_tab() {
        WorkTab::Archive | WorkTab::Comparison => WORK_MIN_HEIGHT + BROWSE_LIST_MIN_HEIGHT,
        WorkTab::Sounds => {
            WORK_MIN_HEIGHT + crate::theme::window_metrics::SOUNDS_TOOLBAR_MIN_HEIGHT
        }
        _ => WORK_MIN_HEIGHT,
    };
    let fits = ui.clip_rect().height() >= minimum.max(protected) + extra;
    if !ink::branded()
        || super::details::narrow(ui)
        || (!fits && ui.available_width() <= f32::from(metrics::WORKSPACE_LIMIT))
    {
        return frames::inset().show(ui, |ui| draw(ui, model)).inner;
    }
    workspace::body(ui, |ui| {
        if fits && let Some((_, key)) = WORK_TABS.iter().find(|(tab, _)| *tab == model.work_tab()) {
            let category = model.texts().get(Text::Workspace);
            let name = model.texts().get(*key);
            workspace::headline(ui, &category, &name, 0.0, |_| {});
        }
        draw(ui, model)
    })
}
