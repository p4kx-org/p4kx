// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{AsIdSalt, Id, Ui};
use flieder_egui::navigation::{Bar, Event, Item};

/// Preserves the product key independently of label translations and visible order.
pub(crate) fn tabs<K: Copy + Eq + AsIdSalt>(
    ui: &mut Ui,
    id: Id,
    name: &str,
    current: K,
    labels: &[(K, String)],
) -> Option<K> {
    let tabs: Vec<_> = labels
        .iter()
        .map(|(key, label)| Item::tab(*key, label))
        .collect();
    match Bar::new(id, name, &tabs).tabs(ui, current) {
        Some(Event::Select(key)) => Some(key),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::theme::{self, Design};
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    #[test]
    fn the_selected_tab_stays_visible_when_the_label_widths_change() {
        use egui_kittest::kittest::{NodeT, Queryable};

        let labels = ["Archiv", "Vergleich", "Inhaltssuche", "Abfragen", "UI"]
            .into_iter()
            .map(str::to_owned)
            .enumerate()
            .collect::<Vec<_>>();
        let mut harness = Harness::builder()
            .with_context_setup(theme::apply)
            .with_size([220.0, 100.0])
            .build_ui_state(
                move |ui, design: &mut Design| {
                    let profile = theme::Profile {
                        design: *design,
                        ..Default::default()
                    };
                    theme::paint(ui, profile, theme::Platform::default(), |ui, _| {
                        super::tabs(
                            ui,
                            ui.make_persistent_id("areas"),
                            "Bereiche",
                            labels.len() - 1,
                            &labels,
                        );
                    });
                },
                Design::Flieder,
            );
        for design in [Design::Flieder, Design::Krt, Design::Flieder] {
            *harness.state_mut() = design;
            harness.run_steps(3);
            let button = harness.get_by_role_and_label(Role::Button, "Bereiche");
            assert_eq!(button.accesskit_node().data().value(), Some("UI"));
            let rect = button.rect();
            assert!(
                rect.width() >= 36.0 && rect.right() <= 220.0,
                "{design:?}: {rect:?}"
            );
        }
    }
}
