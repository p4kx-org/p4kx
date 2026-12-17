// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model::{Material, MaterialStatus, Mesh, Model, Node};

#[cfg(test)]
mod tests;

/// Meshes that have no static extent in any instance of a shared model.
pub(super) struct BoundsExclusions<'a> {
    nodes: &'a [Node],
    meshes: &'a [Mesh],
    ordinals: Vec<usize>,
}

fn excluded(nodes: &[Node], mesh: &Mesh, materials: &MaterialStatus) -> bool {
    let Some(library) = materials.library() else {
        return false;
    };
    if mesh.submeshes.is_empty() {
        return false;
    }
    let all = |matches: fn(&Material) -> bool| {
        mesh.submeshes
            .iter()
            .all(|range| library.material(range.material_id).is_some_and(matches))
    };
    all(Material::is_render_to_texture_decal)
        || nodes
            .get(mesh.node)
            .is_some_and(|node| node.name.eq_ignore_ascii_case("bbox_hack"))
            && all(|material| material.shader.eq_ignore_ascii_case("NoDraw"))
}

impl<'a> BoundsExclusions<'a> {
    pub(super) fn new(model: &'a Model, level: u32, materials: &MaterialStatus) -> Self {
        let meshes: &[Mesh] = model.nearest_lod(level).map_or(&[], |lod| &lod.meshes);
        let ordinals = meshes
            .iter()
            .enumerate()
            .filter_map(|(index, mesh)| excluded(&model.nodes, mesh, materials).then_some(index))
            .collect();
        Self {
            nodes: &model.nodes,
            meshes,
            ordinals,
        }
    }

    pub(super) fn retain_shared(&mut self, materials: &MaterialStatus) {
        self.ordinals.retain(|&index| {
            self.meshes
                .get(index)
                .is_some_and(|mesh| excluded(self.nodes, mesh, materials))
        });
    }

    pub(super) fn ordinals(&self) -> &[usize] {
        // Fully suppressed models still reach placement to record whole-piece evidence.
        if self.ordinals.len() == self.meshes.len() {
            &[]
        } else {
            &self.ordinals
        }
    }
}
