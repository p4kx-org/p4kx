// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use egui::text::{CCursor, CCursorRange, CharIndex};
use egui::text_edit::TextEditState;
use egui::{Id, Key, KeyboardShortcut, Modifiers, PopupKind, ScrollArea, SurrenderFocusOn, Ui};
use flieder_egui::feedback::Bounded;
use flieder_egui::inputs::{Completion, Proposition, Suggestions};

use super::extraction::number;
use crate::query::{CompletionState, Trigger};
use crate::theme::desktop::{QUERY_EDITOR_MAX_ROWS, TEXTAREA_PADDING_Y};
use crate::{Model, QueryText, Texts};

pub(super) fn editor_id() -> Id {
    crate::widgets::field::editor_id(Id::unique("p4kx-query"))
}

fn summary(texts: &Texts, completion: &CompletionState) -> String {
    let Some((shown, _)) = completion.shown() else {
        return String::new();
    };
    if shown.more() > 0 {
        texts.format(
            QueryText::CompletionMore,
            &[
                ("count", shown.more().into()),
                ("number", number(texts, shown.more())),
            ],
        )
    } else {
        super::search::shown(texts, shown.candidates().len())
    }
}

/// Resolves completion keys in the same schema generation that supplied their names.
pub(super) fn show(ui: &mut Ui, model: &mut Model, label: &str, hint: &str) -> bool {
    let id = Id::unique("p4kx-query");
    let editor = editor_id();
    let focused = ui.memory(|m| m.has_focus(editor));
    let asked = focused
        && ui.input_mut(|input| {
            input.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Space))
        });
    let status = summary(model.texts(), model.query().completion());
    let (text, list) = model.query_mut().editing();
    let generation = list.generation();
    let labels = descriptions(list);
    let items: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| Proposition::new((generation, index), label))
        .collect();
    let enter = ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none());
    let before = Id::unique(&*text);
    let intent = suggest(ui, id, label, text, &items, &status);
    let changed = before != Id::unique(&*text);
    let Some(response) = ui.ctx().read_response(editor) else {
        return false;
    };
    let expanded = response.has_focus() && !items.is_empty() && intent.is_none();
    ui.ctx()
        .accesskit_node_builder(editor, |node| node.set_expanded(expanded));
    if text.is_empty() {
        response.clone().on_hover_text(hint);
    }
    match intent {
        Some(Completion::Submit) => {
            list.close();
            return true;
        }
        Some(Completion::Dismiss) => {
            list.dismiss();
            return false;
        }
        Some(Completion::Accept((version, index))) if generation == version && !changed => {
            list.choose(index);
            let line_break = enter && list.active_is_written(text);
            if let Some(mut end) = list.accept(text) {
                if line_break {
                    text.insert(end, '\n');
                    end += 1;
                }
                place_cursor(ui.ctx(), text, end);
                response.request_focus();
                ui.ctx().request_repaint();
            }
            return false;
        }
        _ => {}
    }
    if !response.has_focus() {
        list.close();
        return false;
    }
    refresh(ui, model, &response, asked, changed, generation);
    false
}

fn descriptions(list: &CompletionState) -> Vec<String> {
    list.shown()
        .into_iter()
        .flat_map(|(shown, _)| shown.candidates())
        .map(|candidate| {
            let mut label = crate::shown_line::full_text(candidate.name());
            if let Some(detail) = candidate.detail() {
                label.push_str(" · ");
                label.push_str(&crate::shown_line::full_text(detail));
            }
            label
        })
        .collect()
}

fn suggest(
    ui: &mut Ui,
    id: Id,
    label: &str,
    text: &mut String,
    items: &[Proposition<'_, (u64, usize)>],
    status: &str,
) -> Option<Completion<(u64, usize)>> {
    let rows = f32::from(u16::try_from(QUERY_EDITOR_MAX_ROWS).unwrap_or(u16::MAX));
    let height = ui
        .text_style_height(&egui::TextStyle::Body)
        .mul_add(rows, 2.0 * TEXTAREA_PADDING_Y);
    // egui resolves focus before the suggestion can accept the click.
    let popup = egui::LayerId::new(PopupKind::Popup.order(), id.with("popup"));
    let on_popup = !items.is_empty()
        && ui.input(|input| input.pointer.any_pressed() || input.pointer.any_click())
        && ui
            .ctx()
            .pointer_interact_pos()
            .and_then(|pos| ui.ctx().layer_id_at(pos))
            == Some(popup);
    let previous = on_popup.then(|| {
        ui.ctx().options_mut(|options| {
            std::mem::replace(
                &mut options.input_options.surrender_focus_on,
                SurrenderFocusOn::Never,
            )
        })
    });
    let intent = ScrollArea::vertical()
        .id_salt(id.with("scroll"))
        .max_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            Suggestions::new(id, label).show(ui, text, items, status)
        })
        .inner;
    if let Some(previous) = previous {
        ui.ctx()
            .options_mut(|options| options.input_options.surrender_focus_on = previous);
    }
    intent
}

fn refresh(
    ui: &Ui,
    model: &mut Model,
    response: &egui::Response,
    asked: bool,
    changed: bool,
    generation: u64,
) {
    if let Some(range) =
        TextEditState::load(ui.ctx(), editor_id()).and_then(|state| state.cursor.char_range())
    {
        let cursor = byte_of(model.query().text(), range.primary.index.0);
        let trigger = if asked {
            Trigger::Asked
        } else if changed {
            Trigger::Typed
        } else {
            Trigger::Moved
        };
        if asked || response.gained_focus() || model.query_completion_unprepared() {
            let ctx = ui.ctx().clone();
            model.prepare_query_completion(move || ctx.request_repaint());
        }
        model.update_query_completion(cursor, trigger);
        if model.query().completion().generation() != generation {
            ui.ctx().request_repaint();
        }
    }
}

pub(super) fn diagnostic(ui: &mut Ui, text: &str, span: &Range<usize>) {
    if let Some(range) = shown_span(text, span)
        && let Some(part) = text.get(range)
    {
        let safe = crate::shown_line::full_text(part);
        Bounded::new(&safe, &safe)
            .highlighted()
            .show(ui, ui.available_width());
    }
}

fn place_cursor(ctx: &egui::Context, text: &str, end: usize) {
    let id = editor_id();
    let index = text.get(..end).map_or(0, |before| before.chars().count());
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(CharIndex(index)))));
    state.store(ctx, id);
}

fn byte_of(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(byte, _)| byte)
}

fn shown_span(text: &str, span: &Range<usize>) -> Option<Range<usize>> {
    if span.start > text.len() || !text.is_char_boundary(span.start) {
        return None;
    }
    let end = if span.is_empty() {
        span.start + text.get(span.start..)?.chars().next()?.len_utf8()
    } else {
        span.end.min(text.len())
    };
    text.is_char_boundary(end).then_some(span.start..end)
}

#[cfg(test)]
mod tests {
    use super::shown_span;

    #[test]
    fn diagnostic_exposes_direction_controls_as_text() {
        use egui_kittest::kittest::Queryable;
        let sample = "field\u{202e}";
        let mut host = egui_kittest::Harness::builder().build_ui(|ui| {
            super::diagnostic(ui, sample, &(0..sample.len()));
        });
        host.run();
        host.get_by_label("field\\u{202E}");
        assert!(host.query_by_label(sample).is_none());
    }

    #[test]
    fn a_span_is_marked_as_it_is() {
        assert_eq!(
            shown_span("from Item select mas", &(17..20)),
            Some(17..20),
            "span"
        );
    }

    #[test]
    fn an_empty_span_marks_the_character_at_it() {
        assert_eq!(shown_span("from Ä x", &(5..5)), Some(5..7), "two bytes");
    }

    #[test]
    fn an_empty_span_at_the_end_marks_nothing() {
        assert_eq!(shown_span("from", &(4..4)), None, "end");
    }

    #[test]
    fn a_span_of_another_text_marks_nothing() {
        assert_eq!(shown_span("from Ä", &(6..6)), None, "inside a character");
        assert_eq!(shown_span("from", &(9..12)), None, "beyond the end");
    }
}
