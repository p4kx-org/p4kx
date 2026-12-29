// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use egui::{Frame, Galley, Id, Margin, Ui, vec2};
use flieder_egui::ControlLayout;
use flieder_egui::design::ControlRole;

use super::comparison_extraction;
use super::comparison_list::{self, ListAction};
use super::comparison_lists;
use super::filter_text::filter_problem;
use super::search::{eyebrow, filter_field};
use super::{Dialog, Requests};
use crate::theme::desktop::{SEARCH_WIDTH, TOOLBAR_PADDING};
use crate::theme::ink;
use crate::theme::tokens::{FS_XS, Weight};
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::frames::px;
use crate::widgets::text::{hairline_below, line, plain};
use crate::{
    ComparisonSide, ComparisonText, ComparisonView, ExtractionScope, Model, ReportStatus, Text,
    Texts, format,
};

/// Shows the list panel of the changes: the Filter, the report and the sortable list.
pub(super) fn show(ui: &mut Ui, model: &mut Model, requests: &mut Requests) {
    toolbar(ui, model, requests);
    if model
        .comparison()
        .view()
        .is_some_and(comparison_lists::records_shown)
    {
        comparison_lists::records(ui, model);
        return;
    }
    let reveal = model
        .comparison_mut()
        .view_mut()
        .and_then(ComparisonView::take_reveal);
    let texts = model.texts();
    let Some(view) = model.comparison().view() else {
        return;
    };
    let action = comparison_list::show(ui, texts, view, reveal);
    let Some(view) = model.comparison_mut().view_mut() else {
        return;
    };
    match action {
        Some(ListAction::Sort(column)) => view.sort_by(column),
        Some(ListAction::Select(id)) => view.select(id),
        None => {}
    }
}

/// The laid-out toolbar labels and editable filter.
#[derive(Clone, Default)]
struct ToolbarCache {
    key: Option<Id>,
    label: Option<Arc<Galley>>,
    hint: String,
    save: String,
    shown: Option<Arc<Galley>>,
    note: Option<Arc<Galley>>,
    extract: [String; 2],
    filter: String,
}

impl ToolbarCache {
    fn load(ui: &Ui, texts: &Texts, view: &ComparisonView) -> Self {
        let id = Id::unique("comparison-toolbar");
        let mut cache: Self =
            ui.data_mut(|data| std::mem::take(data.get_temp_mut_or_default::<Self>(id)));
        let key = Id::unique((
            texts.language(),
            ink::layout_key(ui),
            view.generation(),
            view.shown_len(),
            view.report_status(),
            view.revision(),
            view.is_filtering(),
            view.list(),
        ));
        if cache.key != Some(key) {
            cache.key = Some(key);
            cache.label = Some(line(
                ui,
                eyebrow(&texts.get(Text::SearchLabel)),
                f32::INFINITY,
            ));
            cache.hint = texts.get(Text::SearchHint);
            cache.save = texts.get(ComparisonText::SaveReport);
            cache.extract = comparison_extraction::labels(texts, view);
            let shown = plain(shown_note(texts, view), FS_XS, Weight::Regular);
            cache.shown = Some(line(ui, shown.color(ink::muted()), f32::INFINITY));
            cache.note = report_note(texts, view).map(|(note, colour)| {
                let note = plain(note, FS_XS, Weight::Regular).color(colour);
                line(ui, note, f32::INFINITY)
            });
        }
        if cache.filter != view.filter_text() {
            cache.filter.clear();
            cache.filter.push_str(view.filter_text());
        }
        cache
    }

    fn store(self, ui: &Ui) {
        let id = Id::unique("comparison-toolbar");
        ui.data_mut(|data| *data.get_temp_mut_or_default::<Self>(id) = self);
    }
}

/// What the user did in the toolbar this frame.
#[derive(Default)]
struct Pressed {
    filter_changed: bool,
    extract: Option<ComparisonSide>,
    save: bool,
}

fn toolbar(ui: &mut Ui, model: &mut Model, requests: &mut Requests) {
    let texts = model.texts();
    let Some(view) = model.comparison().view() else {
        return;
    };
    let mut cache = ToolbarCache::load(ui, texts, view);
    let saving = view.is_saving();
    let frame = Frame::NONE
        .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
        .show(ui, |ui| rows(ui, model, &mut cache, saving));
    hairline_below(ui, frame.response.rect);
    let pressed = frame.inner;
    if pressed.save {
        requests.dialog = Some(Dialog::ComparisonReport);
    }
    if let Some(side) = pressed.extract {
        model.begin_extraction(ExtractionScope::Changes(side));
    }
    if pressed.filter_changed {
        let ctx = ui.ctx().clone();
        if let Some(view) = model.comparison_mut().view_mut() {
            view.set_filter(&cache.filter, move || ctx.request_repaint());
        }
    }
    cache.store(ui);
}

/// Lays the toolbar out left to right in reading and tab order: the label, the search field,
/// the extraction actions, the count and Save report; the actions move onto a right-aligned row
/// of their own when the field would get less than its base width beside them.
fn rows(ui: &mut Ui, model: &Model, cache: &mut ToolbarCache, saving: bool) -> Pressed {
    ui.spacing_mut().item_spacing = vec2(TOOLBAR_PADDING, TOOLBAR_PADDING);
    let gap = TOOLBAR_PADDING;
    let entries = model
        .comparison()
        .view()
        .is_none_or(|view| !comparison_lists::records_shown(view));
    let actions = if entries {
        comparison_extraction::width(ui, &cache.extract)
    } else {
        0.0
    };
    let shown = cache
        .shown
        .as_ref()
        .map_or(0.0, |shown| shown.size().x + gap);
    let rest = shown + button::width(ui, Size::Normal, &cache.save);
    let mut pressed = Pressed::default();
    let mut inline = true;
    let problem = filter_problem(model.texts(), &cache.filter);
    ui.horizontal(|ui| {
        let label = cache.label.clone().map(|label| ui.label(label));
        let label = label.map_or_else(|| ui.next_auto_id(), |label| label.id);
        let beside = actions + gap + rest;
        inline = ui.available_width() - gap - beside >= SEARCH_WIDTH;
        let trail = if inline { beside } else { rest };
        let width = (ui.available_width() - gap - trail).max(SEARCH_WIDTH);
        let search = ControlLayout::new(ui, ControlRole::Search);
        ui.allocate_ui(vec2(width, search.minimum.y), |ui| {
            pressed.filter_changed = filter_field(
                ui,
                &mut cache.filter,
                (&cache.hint, label),
                problem.as_deref(),
            );
        });
        if inline && entries {
            pressed.extract = comparison_extraction::actions(ui, model, &cache.extract);
        }
        if let Some(shown) = cache.shown.clone() {
            ui.label(shown);
        }
        pressed.save = button::button(
            ui,
            Kind::Ghost,
            Size::Normal,
            &cache.save,
            !saving && problem.is_none(),
        )
        .clicked();
    });
    if !inline && entries {
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - actions - gap).max(0.0));
            pressed.extract = comparison_extraction::actions(ui, model, &cache.extract);
        });
    }
    if let Some(note) = cache.note.clone() {
        ui.label(note);
    }
    pressed
}

fn shown_note(texts: &Texts, view: &ComparisonView) -> String {
    let number = format::number(
        u64::try_from(view.shown_len()).unwrap_or(u64::MAX),
        texts.language(),
    );
    texts.format(ComparisonText::Shown, &[("number", number.into())])
}

fn report_note(texts: &Texts, view: &ComparisonView) -> Option<(String, egui::Color32)> {
    let path = |path: &std::path::Path| ("path", path.display().to_string().into());
    Some(match view.report_status()? {
        ReportStatus::Saving(at) => (
            texts.format(ComparisonText::ReportSaving, &[path(at)]),
            ink::accent(),
        ),
        ReportStatus::Saved(at) => (
            texts.format(ComparisonText::ReportSaved, &[path(at)]),
            ink::muted(),
        ),
        ReportStatus::Failed(at, reason) => (
            texts.format(
                ComparisonText::ReportFailed,
                &[path(at), ("reason", reason.clone().into())],
            ),
            ink::error(),
        ),
    })
}
