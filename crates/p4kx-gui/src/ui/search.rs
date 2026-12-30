// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Frame, Id, Layout, Margin, Ui, vec2};

use super::filter_text::filter_problem;
use super::{extraction, wrapped_actions};
use crate::theme::desktop::{SEARCH_WIDTH, TOOLBAR_PADDING};
use crate::theme::ink;
use crate::theme::tokens::{FS_2XS, TRACKING_OVERLINE, Weight};
use crate::widgets::frames::px;
use crate::widgets::text::{caps, hairline_below};
use crate::{Model, Text, Texts};
use flieder_egui::design::ControlRole;
use flieder_egui::{Action, ControlLayout, Field, SearchEvent};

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
    let label = texts.get(Text::SearchLabel);
    let hint = texts.get(Text::SearchHint);
    let filters = eyebrow(&texts.get(Text::QuickFilters));
    let problem = filter_problem(texts, &text);
    let results = if browser.is_searching() {
        texts.get(Text::StatusSearching)
    } else {
        shown(texts, browser.view_len())
    };
    let search = Search::new("archive-filter", texts, &label, &hint, &results);
    let mut changed = false;
    let toolbar = Frame::NONE
        .inner_margin(Margin::same(px(TOOLBAR_PADDING)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(TOOLBAR_PADDING, TOOLBAR_PADDING);
            let mut stacked = false;
            ui.horizontal(|ui| {
                stacked = !extraction::fit_beside(ui, model, SEARCH_WIDTH);
                if stacked {
                    changed |= search.show(ui, &mut text, problem.as_deref()).changed();
                    return;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    extraction::actions(ui, model);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        changed |= search.show(ui, &mut text, problem.as_deref()).changed();
                    });
                });
            });
            if stacked {
                extraction::stacked_actions(ui, model);
            } else {
                wrapped_actions::record(ui.ctx(), false);
            }
            changed |= quick_filters(ui, filters, &mut text);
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

fn quick_filters(ui: &mut Ui, label: egui::RichText, text: &mut String) -> bool {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        let mut changed = false;
        for chip in QUICK_FILTERS {
            let active = text == chip;
            let action = Action::toggle(ui.make_persistent_id(chip), chip, active);
            if ui.add(action).clicked() {
                text.clear();
                if !active {
                    text.push_str(chip);
                }
                changed = true;
            }
        }
        changed
    })
    .inner
}

pub(super) fn eyebrow(text: &str) -> egui::RichText {
    caps(text, FS_2XS, Weight::Bold, TRACKING_OVERLINE).color(ink::muted())
}

pub(super) fn shown(texts: &Texts, count: usize) -> String {
    texts.format(
        Text::SearchMatches,
        &[("number", extraction::number(texts, count))],
    )
}

pub(super) struct Search<'a> {
    id: Id,
    label: &'a str,
    hint: &'a str,
    clear: String,
    results: &'a str,
}

impl<'a> Search<'a> {
    pub(super) fn new(
        id: &'static str,
        texts: &Texts,
        label: &'a str,
        hint: &'a str,
        results: &'a str,
    ) -> Self {
        Self {
            id: Id::unique(id),
            label,
            hint,
            results,
            clear: texts.get(Text::SearchClear),
        }
    }

    pub(super) fn show(
        &self,
        ui: &mut Ui,
        draft: &mut String,
        problem: Option<&str>,
    ) -> egui::Response {
        let status = self.results;
        let clear = Action::new(self.id.with("clear"), &self.clear).width(ui);
        let measure = |label: &str| {
            egui::WidgetText::from(label)
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Body,
                )
                .size()
                .x
                .ceil()
        };
        let layout = ControlLayout::new(ui, ControlRole::Search);
        let space = ui.spacing().item_spacing.x;
        let reserved = 3.0_f32.mul_add(space, clear + measure(self.label) + measure(status))
            + layout.minimum.x;
        let available = ui.available_width();
        let compact = available < reserved + layout.minimum.x;
        let width = if compact {
            available
        } else {
            available - reserved
        };
        let draw = |ui: &mut Ui| {
            ui.spacing_mut().text_edit_width = width;
            let response =
                Field::search_response(ui, self.id, self.label, draft, &self.clear, status);
            let mut field = response.response;
            if response.inner == Some(SearchEvent::Changed) {
                field.mark_changed();
            }
            field.on_hover_text(problem.unwrap_or(self.hint))
        };
        let response = if compact {
            ui.vertical(draw).inner
        } else {
            ui.horizontal_wrapped(draw).inner
        };
        if let Some(reason) = problem {
            let warning =
                super::warning_notice::failure_response(ui, self.id.with("problem"), reason);
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_invalid(egui::accesskit::Invalid::True);
                node.set_error_message(warning.id.accesskit_id());
            });
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;
    use egui::{Key, accesskit::Role};
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn escape_and_clear_return_focus_to_the_live_search() {
        for language in [Language::German, Language::BritishEnglish] {
            let texts = Texts::new(language);
            let name = texts.get(Text::SearchLabel);
            let hint = texts.get(Text::SearchHint);
            let mut host = Harness::builder().build_ui_state(
                |ui, state: &mut (String, usize)| {
                    let results = shown(&texts, usize::from(state.0.is_empty()));
                    let search = Search::new("live-search", &texts, &name, &hint, &results);
                    state.1 += usize::from(search.show(ui, &mut state.0, None).changed());
                },
                (String::from("missing"), 0),
            );
            assert!(
                host.query_by_role_and_label(Role::Status, &shown(&texts, 0))
                    .is_some()
            );
            host.get_by_role_and_label(Role::SearchInput, &name).focus();
            host.run();
            host.key_press(Key::Escape);
            host.run();
            assert_eq!(host.state().0, "");
            assert!(host.get_by_role(Role::SearchInput).is_focused());
            host.state_mut().0.push_str("again");
            host.run();
            host.get_by_label(&texts.get(Text::SearchClear)).click();
            host.run();
            assert_eq!(host.state(), &(String::new(), 2));
            assert!(host.get_by_role(Role::SearchInput).is_focused());
        }
    }
}
