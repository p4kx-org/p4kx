// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Label, Layout, Margin, Ui};
use flieder_egui::i18n::FluentValue;

use super::details::{self as route, Pane};
use super::entity_loadout;
use super::entity_view;
use super::search::{self, Search};
use super::{empty, entity_replace, list_footer};
use super::{entity_list, panes};
use crate::theme::assembly_metrics::{
    ASSEMBLY_PANEL_HEIGHT, ASSEMBLY_PANEL_MIN_HEIGHT, ASSEMBLY_PANEL_SHARE,
};
use crate::theme::desktop::{
    SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SIDEBAR_WIDTH, SPINNER, SPINNER_INLINE, TOOLBAR_PADDING,
};
use crate::theme::ink;
use crate::theme::tokens::{FS_SM, Weight};
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::frames::{self, px};
use crate::widgets::indicator;
use crate::widgets::text::plain;
use crate::{EntitiesStatus, EntityFilter, EntityList, EntityText, Model, Texts, format};
use flieder_egui::responsive::Axis;
use flieder_egui::segmented::{self, Kind as SegmentKind};

const TOOLBAR: &str = "entities-toolbar-height";

/// Reserves the measured toolbar, preview and port list in the scrollable work surface.
pub(super) fn minimum_height(ui: &Ui, model: &Model) -> f32 {
    if model.work_tab() != crate::WorkTab::Entities || model.entities().loadout().is_none() {
        return 0.0;
    }
    let toolbar = ui
        .data(|data| data.get_temp::<f32>(egui::Id::unique(TOOLBAR)))
        .unwrap_or_default();
    toolbar
        + frames::inset().total_margin().sum().y
        + frames::panel().total_margin().sum().y
        + if route::narrow(ui) {
            route::action_height(ui)
        } else {
            0.0
        }
        + panes::handle(ui)
        + ASSEMBLY_PANEL_MIN_HEIGHT
        + entity_loadout::minimum_height(ui)
}

/// Shows the Entities tab: the search and the export action, the kinds to list, then the picker
/// beside the Loadout of the selected Entity, or the state of listing the Entities.
pub(super) fn show(ui: &mut Ui, model: &mut Model) {
    if model.browser().is_none() {
        let texts = model.texts();
        let title = texts.get(EntityText::EmptyTitle);
        let hint = texts.get(EntityText::EmptyHint);
        empty::notice(ui, &title, &hint);
        return;
    }
    if !model.entities().is_started() {
        let ctx = ui.ctx().clone();
        model.load_entities(move || ctx.request_repaint());
    }
    if matches!(model.entities().status(), EntitiesStatus::Ready(_)) {
        let top = ui.cursor().top();
        frames::panel()
            .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
            .show(ui, |ui| toolbar(ui, model));
        panes::remember_height(ui, TOOLBAR, top);
    }
    frames::panel().show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        body(ui, model);
    });
    entity_replace::show(ui, model);
}

fn toolbar(ui: &mut Ui, model: &mut Model) {
    ui.spacing_mut().item_spacing = egui::Vec2::splat(ink::gap());
    let texts = model.texts();
    let label = texts.get(EntityText::Label);
    let hint = texts.get(EntityText::Hint);
    let export = texts.get(EntityText::Export);
    let available = model.assembly_export_available();
    let mut text = model.entities().query().to_owned();
    let (mut changed, mut open) = (false, false);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            open = button::button(ui, Kind::Cta, Size::Normal, &export, available).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                changed = Search::new(
                    "entities-filter",
                    texts,
                    &label,
                    &hint,
                    &search::shown(
                        texts,
                        match model.entities().status() {
                            EntitiesStatus::Ready(list) => list.shown_len(),
                            _ => 0,
                        },
                    ),
                )
                .show(ui, &mut text, None)
                .changed();
            });
        });
    });
    let chosen = filters(ui, model);
    if changed {
        model.entities_mut().set_query(&text);
    }
    if let Some(filter) = chosen {
        model.entities_mut().set_filter(filter);
    }
    if open {
        model.begin_assembly_export();
    }
}

fn filters(ui: &mut Ui, model: &Model) -> Option<EntityFilter> {
    let EntitiesStatus::Ready(list) = model.entities().status() else {
        return None;
    };
    let texts = model.texts();
    let labels = EntityFilter::ALL.map(|filter| super::segments::Counted {
        key: filter,
        name: texts.get(filter_text(filter)),
        count: number(texts, list.total(filter)),
    });
    let options = labels.each_ref().map(super::segments::Counted::segment);
    segmented::show(
        ui,
        ui.make_persistent_id("entity-kind"),
        &texts.get(EntityText::FilterKind),
        SegmentKind::Text,
        model.entities().filter(),
        &options,
    )
}

const fn filter_text(filter: EntityFilter) -> EntityText {
    match filter {
        EntityFilter::All => EntityText::FilterAll,
        EntityFilter::Ships => EntityText::FilterShips,
        EntityFilter::Vehicles => EntityText::FilterVehicles,
        EntityFilter::Weapons => EntityText::FilterWeapons,
    }
}

fn body(ui: &mut Ui, model: &mut Model) {
    let texts = model.texts();
    match model.entities().status() {
        EntitiesStatus::Idle | EntitiesStatus::Loading => loading(ui, texts),
        EntitiesStatus::NoEntities => message(ui, texts.get(EntityText::NoEntities)),
        EntitiesStatus::Failed(Some(reason)) => {
            let text = texts.format(EntityText::Failed, &[("reason", reason.to_owned().into())]);
            frames::danger_alert(ui, |ui| {
                ui.add(Label::new(text).selectable(true));
            });
        }
        EntitiesStatus::Failed(None) => {
            let text = texts.get(EntityText::Stopped);
            frames::danger_alert(ui, |ui| {
                ui.add(Label::new(text).selectable(true));
            });
        }
        EntitiesStatus::ArchiveChanged => {
            let text = texts.get(EntityText::ArchiveChanged);
            frames::warning_alert(ui, |ui| {
                ui.add(Label::new(text).selectable(true));
            });
        }
        EntitiesStatus::Ready(_) => ready(ui, model),
    }
}

fn ready(ui: &mut Ui, model: &mut Model) {
    if route::narrow(ui) {
        let top = ui.next_widget_position();
        let opened = route::show(
            ui,
            model,
            "entities",
            |model| model.entities().selected().map(egui::Id::unique),
            |ui, model, pane| match pane {
                Pane::List => entities(ui, model),
                Pane::Inspector => details(ui, model),
            },
        );
        if opened {
            // Reserve the first visible part of the assembly below the return action.
            ui.scroll_to_rect(
                egui::Rect::from_min_size(top, egui::Vec2::ZERO),
                Some(Align::Min),
            );
        }
        return;
    }
    let width = ui.available_width();
    let minimum = (width - SIDEBAR_MAX_WIDTH - panes::handle(ui)).max(SIDEBAR_MIN_WIDTH);
    let label = model.texts().get(crate::Text::EntitySplit);
    panes::split(
        ui,
        ui.make_persistent_id("entities-list"),
        &label,
        Axis::Horizontal,
        [SIDEBAR_MIN_WIDTH, minimum],
        SIDEBAR_WIDTH.min(width / 2.0),
        |left, right| {
            entities(left, model);
            details(right, model);
        },
    );
}

fn entities(left: &mut Ui, model: &mut Model) {
    let picked = panes::INNER
        .show(left, |ui| {
            let EntitiesStatus::Ready(list) = model.entities().status() else {
                return None;
            };
            let shown = (model.entities().filter(), model.entities().query());
            footer(ui, model.texts(), list, shown);
            if list.shown_len() == 0 {
                message(ui, model.texts().get(EntityText::NoMatch));
                return None;
            }
            entity_list::show(ui, model.texts(), list, model.entities().selected())
        })
        .inner;
    match picked {
        Some(entity_list::Action::Select(position)) => {
            let ctx = left.ctx().clone();
            model.request_details();
            model.select_entity(position, move || ctx.request_repaint());
        }
        Some(entity_list::Action::Toggle(position)) => {
            model.entities_mut().toggle_variants(position);
        }
        None => {}
    }
}

fn details(ui: &mut Ui, model: &mut Model) {
    if model.entities().loadout().is_some() {
        let least = ASSEMBLY_PANEL_MIN_HEIGHT;
        let support = model.viewer_support().clone();
        let label = model.texts().get(crate::Text::LoadoutSplit);
        let first = (ui.available_height() * ASSEMBLY_PANEL_SHARE).max(ASSEMBLY_PANEL_HEIGHT);
        let minima = [least, entity_loadout::minimum_height(ui)];
        panes::split(
            ui,
            ui.make_persistent_id("entities-view"),
            &label,
            Axis::Vertical,
            minima,
            first,
            |upper, lower| {
                panes::INNER.show(upper, |ui| {
                    let (tab, texts) = model.entities_with_texts();
                    entity_view::show(ui, tab, texts, &support);
                });
                loadout(lower, model);
            },
        );
    } else {
        loadout(ui, model);
    }
}

fn loadout(ui: &mut Ui, model: &mut Model) {
    panes::INNER.show(ui, |ui| {
        frames::preview_body().show(ui, |ui| entity_loadout::show(ui, model));
    });
}

fn footer(ui: &mut Ui, texts: &Texts, list: &EntityList, (filter, query): (EntityFilter, &str)) {
    let total = list.total(filter);
    let shown = list.matched_len();
    let value = |count: usize| FluentValue::from(u64::try_from(count).unwrap_or(u64::MAX));
    let numbered = |count: usize| number(texts, count);
    let text = if shown == total && query.is_empty() {
        texts.format(
            EntityText::Count,
            &[("count", value(total)), ("number", numbered(total).into())],
        )
    } else {
        texts.format(
            EntityText::CountShown,
            &[
                ("count", value(total)),
                ("number", numbered(shown).into()),
                ("total", numbered(total).into()),
            ],
        )
    };
    list_footer::show(ui, "entities-footer", |ui| {
        flieder_egui::feedback::Strip::new(&text, "", "").show(ui);
    });
}

fn number(texts: &Texts, value: usize) -> String {
    format::number(u64::try_from(value).unwrap_or(u64::MAX), texts.language())
}

fn loading(ui: &mut Ui, texts: &Texts) {
    ui.add_space(SPINNER);
    ui.horizontal(|ui| {
        indicator::spinner(ui, SPINNER_INLINE);
        ui.add(
            Label::new(
                plain(texts.get(EntityText::Loading), FS_SM, Weight::Regular).color(ink::text()),
            )
            .selectable(false),
        );
    });
}

fn message(ui: &mut Ui, text: String) {
    frames::preview_body().show(ui, |ui| {
        ui.add(Label::new(
            plain(text, FS_SM, Weight::Regular).color(ink::muted()),
        ));
    });
}
