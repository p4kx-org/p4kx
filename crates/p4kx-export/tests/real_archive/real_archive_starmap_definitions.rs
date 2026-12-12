// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::env;
use std::error::Error;

use p4kx_export::catalog_queries::starmap::{
    StarmapDefinitionFamily, StarmapDefinitionRows, StarmapDefinitionSelection,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries, ProvenanceMode,
};
use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{Archive, DataForge, DataForgeEntry, Record, TreeBuilder};
use serde::Serialize;

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, StreamedDefinitionDigests, require_marker_inventory,
    with_bound_measurement_from_producer,
};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

#[path = "starmap_definitions_compare.rs"]
mod compare;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy)]
struct Family {
    kind: Kind,
    source_type: &'static str,
    selection: StarmapDefinitionFamily,
}

const AR_MARKER_DATASET: &str = "/definitions/arMarkerConfigurations";
const WORLD_PRODUCER: &str = "P4KX_WORLD_DEFINITION_CATALOG_PRODUCER_REVISION";
const AR_MARKER_CONFIGURATIONS: Family = Family {
    kind: Kind::ArMarkerConfigurations,
    source_type: "Marker_Configuration",
    selection: StarmapDefinitionFamily::ArMarkerConfigurations,
};

const FAMILIES: [Family; 4] = [
    Family {
        kind: Kind::StarmapObjects,
        source_type: "StarMapObject",
        selection: StarmapDefinitionFamily::Objects,
    },
    Family {
        kind: Kind::StarmapTypes,
        source_type: "StarMapObjectType",
        selection: StarmapDefinitionFamily::Types,
    },
    Family {
        kind: Kind::StarmapPresets,
        source_type: "StarMapPreset",
        selection: StarmapDefinitionFamily::Presets,
    },
    Family {
        kind: Kind::StarmapAmenities,
        source_type: "StarMapAmenityTypeEntry",
        selection: StarmapDefinitionFamily::Amenities,
    },
];

struct Census {
    declared: bool,
    records: BTreeSet<u32>,
}

#[derive(Default)]
struct Counts {
    rows: usize,
    preset_settings: usize,
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn original_starmap_types_presets_and_amenities_match_the_catalog() -> TestResult {
    equipment_input::with_archive(|archive| verify_archive(archive, &FAMILIES))
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_ar_marker_configurations_match_original_records() -> TestResult {
    equipment_input::with_archive(|archive| verify_archive(archive, &[AR_MARKER_CONFIGURATIONS]))
}

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal producer"]
fn installed_ar_marker_configurations_match_complete_catalog() -> TestResult {
    let producer = env::var(WORLD_PRODUCER)?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let scratch = tempfile::tempdir()?;
        let mut proof = StreamedDefinitionDigests::new(scratch.path(), [DefinitionOwner::Record]);
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let selection = StarmapDefinitionSelection::new(
            AR_MARKER_CONFIGURATIONS.selection,
            CatalogRecordSelection::All,
        );
        session.with_starmap_definitions(selection, None, |snapshot| -> TestResult {
            compare::require(
                snapshot.build.as_ref() == archive.build(),
                "AR marker SDK and installed Build differ",
            )?;
            require_marker_inventory(&snapshot.source_inventory)?;
            compare::require(
                snapshot.coverage.unreadable_headers.is_empty()
                    && snapshot.coverage.unreadable_bodies.is_empty()
                    && snapshot.coverage.incomplete_fields.is_empty()
                    && snapshot.coverage.skipped_leftovers == 0,
                "AR marker SDK coverage is incomplete",
            )?;
            let StarmapDefinitionRows::ArMarkerConfigurations(rows) = &snapshot.rows else {
                return Err("expected the AR marker configuration family".into());
            };
            proof.retain(0, snapshot.availability, rows, &snapshot.source_inventory)
        })??;
        let counts = proof.compare_with_retained_origins(measurement, AR_MARKER_DATASET)?;
        real_archive_verification::print_line(&format!(
            "AR marker SDK parity: rows={} sourceUses={} physicalSources={}",
            counts.rows[0], counts.source_uses, counts.physical_sources,
        ));
        Ok(())
    })
}

fn verify_archive(archive: &Archive, families: &[Family]) -> TestResult {
    let entry = DataForgeEntry::read(archive).map_err(|_| "read original DataForge")?;
    let forge = entry.open().map_err(|_| "open original DataForge")?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    for &family in families {
        let census = source_census(&forge, family)?;
        let counts = read_family(archive, &parsed, &forge, family, &census)?;
        real_archive_verification::print_line(&format!(
            "Starmap source oracle (MarkersOnly): family={} declared={} rows={} checkedPresetSettings={}",
            family.kind, census.declared, counts.rows, counts.preset_settings,
        ));
    }
    Ok(())
}

fn read_family(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    forge: &DataForge<'_>,
    family: Family,
    census: &Census,
) -> TestResult<Counts> {
    let selection = StarmapDefinitionSelection::new(family.selection, CatalogRecordSelection::All);
    parsed.with_starmap_definitions(selection, None, |snapshot| {
        compare::require(
            snapshot.build.as_ref() == archive.build(),
            "starmap snapshot Build mismatch",
        )?;
        compare::require(
            snapshot.source_inventory.provenance_mode() == ProvenanceMode::MarkersOnly,
            "starmap source oracle requires MarkersOnly",
        )?;
        compare::require(
            snapshot.coverage.unreadable_headers.is_empty()
                && snapshot.coverage.unreadable_bodies.is_empty(),
            "unreadable starmap source scope",
        )?;
        verify_availability(census.declared, snapshot.availability)?;
        match (family.selection, &snapshot.rows) {
            (StarmapDefinitionFamily::Objects, StarmapDefinitionRows::Objects(rows)) => {
                verify_rows(forge, family, census, rows)
            }
            (StarmapDefinitionFamily::Types, StarmapDefinitionRows::Types(rows)) => {
                verify_rows(forge, family, census, rows)
            }
            (StarmapDefinitionFamily::Presets, StarmapDefinitionRows::Presets(rows)) => {
                verify_rows(forge, family, census, rows)
            }
            (StarmapDefinitionFamily::Amenities, StarmapDefinitionRows::Amenities(rows)) => {
                verify_rows(forge, family, census, rows)
            }
            (
                StarmapDefinitionFamily::ArMarkerConfigurations,
                StarmapDefinitionRows::ArMarkerConfigurations(rows),
            ) => verify_rows(forge, family, census, rows),
            _ => Err("unexpected starmap definition row family".into()),
        }
    })?
}

fn verify_rows<Row: Serialize>(
    forge: &DataForge<'_>,
    family: Family,
    census: &Census,
    rows: &[Row],
) -> TestResult<Counts> {
    let mut builder = TreeBuilder::new();
    let mut seen = BTreeSet::new();
    let mut counts = Counts::default();
    for row in rows {
        let row = serde_json::to_value(row)?;
        let index = compare::physical_index(&row)?;
        compare::require(seen.insert(index), "duplicate physical starmap definition")?;
        let record = forge.record(index).ok_or("original starmap Record")?;
        compare::identity(&record, &row, family.source_type)?;
        let tree = builder
            .build(&record)
            .map_err(|_| "read original starmap definition")?;
        counts.preset_settings += compare::body(family.kind, &tree, &row)?;
        counts.rows += 1;
    }
    compare::require(seen == census.records, "starmap source membership mismatch")?;
    if family.kind == Kind::StarmapPresets && counts.rows != 0 {
        compare::require(
            counts.preset_settings != 0,
            "no checked authored starmap preset setting",
        )?;
    }
    Ok(counts)
}

fn source_census(forge: &DataForge<'_>, family: Family) -> TestResult<Census> {
    let mut declared = false;
    let mut unclassified = false;
    for structure in forge.structs() {
        match structure.name() {
            Ok(name) => declared |= name == family.source_type,
            Err(_) => unclassified = true,
        }
    }
    compare::require(
        declared || !unclassified,
        "unclassified starmap source declaration",
    )?;
    let mut records = BTreeSet::new();
    for record in forge.records() {
        let source_type = record
            .type_name()
            .map_err(|_| "unclassified starmap source Record")?;
        if source_type == family.source_type && admitted(&record, family.kind)? {
            records.insert(record.index());
        }
    }
    Ok(Census { declared, records })
}

fn admitted(record: &Record<'_>, kind: Kind) -> TestResult<bool> {
    if kind != Kind::StarmapObjects {
        return Ok(true);
    }
    let path = record
        .record_path()
        .map_err(|_| "unreadable starmap object path")?;
    let name = record
        .name()
        .map_err(|_| "unreadable starmap object name")?;
    let rule = kind.rule().ok_or("starmap object selection rule")?;
    Ok(rule.matches_path(path) && !is_kind_leftover(kind, path, name))
}

fn verify_availability(declared: bool, availability: DatasetAvailability) -> TestResult {
    compare::require(
        matches!(
            (declared, availability),
            (true, DatasetAvailability::Available) | (false, DatasetAvailability::Absent)
        ),
        "starmap declaration availability mismatch",
    )
}

#[cfg(test)]
#[path = "starmap_definitions_oracle_tests.rs"]
mod tests;
