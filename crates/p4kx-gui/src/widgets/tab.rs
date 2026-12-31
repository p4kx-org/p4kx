// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{AsIdSalt, Id, Ui};
use flieder_egui::icons::Icon;
use flieder_egui::navigation::{Bar, Event, Item};

/// Localised navigation shared by measurement and the selected presentation.
#[must_use]
pub(crate) struct Tabs<'a, K> {
    pub(crate) id: Id,
    pub(crate) name: String,
    items: Vec<Item<'a, K>>,
}

impl<'a, K: Copy + Eq + AsIdSalt> Tabs<'a, K> {
    pub(crate) fn new(id: Id, name: String, labels: &'a [(K, String)]) -> Self {
        let items = labels
            .iter()
            .map(|(key, label)| Item::tab(*key, label))
            .collect();
        Self { id, name, items }
    }

    pub(crate) fn with_icons(id: Id, name: String, labels: &'a [(K, String, Icon)]) -> Self {
        let items = labels
            .iter()
            .map(|(key, label, icon)| Item::tab(*key, label).icon(*icon))
            .collect();
        Self { id, name, items }
    }

    pub(crate) fn bar(&self) -> Bar<'_, K> {
        Bar::new(self.id, &self.name, &self.items)
    }

    pub(crate) fn width(&self, ui: &Ui, current: K) -> f32 {
        self.bar().tabs_width(ui, current)
    }

    pub(crate) fn workspace(&self, ui: &mut Ui, current: K) -> Option<K> {
        selection(self.bar().tabs(ui, current))
    }

    pub(crate) fn panel(&self, ui: &mut Ui, current: K) -> Option<K> {
        selection(self.bar().panel_tabs(ui, current))
    }
}

fn selection<K>(event: Option<Event<K>>) -> Option<K> {
    match event {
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
                        let tabs = super::Tabs::new(
                            ui.make_persistent_id("areas"),
                            "Bereiche".into(),
                            &labels,
                        );
                        tabs.workspace(ui, labels.len() - 1);
                    });
                },
                Design::Flieder,
            );
        for design in [Design::Flieder, Design::Krt, Design::Flieder] {
            *harness.state_mut() = design;
            harness.set_size(egui::vec2(220.0, 100.0));
            harness.run_steps(3);
            let tab = harness.get_by_role_and_label(Role::Tab, "UI");
            assert_eq!(tab.accesskit_node().is_selected(), Some(true), "{design:?}");
            let rect = tab.rect();
            assert!(
                rect.width() >= 36.0 && rect.left() >= 0.0 && rect.right() <= 220.0,
                "{design:?}: {rect:?}"
            );

            harness.set_size(egui::vec2(96.0, 100.0));
            harness.run_steps(3);
            let button = harness.get_by_role_and_label(Role::Button, "Bereiche");
            assert_eq!(
                button.accesskit_node().data().value(),
                Some("UI"),
                "{design:?}"
            );
            let rect = button.rect();
            assert!(
                rect.width() >= 36.0 && rect.left() >= 0.0 && rect.right() <= 96.0,
                "{design:?}: {rect:?}"
            );
        }
    }
}
