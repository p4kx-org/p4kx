// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::io;
use std::ops::Range;

use p4kx_model::{CrchMeshSource, Lod, Mesh, ModelChunk, ModelFile};

use super::submesh_origins::{
    covers_mesh_indices, original_count, original_material, source_chunk,
};
use crate::model_geometry_scope::ModelGeometryScope;
use crate::source_provenance::ChunkHeaderField;
use crate::{
    CancelToken, FieldOrigin, ModelSource, SourceLocation, SourceUse, SourceUseRole, SourceUses,
};

#[path = "model_overview_mesh_fields.rs"]
mod fields;
#[path = "model_topology_origins.rs"]
mod topology;
#[path = "model_overview_vertex_origins.rs"]
mod vertex;

pub use topology::ModelTopologyOrigins;

/// Geometry origins of the displayed model summary.
#[derive(Debug)]
#[non_exhaustive]
pub struct ModelMeshSummaryOrigins {
    /// Counts in the emitted LOD row order.
    pub lod_counts: Vec<ModelLodCountOrigins>,
    /// The material IDs included in the supplied display list.
    pub material_ids: FieldOrigin,
    /// Selection evidence for geometry and the displayed LOD and mesh counts.
    pub topology: ModelTopologyOrigins,
}

/// Proven contributors to the counts derived from one decoded LOD.
#[derive(Debug)]
#[non_exhaustive]
pub struct ModelLodCountOrigins {
    /// The number of vertices retained by the decoder.
    pub vertices: FieldOrigin,
    /// The number of triangles retained by the decoder.
    pub triangles: FieldOrigin,
}

/// Writes retained geometry inputs for model summaries.
pub struct ModelOverviewMeshOrigins<'a> {
    source: &'a ModelSource,
    uses: &'a SourceUses,
}

impl<'a> ModelOverviewMeshOrigins<'a> {
    /// Binds the summary to the model read and its output inventory.
    #[must_use]
    pub const fn new(source: &'a ModelSource, uses: &'a SourceUses) -> Self {
        Self { source, uses }
    }

    /// Returns the selected geometry companion or in-file mesh evidence from this model read.
    ///
    /// # Errors
    /// Returns a source evidence error.
    pub fn geometry_origin(&self) -> io::Result<FieldOrigin> {
        topology::geometry_origin(self.source, self.uses)
    }

    /// Captures counts and the supplied visible material IDs from the same model read.
    ///
    /// # Errors
    /// Returns an interruption or source evidence error.
    pub fn capture_summary(
        &self,
        visible_material_ids: &[u16],
        cancel: &CancelToken,
    ) -> io::Result<ModelMeshSummaryOrigins> {
        let observed = self.observe(MeshObservation {
            material_ids: Some(visible_material_ids),
            cancel: Some(cancel),
            triangles: TriangleOrigins::Observe,
        })?;
        Ok(ModelMeshSummaryOrigins {
            lod_counts: observed.lod_counts,
            material_ids: material_ids_origin(self.uses, observed.materials),
            topology: ModelTopologyOrigins::capture(self.source, self.uses, cancel)?,
        })
    }

    fn observe(&self, observation: MeshObservation<'_>) -> io::Result<OverviewUses> {
        observation.check_cancelled()?;
        let mut materials = BTreeMap::new();
        let mut generated_material = false;
        let mut lod_counts = Vec::with_capacity(self.source.model().lods.len());
        for lod in &self.source.model().lods {
            let counts = self.lod_words(lod, &mut materials, observation)?;
            generated_material |= counts.generated_material;
            lod_counts.push(ModelLodCountOrigins {
                vertices: self.uses.origin(&counts.vertices, false),
                triangles: self.uses.origin(&counts.triangles, false),
            });
        }
        observation.check_cancelled()?;
        if generated_material
            && observation.includes_material(0)
            && let Some(selector) = self.generated_material_selector()?
        {
            materials.entry(0).or_default().push(selector);
        }
        Ok(OverviewUses {
            lod_counts,
            materials,
        })
    }

    fn lod_words(
        &self,
        lod: &Lod,
        materials: &mut BTreeMap<u16, Vec<SourceUse>>,
        observation: MeshObservation<'_>,
    ) -> io::Result<LodCountUses> {
        let mut counts = LodCountUses::default();
        let model = self.source.model();
        for mesh in &lod.meshes {
            observation.check_cancelled()?;
            if let Some(physics) = mesh.crch_physics_source(&model.chunks) {
                if let Some(scope) =
                    ModelGeometryScope::capture(self.uses, self.source, ModelFile::Model)?
                {
                    counts.append_crch(&scope, physics, observation.triangles)?;
                    counts.generated_material |=
                        mesh.submeshes.iter().any(|row| row.material_id == 0);
                }
                continue;
            }
            let Some(chunk) = source_chunk(self.source, mesh) else {
                continue;
            };
            let Some(scope) = ModelGeometryScope::capture(self.uses, self.source, chunk.file)?
            else {
                continue;
            };
            let words = MeshWords::capture(mesh, chunk, observation)?;
            words.vertices.append(&mut counts.vertices, &scope, chunk)?;
            if observation.triangles == TriangleOrigins::Observe
                && covers_mesh_indices(mesh, words.observed_counts)
            {
                append_uses(
                    &mut counts.triangles,
                    &scope,
                    chunk,
                    "indexCount",
                    SourceUseRole::Conversion,
                    words.counts,
                )?;
            }
            for (material, runs) in words.materials {
                append_uses(
                    materials.entry(material).or_default(),
                    &scope,
                    chunk,
                    "materialId",
                    SourceUseRole::Conversion,
                    runs,
                )?;
            }
        }
        Ok(counts)
    }

    fn generated_material_selector(&self) -> io::Result<Option<SourceUse>> {
        let Some(scope) = ModelGeometryScope::capture(self.uses, self.source, ModelFile::Model)?
        else {
            return Ok(None);
        };
        // CrCh physics meshes use a generated material 0. The signature selects that layout.
        ChunkHeaderField::Signature
            .observe(scope.scope(), SourceUseRole::Selector)
            .map(Some)
            .map_err(io::Error::other)
    }
}

struct OverviewUses {
    lod_counts: Vec<ModelLodCountOrigins>,
    materials: BTreeMap<u16, Vec<SourceUse>>,
}

fn material_ids_origin(uses: &SourceUses, materials: BTreeMap<u16, Vec<SourceUse>>) -> FieldOrigin {
    let combined: Vec<_> = materials.into_values().flatten().collect();
    uses.origin(&combined, false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TriangleOrigins {
    Observe,
    Omit,
}

#[derive(Clone, Copy)]
struct MeshObservation<'a> {
    material_ids: Option<&'a [u16]>,
    cancel: Option<&'a CancelToken>,
    triangles: TriangleOrigins,
}

impl MeshObservation<'_> {
    fn includes_material(self, id: u16) -> bool {
        self.material_ids.is_none_or(|ids| ids.contains(&id))
    }

    fn check_cancelled(self) -> io::Result<()> {
        if self.cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }
}

#[derive(Default)]
struct LodCountUses {
    triangles: Vec<SourceUse>,
    vertices: Vec<SourceUse>,
    generated_material: bool,
}

impl LodCountUses {
    fn append_crch(
        &mut self,
        scope: &ModelGeometryScope,
        source: CrchMeshSource,
        triangles: TriangleOrigins,
    ) -> io::Result<()> {
        let primitive = scope.word(
            source.primitive_range(),
            "primitive",
            SourceUseRole::Selector,
        )?;
        if triangles == TriangleOrigins::Observe {
            self.triangles.push(primitive.clone());
            self.triangles.push(scope.word(
                source.triangle_count_range(),
                "triangleCount",
                SourceUseRole::Conversion,
            )?);
        }
        self.vertices.push(primitive);
        self.vertices.push(scope.word(
            source.vertex_count_range(),
            "vertexCount",
            SourceUseRole::Conversion,
        )?);
        Ok(())
    }
}

#[derive(Default)]
struct MeshWords {
    observed_counts: usize,
    counts: Vec<WordRun>,
    vertices: vertex::IvoVertexInputs,
    materials: BTreeMap<u16, Vec<WordRun>>,
}

impl MeshWords {
    fn capture(
        mesh: &Mesh,
        chunk: &ModelChunk,
        observation: MeshObservation<'_>,
    ) -> io::Result<Self> {
        let mut words = Self::default();
        for (index, submesh) in mesh.submeshes.iter().enumerate() {
            observation.check_cancelled()?;
            let Some(original) = mesh.source_submesh(index, chunk) else {
                continue;
            };
            let row = original.range();
            let stride = row.end - row.start;
            if let Some(source) = mesh.source_submesh_indices(index, chunk) {
                words.vertices.record(original, source, stride);
            }
            if observation.triangles == TriangleOrigins::Observe
                && let Some(count) = original_count(Some(original), submesh.index_count)
            {
                words.observed_counts += 1;
                WordRun::push(&mut words.counts, count, stride);
            }
            if observation.includes_material(submesh.material_id)
                && let Some(material) = original_material(Some(original), submesh.material_id)
            {
                WordRun::push(
                    words.materials.entry(submesh.material_id).or_default(),
                    material,
                    stride,
                );
            }
        }
        Ok(words)
    }
}

struct WordRun {
    first: Range<u64>,
    stride: u64,
    count: u64,
}

impl WordRun {
    fn push(runs: &mut Vec<Self>, word: Range<u64>, stride: u64) {
        if let Some(last) = runs.last_mut()
            && last.stride == stride
            && last.stride.checked_mul(last.count).is_some_and(|offset| {
                last.first.start.checked_add(offset) == Some(word.start)
                    && last.first.end.checked_add(offset) == Some(word.end)
            })
        {
            last.count += 1;
        } else {
            runs.push(Self {
                first: word,
                stride,
                count: 1,
            });
        }
    }
}

fn append_uses(
    target: &mut Vec<SourceUse>,
    scope: &ModelGeometryScope,
    chunk: &ModelChunk,
    field: &str,
    role: SourceUseRole,
    runs: Vec<WordRun>,
) -> io::Result<()> {
    for run in runs {
        let source_use = scope
            .scope()
            .at(
                SourceLocation::Subresource {
                    namespace: "model-submesh-words".into(),
                    indices: vec![
                        chunk.index as u64,
                        run.first.start,
                        run.first.end,
                        run.stride,
                        run.count,
                    ],
                    field: field.into(),
                },
                role,
            )
            .map_err(io::Error::other)?;
        target.push(source_use);
    }
    Ok(())
}
