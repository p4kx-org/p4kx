// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, Ui};
use p4kx_settings::ModelMaterials;

use super::segments;
use crate::theme::ink;
use crate::widgets::button::{self, Kind, Size};
use crate::{CHARACTER_LODS, CharacterText as T, CharactersTab, Model, Texts};

enum Ask {
    Lod(u32),
    Materials(ModelMaterials),
    Export,
}

/// Shows the toolbar of the Characters tab: the level of detail, how the materials are written
/// and the export, which opens its setup.
pub(super) fn show(ui: &mut Ui, model: &mut Model) {
    let ask = {
        let (tab, texts) = model.characters_with_texts();
        let tab: &CharactersTab = tab;
        ui.spacing_mut().item_spacing = egui::Vec2::splat(ink::gap());
        let settings_width = segments::width(ui, |ui| {
            let _sample = settings(ui, tab, texts);
        });
        let export_width = button::width(ui, Kind::Cta, &texts.get(T::ExportAction));
        let id = ui.make_persistent_id("character-toolbar");
        if settings_width > ui.available_width() {
            let picked = settings(ui, tab, texts);
            export_button(ui, tab, texts).or(picked)
        } else {
            super::panes::toolbar(ui, id, |toolbar| {
                let picked = toolbar.group(Id::unique("settings"), settings_width, |ui| {
                    settings(ui, tab, texts)
                });
                let exported = toolbar.group(Id::unique("export"), export_width, |ui| {
                    export_button(ui, tab, texts)
                });
                exported.or(picked)
            })
        }
    };
    match ask {
        Some(Ask::Lod(level)) => model.characters_mut().set_lod(level),
        Some(Ask::Materials(materials)) => model.characters_mut().set_materials(materials),
        Some(Ask::Export) => {
            model.begin_character_export();
        }
        None => {}
    }
}

fn export_button(ui: &mut Ui, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    let action = texts.get(T::ExportAction);
    button::button(ui, Kind::Cta, Size::Normal, &action, tab.export_available())
        .clicked()
        .then_some(Ask::Export)
}

fn settings(ui: &mut Ui, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    let detail = segments::lod(ui, texts, CHARACTER_LODS, tab.lod()).map(Ask::Lod);
    segments::materials(ui, texts, tab.materials())
        .map(Ask::Materials)
        .or(detail)
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role;
    use egui::{Key, vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use crate::{Language, Model, theme};

    #[test]
    fn reflow_preserves_a_pending_detail_level() {
        let mut window = Harness::builder()
            .with_context_setup(theme::apply)
            .with_size([960.0, 180.0])
            .build_ui_state(super::show, Model::new(Language::German));
        window.run_steps(3);
        window.get_by_role_and_label(Role::RadioButton, "0").focus();
        window.run_steps(2);
        window.key_press(Key::ArrowRight);
        window.run_steps(2);
        window.set_size(vec2(510.0, 180.0));
        window.run_steps(4);
        let pending = window.get_by_role_and_label(Role::RadioButton, "1");
        assert!(pending.accesskit_node().is_focused());
        assert!(
            window
                .get_by_role_and_label(Role::Button, "Exportieren …")
                .rect()
                .top()
                >= pending.rect().bottom()
        );
        window.key_press(Key::Enter);
        window.run_steps(2);
        assert_eq!(window.state().characters().lod(), 1);
    }
}
