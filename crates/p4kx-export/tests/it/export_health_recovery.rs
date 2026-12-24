// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Recovered root directories cannot establish complete catalog source inventories.

use std::cell::Cell;
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::starmap::{
    visit_container_placements, visit_location_placements,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{
    CatalogError, CatalogFile, CatalogOptions, CatalogPublicationMode, Compression,
    ExportDiagnosticCode, ExportStageStatus, Kind, build_catalog, write_catalog_from,
};
use p4kx_extraction::{Archive, DataForgeEntry, EntryIssue, OpenOptions};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
};
use serde_json::Value;

#[path = "../support/recovered_archive.rs"]
mod damaged_archive;
pub(crate) use damaged_archive::remove_directory_record_and_end;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn archive(damaged: bool) -> Result<(tempfile::TempDir, Archive), Box<dyn std::error::Error>> {
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("SCItemManufacturer").field("Code", TestType::String))
        .record(
            TestRecord::new(
                1,
                "SCItemManufacturer",
                "SCItemManufacturer.One",
                "libs/foundry/records/scitemmanufacturer/one.xml",
            )
            .value("Code", TestValue::text("ONE")),
        )
        .build();
    archive_with_database(damaged, database)
}

fn archive_with_database(
    damaged: bool,
    database: Vec<u8>,
) -> Result<(tempfile::TempDir, Archive), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let mut bytes = ArchiveBuilder::new()
        .entry(TestEntry::stored("Data\\Game2.dcb", database))
        .entry(TestEntry::stored(
            "Data\\unneeded.xml",
            b"<unused/>".as_slice(),
        ))
        .build();
    if damaged {
        remove_directory_record_and_end(&mut bytes)?;
    }
    std::fs::write(&path, bytes)?;
    let archive = Archive::open_with(&path, OpenOptions::new().recover(true))?;
    assert_eq!(
        archive.entries().len(),
        if damaged { 1 } else { 2 },
        "the recovered fixture genuinely loses an Entry while retaining readable DCB data"
    );
    assert_eq!(
        archive
            .issues()
            .iter()
            .any(|(_, issue)| matches!(issue, EntryIssue::Recovered)),
        damaged,
        "only actual recovery sets the root-wide marker"
    );
    Ok((directory, archive))
}

#[test]
fn empty_placement_tables_require_a_complete_root_directory_in_both_scopes() -> TestResult {
    for damaged in [false, true] {
        let expected = if damaged { "unavailable" } else { "absent" };
        let (_directory, inventory) = archive(damaged)?;
        verify_empty_placements(&inventory, expected, !damaged)?;
        let database = DataForgeBuilder::new()
            .version(8)
            .structure(TestStruct::new("StarMapObject").field("hideInStarmap", TestType::Bool))
            .record(
                TestRecord::new(
                    2,
                    "StarMapObject",
                    "StarMapObject.One",
                    "libs/foundry/records/starmap/pu/fixture/one.xml",
                )
                .value("hideInStarmap", TestValue::Bool(false)),
            )
            .build();
        let (_directory, selected) = archive_with_database(damaged, database)?;
        verify_empty_placements(&selected, expected, !damaged)?;
    }
    Ok(())
}

fn verify_empty_placements(archive: &Archive, expected: &str, complete: bool) -> TestResult {
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let built = build_catalog(archive, options.with_full_provenance())?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    let containers = visit_container_placements(archive, None, |_| Ok(()))?;
    let locations = visit_location_placements(archive, None, |_| Ok(()))?;
    assert_eq!(
        containers.is_complete(),
        complete,
        "container directory coverage"
    );
    assert_eq!(
        locations.is_complete(),
        complete,
        "location directory coverage"
    );
    for (table, observed) in [
        ("containerInstances", containers.availability),
        ("unresolvedContainerLinks", containers.availability),
        ("locationInstances", locations.availability),
        (
            "locationPhysicsGrids",
            locations.location_physics_availability,
        ),
    ] {
        let path = format!("/placements/{table}/availability");
        assert_eq!(
            catalog.pointer(&path).and_then(Value::as_str),
            Some(expected),
            "{path}"
        );
        assert_eq!(
            serde_json::to_value(observed)?.as_str(),
            Some(expected),
            "SDK {path}"
        );
    }
    Ok(())
}

#[test]
fn recovered_directory_can_be_incomplete_without_any_loadout_owner_failures() -> TestResult {
    let (_directory, archive) = archive(true)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let summary =
        session.visit_loadouts::<CatalogError>(CatalogRecordSelection::All, None, |_| Ok(()))?;
    assert_eq!(summary.owner_count, 0, "no admitted owners");
    assert_eq!(
        summary.owners_with_incomplete_dependencies, 0,
        "no owner failed"
    );
    assert!(
        !summary.dependencies_complete,
        "the directory is incomplete"
    );
    Ok(())
}

#[test]
fn recovered_directory_preserves_facility_absence_and_unreadable_loadout_states() -> TestResult {
    use p4kx_extraction::SourceValueState::{Absent, Unreadable};

    let (_directory, archive) = archive(true)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    for index in [0, u32::MAX] {
        let checked = parsed.read_facility_interior_coverage(index, None)?;
        assert_eq!(checked.root_state, Absent, "non-Ship or missing Record");
        assert_eq!(checked.loadout_state, Unreadable, "recovered directory");
        for coverage in [
            values.read_facility_interior_coverage(index, None)?,
            values
                .read_facility_interior_placements(index, None)?
                .coverage,
            values.read_ship_facility_placements(index, None)?.coverage,
        ] {
            assert_eq!(coverage.root_state, checked.root_state, "same root state");
            assert_eq!(
                coverage.loadout_state, checked.loadout_state,
                "same Loadout state"
            );
        }
        let ports = parsed.read_loadout_facility_placements(index, None)?;
        assert_eq!(ports.loadout_state, Absent, "Loadout-only absence");
        let projected = values.read_loadout_facility_placements(index, None)?;
        assert_eq!(
            projected.coverage.loadout_state, ports.loadout_state,
            "same Loadout-only state"
        );
    }
    Ok(())
}

#[test]
fn an_actual_recovered_directory_refuses_normal_in_memory_publication() -> TestResult {
    let (_directory, archive) = archive(true)?;
    let result = build_catalog(
        &archive,
        CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
    );
    assert!(
        matches!(result, Err(CatalogError::IncompleteExport(_))),
        "a recovered subset cannot establish successful absence for any catalog kind"
    );
    Ok(())
}

#[test]
fn recovered_diagnostic_output_has_one_global_marker_and_only_observed_counts() -> TestResult {
    let (_directory, archive) = archive(true)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let built = build_catalog(&archive, options.with_full_provenance())?;
    let health = built.summary().export_health();
    assert!(
        !health.is_complete(),
        "recovery uncertainty survives copying the catalog"
    );
    assert_eq!(
        health.unique_selected_source_records, 1,
        "the one readable manufacturer source is observed once"
    );
    assert!(
        health.failed_records().is_empty() && health.failed_entries().is_empty(),
        "archive-wide uncertainty is not assigned to a fabricated Record or Entry zero"
    );
    let global: Vec<_> = health
        .diagnostics()
        .iter()
        .filter(|diagnostic| {
            diagnostic.kind.is_none()
                && diagnostic.code == ExportDiagnosticCode::IncompleteInventory
        })
        .collect();
    assert_eq!(
        global.len(),
        1,
        "the root marker is not cloned into every kind"
    );
    let marker = global.first().ok_or("global marker")?;
    assert_eq!(
        marker.warning_code.as_deref(),
        Some("recovered_archive_directory"),
        "a stable technical code identifies actual root recovery"
    );
    assert_eq!(marker.count, 1, "unknown lost Entry counts are not guessed");
    assert!(
        marker.examples().is_empty(),
        "the archive-wide diagnostic fabricates no physical source identity"
    );
    assert_unknown_inventories(health)?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    assert_eq!(
        catalog.get("exportHealth"),
        Some(&serde_json::to_value(health)?),
        "the file-only roundtrip retains the exact uncertainty"
    );
    assert_incomplete_language_absence(&catalog)
}

fn assert_incomplete_language_absence(catalog: &Value) -> TestResult {
    let language = catalog
        .pointer("/texts/languageSources/fr")
        .ok_or("observed French availability")?;
    assert_eq!(
        language.get("state").and_then(Value::as_str),
        Some("absent"),
        "no French Entry was found in the admitted paths"
    );
    assert_eq!(
        language.get("sourceSetComplete").and_then(Value::as_bool),
        Some(false),
        "recovery uncertainty leaves the absence proof incomplete"
    );
    let sites = crate::health_origin_assertions::uses(catalog, language)?;
    let [site] = sites.as_slice() else {
        return Err("one retained survey of the admitted paths".into());
    };
    assert_eq!(
        site.pointer("/location/type").and_then(Value::as_str),
        Some("archiveDirectoryPaths"),
        "absence keeps the actually consulted directory evidence"
    );
    Ok(())
}

fn assert_unknown_inventories(health: &p4kx_export::ExportHealth) -> TestResult {
    for kind in health.kinds() {
        assert!(
            !kind.source_inventory_complete,
            "the root directory may hide inputs of any kind"
        );
        assert_eq!(
            (kind.read, kind.projection),
            (ExportStageStatus::Incomplete, ExportStageStatus::Incomplete),
            "observed lower bounds do not establish complete required reads"
        );
        assert_eq!(
            kind.source_records.failed_selection_candidates, 0,
            "root uncertainty does not invent a failed selection Record"
        );
    }
    let manufacturers = health
        .kind(Kind::Manufacturers)
        .ok_or("manufacturer health")?;
    assert_eq!(
        (
            manufacturers.source_records.selected,
            manufacturers.written_rows
        ),
        (1, 1),
        "readable data remains retained with its actual units"
    );
    Ok(())
}

#[test]
fn recovered_normal_writes_preserve_fresh_and_existing_destinations() -> TestResult {
    let (directory, archive) = archive(true)?;
    let entry = DataForgeEntry::read(&archive)?;
    for compression in [Compression::None, Compression::ZSTD] {
        for existing in [false, true] {
            let path = directory
                .path()
                .join(format!("catalog-{compression:?}-{existing}.json"));
            if existing {
                std::fs::write(&path, b"previous healthy snapshot")?;
            }
            let created = Cell::new(false);
            let result = write_catalog_from(
                &archive,
                &entry,
                CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
                compression,
                || {
                    created.set(true);
                    CatalogFile::create(&path)
                },
            );
            assert!(
                matches!(result, Err(CatalogError::IncompleteExport(_))),
                "root recovery blocks both plain and compressed normal writes"
            );
            assert!(!created.get(), "the destination factory is not called");
            if existing {
                assert_eq!(
                    std::fs::read(&path)?,
                    b"previous healthy snapshot",
                    "the existing output is unchanged"
                );
            } else {
                assert!(!path.exists(), "a fresh destination is not created");
            }
        }
    }
    Ok(())
}

#[test]
fn allowing_recovery_with_a_healthy_directory_keeps_normal_publication_healthy() -> TestResult {
    let (_directory, archive) = archive(false)?;
    let built = build_catalog(
        &archive,
        CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
    )?;
    let health = built.summary().export_health();
    assert!(
        health.is_complete(),
        "the option alone is not evidence of actual recovery"
    );
    assert!(
        health
            .kinds()
            .iter()
            .all(|kind| kind.source_inventory_complete),
        "a regular intact directory has no root inventory uncertainty"
    );
    Ok(())
}
