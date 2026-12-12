// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::ops::Range;

use p4kx_gltf::{MeshPrimitiveMap, MeshVertexMap, PrimitiveMaterialSource};
use p4kx_model::MaterialStatus;

use crate::model_geometry_scope::ModelGeometryScope;
use crate::{FieldOrigin, FieldPath, SourceUseRole, SourceUses};

pub(crate) fn observe(
    uses: &SourceUses,
    scope: Option<&ModelGeometryScope>,
    mesh: MeshVertexMap<'_>,
    materials: &MaterialStatus,
    mut retain: impl FnMut(FieldPath, FieldOrigin),
) -> io::Result<()> {
    for primitive in mesh.primitives() {
        if let Some(accessor) = primitive.index_accessor {
            let origin = index_origin(uses, scope, primitive)?;
            let path = FieldPath::parse(&format!("/accessors/{accessor}/count"))
                .map_err(io::Error::other)?;
            retain(path, origin);
        }
        if primitive.material_index.is_some() {
            let origin = material_origin(uses, scope, primitive, materials)?;
            let pointer = format!(
                "/meshes/{}/primitives/{}/material",
                mesh.mesh, primitive.primitive
            );
            let path = FieldPath::parse(&pointer).map_err(io::Error::other)?;
            retain(path, origin);
        }
    }
    Ok(())
}

fn index_origin(
    uses: &SourceUses,
    scope: Option<&ModelGeometryScope>,
    primitive: MeshPrimitiveMap,
) -> io::Result<FieldOrigin> {
    match (scope, primitive.original) {
        (Some(scope), Some(source))
            if primitive.index_count == Some(u64::from(source.index_count())) =>
        {
            word_origin(
                uses,
                scope,
                source.index_count_range(),
                "indexCount",
                SourceUseRole::Payload,
                scope.complete,
            )
        }
        _ => Ok(uses.origin(&[], false)),
    }
}

fn material_origin(
    uses: &SourceUses,
    scope: Option<&ModelGeometryScope>,
    primitive: MeshPrimitiveMap,
    materials: &MaterialStatus,
) -> io::Result<FieldOrigin> {
    let (Some(scope), Some(source), PrimitiveMaterialSource::Library(slot)) =
        (scope, primitive.original, primitive.material_source)
    else {
        return Ok(uses.origin(&[], false));
    };
    if usize::from(source.material()) != slot
        || !materials
            .library()
            .is_some_and(|library| !library.single && !library.is_empty_slot(source.material()))
    {
        return Ok(uses.origin(&[], false));
    }
    word_origin(
        uses,
        scope,
        source.material_range(),
        "materialId",
        SourceUseRole::Selector,
        false,
    )
}

fn word_origin(
    uses: &SourceUses,
    scope: &ModelGeometryScope,
    range: Range<u64>,
    field: &str,
    role: SourceUseRole,
    complete: bool,
) -> io::Result<FieldOrigin> {
    let source = scope.word(range, field, role)?;
    Ok(uses.origin(std::slice::from_ref(&source), complete))
}
