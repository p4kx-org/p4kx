// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::ReputationRewardAmountDefinition;
use p4kx_export::{
    CatalogOptions, CatalogPublicationMode, CatalogSummary, Filter, build_catalog_from,
};
use p4kx_extraction::{
    Archive, DataForgeEntry, DataForgeOrigin, InputScope, PhysicalSourceKind, SourceEncryption,
    SourceInventory, SourceLocation, SourceUseRole,
};
use serde_json::Value;

use super::{TABLE, TestResult};
use crate::real_archive_catalog_table_parity::{first_difference, project_full_value};

#[path = "real_archive_reputation_reward_source_tests.rs"]
mod tests;

pub(super) struct Rewards {
    rows: BTreeMap<u32, Value>,
    summary: CatalogSummary,
    dataforge_entry: usize,
    marker: Option<bool>,
}

impl Rewards {
    pub(super) fn read(archive: &Archive, entry: &DataForgeEntry) -> TestResult<Self> {
        let DataForgeOrigin::Archive(input) = entry.origin() else {
            return Err("the reward census needs original DataForge Entry identity".into());
        };
        let filter = Filter::new("reputation/");
        let options = CatalogOptions {
            filter: Some(&filter),
            publication_mode: CatalogPublicationMode::DiagnosticPartial,
            ..CatalogOptions::new(UNIX_EPOCH)
        };
        let (json, summary) =
            build_catalog_from(archive, entry, options.with_full_provenance())?.into_parts();
        let mut catalog: Value = serde_json::from_slice(&json)?;
        let Value::Array(values) = catalog
            .pointer_mut(&format!("{TABLE}/rows"))
            .ok_or("the Full Catalog omitted the reward table")?
            .take()
        else {
            return Err("the Full reward table needs a row array".into());
        };
        let mut rows = BTreeMap::new();
        for row in values {
            let index = row
                .pointer("/recordIndex/value")
                .and_then(Value::as_u64)
                .ok_or("an original reward has no owner ordinal")?;
            if rows.insert(u32::try_from(index)?, row).is_some() {
                return Err("the Full producer repeated one original reward owner".into());
            }
        }
        let marker = match entry.origin().encryption() {
            SourceEncryption::Encrypted => Some(true),
            SourceEncryption::Unencrypted => Some(false),
            _ => None,
        };
        Ok(Self {
            rows,
            summary,
            dataforge_entry: input.entry().index(),
            marker,
        })
    }

    pub(super) const fn owner_count(&self) -> usize {
        self.rows.len()
    }

    pub(super) fn verify(
        &self,
        index: u32,
        row: &ReputationRewardAmountDefinition<'_>,
        wire: &Value,
    ) -> TestResult {
        let full = self
            .rows
            .get(&index)
            .ok_or("the Full producer omitted an original reward")?;
        for (name, marker) in [
            ("reputationAmount", row.reputation_amount().origin()),
            ("editorName", row.editor_name().origin()),
        ] {
            let field = full
                .get(name)
                .ok_or("the Full reward lacks an authored field")?;
            if !marker.source_set_complete()
                || marker.contains_encrypted_source() != self.marker
                || !marker.source_uses_refs().is_empty()
                || field.get("sourceSetComplete") != Some(&Value::Bool(true))
                || !payload(
                    field,
                    index,
                    self.dataforge_entry,
                    self.summary.source_inventory(),
                )?
            {
                return Err(
                    format!("reward {name} lost its original selected DataForge owner").into(),
                );
            }
        }
        let mut expected = full.clone();
        project_full_value(&mut expected)?;
        if let Some(location) = first_difference(&expected, wire) {
            return Err(format!("reward markers and original values differ at {location}").into());
        }
        Ok(())
    }
}

fn payload(
    field: &Value,
    owner: u32,
    dataforge: usize,
    inventory: &SourceInventory,
) -> TestResult<bool> {
    let references = field
        .get("sourceUsesRefs")
        .and_then(Value::as_array)
        .ok_or("Full reward source-use references")?;
    let mut matched = false;
    for reference in references {
        let id = reference
            .as_str()
            .ok_or("a reward source-use ID must be text")?;
        let used = inventory
            .iter_uses()
            .find(|used| used.id().as_str() == id)
            .ok_or("a Full reward source-use reference is dangling")?;
        let origin = inventory
            .iter_sources()
            .find(|source| source.id() == used.source())
            .ok_or("a Full reward physical source reference is dangling")?;
        let original = match used.location() {
            SourceLocation::DataForge { record_index, .. } => *record_index == owner,
            SourceLocation::Subresource {
                namespace, indices, ..
            } => namespace == "dataforgeValue" && indices.first() == Some(&u64::from(owner)),
            _ => false,
        };
        matched |= original
            && used.role() == SourceUseRole::Payload
            && used.scope() == InputScope::Payload
            && origin.ancestors().is_empty()
            && match origin.kind() {
                PhysicalSourceKind::ArchiveEntry(entry) => entry.entry_index() == dataforge,
                PhysicalSourceKind::ArchiveEntryProof(entry) => {
                    usize::try_from(entry.entry_index().get()) == Ok(dataforge)
                }
                _ => false,
            };
    }
    Ok(matched)
}
