// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use gltf_json::Root;
use gltf_json::mesh::Semantic;
use gltf_json::validation::Checked::Valid;

use crate::colour_samples;
use crate::instance::{Content, MaterialIds};
use crate::material_index::MaterialIndex;
use crate::materials::Slot;

/// Attaches a separate swatch to each fully mapped package slot without vertex colours.
pub(crate) fn collect(
    root: &Root,
    index: &mut MaterialIndex,
    content: &Content<'_, '_>,
    materials: &[MaterialIds],
) {
    let (Some(tiles), [instance], [ids], None) = (
        content.viewport_tiles,
        content.instances,
        materials,
        content.rig,
    ) else {
        return;
    };
    // All primitives using this material share one Blender viewport colour.
    let excluded: BTreeSet<_> = root
        .meshes
        .iter()
        .flat_map(|mesh| &mesh.primitives)
        .filter(|primitive| {
            !primitive
                .attributes
                .contains_key(&Valid(Semantic::TexCoords(0)))
                || primitive
                    .attributes
                    .contains_key(&Valid(Semantic::Colors(0)))
        })
        .filter_map(|primitive| primitive.material.map(|id| id.value()))
        .collect();
    let mut visited = BTreeSet::new();
    for (usage, id) in ids {
        let id = id.value();
        if excluded.contains(&id)
            || index.inferred_colours.contains(&id)
            || index.static_overlays.contains(&id)
            || !visited.insert(id)
        {
            continue;
        }
        let Some(slot @ Slot::Library(_)) = instance.plan.slot(usage.id) else {
            continue;
        };
        let material = instance.plan.material(slot);
        if let Some(colour) = colour_samples::viewport_colour(material, tiles)
            && colour.iter().all(|c| (0.0..=1.0).contains(c))
        {
            index.swatches.insert(id, colour);
        }
    }
}
