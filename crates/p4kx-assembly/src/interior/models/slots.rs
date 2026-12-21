// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{MaterialStatus, Model};

/// Visits material IDs of triangle ranges, including the implicit slot of an unsplit mesh.
pub(super) fn used(model: &Model) -> impl Iterator<Item = u16> {
    model
        .lods
        .iter()
        .flat_map(|lod| &lod.meshes)
        .flat_map(|mesh| {
            let implicit = (mesh.submeshes.is_empty() && mesh.indices.len() >= 3).then_some(0);
            implicit.into_iter().chain(
                mesh.submeshes
                    .iter()
                    .filter(|range| range.index_count >= 3)
                    .map(|range| range.material_id),
            )
        })
}

/// Reports a library's layer failures only on placements that refer to an affected slot.
pub(super) fn problem(status: &MaterialStatus, model: &Model) -> Option<String> {
    let Some(library) = status.library() else {
        return status.problem();
    };
    if library.unresolved_layers.is_empty() {
        return None;
    }
    let affected = used(model)
        .filter_map(|id| library.material(id))
        .any(|material| {
            material.layers.iter().any(|layer| {
                layer.surface.is_none()
                    && layer
                        .attribute("Path")
                        .is_some_and(|path| !path.trim().is_empty())
            })
        });
    if affected {
        status.layer_problem()
    } else {
        None
    }
}
