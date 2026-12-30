// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use egui::text::{CCursor, CCursorRange, CharIndex};
use egui::{Id, Key, KeyboardShortcut, Modifiers, Ui};
use flieder_egui::feedback::Bounded;
use flieder_egui::inputs::{Annotation, Completion, Proposition, SuggestionResponse, Suggestions};

use super::extraction::number;
use crate::query::{CompletionState, Trigger};
use crate::theme::desktop::{QUERY_EDITOR_MAX_ROWS, TEXTAREA_PADDING_Y};
use crate::{Model, QueryText, Texts};

fn editor(label: &str) -> Suggestions<'_> {
    Suggestions::new(Id::unique("p4kx-query"), label)
}

pub(super) fn editor_id() -> Id {
    editor("").target().id()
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
pub(super) fn show(
    ui: &mut Ui,
    model: &mut Model,
    label: &str,
    hint: &str,
    error: Option<&str>,
) -> bool {
    let field = editor(label);
    let target = field.target();
    let asked = target.has_focus(ui.ctx())
        && ui.input_mut(|input| {
            input.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Space))
        });
    let enter = ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none());
    let output = suggest(ui, model, field, error);
    let (text, list) = model.query_mut().editing();
    let generation = list.generation();
    let response = &output.response;
    let changed = response.changed();
    if text.is_empty() {
        response.clone().on_hover_text(hint);
    }
    match output.event {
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
                let index = text[..end].chars().count();
                target.select(ui.ctx(), CCursorRange::one(CCursor::new(CharIndex(index))));
                target.request_focus(ui.ctx());
            }
            return false;
        }
        _ => {}
    }
    if !response.has_focus() {
        list.close();
        return false;
    }
    refresh(ui, model, &output, asked, generation);
    false
}

fn suggest(
    ui: &mut Ui,
    model: &mut Model,
    field: Suggestions<'_>,
    error: Option<&str>,
) -> SuggestionResponse<(u64, usize)> {
    let status = summary(model.texts(), model.query().completion());
    let invalid = model.query().mark();
    let (text, list) = model.query_mut().editing();
    let generation = list.generation();
    let labels = descriptions(list);
    let items: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(index, (label, detail))| {
            let item = Proposition::new((generation, index), label);
            detail.as_ref().map_or(item, |detail| item.detail(detail))
        })
        .collect();
    let rows = f32::from(u16::try_from(QUERY_EDITOR_MAX_ROWS).unwrap_or(u16::MAX));
    let height = ui
        .text_style_height(&egui::TextStyle::Body)
        .mul_add(rows, 2.0 * TEXTAREA_PADDING_Y);
    let problem = invalid.and_then(|span| fragment(text, shown_span(text, &span)?));
    let prefix = list
        .shown()
        .and_then(|(shown, _)| fragment(text, shown.replace()));
    let mark = match (problem.as_ref(), error) {
        (Some((start, expected)), Some(message)) => {
            Some(Annotation::error(*start, expected, message))
        }
        _ => prefix
            .as_ref()
            .map(|(start, expected)| Annotation::highlight(*start, expected)),
    };
    field
        .max_height(height)
        .scroll_to_cursor()
        .annotations(mark.as_slice())
        .show_response(ui, text, &items, &status)
}

fn fragment(text: &str, span: Range<usize>) -> Option<(usize, String)> {
    let expected = text.get(span.clone()).filter(|part| !part.is_empty())?;
    Some((text.get(..span.start)?.chars().count(), expected.to_owned()))
}

fn descriptions(list: &CompletionState) -> Vec<(String, Option<String>)> {
    list.shown()
        .into_iter()
        .flat_map(|(shown, _)| shown.candidates())
        .map(|candidate| {
            (
                crate::shown_line::full_text(candidate.name()),
                candidate.detail().map(crate::shown_line::full_text),
            )
        })
        .collect()
}

fn refresh(
    ui: &Ui,
    model: &mut Model,
    output: &SuggestionResponse<(u64, usize)>,
    asked: bool,
    generation: u64,
) {
    if let Some(range) = output.selection {
        let cursor = byte_of(model.query().text(), range.primary.index.0);
        let trigger = if asked {
            Trigger::Asked
        } else if output.response.changed() {
            Trigger::Typed
        } else {
            Trigger::Moved
        };
        if asked || output.response.gained_focus() || model.query_completion_unprepared() {
            let ctx = ui.ctx().clone();
            model.prepare_query_completion(move || ctx.request_repaint());
        }
        model.update_query_completion(cursor, trigger);
        if model.query().completion().generation() != generation {
            ui.ctx().request_repaint();
        }
    }
}

pub(super) fn diagnostic(ui: &mut Ui, text: &str, span: &Range<usize>) -> bool {
    if let Some(range) = shown_span(text, span)
        && let Some(part) = text.get(range)
    {
        let safe = crate::shown_line::full_text(part);
        Bounded::new(&safe, &safe)
            .highlighted()
            .show(ui, ui.available_width());
        return true;
    }
    false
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
    fn annotation_offsets_count_characters_before_the_replacement() {
        assert_eq!(
            super::fragment("Ä🌱 name", 7..11),
            Some((3, "name".to_owned()))
        );
        assert!(super::fragment("Ä🌱 name", 3..11).is_none());
    }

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
