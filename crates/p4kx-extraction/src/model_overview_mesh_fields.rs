// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;

use crate::{FieldOrigins, FieldPath};

use super::{MeshObservation, ModelOverviewMeshOrigins, TriangleOrigins, material_ids_origin};

impl ModelOverviewMeshOrigins<'_> {
    /// Writes the LOD counts and material IDs at the caller's summary paths.
    ///
    /// # Errors
    /// Returns an invalid path, duplicate field, or source evidence error.
    pub fn write(
        &self,
        root: &FieldPath,
        material_ids: &[u16],
        fields: &mut FieldOrigins,
    ) -> io::Result<()> {
        self.write_selected(root, material_ids, fields, TriangleOrigins::Observe)
    }

    pub(in crate::model_info) fn write_vertices_and_material_ids(
        &self,
        material_ids: &[u16],
        fields: &mut FieldOrigins,
    ) -> io::Result<()> {
        self.write_selected(
            &FieldPath::root(),
            material_ids,
            fields,
            TriangleOrigins::Omit,
        )
    }

    fn write_selected(
        &self,
        root: &FieldPath,
        material_ids: &[u16],
        fields: &mut FieldOrigins,
        triangles: TriangleOrigins,
    ) -> io::Result<()> {
        let observed = self.observe(MeshObservation {
            material_ids: Some(material_ids),
            cancel: None,
            triangles,
        })?;
        let mut path = root.clone();
        path.push_field("lods").map_err(io::Error::other)?;
        for (index, origins) in observed.lod_counts.into_iter().enumerate() {
            path.push_index(index).map_err(io::Error::other)?;
            for (name, origin) in [
                (
                    "triangles",
                    (triangles == TriangleOrigins::Observe).then_some(origins.triangles),
                ),
                ("vertices", Some(origins.vertices)),
            ] {
                if let Some(origin) = origin {
                    path.push_field(name).map_err(io::Error::other)?;
                    fields
                        .insert(path.clone(), origin)
                        .map_err(io::Error::other)?;
                    path.pop();
                }
            }
            path.pop();
        }
        let materials = observed.materials;
        path.pop();
        path.push_field("material_ids").map_err(io::Error::other)?;
        for (index, material) in material_ids.iter().enumerate() {
            path.push_index(index).map_err(io::Error::other)?;
            let uses = materials.get(material).map_or(&[][..], Vec::as_slice);
            fields
                .insert(path.clone(), self.uses.origin(uses, false))
                .map_err(io::Error::other)?;
            path.pop();
        }
        fields
            .insert(path, material_ids_origin(self.uses, materials))
            .map_err(io::Error::other)
    }
}
