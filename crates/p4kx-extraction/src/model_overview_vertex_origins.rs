// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::ops::Range;

use p4kx_model::{MeshSubmeshIndexSource, MeshSubmeshSource, ModelChunk};

use crate::SourceUse;
use crate::SourceUseRole::{Conversion, Selector};
use crate::model_geometry_scope::ModelGeometryScope;

use super::{WordRun, append_uses};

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
