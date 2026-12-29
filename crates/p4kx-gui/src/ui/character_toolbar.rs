// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align, Layout, Ui};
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
        let id = ui
            .make_persistent_id("character-toolbar-settings")
            .with(texts.language())
            .with(ink::layout_key(ui));
        let settings_width = ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0);
        let export_width = button::width(ui, Size::Normal, &texts.get(T::ExportAction));
        let needed = settings_width + export_width + ui.spacing().item_spacing.x;
        let beside = needed <= ui.available_width();
        let beside_id = id.with("beside");
        let before = ui.data(|data| data.get_temp::<bool>(beside_id));
        ui.data_mut(|data| data.insert_temp(beside_id, beside));
        if before.is_some_and(|before| before != beside) {
            ui.request_repaint();
        }
        rows(ui, beside, id, tab, texts)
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

/// Shows the settings and the export in one line when `beside`, else the export in a line below.
/// `id` keeps the width the settings take.
fn rows(
    ui: &mut Ui,
    beside: bool,
    id: egui::Id,
    tab: &CharactersTab,
    texts: &Texts,
) -> Option<Ask> {
    let put_settings = |ui: &mut Ui| measured(ui, id, tab, texts);
    let put_export = |ui: &mut Ui| export_button(ui, tab, texts);
    if beside {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let exported = put_export(ui);
                let chosen = ui
                    .with_layout(Layout::left_to_right(Align::Center), put_settings)
                    .inner;
                exported.or(chosen)
            })
            .inner
        })
        .inner
    } else {
        let chosen = put_settings(ui);
        let exported = ui
            .horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), put_export)
                    .inner
            })
            .inner;
        exported.or(chosen)
    }
}

fn export_button(ui: &mut Ui, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    let action = texts.get(T::ExportAction);
    button::button(ui, Kind::Cta, Size::Normal, &action, tab.export_available())
        .clicked()
        .then_some(Ask::Export)
}

/// Shows the settings in one line and remembers the width they take under `id`.
fn measured(ui: &mut Ui, id: egui::Id, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    let shown = ui.horizontal(|ui| {
        ui.set_max_width(f32::INFINITY);
        settings(ui, tab, texts)
    });
    ui.data_mut(|data| data.insert_temp(id, shown.response.rect.width()));
    shown.inner
}

fn settings(ui: &mut Ui, tab: &CharactersTab, texts: &Texts) -> Option<Ask> {
    let detail = segments::lod(ui, texts, CHARACTER_LODS, tab.lod()).map(Ask::Lod);
    segments::materials(ui, texts, tab.materials())
        .map(Ask::Materials)
        .or(detail)
}
