// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::ops::Range;

use p4kx_model::{ModelNodeMeshChunk, ModelNodeSelection, ModelNodeSources};

use super::{ModelNodeOrigins, NodeEntryOrigins, selector};
use crate::source_provenance::ChunkHeaderField;
use crate::{FieldOrigin, FieldOrigins, FieldPath, SourceLocation, SourceUse, SourceUseRole};

const WORD_BYTES: u64 = size_of::<u16>() as u64;

impl ModelNodeOrigins<'_> {
    pub(in crate::model_info) fn write_material_indices(
        &self,
        fields: &mut FieldOrigins,
        values: &[u16],
    ) -> io::Result<()> {
        let mut path = FieldPath::parse("/node_material_indices").map_err(io::Error::other)?;
        if let Some(table) = self.material_table(values) {
            let mut selected = self.selection.clone();
            let layout = table.chunk.material_layout();
            selected.push(selector(
                &self.entry,
                "cryEngineNodes",
                "materialLayout",
                vec![table.chunk.index() as u64, layout.start, layout.end],
            )?);
            let mut sequence = selected.clone();
            if !table.bytes.is_empty() {
                sequence.push(table.sequence_site(&self.entry)?);
            }
            place(
                fields,
                &path,
                self.entry.origin_when(&sequence, self.complete),
            )?;
            for index in 0..values.len() {
                path.push_index(index).map_err(io::Error::other)?;
                let mut uses = selected.clone();
                uses.push(table.word_site(&self.entry, index)?);
                place(fields, &path, self.entry.origin_when(&uses, self.complete))?;
                path.pop();
            }
            return Ok(());
        }
        let collection = if values.is_empty() {
            self.empty_material_indices()?
        } else {
            self.entry.origin_when(&[], false)
        };
        place(fields, &path, collection)?;
        for index in 0..values.len() {
            path.push_index(index).map_err(io::Error::other)?;
            place(fields, &path, self.entry.origin_when(&[], false))?;
            path.pop();
        }
        Ok(())
    }

    fn material_table(&self, values: &[u16]) -> Option<MaterialTable<'_>> {
        let bytes = self.sources?.material_indices()?;
        let chunk = self.chunk?;
        (bytes.end - bytes.start == values.len() as u64 * WORD_BYTES)
            .then_some(MaterialTable { bytes, chunk })
    }

    fn empty_material_indices(&self) -> io::Result<FieldOrigin> {
        let sources = self.sources;
        match sources.and_then(ModelNodeSources::selection) {
            Some(ModelNodeSelection::CrCh { .. }) => {
                let format = ChunkHeaderField::Signature
                    .observe(self.entry.scope()?.scope(), SourceUseRole::Selector)
                    .map_err(io::Error::other)?;
                Ok(self.entry.origin_when(&[format], self.complete))
            }
            Some(ModelNodeSelection::NodeMeshCombo { .. })
                if sources.is_some_and(ModelNodeSources::uses_synthetic_root) =>
            {
                Ok(self.entry.origin_when(&self.selection, self.complete))
            }
            _ => Ok(self.entry.origin_when(&[], false)),
        }
    }
}

struct MaterialTable<'a> {
    bytes: Range<u64>,
    chunk: &'a ModelNodeMeshChunk,
}

impl MaterialTable<'_> {
    fn sequence_site(&self, entry: &NodeEntryOrigins<'_>) -> io::Result<SourceUse> {
        self.observe(entry, "materialIndices", None, &self.bytes)
    }

    fn word_site(&self, entry: &NodeEntryOrigins<'_>, index: usize) -> io::Result<SourceUse> {
        let ordinal = index as u64;
        let start = self.bytes.start + ordinal * WORD_BYTES;
        self.observe(
            entry,
            "materialIndex",
            Some(ordinal),
            &(start..start + WORD_BYTES),
        )
    }

    fn observe(
        &self,
        entry: &NodeEntryOrigins<'_>,
        field: &str,
        ordinal: Option<u64>,
        bytes: &Range<u64>,
    ) -> io::Result<SourceUse> {
        let mut indices = vec![self.chunk.index() as u64];
        indices.extend(ordinal);
        indices.extend([bytes.start, bytes.end]);
        entry.subresource(
            SourceLocation::Subresource {
                namespace: "cryEngineNodes".into(),
                field: field.into(),
                indices,
            },
            SourceUseRole::Payload,
        )
    }
}

fn place(fields: &mut FieldOrigins, path: &FieldPath, origin: FieldOrigin) -> io::Result<()> {
    fields
        .insert(path.clone(), origin)
        .map_err(io::Error::other)
}
