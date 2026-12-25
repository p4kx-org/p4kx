// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_dataforge::{DataForge, Guid, JsonLayout, RecordJson, TreeBuilder};
use serde::Serialize;
use serde_json::Value as Json;

use super::{CanvasBindingsError, Selection, serialize_guid};
use crate::{DataForgeEntry, EvidenceStatus};

/// Authored presentation values without a source or completeness assessment.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct BindingValues {
    /// Physical Record position.
    pub record_index: u32,
    /// Record identity for joining incoming references.
    #[serde(serialize_with = "serialize_guid")]
    pub guid: Guid,
    /// Authored Record path.
    pub record_path: String,
    /// Selected canonical Record JSON fields.
    pub declarations: BTreeMap<String, Json>,
    /// Source and dependency assessment status.
    pub evidence: EvidenceStatus,
}

impl BindingValues {
    /// Reads selected canvas fields without tracking origins.
    ///
    /// # Errors
    /// Rejects unbound data, a different Record type or unreadable values.
    pub fn canvas(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        index: u32,
    ) -> Result<Self, CanvasBindingsError> {
        Self::read(entry, forge, index, Selection::Canvas)
    }

    /// Reads all shared style fields without tracking origins.
    ///
    /// # Errors
    /// Rejects unbound data, a different Record type or unreadable values.
    pub fn style(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        index: u32,
    ) -> Result<Self, CanvasBindingsError> {
        Self::read(entry, forge, index, Selection::Style)
    }

    fn read(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        record_index: u32,
        selection: Selection,
    ) -> Result<Self, CanvasBindingsError> {
        let (_, record) = selection.record(entry, forge, record_index)?;
        let tree = TreeBuilder::new().build(&record)?;
        let mut writer = RecordJson::new(JsonLayout::Compact);
        let mut bytes = Vec::new();
        let mut declarations = BTreeMap::new();
        for field in tree
            .root()
            .fields()
            .iter()
            .filter(|field| selection.includes(field.name()))
        {
            bytes.clear();
            writer.write_value(field.value(), &mut bytes)?;
            declarations.insert(field.name().to_owned(), serde_json::from_slice(&bytes)?);
        }
        Ok(Self {
            record_index,
            guid: record.guid(),
            record_path: record.record_path()?.to_owned(),
            declarations,
            evidence: EvidenceStatus::Unassessed,
        })
    }
}
