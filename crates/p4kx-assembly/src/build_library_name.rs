// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_model::Lod;

use crate::ModelProvider;
use crate::build::{self, Libraries};
use crate::build_models::Loaded;
use crate::flatten::Draft;
use crate::paint_provenance::MaterialPreference;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LibrarySource {
    Override,
    Geometry,
    CharacterDefinition,
    Model,
}

impl LibrarySource {
    pub(crate) const fn uses_model_material(self) -> bool {
        matches!(self, Self::CharacterDefinition | Self::Model)
    }
}

pub(crate) struct Selection<'a> {
    pub(crate) entry: &'a str,
    pub(crate) name: &'a str,
    pub(crate) source: LibrarySource,
}

pub(crate) struct Resolved {
    pub(crate) key: String,
    pub(crate) source: LibrarySource,
}

pub(crate) fn resolve(
    draft: &Draft<'_>,
    loaded: &Loaded,
    level: u32,
    libraries: &mut Libraries,
    provider: &dyn ModelProvider,
) -> Option<Resolved> {
    let selected = choose(draft, loaded)?;
    let key = build::library_key_of(selected.name, selected.entry);
    let primary = Resolved {
        key,
        source: selected.source,
    };
    if primary.source != LibrarySource::Geometry
        || draft.port.is_none()
        || loaded.rig_only
        || loaded.cdf_material.is_some()
    {
        return Some(primary);
    }
    let (Some(name), Some(lod)) = (
        loaded.model.material_library.as_deref(),
        loaded.model.nearest_lod(level),
    ) else {
        return Some(primary);
    };
    if !primary.out_of_range(lod, libraries) || !build::is_prop(draft, Some(loaded), level) {
        return Some(primary);
    }
    let key = build::library_key_of(name, selected.entry);
    let library = libraries
        .entry(key.clone())
        .or_insert_with(|| Arc::new(provider.library_observed(selected.entry, name)));
    if library.status.library().is_some_and(|table| !table.single)
        && !lod.requires_material_fallback(&library.status)
    {
        return Some(Resolved {
            key,
            source: LibrarySource::Model,
        });
    }
    Some(primary)
}

impl Resolved {
    fn out_of_range(&self, lod: &Lod, libraries: &Libraries) -> bool {
        // An explicitly empty slot still belongs to the authored table.
        libraries
            .get(&self.key)
            .and_then(|library| library.status.library())
            .is_some_and(|table| {
                lod.drawable_material_ids()
                    .any(|id| table.material(id).is_none())
            })
    }
}

pub(crate) fn choose<'a>(draft: &'a Draft<'_>, loaded: &'a Loaded) -> Option<Selection<'a>> {
    let (entry, model) = if loaded.rig_only {
        let primary = loaded.attachments.first()?;
        (primary.entry.as_str(), primary.model.as_ref())
    } else {
        (loaded.entry.as_str(), loaded.model.as_ref())
    };
    let geometry = || draft.geometry.and_then(|geometry| geometry.material());
    let model = model.material_library.as_deref();
    let definition = loaded.cdf_material.as_ref().and(model);
    let preference = draft
        .node
        .rendered_paint(draft.geometry)
        .map_or(MaterialPreference::Geometry, |paint| {
            paint.material_preference
        });
    let preferred = match preference {
        MaterialPreference::Geometry => None,
        MaterialPreference::CharacterDefinition => {
            definition.map(|name| (name, LibrarySource::CharacterDefinition))
        }
        MaterialPreference::Model => model.map(|name| (name, LibrarySource::Model)),
    };
    let (name, source) = draft
        .library
        .map(|name| (name, LibrarySource::Override))
        .or(preferred)
        .or_else(|| geometry().map(|name| (name, LibrarySource::Geometry)))
        .or_else(|| definition.map(|name| (name, LibrarySource::CharacterDefinition)))
        .or_else(|| model.map(|name| (name, LibrarySource::Model)))?;
    Some(Selection {
        entry,
        name,
        source,
    })
}
