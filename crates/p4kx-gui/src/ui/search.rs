// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Frame, Id, Layout, Margin, Rect, TextEdit, Ui, pos2, vec2};

use super::filter_text::filter_problem;
use super::{extraction, wrapped_actions};
use crate::theme::desktop::{
    ICON, SEARCH_ICON_INSET, SEARCH_PADDING_LEFT, SEARCH_WIDTH, TOOLBAR_PADDING,
};
use crate::theme::ink;
use crate::theme::tokens::{FS_2XS, TRACKING_OVERLINE, Weight};
use crate::widgets::frames::px;
use crate::widgets::text::{caps, hairline_below};
use crate::widgets::{field, indicator};
use crate::{Model, Text};
use flieder_egui::design::ControlRole;
use flieder_egui::{Action, ControlLayout};

/// The Filters the quick-filter chips apply.
const QUICK_FILTERS: [&str; 5] = ["*.xml", "*.dds", "*.dcb", "Game2.dcb", "aurora"];

/// Shows the toolbar of the list panel: the search field, the Extraction actions and the quick
/// filters.
pub(super) fn show(ui: &mut Ui, model: &mut Model) {
    let Some(browser) = model.browser() else {
        return;
    };
    let mut text = browser.search_text().to_owned();
    let texts = model.texts();
    let label = eyebrow(&texts.get(Text::SearchLabel));
    let hint = texts.get(Text::SearchHint);
    let filters = eyebrow(&texts.get(Text::QuickFilters));
    let problem = filter_problem(texts, &text);
    let mut changed = false;
    let toolbar = Frame::NONE
        .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(TOOLBAR_PADDING, TOOLBAR_PADDING);
            let mut stacked = false;
            ui.horizontal(|ui| {
                let label = ui.label(label);
                stacked = !extraction::fit_beside(ui, model, SEARCH_WIDTH);
                if stacked {
                    changed |= filter_field(ui, &mut text, (&hint, label.id), problem.as_deref());
                    return;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    extraction::actions(ui, model);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        changed |=
                            filter_field(ui, &mut text, (&hint, label.id), problem.as_deref());
                    });
                });
            });
            if stacked {
                extraction::stacked_actions(ui, model);
            } else {
                wrapped_actions::record(ui.ctx(), false);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(filters);
                for chip in QUICK_FILTERS {
                    let active = text == chip;
                    let action = Action::toggle(ui.make_persistent_id(chip), chip, active);
                    if ui.add(action).clicked() {
                        text = if active {
                            String::new()
                        } else {
                            chip.to_owned()
                        };
                        changed = true;
                    }
                }
            });
        });
    hairline_below(ui, toolbar.response.rect);
    if !changed {
        return;
    }
    let ctx = ui.ctx().clone();
    if let Some(browser) = model.browser_mut() {
        browser.search(&text, move || ctx.request_repaint());
    }
}

pub(super) fn eyebrow(text: &str) -> egui::RichText {
    caps(text, FS_2XS, Weight::Bold, TRACKING_OVERLINE).color(ink::muted())
}

pub(super) fn field(ui: &mut Ui, text: &mut String, hint: &str, label: Id) -> bool {
    field_response(ui, text, hint, label).changed()
}

/// Shows the search field of a Filter like [`field`]; with a `problem` the frame is that of an
/// error and the text appears on hover.
pub(super) fn filter_field(
    ui: &mut Ui,
    text: &mut String,
    (hint, label): (&str, Id),
    problem: Option<&str>,
) -> bool {
    let response = edit(ui, text, hint, label, problem.is_some());
    let changed = response.changed();
    if let Some(problem) = problem {
        response.on_hover_text(problem);
    }
    changed
}

/// Shows the search field like [`field`] and returns its response.
pub(super) fn field_response(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    label: Id,
) -> egui::Response {
    edit(ui, text, hint, label, false)
}

fn edit(ui: &mut Ui, text: &mut String, hint: &str, label: Id, refused: bool) -> egui::Response {
    let bloom = field::bloom_slot(ui);
    let frame = field::frame_slot(ui);
    let layout = ControlLayout::new(ui, ControlRole::Search);
    let edit = TextEdit::singleline(text)
        .hint_text(
            egui::RichText::new(hint)
                .font(layout.font.clone())
                .italics(),
        )
        .font(layout.font)
        .frame(Frame::NONE.inner_margin(Margin {
            left: px(SEARCH_PADDING_LEFT),
            right: px(TOOLBAR_PADDING),
            top: 0,
            bottom: 0,
        }))
        .min_size(vec2(
            SEARCH_WIDTH.min(ui.available_width()),
            layout.minimum.y,
        ))
        .desired_width(ui.available_width())
        .align(egui::Align2::LEFT_CENTER);
    let response = ui.add(edit).labelled_by(label);
    if refused {
        field::paint_error_frame(ui, frame, response.rect);
    } else {
        field::paint_frame(ui, frame, response.rect, response.has_focus());
    }
    if response.has_focus() {
        field::paint_bloom(ui, bloom, response.rect);
    }
    let icon = Rect::from_min_size(
        pos2(
            response.rect.left() + SEARCH_ICON_INSET,
            response.rect.center().y - ICON / 2.0,
        ),
        vec2(ICON, ICON),
    );
    indicator::search_icon(ui, icon, ink::muted());
    response
}
