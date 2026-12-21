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

pub(crate) fn samples(
    content: &Content<'_, '_>,
    root: &Root,
    layout: &crate::layout::Layout<'_>,
    index: &MaterialIndex,
) -> Vec<crate::SlotSamples> {
    if content.viewport_tiles.is_none() || content.rig.is_some() || content.instances.len() != 1 {
        return Vec::new();
    }
    colour_samples::viewport_faces::collect(root, layout, index)
}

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
    if let Some(&target) = index.inferred_colours.first()
        && index.inferred_colours.len() == 1
        && !excluded.contains(&target)
        && let Some(panels) = instance.plan.preview_panels()
    {
        index.panel_sources = panels
            .map(|slot| panel_material(ids, slot))
            .collect::<Option<Vec<_>>>()
            .map(|sources| (target, sources));
    }
    let mut visited = BTreeSet::new();
    for (usage, id) in ids {
        let id = id.value();
        if excluded.contains(&id) || !index.authored(id) || !visited.insert(id) {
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

fn panel_material(ids: &MaterialIds, slot: u16) -> Option<usize> {
    let mut matching = ids
        .iter()
        .filter(|(usage, _)| usage.id == slot && usage.has_uvs);
    let first = matching.next()?.1;
    matching.all(|(_, id)| id == first).then(|| first.value())
}

#[cfg(test)]
mod tests {
    use gltf_json::Index;

    use super::{MaterialIds, panel_material};
    use crate::layout::{MaterialUse, PrimitiveColour};

    #[test]
    fn panel_source_requires_one_unambiguous_mapped_material() {
        let mut ids = MaterialIds::new();
        let panel = MaterialUse {
            id: 21,
            has_uvs: true,
            flat_colour: PrimitiveColour::Material,
        };
        ids.insert(
            MaterialUse {
                has_uvs: false,
                ..panel
            },
            Index::new(1),
        );
        assert_eq!(panel_material(&ids, panel.id), None);
        ids.insert(panel, Index::new(3));
        assert_eq!(panel_material(&ids, panel.id), Some(3));
        assert_eq!(panel_material(&ids, 22), None);

        let other = MaterialUse {
            flat_colour: PrimitiveColour::Sampled([0; 3]),
            ..panel
        };
        ids.insert(other, Index::new(3));
        assert_eq!(panel_material(&ids, panel.id), Some(3));
        ids.insert(other, Index::new(4));
        assert_eq!(panel_material(&ids, panel.id), None);
    }
}
