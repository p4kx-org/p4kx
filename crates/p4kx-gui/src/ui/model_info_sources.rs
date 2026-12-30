// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{Laid, ModelInfoProvenance, Origins, T, source_origin};
use crate::{Text, Texts};
use egui::{Id, Ui};
use flieder_egui::design::Message;
use flieder_egui::feedback::{Property, PropertyEvent};
use flieder_egui::{Action, dialog, status};
use p4kx_extraction::{FieldOrigin, MaterialSummaryDetailOrigin, MaterialSummaryOrigins};

pub(super) fn available(name: T, origins: Origins<'_>) -> bool {
    matches!(name, T::Materials | T::Chunks | T::Animations)
        || fact_origin(name, origins.model).is_some()
}

pub(super) fn fields(
    name: T,
    origins: Origins<'_>,
    mut visit: impl FnMut(T, Option<&FieldOrigin>),
) {
    match name {
        T::Materials => material_origins(
            origins.model.map(ModelInfoProvenance::material_library),
            visit,
        ),
        T::Chunks => chunk_count_origins(origins.model, visit),
        T::Animations => visit(name, origins.animation_count),
        _ => {
            if let Some((field, origin)) = fact_origin(name, origins.model) {
                visit(field, origin);
            }
        }
    }
}

pub(super) fn show(ui: &mut Ui, texts: &Texts, laid: &Laid, origins: Origins<'_>) {
    let title = texts.get(Text::FieldSources);
    let id = ui.make_persistent_id(("model-sources", laid.key.serial));
    let opener = ui.add(Action::link(id, &title));
    let open = opener.clicked() || ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
    let keep = dialog::preview(
        ui,
        &opener,
        open,
        &title,
        texts.shared(Message::Close),
        |ui| {
            let copy = texts.get(Text::PreviewCopy);
            for (index, fact) in laid.facts.iter().enumerate() {
                let row = id.with(index);
                let key = &fact.key.0;
                let value = &fact.value.0;
                let mut property = Property::new(row, key, Some(value), value).copy(&copy, value);
                let source = format!("{title} · {key}");
                if available(fact.name, origins) {
                    property = property.source(&source);
                }
                let mut expanded = ui.data(|d| d.get_temp::<bool>(row)).unwrap_or_default();
                match property.show(ui) {
                    Some(PropertyEvent::Copy(text)) => crate::ui::status::copy(ui, text.to_owned()),
                    Some(PropertyEvent::Source) => {
                        expanded = !expanded;
                        ui.data_mut(|d| d.insert_temp(row, expanded));
                    }
                    _ => {}
                }
                if expanded {
                    details(ui, texts, row, &source, fact.name, origins);
                }
            }
        },
    );
    if open {
        ui.data_mut(|d| d.insert_temp(id, keep));
    }
}

fn details(ui: &mut Ui, texts: &Texts, id: Id, source: &str, name: T, origins: Origins<'_>) {
    let mut notes = Vec::new();
    fields(name, origins, |field, origin| {
        notes.push(format!(
            "{} · {}",
            texts.get(field),
            texts.get(source_origin::label(origin))
        ));
    });
    let messages: Vec<_> = notes.iter().map(String::as_str).collect();
    let height = crate::theme::desktop::row_height()
        * f32::from(u16::try_from(messages.len().max(1)).unwrap_or(u16::MAX));
    ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
        status::details(ui, id.with("sources"), source, &messages);
    });
}

fn fact_origin(
    name: T,
    origins: Option<&ModelInfoProvenance>,
) -> Option<(T, Option<&FieldOrigin>)> {
    let summary = origins.map(ModelInfoProvenance::mesh_summary);
    let topology = summary.map(|summary| &summary.topology);
    let (label, origin) = match name {
        T::Nodes => (name, origins.map(ModelInfoProvenance::node_count)),
        T::Meshes => (name, topology.and_then(|proof| proof.meshes_by_lod.first())),
        T::Lods => (name, topology.map(|proof| &proof.lod_count)),
        T::Geometry => (name, topology.map(|proof| &proof.geometry)),
        T::Bones => (name, origins.map(ModelInfoProvenance::bone_count)),
        T::MaterialIds => (
            T::ListedMaterialIds,
            summary.map(|proof| &proof.material_ids),
        ),

        _ => return None,
    };
    Some((label, origin))
}

fn chunk_count_origins(
    origins: Option<&ModelInfoProvenance>,
    mut visit: impl FnMut(T, Option<&FieldOrigin>),
) {
    let usage = origins.map(ModelInfoProvenance::chunk_usage);
    for (label, origin) in [
        (
            T::ChunksTotal,
            origins.map(ModelInfoProvenance::chunk_total),
        ),
        (T::ChunksRead, usage.map(|origin| &origin.read)),
        (T::ChunksSkipped, usage.map(|origin| &origin.skipped)),
        (T::ChunksUnknown, usage.map(|origin| &origin.unknown)),
    ] {
        visit(label, origin);
    }
}

fn material_origins(
    origins: Option<&MaterialSummaryOrigins>,
    mut visit: impl FnMut(T, Option<&FieldOrigin>),
) {
    if let Some(path) = origins.and_then(|summary| summary.path.as_ref()) {
        visit(T::Materials, Some(path));
    }
    visit(T::MaterialsStatus, origins.map(|summary| &summary.status));
    let (label, origin) = match origins.and_then(|summary| summary.detail.as_ref()) {
        Some(MaterialSummaryDetailOrigin::Single(origin)) => (T::MaterialSingle, origin),
        Some(MaterialSummaryDetailOrigin::Count(origin)) => (T::MaterialCount, origin),
        _ => return,
    };
    visit(label, Some(origin));
}
