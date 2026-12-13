// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;

use p4kx_gltf::MeshVertexMap;
use p4kx_model::{MaterialStatus, MeshOrigin};

use super::glb_primitive_origins;
use crate::model_geometry_scope::ModelGeometryScope;
use crate::{
    Archive, EntryOrigin, FieldOrigin, FieldPath, InputScope, ModelArchiveSource,
    OriginArtifactBinding, OriginOutputAddress, SourceCoordinateOmission, SourceInput,
    SourceInventory, SourceLocation, SourceScope, SourceUse, SourceUseRole, SourceUses,
    write_origin_companion,
};

/// Collects the original mesh geometry and opened Container inputs of one emitted GLB.
pub struct GlbMeshOrigins {
    uses: SourceUses,
    fields: Vec<(OriginOutputAddress, FieldOrigin)>,
    containers: Vec<SourceUse>,
}

impl Default for GlbMeshOrigins {
    fn default() -> Self {
        Self::new()
    }
}

impl GlbMeshOrigins {
    /// Starts a field-origin capture for one GLB.
    #[must_use]
    pub fn new() -> Self {
        Self::with_uses(SourceUses::with_compact_use_refs())
    }

    /// Starts a capture using expanded source-use references.
    #[must_use]
    pub fn with_expanded_use_refs() -> Self {
        Self::with_uses(SourceUses::new())
    }

    const fn with_uses(uses: SourceUses) -> Self {
        Self {
            uses,
            fields: Vec::new(),
            containers: Vec::new(),
        }
    }

    /// Returns the original registry for additional field projections.
    #[must_use]
    pub const fn source_uses(&self) -> &SourceUses {
        &self.uses
    }

    /// Adds origins for distinct emitted JSON fields captured in this registry.
    pub fn include_json_fields(
        &mut self,
        fields: impl IntoIterator<Item = (FieldPath, FieldOrigin)>,
    ) {
        self.fields.extend(
            fields
                .into_iter()
                .map(|(path, origin)| (OriginOutputAddress::GlbJsonField { path }, origin)),
        );
    }

    /// Retains original Container inputs that were opened to build the scene.
    ///
    /// # Errors
    /// Returns an error if a source observation cannot be registered.
    pub fn observe_containers(&mut self, opened: &[Archive]) -> io::Result<()> {
        for entry in opened.iter().filter_map(Archive::container_input_origin) {
            let source = self
                .payload(&entry)?
                .at_opaque(
                    SourceUseRole::Conversion,
                    SourceCoordinateOmission::Unavailable,
                )
                .map_err(io::Error::other)?;
            self.containers.push(source);
        }
        Ok(())
    }

    /// Captures the geometry contributor to an emitted POSITION accessor count.
    /// The result remains incomplete when the full set of emission operands is unavailable.
    ///
    /// # Errors
    /// Returns an error if an address or observation cannot be registered.
    pub fn observe_mesh(
        &mut self,
        accessor: usize,
        geometry: Option<MeshOrigin>,
        sources: &[ModelArchiveSource],
    ) -> io::Result<()> {
        let scope = mesh_scope(&self.uses, geometry, sources)?;
        self.observe_position(accessor, geometry.zip(scope.as_ref()))
    }

    /// Retains output POSITION and primitive metadata with the placed material library.
    ///
    /// # Errors
    /// Returns an error if an address or original source cannot be registered.
    pub fn observe_mesh_with_primitives(
        &mut self,
        mesh: MeshVertexMap<'_>,
        materials: &MaterialStatus,
        sources: &[ModelArchiveSource],
    ) -> io::Result<()> {
        let scope = mesh_scope(&self.uses, mesh.origin, sources)?;
        self.observe_position(mesh.position_accessor, mesh.origin.zip(scope.as_ref()))?;
        glb_primitive_origins::observe(
            &self.uses,
            scope.as_ref(),
            mesh,
            materials,
            |path, origin| {
                self.fields
                    .push((OriginOutputAddress::GlbJsonField { path }, origin));
            },
        )
    }

    fn observe_position(
        &mut self,
        accessor: usize,
        geometry: Option<(MeshOrigin, &ModelGeometryScope)>,
    ) -> io::Result<()> {
        let contribution = geometry
            .map(|(geometry, scope)| {
                let location = SourceLocation::Subresource {
                    namespace: "modelChunk".into(),
                    indices: vec![geometry.chunk as u64],
                    field: "geometry".into(),
                };
                scope
                    .scope()
                    .at(location, SourceUseRole::Conversion)
                    .map_err(io::Error::other)
            })
            .transpose()?;
        let count_origin = self.uses.origin(contribution.as_slice(), false);

        let path =
            FieldPath::parse(&format!("/accessors/{accessor}/count")).map_err(io::Error::other)?;
        self.fields
            .push((OriginOutputAddress::GlbJsonField { path }, count_origin));
        Ok(())
    }

    fn payload(&self, entry: &EntryOrigin) -> io::Result<SourceScope> {
        self.uses
            .observe(SourceInput::Archive(entry), InputScope::Payload)
            .map_err(io::Error::other)
    }

    /// Freezes the addressed observations and the partial artifact summary.
    ///
    /// # Errors
    /// Returns an error if the physical evidence cannot be frozen.
    pub fn finish(self) -> io::Result<FrozenGlbMeshOrigins> {
        let containers = self.uses.origin(&self.containers, false);
        let artifact = self
            .uses
            .origin_with_origins(
                std::iter::once(&containers).chain(self.fields.iter().map(|(_, origin)| origin)),
                false,
            )
            .map_err(io::Error::other)?;
        Ok(FrozenGlbMeshOrigins {
            inventory: self.uses.freeze().map_err(io::Error::other)?,
            artifact,
            fields: self.fields,
        })
    }
}

fn mesh_scope(
    uses: &SourceUses,
    geometry: Option<MeshOrigin>,
    sources: &[ModelArchiveSource],
) -> io::Result<Option<ModelGeometryScope>> {
    geometry
        .and_then(|geometry| sources.iter().find(|source| source.file() == geometry.file))
        .map_or_else(
            || Ok(None),
            |source| ModelGeometryScope::from_model_read(uses, source),
        )
}

/// Observed GLB geometry fields and their shared physical origin inventory.
#[derive(Debug)]
pub struct FrozenGlbMeshOrigins {
    inventory: SourceInventory,
    artifact: FieldOrigin,
    fields: Vec<(OriginOutputAddress, FieldOrigin)>,
}

impl FrozenGlbMeshOrigins {
    /// Returns the immediate encryption marker of the observed GLB payload.
    #[must_use]
    pub fn artifact_contains_encrypted_source(&self) -> Option<bool> {
        self.artifact.contains_encrypted_source()
    }

    /// Writes a digest-bound companion containing the observed fields.
    ///
    /// # Errors
    /// Returns an error if the companion cannot be serialized or written.
    pub fn write_companion(
        &self,
        writer: &mut dyn io::Write,
        binding: &OriginArtifactBinding,
    ) -> io::Result<()> {
        write_origin_companion(
            writer,
            binding,
            &self.inventory,
            std::iter::once((&OriginOutputAddress::OpaquePayload, &self.artifact)).chain(
                self.fields
                    .iter()
                    .map(|(address, origin)| (address, origin)),
            ),
        )
    }
}
