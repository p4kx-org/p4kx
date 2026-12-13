// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::component_definitions::{
    ComponentDefinitionSnapshot, ConsumableSubtype, DamageResistanceMacro,
    MiningLaserGlobalDefinition,
};
use p4kx_export::catalog_queries::{
    CanonicalRecordHeader, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, Build, DataForge, DataForgeEntry, RecordTree};
use serde::Serialize;
use serde_json::Value;

use super::{Evidence, TestResult, selection, values};
use crate::authored_component_witness::{compare_marker_row, read_scoped_full_catalog};
use crate::real_archive_catalog_table_parity::{Origins, require_marker_inventory};
use crate::real_archive_item_components::cell as field;
use crate::real_archive_item_durability::{Trace, indexed, rows};

#[cfg(test)]
#[path = "definition_sdk_linked_marker_test.rs"]
mod tests;

pub(crate) fn verify_linked_tool_definitions<'source>(
    sdk: &ParsedCatalogQueries<'_>,
    archive: &Archive,
    entry: &DataForgeEntry,
    forge: &'source DataForge<'source>,
    build: &'source Build,
    globals: impl IntoIterator<Item = u32>,
    subtypes: impl IntoIterator<Item = u32>,
) -> TestResult {
    let source = DefinitionEvidence::new(archive, entry, forge, build)?;
    for index in globals {
        sdk.with_mining_laser_globals(
            CatalogRecordSelection::RecordIndex(index),
            None,
            |snapshot| {
                source.verify(
                    &snapshot,
                    index,
                    &MINING,
                    MiningLaserGlobalDefinition::source,
                    values::mining_with_source,
                )
            },
        )??;
    }
    for index in subtypes {
        sdk.with_consumable_subtypes(
            CatalogRecordSelection::RecordIndex(index),
            None,
            |snapshot| {
                source.verify(
                    &snapshot,
                    index,
                    &SUBTYPE,
                    ConsumableSubtype::source,
                    |row, full, tree, trace| {
                        values::text_with_source(
                            row.type_name(),
                            field(full, "typeName")?,
                            tree.field("typeName"),
                            trace,
                        )
                    },
                )
            },
        )??;
    }
    Ok(())
}

pub(super) struct DefinitionTable {
    family: &'static str,
    rows: &'static str,
    header: &'static str,
}

pub(super) const MINING: DefinitionTable = DefinitionTable {
    family: selection::MINING_LASER_GLOBAL,
    rows: "/definitions/miningLaserGlobals/rows",
    header: "/source",
};

pub(super) const ARMOR: DefinitionTable = DefinitionTable {
    family: selection::DAMAGE_RESISTANCE_MACRO,
    rows: "/definitions/damageResistanceMacros/rows",
    header: "/source",
};

pub(super) const TURRET: DefinitionTable = DefinitionTable {
    family: selection::TURRET_HEALTH_MODIFIER,
    rows: "/definitions/turretHealthModifiers/rows",
    header: "/source",
};

pub(super) const CONSUMABLE: DefinitionTable = DefinitionTable {
    family: selection::CONSUMABLE_TYPE,
    rows: "/definitions/consumableTypes/rows",
    header: "",
};

pub(super) const SUBTYPE: DefinitionTable = DefinitionTable {
    family: selection::CONSUMABLE_SUBTYPE,
    rows: "/definitions/consumableSubtypes/rows",
    header: "",
};

pub(crate) struct DefinitionEvidence<'source, 'archive> {
    evidence: Evidence<'source>,
    archive: &'archive Archive,
    entry: &'archive DataForgeEntry,
}

impl<'source, 'archive> DefinitionEvidence<'source, 'archive> {
    pub(crate) fn new(
        archive: &'archive Archive,
        entry: &'archive DataForgeEntry,
        forge: &'source DataForge<'source>,
        build: &'source Build,
    ) -> TestResult<Self> {
        Ok(Self {
            evidence: Evidence::new(forge, entry.origin(), build)?,
            archive,
            entry,
        })
    }

    pub(crate) fn verify_resistance<'sdk>(
        &self,
        snapshot: &ComponentDefinitionSnapshot<'sdk, DamageResistanceMacro<'sdk>>,
        index: u32,
        compare: impl FnOnce(&Value, &RecordTree<'source>, &Trace<'_, 'source>) -> TestResult,
    ) -> TestResult {
        self.verify(
            snapshot,
            index,
            &ARMOR,
            DamageResistanceMacro::source,
            |_, full, tree, trace| compare(full, tree, trace),
        )
    }
    pub(super) fn verify<'sdk, Row: Serialize>(
        &self,
        snapshot: &ComponentDefinitionSnapshot<'sdk, Row>,
        index: u32,
        table: &DefinitionTable,
        header: impl for<'row> FnOnce(&'row Row) -> &'row CanonicalRecordHeader<'sdk>,
        compare: impl FnOnce(&Row, &Value, &RecordTree<'source>, &Trace<'_, 'source>) -> TestResult,
    ) -> TestResult {
        require_marker_inventory(snapshot.source_inventory())?;
        let (row, tree) = self
            .evidence
            .checked_row(snapshot, index, table.family, header)?;
        let (catalog, summary) = read_scoped_full_catalog(
            self.archive,
            self.entry,
            self.evidence.forge,
            index,
            table.family,
        )?;
        let index_path = format!("{}/recordIndex", table.header);
        let mut selected = rows(&catalog, table.rows)?.iter().filter(|row| {
            row.pointer(&index_path)
                .and_then(|cell| cell.get("value"))
                .and_then(Value::as_u64)
                == Some(u64::from(index))
        });
        let full = selected
            .next()
            .ok_or("the Full producer omitted the linked physical definition")?;
        if selected.next().is_some() {
            return Err("the Full producer repeated the linked physical definition".into());
        }
        let mut origins = Origins::default();
        origins.extend(summary.source_inventory(), std::slice::from_ref(full))?;
        let uses = indexed(&catalog, "/provenance/uses", "id")?;
        let trace = Trace::of(&tree, &uses, &self.evidence.scope, self.evidence.encrypted);
        let full_index = full
            .pointer(&index_path)
            .ok_or("the Full producer omitted the Record index")?;
        trace.header(full_index, "recordIndex", "selector")?;
        let guid = full
            .pointer(&format!("{}/guid", table.header))
            .ok_or("the Full producer omitted the Record GUID")?;
        trace.header(guid, "guid", "payload")?;
        compare_marker_row(full, row)?;
        compare(row, full, &tree, &trace)?;
        origins.verify_in_document(&catalog)
    }
}
