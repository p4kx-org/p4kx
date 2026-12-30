// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::task::{self, Status};
use egui::{Align, Layout, Margin, Panel, Ui, UiBuilder, vec2};
use flieder_egui::progress::Task;

use super::archive_picker::{self, Picked};
use super::details::{self, Pane};
use super::search::eyebrow;
use super::{
    Dialog, Requests, comparison_diff, comparison_lists, comparison_schema, comparison_summary,
    comparison_table, panes, record_fields,
};
use crate::theme::desktop::{COMPARISON_PROGRESS_WIDTH, PREVIEW_MIN_HEIGHT, TOOLBAR_PADDING};
use crate::theme::ink;
use crate::theme::tokens::{FS_SM, Weight};
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::frames::{self, px};
use crate::widgets::text::plain;
use crate::widgets::toggle;
use crate::{
    ComparisonSide, ComparisonStage, ComparisonStatus, ComparisonText, Model, RecordChangeText,
    RecordChangeView, Texts,
};

const SIDES: [(ComparisonSide, ComparisonText); 2] = [
    (ComparisonSide::Old, ComparisonText::OldArchive),
    (ComparisonSide::New, ComparisonText::NewArchive),
];

const HEADER: &str = "comparison-header-height";
pub(super) const TOOLBAR: &str = "comparison-toolbar-height";

pub(super) fn minimum_height(ui: &Ui, model: &Model) -> f32 {
    let Some(view) = model.comparison().view() else {
        return 0.0;
    };
    let measured = |key| {
        ui.data(|d| d.get_temp::<f32>(egui::Id::unique(key)))
            .unwrap_or_default()
    };
    let panel = frames::panel().total_margin().sum().y;
    let rows = crate::theme::desktop::row_height() * 2.0;
    let list = measured(TOOLBAR) + rows;
    let result = if comparison_lists::schema_shown(view) {
        PREVIEW_MIN_HEIGHT
    } else if details::narrow(ui) {
        list.max(PREVIEW_MIN_HEIGHT) + details::action_height(ui)
    } else if selection(model).is_some() {
        list + PREVIEW_MIN_HEIGHT + panel + f32::from(panes::GAP_ABOVE.top)
    } else {
        list
    };
    frames::inset().total_margin().sum().y + measured(HEADER) + panel + result
}

/// Shows the Comparison tab: the pickers and levels, the progress, and the result.
pub(super) fn show(ui: &mut Ui, model: &mut Model, requests: &mut Requests, pinned: bool) {
    let top = ui.cursor().top();
    frames::panel()
        .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
        .show(ui, |ui| setup(ui, model, requests));
    if model.comparison().view().is_some() {
        comparison_summary::show(ui, model);
        if !pinned {
            comparison_lists::tabs(ui, model);
        }
        panes::remember_height(ui, HEADER, top);
        let Some(view) = model.comparison().view() else {
            return;
        };
        if comparison_lists::schema_shown(view) {
            frames::panel().show(ui, |ui| comparison_schema::show(ui, model));
            return;
        }
        let records = comparison_lists::records_shown(view);
        if details::narrow(ui) {
            details::show(ui, model, "comparison", selection, |ui, model, pane| {
                frames::panel().show(ui, |ui| match pane {
                    Pane::List => comparison_table::show(ui, model, requests),
                    Pane::Inspector => inspector(ui, model, records),
                });
            });
            return;
        }
        let mut list = ui.available_rect_before_wrap();
        if selection(model).is_some() {
            let fields = Panel::bottom(("comparison", records))
                .frame(frames::panel().outer_margin(panes::GAP_ABOVE))
                .show_separator_line(false)
                .resizable(true)
                .default_size((list.height() / 2.0).floor().max(PREVIEW_MIN_HEIGHT))
                .min_size(PREVIEW_MIN_HEIGHT)
                .show(ui, |ui| inspector(ui, model, records));
            list.max.y = list.max.y.min(fields.response.rect.top());
        }
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            frames::panel().show(ui, |ui| comparison_table::show(ui, model, requests));
        });
    } else {
        empty(ui, model.texts());
    }
}

fn selection(model: &Model) -> Option<egui::Id> {
    let view = model.comparison().view()?;
    if comparison_lists::records_shown(view) {
        view.records()
            .and_then(RecordChangeView::selected)
            .map(|id| egui::Id::unique(("record", id)))
    } else {
        view.selected().map(egui::Id::unique)
    }
}

fn inspector(ui: &mut Ui, model: &mut Model, records: bool) {
    if records {
        record_fields::show(ui, model);
    } else {
        comparison_diff::show(ui, model);
    }
}

fn setup(ui: &mut Ui, model: &mut Model, requests: &mut Requests) {
    ui.spacing_mut().item_spacing = vec2(TOOLBAR_PADDING, TOOLBAR_PADDING);
    let gap = ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - gap) / 2.0).floor();
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        for (side, text) in SIDES {
            let label = model.texts().get(text);
            let current = model.comparison().archive(side);
            if let Some(choice) = archive_picker::show(ui, model, side, &label, current, width) {
                picked = Some((side, choice));
            }
        }
    });
    match picked {
        Some((side, Picked::Archive(path))) => model.comparison_mut().set_archive(side, path),
        Some((side, Picked::ChooseFile)) => requests.dialog = Some(Dialog::ComparisonArchive(side)),
        None => {}
    }
    ui.horizontal_wrapped(|ui| {
        levels(ui, model);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui, model);
        });
    });
    progress(ui, model);
}

fn levels(ui: &mut Ui, model: &mut Model) {
    let texts = model.texts();
    let label = texts.get(ComparisonText::Levels);
    let entries_text = texts.get(ComparisonText::LevelEntries);
    let records_text = texts.get(ComparisonText::LevelRecords);
    let running = model.comparison().is_running();
    let mut levels = model.comparison().levels();
    ui.label(eyebrow(&label));
    toggle::checkbox_if(ui, &mut levels.entries, &entries_text, !running);
    toggle::checkbox_if(ui, &mut levels.records, &records_text, !running);
    if levels != model.comparison().levels() {
        model.comparison_mut().set_levels(levels);
    }
}

fn actions(ui: &mut Ui, model: &mut Model) {
    let texts = model.texts();
    if model.comparison().is_running() {
        let cancel = texts.get(ComparisonText::Cancel);
        if button::button(ui, Kind::Ghost, Size::Normal, &cancel, true).clicked() {
            model.comparison_mut().cancel();
        }
        return;
    }
    let start = texts.get(ComparisonText::Start);
    let enabled = model.comparison().can_start();
    if button::button(ui, Kind::Cta, Size::Normal, &start, enabled).clicked() {
        let ctx = ui.ctx().clone();
        model.comparison_mut().start(move || ctx.request_repaint());
    }
}

fn progress(ui: &mut Ui, model: &Model) {
    let texts = model.texts();
    let name = texts.get(ComparisonText::Start);
    match model.comparison().status() {
        ComparisonStatus::Running(stage) => {
            let status = stage_text(texts, stage);
            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width().min(COMPARISON_PROGRESS_WIDTH));
                task::show(ui, &name, task::phase(&status.label, status.count));
            });
        }
        ComparisonStatus::Cancelled => {
            ui.label(
                plain(texts.get(ComparisonText::Cancelled), FS_SM, Weight::Regular)
                    .color(ink::muted()),
            );
        }
        ComparisonStatus::Failed(reason) => {
            let label = reason.map_or_else(
                || texts.get(ComparisonText::Stopped),
                |reason| {
                    texts.format(
                        ComparisonText::Failed,
                        &[("reason", reason.to_owned().into())],
                    )
                },
            );
            task::show(ui, &name, Task::Failed(&label));
        }
        ComparisonStatus::Idle | ComparisonStatus::Finished(_) => {}
    }
}

fn stage_text(texts: &Texts, stage: ComparisonStage) -> Status {
    match stage {
        ComparisonStage::Opening => Status::waiting(texts.get(ComparisonText::Opening)),
        ComparisonStage::Preparing => Status::waiting(texts.get(ComparisonText::Preparing)),
        ComparisonStage::Comparing { done, total } => Status::records(
            texts,
            ComparisonText::Progress,
            done,
            total,
            ComparisonText::Preparing,
        ),
        ComparisonStage::ComparingRecords { done, total } => Status::records(
            texts,
            RecordChangeText::Progress,
            done,
            total,
            ComparisonText::Preparing,
        ),
    }
}

fn empty(ui: &mut Ui, texts: &Texts) {
    let title = texts.get(ComparisonText::EmptyTitle);
    let hint = texts.get(ComparisonText::EmptyHint);
    super::empty::notice(ui, &title, &hint);
}
