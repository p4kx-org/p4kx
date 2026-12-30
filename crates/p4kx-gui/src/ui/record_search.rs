// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Frame, Label, Layout, Margin, Ui, vec2};
use flieder_egui::i18n::FluentValue;

use super::dataforge_summary::message;
use super::extraction;
use super::filter_text::filter_problem;
use super::record_results::{self, Laid, Note};
use super::search::Search;
use super::wrapped_actions;
use crate::texts::RecordSearchText;
use crate::theme::desktop::{SEARCH_WIDTH, SPINNER_INLINE, TOOLBAR_PADDING};
use crate::theme::ink;
use crate::widgets::frames::{self, px};
use crate::widgets::indicator::spinner;
use crate::widgets::text::hairline_below;
use crate::{
    Browser, DataForgeText, Model, PreviewTab, RecordId, RecordTree, RecordTreeStatus, Text, Texts,
    format,
};

/// Shows the Record search in the list panel: the toolbar with the search field and the
/// Extraction actions, then the matching Records.
pub(super) fn show(ui: &mut Ui, model: &mut Model) {
    let Some(laid) = model
        .browser()
        .and_then(|browser| Some((browser, browser.records()?)))
        .map(|(browser, tree)| Laid::get(ui, model.texts(), browser, tree))
    else {
        return;
    };
    let top = ui.cursor().top();
    let changed = toolbar(ui, model, &laid);
    super::panes::remember_height(ui, super::browse_panels::TOOLBAR, top);
    let Some(browser) = model.browser() else {
        return;
    };
    let Some(tree) = browser.records() else {
        return;
    };
    let picked = body(ui, model.texts(), browser, tree, &laid);
    let ctx = ui.ctx().clone();
    if picked.is_some() {
        model.request_details();
        model.set_preview_tab(PreviewTab::Record);
    }
    let Some(browser) = model.browser_mut() else {
        return;
    };
    if let Some(text) = changed {
        browser.search_records(&text, move || ctx.request_repaint());
    }
    if let Some(id) = picked {
        browser.pick_record(id);
    }
}

fn toolbar(ui: &mut Ui, model: &mut Model, laid: &Laid) -> Option<String> {
    let mut changed = None;
    let toolbar = Frame::NONE
        .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(TOOLBAR_PADDING, TOOLBAR_PADDING);
            let mut stacked = false;
            ui.horizontal(|ui| {
                let label = model.texts().get(RecordSearchText::Label);
                let hint = laid.hint();
                stacked = !extraction::fit_beside(ui, model, SEARCH_WIDTH);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !stacked {
                        extraction::actions(ui, model);
                    }
                    let Some(browser) = model.browser() else {
                        return;
                    };
                    let results = progress(ui, model.texts(), browser, laid);
                    let problem = filter_problem(model.texts(), browser.record_search_text());
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        laid.edit(browser.record_search_text(), |text| {
                            if Search::new(
                                "record-filter",
                                model.texts(),
                                &label,
                                &hint,
                                results.text(),
                            )
                            .show(ui, text, problem.as_deref())
                            .changed()
                            {
                                changed = Some(text.clone());
                            }
                        });
                    });
                });
            });
            if stacked {
                extraction::stacked_actions(ui, model);
            } else {
                wrapped_actions::record(ui.ctx(), false);
            }
        });
    hairline_below(ui, toolbar.response.rect);
    changed
}
fn progress(
    ui: &Ui,
    texts: &Texts,
    browser: &Browser,
    laid: &Laid,
) -> std::sync::Arc<egui::Galley> {
    let searching = browser.is_searching_records();
    let matches = browser.record_matches();
    let note = if searching {
        Note::Searching
    } else {
        Note::Count
    };
    laid.note(ui, note, || match (searching, matches) {
        (true, _) => (texts.get(Text::StatusSearching), ink::accent()),
        (false, Some(matches)) => {
            let count = u64::try_from(matches.len()).unwrap_or(u64::MAX);
            let text = texts.format(
                RecordSearchText::Matches,
                &[
                    ("count", FluentValue::from(count)),
                    ("number", format::number(count, texts.language()).into()),
                ],
            );
            (text, ink::muted())
        }
        (false, None) => (String::new(), ink::muted()),
    })
}

fn body(
    ui: &mut Ui,
    texts: &Texts,
    browser: &Browser,
    tree: &RecordTree,
    laid: &Laid,
) -> Option<RecordId> {
    let searched = !browser.record_search_text().is_empty();
    let loading = matches!(tree.status(), RecordTreeStatus::Loading) && searched;
    let galley = match browser.record_matches() {
        Some(matches) if !matches.is_empty() => {
            return record_results::show(ui, tree, laid, matches);
        }
        Some(_) => laid.note(ui, Note::NoMatches, || {
            (texts.get(RecordSearchText::NoMatches), ink::muted())
        }),
        None if loading => laid.note(ui, Note::Status, || {
            let path = ("path", tree.entry_path().to_owned().into());
            (texts.format(DataForgeText::Loading, &[path]), ink::text())
        }),
        None => laid.note(ui, Note::Prompt, || {
            message(texts, tree.entry_path(), tree.status())
                .unwrap_or_else(|| (texts.get(RecordSearchText::Prompt), ink::muted()))
        }),
    };
    frames::preview_body().show(ui, |ui| {
        ui.horizontal(|ui| {
            if loading {
                spinner(ui, SPINNER_INLINE);
            }
            ui.add(Label::new(galley));
        });
    });
    ui.allocate_space(ui.available_size());
    None
}
