// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{Lod, Mesh, Model, Submesh};
use crate::{MaterialStatus, MeshOrigin};

impl Model {
    /// Returns the material IDs the submeshes of every level of detail use, ascending.
    #[must_use]
    pub fn material_ids(&self) -> Vec<u16> {
        let mut ids: Vec<u16> = self
            .lods
            .iter()
            .flat_map(|lod| &lod.meshes)
            .flat_map(|mesh| &mesh.submeshes)
            .map(|submesh| submesh.material_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}

impl Lod {
    /// Returns the material IDs of geometry-bearing submeshes in mesh order, with repeats.
    pub fn drawable_material_ids(&self) -> impl Iterator<Item = u16> + '_ {
        self.meshes.iter().flat_map(|mesh| {
            mesh.submeshes
                .iter()
                .filter_map(|submesh| mesh.submesh_indices(submesh).map(|_| submesh.material_id))
        })
    }

    /// Returns whether one of this level's drawable material IDs requires a fallback.
    #[must_use]
    pub fn requires_material_fallback(&self, materials: &MaterialStatus) -> bool {
        let library = materials.library();
        self.drawable_material_ids().any(|id| {
            library
                .is_none_or(|library| library.material(id).is_none() || library.is_empty_slot(id))
        })
    }
}

fn avoids_repairs(indices: &[u32], repairs: &[u32]) -> bool {
    repairs.is_empty()
        || indices
            .iter()
            .all(|index| repairs.binary_search(index).is_err())
}

impl Mesh {
    /// Returns the physical IVO source that supplied the mesh's stream vertices.
    #[must_use]
    pub const fn origin(&self) -> Option<MeshOrigin> {
        self.origin
    }

    /// Checks primary UVs for a nonempty slice of this mesh's triangle indices.
    /// Pass mesh-local indices before applying any vertex offset.
    #[must_use]
    pub fn has_intact_primary_uvs(&self, indices: &[u32]) -> bool {
        if indices.is_empty()
            || self.uvs.len() != self.positions.len()
            || self.non_finite_primary_uvs != self.repaired_primary_uvs.len()
        {
            return false;
        }
        avoids_repairs(indices, &self.repaired_primary_uvs)
    }

    /// Checks that both decoded UV sets cover these mesh-local indices without repairs.
    #[must_use]
    pub fn has_intact_uv_pair(&self, indices: &[u32]) -> bool {
        self.second_uvs
            .as_ref()
            .is_some_and(|uvs| uvs.len() == self.positions.len())
            && self.has_intact_primary_uvs(indices)
            && self.non_finite_uvs
                == self.repaired_primary_uvs.len() + self.repaired_secondary_only_uvs.len()
            && avoids_repairs(indices, &self.repaired_secondary_only_uvs)
    }

    /// Returns the nonempty index range of this submesh when the mesh carries geometry.
    #[must_use]
    pub fn submesh_indices(&self, submesh: &Submesh) -> Option<&[u32]> {
        let end = submesh.first_index.checked_add(submesh.index_count)?;
        self.indices
            .get(submesh.first_index..end)
            .filter(|indices| !self.positions.is_empty() && !indices.is_empty())
    }
}
