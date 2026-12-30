// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use egui::{Align, Frame, Label, Layout, Margin, Ui, vec2};

use super::task;
use super::{Dialog, Requests, empty, list_footer, query_editor, query_table};
use crate::theme::desktop::{COMPARISON_PROGRESS_WIDTH, TOOLBAR_PADDING};
use crate::widgets::button::{self, Kind, Size};
use crate::widgets::frames::{self, px};
use crate::widgets::text::hairline_below;
use crate::{Model, QueryExportFormat, QueryResult, QueryStatus, QueryTab, QueryText};
use flieder_egui::navigation::Pagination;
use flieder_egui::progress::Task;

mod notes;
mod saved_dialog;
mod saved_list;

use notes::Notes;
pub(super) use saved_dialog::show as saved_dialog;
use saved_list::SavedAction;

/// Shows the Query tab: the editor with its actions and progress, the error of a Query that
/// cannot run, and the result with its export and pages.
pub(super) fn show(ui: &mut Ui, model: &mut Model, requests: &mut Requests) {
    if model.browser().is_none() {
        let texts = model.texts();
        let title = texts.get(QueryText::EmptyTitle);
        let hint = texts.get(QueryText::EmptyHint);
        empty::notice(ui, &title, &hint);
        return;
    }
    let notes = Notes::get(ui, model.texts(), model.query());
    frames::panel()
        .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
        .show(ui, |ui| {
            editor(ui, model, &notes);
            saved(ui, model);
        });
    frames::panel().show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        results(ui, model, &notes, requests);
    });
}

fn editor(ui: &mut Ui, model: &mut Model, notes: &Notes) {
    ui.spacing_mut().item_spacing = vec2(TOOLBAR_PADDING, TOOLBAR_PADDING);
    let mut run = query_editor::show(
        ui,
        model,
        &notes.label,
        &notes.hint,
        notes.alert.as_ref().map(|message| message.text()),
    );
    if let Some(alert) = &notes.alert {
        let query = model.query();
        let annotated = query
            .mark()
            .is_some_and(|span| query_editor::diagnostic(ui, query.text(), &span));
        if !annotated {
            frames::danger_alert(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(Label::new(Arc::clone(alert)).selectable(true));
            });
        }
    }
    let mut cancel = false;
    let mut save = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let enabled = !model.query().text().trim().is_empty();
            if model.query().is_running() {
                cancel =
                    button::button(ui, Kind::Ghost, Size::Normal, &notes.cancel, true).clicked();
            } else {
                run |= button::button(ui, Kind::Cta, Size::Normal, &notes.run, enabled).clicked();
            }
            let opener = button::button(ui, Kind::Ghost, Size::Normal, &notes.save, enabled);
            if opener.clicked() {
                saved_dialog::opener(ui, opener.id);
                save = true;
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                progress(ui, model.query(), notes);
            });
        });
    });
    if save {
        model.query_mut().begin_save();
    }
    if cancel {
        model.query_mut().cancel();
    } else if run {
        let ctx = ui.ctx().clone();
        model.run_query(move || ctx.request_repaint());
    }
}

/// Shows the saved Queries under the editor and carries out what was done with them.
fn saved(ui: &mut Ui, model: &mut Model) {
    let action = saved_list::show(
        ui,
        model.query().saved(),
        model.texts(),
        model.query().saved_revision(),
    );
    match action {
        Some(SavedAction::Run(index)) => {
            let ctx = ui.ctx().clone();
            model.run_saved(index, move || ctx.request_repaint());
        }
        Some(SavedAction::Rename(index)) => model.query_mut().begin_rename(index),
        Some(SavedAction::Delete(index)) => model.query_mut().begin_delete(index),
        None => {}
    }
}

fn progress(ui: &mut Ui, query: &QueryTab, notes: &Notes) {
    let Some(status) = &notes.status else {
        return;
    };
    let phase = match query.status() {
        QueryStatus::Running(_) => task::phase(status.text(), notes.counted),
        QueryStatus::Failed(_) => Task::Failed(status.text()),
        _ => {
            ui.add(Label::new(Arc::clone(status)).selectable(false));
            return;
        }
    };
    ui.vertical(|ui| {
        ui.set_max_width(ui.available_width().min(COMPARISON_PROGRESS_WIDTH));
        task::show(ui, &notes.run, phase);
    });
}

fn results(ui: &mut Ui, model: &mut Model, notes: &Notes, requests: &mut Requests) {
    let Some(result) = model.query().result() else {
        prompt(ui, notes);
        return;
    };
    let exporting = model.query().is_exporting();
    let cancel_export = export_bar(ui, result, notes, (exporting, requests));
    if let Some(notes::ExportNote::Failure(message)) = &notes.export {
        super::warning_notice::failure(
            ui,
            "query-export-failed",
            message,
            crate::theme::ink::error(),
        );
    }
    let page = footer(ui, result, notes);
    let sort = if result.is_empty() {
        prompt(ui, notes);
        None
    } else {
        let laid = query_table::Laid::get(ui, model.texts(), result);
        query_table::show(ui, result, &laid)
    };
    if cancel_export {
        model.query_mut().cancel_export();
    }
    let Some(result) = model.query_mut().result_mut() else {
        return;
    };
    if let Some(column) = sort {
        result.sort_by(column);
    }
    if let Some(page) = page {
        result.set_page(page);
    }
}

fn prompt(ui: &mut Ui, notes: &Notes) {
    if let Some(prompt) = &notes.prompt {
        frames::preview_body().show(ui, |ui| {
            ui.add(Label::new(Arc::clone(prompt)));
        });
    }
}

/// Shows the export actions and the export note above the table; returns whether the running
/// export was asked to stop.
fn export_bar(
    ui: &mut Ui,
    result: &QueryResult,
    notes: &Notes,
    (exporting, requests): (bool, &mut Requests),
) -> bool {
    let mut cancel = false;
    let bar = Frame::NONE
        .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(TOOLBAR_PADDING, TOOLBAR_PADDING);
            ui.horizontal(|ui| {
                if let Some(notes::ExportNote::Status(export)) = &notes.export {
                    ui.add(Label::new(Arc::clone(export)).selectable(true));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if exporting {
                        cancel = button::button(
                            ui,
                            Kind::Ghost,
                            Size::Normal,
                            &notes.export_cancel,
                            true,
                        )
                        .clicked();
                        return;
                    }
                    let enabled = !result.is_empty();
                    for (format, label) in [
                        (QueryExportFormat::Json, notes.export_json.as_ref()),
                        (QueryExportFormat::Csv, notes.export_csv.as_ref()),
                        (QueryExportFormat::CsvStrict, "CSV (RFC 4180)"),
                    ] {
                        if button::button(ui, Kind::Ghost, Size::Normal, label, enabled).clicked() {
                            requests.dialog = Some(Dialog::QueryExport(format));
                        }
                    }
                });
            });
        });
    hairline_below(ui, bar.response.rect);
    cancel
}

/// Shows the `.list-panel__footer` below the table: the number of Records and the pages;
/// returns the page asked for.
fn footer(ui: &mut Ui, result: &QueryResult, notes: &Notes) -> Option<usize> {
    let mut page = None;
    list_footer::show(ui, "query-footer", |ui| {
        if let Some(count) = &notes.count {
            ui.add(Label::new(Arc::clone(count)).selectable(false));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if result.page_count() > 1 {
                let [first, previous, next, last, status] = &notes.page_names;
                let pages = Pagination::new(
                    ui.make_persistent_id("query-pages"),
                    [first, previous, next, last],
                );
                page = pages
                    .show(ui, result.page() as u64, result.page_count() as u64, status)
                    .and_then(|next| usize::try_from(next).ok());
            }
        });
    });
    page
}
