// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;

use serde::Serialize;

use super::{
    ModelBoneOrigins, ModelNodeOrigins, ModelOverviewMeshOrigins, chunk_origins, submesh_origins,
};
use crate::{
    AnimationListing, FieldOrigin, FieldOrigins, FieldPath, ModelSource, ProvenanceMode,
    SourceInventory, SourceUses,
};

#[path = "model_animation_listing_origins.rs"]
mod animation_listing_origins;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ModelFieldOrigins {
    field_origins: FieldOrigins,
    #[serde(skip_serializing_if = "Option::is_none")]
    provenance: Option<SourceInventory>,
}

impl ModelFieldOrigins {
    pub(super) fn capture(
        source: &ModelSource,
        material_ids: &[u16],
        listing: &AnimationListing,
        mode: ProvenanceMode,
    ) -> io::Result<Self> {
        let model = source.model();
        let uses = SourceUses::with_compact_use_refs_for(mode);
        let mut fields = FieldOrigins::new();
        for (level, lod) in model.lods.iter().enumerate() {
            let lod_path = FieldPath::parse(&format!("/lods/{level}")).map_err(io::Error::other)?;
            let mut triangle_uses = Vec::new();
            for index in 0..lod.meshes.len() {
                let path = FieldPath::parse(&format!("/lods/{level}/meshes/{index}"))
                    .map_err(io::Error::other)?;
                triangle_uses.extend(submesh_origins::write_mesh_origins_with_triangle_uses(
                    source,
                    level,
                    index,
                    &path,
                    &uses,
                    &mut fields,
                )?);
            }
            submesh_origins::write_triangle_origin(&lod_path, &uses, &mut fields, &triangle_uses)?;
        }
        let meshes = ModelOverviewMeshOrigins::new(source, &uses);
        fields
            .insert(
                FieldPath::parse("/geometry").map_err(io::Error::other)?,
                meshes.geometry_origin()?,
            )
            .map_err(io::Error::other)?;
        meshes.write_vertices_and_material_ids(material_ids, &mut fields)?;
        for index in 0..model.chunks.len() {
            let path = FieldPath::parse(&format!("/chunks/{index}")).map_err(io::Error::other)?;
            chunk_origins::write_chunk_origins(source, index, &path, &uses, &mut fields)?;
        }
        let nodes = ModelNodeOrigins::capture(source, &uses)?;
        write_rows(
            &mut fields,
            "/nodes",
            model.nodes.len(),
            nodes.collection_origin(),
            |fields, path, index| nodes.write_node(fields, path, index),
        )?;
        nodes.write_material_indices(&mut fields, &model.material_indices)?;
        let bones = ModelBoneOrigins::capture(source, &uses)?;
        write_rows(
            &mut fields,
            "/bones",
            model.bones.len(),
            bones.collection_origin(),
            |fields, path, index| bones.write_bone(fields, path, index),
        )?;
        animation_listing_origins::write(listing, &bones, &uses, &mut fields)?;
        Ok(Self {
            field_origins: fields,
            provenance: (mode == ProvenanceMode::Full)
                .then(|| uses.freeze())
                .transpose()
                .map_err(io::Error::other)?,
        })
    }
}

fn write_rows(
    fields: &mut FieldOrigins,
    pointer: &str,
    count: usize,
    collection: FieldOrigin,
    write: impl Fn(&mut FieldOrigins, &FieldPath, usize) -> io::Result<()>,
) -> io::Result<()> {
    let mut path = FieldPath::parse(pointer).map_err(io::Error::other)?;
    fields
        .insert(path.clone(), collection)
        .map_err(io::Error::other)?;
    for index in 0..count {
        path.push_index(index).map_err(io::Error::other)?;
        write(fields, &path, index)?;
        path.pop();
    }
    Ok(())
}
