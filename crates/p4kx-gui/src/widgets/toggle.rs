// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Response, Ui, accesskit::Toggled};
use flieder_egui::inputs::{Choice, Choices, Setting};

/// The state of a checkbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    Off,
    On,
    Mixed,
}

/// Names the mark through AccessKit while the adjacent column supplies visible text.
pub(crate) fn checkbox_cell(ui: &mut Ui, check: Check, label: &str) -> bool {
    let state = match check {
        Check::On => Toggled::True,
        Check::Off => Toggled::False,
        Check::Mixed => Toggled::Mixed,
    };
    let id = ui.next_auto_id();
    let shown = Setting::new(id, "").check_response(ui, state);
    ui.ctx()
        .accesskit_node_builder(shown.response.id, |node| node.set_label(label));
    shown.inner.is_some()
}

/// Shows a checkbox with `text` beside it; returns whether the user toggled `checked`.
pub(crate) fn checkbox(ui: &mut Ui, checked: &mut bool, text: &str) -> Response {
    checkbox_if(ui, checked, text, true)
}

/// Shows a checkbox with `text` beside it, dimmed and without a click when not `enabled`;
/// returns whether the user toggled `checked`.
pub(crate) fn checkbox_if(ui: &mut Ui, checked: &mut bool, text: &str, enabled: bool) -> Response {
    let setting = Setting::new(ui.next_auto_id(), text);
    let shown = ui
        .add_enabled_ui(enabled, |ui| setting.check_response(ui, (*checked).into()))
        .inner;
    if let Some(value) = shown.inner {
        *checked = value;
    }
    shown.response
}

/// Maps a fixed product order to a keyboard group independent of translated labels.
pub(crate) fn radio<T: Copy + Eq>(
    ui: &mut Ui,
    id: &'static str,
    heading: &str,
    selected: T,
    options: &[(T, String, bool)],
) -> Option<T> {
    let current = options.iter().position(|(key, _, _)| *key == selected);
    let choices: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(index, (_, label, enabled))| {
            let item = Choice::new(index, label);
            if *enabled { item } else { item.disabled() }
        })
        .collect();
    let next = Choices::new(ui.make_persistent_id(id), heading, &choices)
        .radio(ui, current.unwrap_or(options.len()))?;
    options.get(next).map(|(key, _, _)| *key)
}

#[cfg(test)]
mod tests {
    use super::{Check, checkbox_cell};
    use egui::accesskit::{Role, Toggled};
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    #[test]
    fn mixed_cell_has_a_name_and_a_separate_activation() {
        let mut host = Harness::builder()
            .with_context_setup(crate::theme::apply)
            .build_ui_state(
                |ui, changed: &mut bool| {
                    *changed |= checkbox_cell(ui, Check::Mixed, "All");
                },
                false,
            );
        host.run();
        let mark = host.get_by_role_and_label(Role::CheckBox, "All");
        assert_eq!(mark.accesskit_node().data().toggled(), Some(Toggled::Mixed));
        mark.click_accesskit();
        host.run();
        assert!(*host.state());
    }
}
