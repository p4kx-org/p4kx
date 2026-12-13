// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_export::catalog_queries::{ContractOccurrence, SourceValueRef};
use p4kx_extraction::{
    DataForgeEntry, DataForgeOrigin, InputScope, PhysicalSourceRef, RecordTree, SourceEncryption,
    SourceInput, SourceLocation, SourceUseDescription, SourceUseRole, SourceUses, SourcedValue,
    Value,
};
use serde::Serialize;
use serde_json::Value as Json;

use super::TestResult;
use super::full_catalog::Catalog;
use super::source::Rows;

#[path = "contract_sdk_physical_sources.rs"]
mod physical;
use crate::real_archive_auto_spawns::original::Locations;
use crate::real_archive_catalog_table_parity::{first_difference, project_full_value};

pub(super) struct Evidence<'read, 'source> {
    marker_source: PhysicalSourceRef,
    full_source: PhysicalSourceRef,
    catalog: &'read Catalog,
    generator: &'read Json,
    pub(super) locations: Locations<'source>,
    uses: BTreeMap<&'read str, &'read SourceUseDescription>,
    owner: u32,
    encrypted: Option<bool>,
    sites: BTreeMap<Slots, usize>,
}

impl<'read, 'source> Evidence<'read, 'source> {
    pub(super) fn read(
        entry: &DataForgeEntry,
        tree: &RecordTree<'source>,
        catalog: &'read Catalog,
        sources: &Rows<'_, 'source>,
    ) -> TestResult<Self> {
        let DataForgeOrigin::Archive(original) = entry.origin() else {
            return Err("original DataForge must belong to the Archive".into());
        };
        let inventory = SourceUses::new();
        let scope = inventory.observe(SourceInput::Archive(original), InputScope::Payload)?;
        let observed = inventory.freeze()?;
        let full_source =
            physical::original_source(&observed, catalog.inventory(), scope.source_ref())?;
        let generator = catalog.generator(tree.record_index())?;
        if generator.get("inputRef").and_then(Json::as_str) != Some(full_source.as_str()) {
            return Err("the Full definition belongs to a different original Entry".into());
        }
        let locations = Locations::read(tree.root());
        let sites = original_sites(sources, &locations)?;
        Ok(Self {
            marker_source: scope.source_ref().clone(),
            full_source,
            catalog,
            generator,
            locations,
            sites,
            owner: tree.record_index(),
            uses: catalog
                .inventory()
                .iter_uses()
                .map(|used| (used.id().as_str(), used))
                .collect(),
            encrypted: match entry.origin().encryption() {
                SourceEncryption::Encrypted => Some(true),
                SourceEncryption::Unencrypted => Some(false),
                _ => None,
            },
        })
    }

    pub(super) const fn source_ref(&self) -> &PhysicalSourceRef {
        &self.marker_source
    }

    pub(super) fn contract(&self, occurrence: &ContractOccurrence) -> TestResult<&Json> {
        let original = self.catalog.contract(occurrence)?;
        if original.pointer("/source/inputRef").and_then(Json::as_str)
            != Some(self.full_source.as_str())
        {
            return Err("the Full contract occurrence cites a foreign original Entry".into());
        }
        Ok(original)
    }

    pub(super) fn arena_value(&self, reference: SourceValueRef) -> TestResult<&Json> {
        self.generator
            .pointer(&format!("/source/values/{}/value", reference.value_index()))
            .ok_or_else(|| "the Full arena omitted the original value occurrence".into())
    }

    pub(super) fn site(&self, occurrence: &ContractOccurrence) -> TestResult<usize> {
        let slots = Slots {
            handler: occurrence.handler().value_index(),
            contract: occurrence.contract().value_index(),
            sub: occurrence.sub_contract().map(SourceValueRef::value_index),
        };
        self.sites.get(&slots).copied().ok_or_else(|| "SDK occurrence does not identify any original handler, contract and sub-contract slots".into())
    }

    pub(super) fn operand(
        &self,
        original: &Value<'source>,
        marker: &SourcedValue<impl Serialize>,
        full: &Json,
    ) -> TestResult {
        let origin = marker.origin();
        if !origin.source_set_complete()
            || !origin.source_uses_refs().is_empty()
            || origin.contains_encrypted_source() != self.encrypted
            || full.get("sourceSetComplete") != Some(&Json::Bool(true))
        {
            return Err(
                "identity source completeness or encryption differs from the original Entry".into(),
            );
        }
        let ordinal = u64::try_from(self.locations.ordinal(original)?)?;
        let mut actual = false;
        let references = full
            .get("sourceUsesRefs")
            .and_then(Json::as_array)
            .ok_or("the Full operand omitted its original source-use list")?;
        for reference in references {
            let id = reference
                .as_str()
                .ok_or("an original source-use ID must be text")?;
            let used = self
                .uses
                .get(id)
                .ok_or("identity has a dangling source-use reference")?;
            if used.source() != &self.full_source
                || used.scope() != InputScope::Payload
                || !matches!(
                    used.role(),
                    SourceUseRole::Payload | SourceUseRole::Selector | SourceUseRole::Conversion
                )
            {
                return Err("identity cites a foreign or noncontributing source".into());
            }
            actual |= matches!(used.location(), SourceLocation::Subresource { namespace, indices, field }
                if namespace == "dataforgeValue" && indices.as_slice() == [u64::from(self.owner), ordinal] && field == "$value");
        }
        if !actual {
            return Err("identity lost its exact original physical value occurrence".into());
        }
        let mut expected = full.clone();
        project_full_value(&mut expected)?;
        if let Some(location) = first_difference(&expected, &serde_json::to_value(marker)?) {
            return Err(format!(
                "the marker operand differs from the original Full value at {location}"
            )
            .into());
        }
        Ok(())
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Slots {
    handler: u64,
    contract: u64,
    sub: Option<u64>,
}

fn original_sites<'source>(
    sources: &Rows<'_, 'source>,
    locations: &Locations<'source>,
) -> TestResult<BTreeMap<Slots, usize>> {
    let mut sites = BTreeMap::new();
    for (index, site) in sources.sites.iter().enumerate() {
        let sub = site
            .sub
            .map(|value| -> TestResult<u64> { Ok(u64::try_from(locations.ordinal(value)?)?) })
            .transpose()?;
        let slots = Slots {
            handler: u64::try_from(locations.ordinal(site.handler)?)?,
            contract: u64::try_from(locations.ordinal(site.contract)?)?,
            sub,
        };
        if sites.insert(slots, index).is_some() {
            return Err("two original rows share the same physical occurrence".into());
        }
    }
    Ok(sites)
}
