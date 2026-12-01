// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::ops::Range;

use p4kx_model::{
    CrchMeshSource, Mesh, MeshSubmeshIndexSource, MeshSubmeshSource, ModelChunk, ModelFile,
};

use crate::SourceUseRole::{Conversion, Selector};
use crate::model_geometry_scope::ModelGeometryScope;
use crate::{FieldOrigin, SourceUse};

use super::{
    MeshObservation, MeshWords, ModelOverviewMeshOrigins, TriangleOrigins, WordRun, append_uses,
    source_chunk,
};

impl ModelOverviewMeshOrigins<'_> {
    pub(in crate::model_info) fn mesh_vertex_origin(&self, mesh: &Mesh) -> io::Result<FieldOrigin> {
        let mut inputs = Vec::new();
        if let Some(physics) = mesh.crch_physics_source(&self.source.model().chunks) {
            if let Some(scope) =
                ModelGeometryScope::capture(self.uses, self.source, ModelFile::Model)?
            {
                inputs.push(crch_primitive_use(&scope, physics)?);
                inputs.push(crch_vertex_count_use(&scope, physics)?);
            }
        } else if let Some(chunk) = source_chunk(self.source, mesh)
            && let Some(scope) = ModelGeometryScope::capture(self.uses, self.source, chunk.file)?
        {
            let words = MeshWords::capture(
                mesh,
                chunk,
                MeshObservation {
                    material_ids: Some(&[]),
                    cancel: None,
                    triangles: TriangleOrigins::Omit,
                },
            )?;
            words.vertices.append(&mut inputs, &scope, chunk)?;
        }
        Ok(self.uses.origin(&inputs, false))
    }
}

pub(super) fn crch_primitive_use(
    scope: &ModelGeometryScope,
    source: CrchMeshSource,
) -> io::Result<SourceUse> {
    scope.word(source.primitive_range(), "primitive", Selector)
}

pub(super) fn crch_vertex_count_use(
    scope: &ModelGeometryScope,
    source: CrchMeshSource,
) -> io::Result<SourceUse> {
    scope.word(source.vertex_count_range(), "vertexCount", Conversion)
}

#[derive(Default)]
pub(super) struct IvoVertexInputs {
    header: Option<Range<u64>>,
    index_selection: Vec<WordRun>,
    page_bases: Vec<WordRun>,
    nodes: Vec<WordRun>,
    index_words: Vec<Range<u64>>,
}

impl IvoVertexInputs {
    pub(super) fn record(
        &mut self,
        original: MeshSubmeshSource,
        indices: MeshSubmeshIndexSource,
        stride: u64,
    ) {
        self.header.get_or_insert(indices.header);
        WordRun::push(
            &mut self.index_selection,
            original.index_selection_range(),
            stride,
        );
        WordRun::push(&mut self.page_bases, original.page_base_range(), stride);
        if let Some(range) = indices.node {
            WordRun::push(&mut self.nodes, range, stride);
        }
        if let Some(last) = self.index_words.last_mut()
            && last.start <= indices.words.start
            && indices.words.start <= last.end
        {
            last.end = last.end.max(indices.words.end);
        } else {
            self.index_words.push(indices.words);
        }
    }

    pub(super) fn append(
        self,
        output: &mut Vec<SourceUse>,
        scope: &ModelGeometryScope,
        chunk: &ModelChunk,
    ) -> io::Result<()> {
        if let Some(header) = self.header {
            output.push(scope.word(header, "indexStreamHeader", Selector)?);
        }
        for (field, role, runs) in [
            ("indexSelection", Selector, self.index_selection),
            ("vertexPageBase", Conversion, self.page_bases),
            ("nodeId", Selector, self.nodes),
        ] {
            append_uses(output, scope, chunk, field, role, runs)?;
        }
        for range in self.index_words {
            output.push(scope.word(range, "indexWords", Conversion)?);
        }
        Ok(())
    }
}
