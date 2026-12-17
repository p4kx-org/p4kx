// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::ModelArchiveSource;
use p4kx_model::{Model, Transform};

use super::SelectedLibrary;
use crate::assembly::ModelDefinition;
use crate::build_library_name::LibrarySource;
use crate::build_models::Loaded;
use crate::build_place::PlacedPart;
use crate::build_zones::BodyCut;
use crate::flatten::Draft;
use crate::geometry::GeometrySelectors;
use crate::palette::ChosenPalette;
use crate::{AttachedModel, Issue, Part};

#[derive(Default)]
pub(super) struct RenderedGeometry {
    model: Option<Arc<Model>>,
    sources: Arc<[ModelArchiveSource]>,
    definition: ModelDefinition,
    selectors: GeometrySelectors,
}

pub(super) fn rendered_geometry(
    cut: Option<&BodyCut>,
    index: usize,
    draft: &Draft<'_>,
    model: Option<&Loaded>,
    material_source: Option<LibrarySource>,
    issues: &mut Vec<Issue>,
) -> RenderedGeometry {
    let Some(loaded) = model else {
        return RenderedGeometry::default();
    };
    let rendered = cut.map_or_else(
        || Arc::clone(&loaded.model),
        |cut| cut.model_of(index, draft, loaded, issues),
    );
    let sources = model_inputs(loaded, &rendered);
    let selectors = draft
        .geometry
        .map_or_else(GeometrySelectors::default, |geometry| {
            geometry.selectors(material_source == Some(LibrarySource::Geometry))
        });
    RenderedGeometry {
        definition: ModelDefinition::of(loaded, &rendered, material_source),
        model: Some(rendered),
        sources,
        selectors,
    }
}

fn model_inputs(loaded: &Loaded, rendered: &Model) -> Arc<[ModelArchiveSource]> {
    if std::ptr::eq(loaded.model.as_ref(), rendered) {
        Arc::clone(&loaded.archive_sources)
    } else {
        loaded
            .archive_sources
            .iter()
            .filter(|source| source.supplies(rendered))
            .cloned()
            .collect()
    }
}

pub(super) fn build_part(
    draft: &Draft<'_>,
    placement: PlacedPart,
    world: Transform,
    geometry: RenderedGeometry,
    library: SelectedLibrary,
    palette: Option<ChosenPalette>,
    attachments: Vec<AttachedModel>,
) -> Part {
    Part {
        name: draft.name.clone(),
        path: draft.path.clone(),
        guid: draft.node.guid(),
        entity_record_index: if draft.gear.is_none() {
            draft.node.record_index()
        } else {
            None
        },
        class_name: draft.class_name().to_owned(),
        classification: draft
            .gear
            .is_none()
            .then(|| draft.node.classification().clone()),
        landing_gear: placement.gear,
        parent: draft.parent,
        local: placement.local,
        world,
        placement: placement.kind,
        placement_source: placement.port,
        model_placement: placement.nodes,
        geometry: draft.geometry_path().map(str::to_owned),
        model: geometry.model,
        model_archive_sources: geometry.sources,
        model_definition: geometry.definition,
        geometry_selectors: geometry.selectors,
        materials: library.materials,
        palette,
        attachments,
        hidden: draft.hidden,
    }
}
