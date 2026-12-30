// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Label, Sense, Ui, vec2};
use flieder_egui::inputs::{Edit, EditEvent};

use super::indicator::warning_icon;
use super::text::plain;
use crate::theme::ink;
use crate::theme::tokens::{FS_XS, REM, Weight};

/// Identifies the inner text input for host focus and selection.
pub(crate) fn editor_id(field: Id) -> Id {
    field.with("editor")
}

/// Keeps the initial value for Escape while the host validates live input.
pub(crate) fn draft(
    ui: &mut Ui,
    id: Id,
    editor: Edit<'_>,
    current: &str,
    limit: Option<usize>,
) -> (Option<String>, bool) {
    let saved = ui.data_mut(|data| data.remove_temp::<(u64, String)>(id));
    let frame = ui.ctx().cumulative_frame_nr();
    let saved = saved
        .filter(|(last, _)| frame.saturating_sub(*last) <= 1)
        .map(|(_, text)| text);
    let initial = saved.as_deref().unwrap_or(current);
    let mut text = current.to_owned();
    let event = editor.show(ui, &mut text, initial);
    if limit.is_some_and(|max| exceeds_limit(&text, max)) {
        text.clear();
        text.push_str(current);
        ui.ctx().request_repaint();
    }
    let changed = text != initial;
    if changed && event.is_none() {
        let saved = saved.unwrap_or_else(|| current.to_owned());
        ui.data_mut(|data| data.insert_temp(id, (frame, saved)));
    }
    (
        (text != current).then_some(text),
        changed && event == Some(EditEvent::Commit),
    )
}

pub(crate) fn exceeds_limit(text: &str, max: usize) -> bool {
    text.len() > max && text.chars().nth(max).is_some()
}

/// The `margin-top` of `.field-error`.
const ERROR_TOP: f32 = 0.4 * REM;
/// The `gap` of `.field-error` between the warning glyph and the text.
const ERROR_GAP: f32 = 0.35 * REM;

/// Shows `text` under a field as `.field-error`: `fs-xs` in `color-danger-text` with a warning
/// glyph in front, a little below the field.
pub(crate) fn error_note(ui: &mut Ui, text: &str) {
    ui.add_space(ERROR_TOP);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = ERROR_GAP;
        let (icon, _) = ui.allocate_exact_size(vec2(FS_XS, FS_XS), Sense::hover());
        warning_icon(ui, icon, ink::error());
        ui.add(Label::new(plain(text, FS_XS, Weight::Regular).color(ink::error())).wrap());
    });
}

#[cfg(test)]
mod tests {
    use egui::{Id, Key, accesskit::Role};
    use egui_kittest::{Harness, kittest::Queryable};
    use flieder_egui::inputs::Edit;

    #[test]
    fn oversized_insert_keeps_the_existing_suffix() {
        let mut host = Harness::builder().build_ui_state(
            |ui, value: &mut String| {
                let id = Id::unique("exclude");
                let field = Edit::new(id, "Filter");
                if let (Some(next), _) = super::draft(ui, id, field, value, Some(5)) {
                    *value = next;
                }
            },
            "*.xml".to_owned(),
        );
        host.get_by_role(Role::TextInput).focus();
        host.run_steps(2);
        host.key_press(Key::Home);
        host.run_steps(2);
        host.get_by_role(Role::TextInput).type_text("ä");
        host.run_steps(3);
        assert_eq!(host.state(), "*.xml");
    }
}
