// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::SourceInventory;
use serde::Serialize;
use serde_json::Value;

use super::super::compare_rows::Projection;
use super::super::digest_parity::fingerprint;
use super::super::retained_origins::RetainedOriginProjection;
use super::super::{
    BoundMeasurement, Counts, RetainedOriginClosure, TestResult, collect_references,
    require_marker_inventory, wire_row,
};
use super::digest_runs::Fingerprint;
use super::wire::{EncounterRow, OrderedRows, RowDigest};
use super::{RetainedMarkerEvidence, StreamedRowPaths};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LootHarvestDataset {
    ContextPresets,
    HarvestConfigs,
    HarvestMultiConfigs,
    WeightedTables,
    WeightedArchetypes,
    LegacyTables,
    LegacyArchetypes,
    SlotPresets,
}

const TABLES: [LootHarvestDataset; 3] = [
    LootHarvestDataset::ContextPresets,
    LootHarvestDataset::HarvestConfigs,
    LootHarvestDataset::HarvestMultiConfigs,
];
const ARRAYS: [LootHarvestDataset; 5] = [
    LootHarvestDataset::WeightedTables,
    LootHarvestDataset::WeightedArchetypes,
    LootHarvestDataset::LegacyTables,
    LootHarvestDataset::LegacyArchetypes,
    LootHarvestDataset::SlotPresets,
];

impl LootHarvestDataset {
    pub(crate) const ALL: [Self; TABLES.len() + ARRAYS.len()] = [
        Self::ContextPresets,
        Self::HarvestConfigs,
        Self::HarvestMultiConfigs,
        Self::WeightedTables,
        Self::WeightedArchetypes,
        Self::LegacyTables,
        Self::LegacyArchetypes,
        Self::SlotPresets,
    ];

    pub(crate) const fn path(self) -> &'static str {
        match self {
            Self::ContextPresets => "/definitions/hierarchicalContextualDataPresets",
            Self::HarvestConfigs => "/definitions/subHarvestableConfigs",
            Self::HarvestMultiConfigs => "/definitions/subHarvestableMultiConfigs",
            Self::WeightedTables => "/lootTables",
            Self::WeightedArchetypes => "/lootArchetypes",
            Self::LegacyTables => "/legacyLootTables",
            Self::LegacyArchetypes => "/legacyLootArchetypes",
            Self::SlotPresets => "/subHarvestableMultiConfigs",
        }
    }

    const fn shape(self) -> EncounterRow {
        match self {
            Self::WeightedTables | Self::WeightedArchetypes => EncounterRow::LootWeighted,
            Self::SlotPresets => EncounterRow::HarvestSlotPreset,
            _ => EncounterRow::LootOriginal,
        }
    }
}

pub(crate) struct LootHarvestDigests {
    original: [OrderedRows; TABLES.len()],
    arrays: [OrderedRows; ARRAYS.len()],
    available: [Option<DatasetAvailability>; TABLES.len()],
    visited: Vec<LootHarvestDataset>,
}

pub(crate) struct LootHarvestCounts {
    pub(crate) original: Counts<{ TABLES.len() }>,
    pub(crate) arrays: [usize; ARRAYS.len()],
}

impl LootHarvestDigests {
    pub(crate) fn new() -> TestResult<Self> {
        let mut original = TABLES.map(|dataset| OrderedRows::with_encounter(dataset.shape()));
        let mut arrays = ARRAYS.map(|dataset| OrderedRows::with_encounter(dataset.shape()));
        for rows in original.iter_mut().chain(&mut arrays) {
            rows.use_marker_projection()?;
        }
        Ok(Self {
            original,
            arrays,
            available: [None; TABLES.len()],
            visited: Vec::with_capacity(LootHarvestDataset::ALL.len()),
        })
    }

    pub(crate) fn retain(
        &mut self,
        dataset: LootHarvestDataset,
        availability: DatasetAvailability,
        rows: &[impl Serialize],
        inventory: &SourceInventory,
    ) -> TestResult {
        require_marker_inventory(inventory)?;
        if self.visited.contains(&dataset) {
            return Err(format!("duplicate SDK proof for {}", dataset.path()).into());
        }
        let ordered = if let Some(position) = TABLES.iter().position(|value| *value == dataset) {
            let state = self
                .available
                .get_mut(position)
                .ok_or("missing Loot table state")?;
            *state = Some(availability);
            self.original
                .get_mut(position)
                .ok_or("missing Loot table rows")?
        } else {
            let position = ARRAYS
                .iter()
                .position(|value| *value == dataset)
                .ok_or("unknown Loot array")?;
            self.arrays
                .get_mut(position)
                .ok_or("missing Loot array rows")?
        };
        retain_rows(dataset, rows, ordered)?;
        self.visited.push(dataset);
        Ok(())
    }

    pub(crate) fn compare(self, measurement: &BoundMeasurement) -> TestResult<LootHarvestCounts> {
        if self.visited.len() != LootHarvestDataset::ALL.len() {
            return Err("an exact Loot or harvest route is missing from the SDK comparison".into());
        }
        let [Some(context), Some(single), Some(multi)] = self.available else {
            return Err("an original Loot or harvest table availability was not recorded".into());
        };
        let arrays = self.arrays.map(OrderedRows::finish);
        let original = measurement.verify_retained_marker_scope_with_origins(
            StreamedRowPaths::Tables(TABLES.map(LootHarvestDataset::path)),
            [context, single, multi],
            RetainedMarkerEvidence {
                rows: self.original.map(OrderedRows::finish),
                members: &[],
                texts: None,
            },
            &RetainedOriginClosure::default(),
            |capture, origins| {
                for (dataset, rows) in ARRAYS.into_iter().zip(arrays) {
                    capture.project(
                        dataset.path(),
                        Projection::RetainedOrigins(RetainedOriginProjection::Rows(rows, origins)),
                    );
                }
            },
            |catalog| verify_array_sizes(catalog, &arrays),
        )?;
        Ok(LootHarvestCounts {
            original,
            arrays: arrays.map(|row| row.count),
        })
    }
}

fn retain_rows(
    dataset: LootHarvestDataset,
    rows: &[impl Serialize],
    ordered: &mut OrderedRows,
) -> TestResult {
    let mut identities = HashSet::new();
    for row in rows {
        let wire = wire_row(row)?;
        let key = loot_harvest_key(dataset.shape(), &wire)?;
        if !identities.insert(key) {
            return Err(format!("{} repeats an original row identity", dataset.path()).into());
        }
        let mut row_refs = HashSet::new();
        collect_references(&wire, &mut row_refs);
        if !row_refs.is_empty() {
            return Err(format!("{} SDK marker row retained source uses", dataset.path()).into());
        }
        ordered.append_encounter_row(key, fingerprint(wire)?)?;
    }
    Ok(())
}

fn verify_array_sizes(catalog: &Value, expected: &[RowDigest; ARRAYS.len()]) -> TestResult {
    for (dataset, rows) in ARRAYS.into_iter().zip(expected) {
        if catalog.pointer(dataset.path()) != Some(&Value::from(rows.count)) {
            return Err(format!("{} is missing or incomplete", dataset.path()).into());
        }
    }
    Ok(())
}

pub(super) fn loot_harvest_key(shape: EncounterRow, row: &Value) -> TestResult<Fingerprint> {
    let value = match shape {
        EncounterRow::LootOriginal => {
            if row.pointer("/recordIndex/state").and_then(Value::as_str) != Some("present") {
                return Err("an original Loot row has no present physical Record index".into());
            }
            record_index(row.pointer("/recordIndex/value"))?
        }
        EncounterRow::LootWeighted => record_index(row.get("recordIndex"))?,
        EncounterRow::HarvestSlotPreset => {
            let guid = row
                .get("guid")
                .and_then(Value::as_str)
                .ok_or("missing harvest preset GUID")?;
            let path = row
                .get("recordPath")
                .and_then(Value::as_str)
                .ok_or("missing harvest preset Record path")?;
            serde_json::to_value((guid, path))?
        }
        _ => return Err("unknown Loot or harvest row layout".into()),
    };
    Ok(fingerprint(value)?)
}

fn record_index(value: Option<&Value>) -> TestResult<Value> {
    let index = value
        .and_then(Value::as_u64)
        .and_then(|index| u32::try_from(index).ok())
        .ok_or("missing or invalid physical Loot Record index")?;
    Ok(Value::from(index))
}

#[test]
fn loot_harvest_comparison_retains_physical_and_projected_identity() -> TestResult {
    use serde_json::json;

    let sourced = json!({"recordIndex":{"state":"present","value":5}});
    let weighted = json!({"recordIndex":5});
    let aliases = [
        json!({"guid":"same","recordPath":"first"}),
        json!({"guid":"same","recordPath":"second"}),
    ];
    assert_eq!(
        loot_harvest_key(EncounterRow::LootOriginal, &sourced)?,
        loot_harvest_key(EncounterRow::LootWeighted, &weighted)?,
        "both published views identify the same original Record",
    );
    assert!(
        loot_harvest_key(EncounterRow::LootOriginal, &weighted).is_err(),
        "an original row must retain its sourced header cell",
    );
    let [first, second] = &aliases;
    assert_ne!(
        loot_harvest_key(EncounterRow::HarvestSlotPreset, first)?,
        loot_harvest_key(EncounterRow::HarvestSlotPreset, second)?,
        "projected GUID aliases retain their authored record paths",
    );
    Ok(())
}

#[test]
fn loot_harvest_comparison_accepts_empty_routes() -> TestResult {
    use p4kx_extraction::{ProvenanceMode, SourceUses};

    let mut proof = LootHarvestDigests::new()?;
    let inventory = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly).freeze()?;
    let no_rows: &[Value] = &[];
    proof.retain(
        LootHarvestDataset::ContextPresets,
        DatasetAvailability::Absent,
        no_rows,
        &inventory,
    )?;
    proof.retain(
        LootHarvestDataset::HarvestConfigs,
        DatasetAvailability::Available,
        no_rows,
        &inventory,
    )?;
    proof.retain(
        LootHarvestDataset::SlotPresets,
        DatasetAvailability::Available,
        no_rows,
        &inventory,
    )?;
    assert_eq!(
        proof.visited.len(),
        3,
        "empty source closures keep their exact route populations in the comparison"
    );
    Ok(())
}

#[test]
fn loot_harvest_comparison_checks_slot_preset_markers_and_full_sources() -> TestResult {
    use p4kx_extraction::{ProvenanceMode, SourceUses};
    use serde_json::json;

    let full = json!({
        "guid":"slot",
        "recordPath":"slot-presets/one",
        "fieldOrigins":{"/guid":{
            "containsEncryptedSource":true,
            "sourceSetComplete":true,
            "sourceUsesRefs":["preset-use"]
        }}
    });
    let mut markers = full.clone();
    super::super::project_full_value(&mut markers)?;
    let mut proof = LootHarvestDigests::new()?;
    let inventory = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly).freeze()?;
    let dataset = LootHarvestDataset::SlotPresets;
    assert!(
        proof
            .retain(
                dataset,
                DatasetAvailability::Available,
                std::slice::from_ref(&full),
                &inventory
            )
            .is_err(),
        "a projected SDK row cannot carry detailed provenance"
    );
    proof.retain(
        dataset,
        DatasetAvailability::Available,
        &[markers],
        &inventory,
    )?;
    let [_, _, _, _, slot_presets] = proof.arrays;
    let digest = slot_presets.finish();
    let uses = json!([{"id":"preset-use","source":"entry"}]);
    assert_eq!(replay_slot_presets(digest, &full, &uses)?, (1, 1));
    assert!(
        replay_slot_presets(digest, &full, &json!([])).is_err_and(|error| error
            .to_string()
            .contains("source-use reference is unresolved")),
        "each claimed Full source must resolve inside the retained Catalog"
    );
    let mut changed_path = full;
    *changed_path
        .pointer_mut("/recordPath")
        .ok_or("fixture Record path")? = json!("slot-presets/other");
    assert!(
        replay_slot_presets(digest, &changed_path, &uses).is_err(),
        "an unchanged GUID cannot hide another original Record path"
    );
    Ok(())
}

#[cfg(test)]
fn replay_slot_presets(digest: RowDigest, row: &Value, uses: &Value) -> TestResult<(usize, usize)> {
    let origins = RetainedOriginClosure::default();
    let mut capture = crate::catalog_capture::CatalogCapture::default();
    capture.project(
        LootHarvestDataset::SlotPresets.path(),
        Projection::RetainedOrigins(RetainedOriginProjection::Rows(digest, &origins)),
    );
    origins.project(&mut capture);
    let frame = format!(
        r#"{{"provenance":{{"sources":[{{"id":"entry","ancestors":[]}}],"uses":{uses}}},"subHarvestableMultiConfigs":[{row}]}}"#
    );
    let rows = capture.read(frame.as_bytes())?;
    origins.finish(&rows, || {
        let mut inventory = crate::catalog_capture::CatalogCapture::default();
        origins.project(&mut inventory);
        Ok(inventory.read(frame.as_bytes())?)
    })
}
