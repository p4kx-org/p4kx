// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::EquipmentDependencyCoverage;
use p4kx_export::catalog_queries::equipment::paints::{
    PaintCompatibilityRow, PaintCompatibilityStatus, PaintFleetValues, PaintLinkSelection,
    PaintSelection,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, CancelToken, EvidenceMode, EvidenceStatus, Guid, OpenOptions};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestValue};
use serde_json::Value;

use super::vehicle_lookup::{self, ExplicitPatchInput, VehicleLookupInput};
use crate::sdk_marker_values;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[derive(Debug, PartialEq, Eq)]
struct Owners {
    paint: u32,
    ships: Vec<u32>,
}

fn capture(
    owner: &PaintCompatibilityRow<'_>,
    owners: &mut Vec<Owners>,
    rows: &mut Vec<Value>,
) -> TestResult {
    owners.push(Owners {
        paint: owner.record_index(),
        ships: owner.ship_record_indices().collect(),
    });
    rows.push(serde_json::to_value(owner.paint())?);
    Ok(())
}

#[test]
fn values_share_effective_ports_tag_ancestry_and_physical_order() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        super::write_archive(dir.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut owners = Vec::new();
    let mut rows = Vec::new();
    let values = parsed.values_only().visit_paint_compatibility(
        CatalogRecordSelection::All,
        None,
        |owner| {
            assert_eq!(
                owner.paint().item_guid_origin().evidence_mode(),
                EvidenceMode::ValuesOnly,
                "physical owner identity"
            );
            capture(&owner, &mut owners, &mut rows)
        },
    )?;
    let mut expected = Vec::new();
    let mut checked = Vec::new();
    let summary = parsed.visit_paint_compatibility(CatalogRecordSelection::All, None, |owner| {
        assert_eq!(
            owner.paint().item_guid_origin().contains_encrypted_source(),
            Some(true),
            "default still checks encrypted owners"
        );
        capture(&owner, &mut expected, &mut checked)
    })?;
    assert_eq!(owners, expected, "matching and unmatched physical owners");
    assert!(
        owners.iter().any(|owner| owner.ships.is_empty()),
        "the orphan is still delivered"
    );
    assert_eq!(values.row_count, summary.row_count, "same selected owners");
    assert!(
        values.failed_paint_inputs.is_empty(),
        "a regular non-Paint item is no failure"
    );
    assert_eq!(
        values.paint_records.skipped_leftovers, summary.paint_records.skipped_leftovers,
        "leftover policy"
    );
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    let fleet = values.fleet.ok_or("vehicle reads")?;
    let vehicle = summary
        .vehicle_dependencies
        .ok_or("checked vehicle reads")?;
    compare_failures(&fleet, &vehicle);
    sdk_marker_values::check(&checked, &rows)
}

fn compare_failures(fleet: &PaintFleetValues, vehicle: &EquipmentDependencyCoverage) {
    assert_eq!(
        fleet.failed_entries,
        vehicle.failed_entries(),
        "malformed XML remains visible"
    );
    assert!(
        !fleet.failed_entries.is_empty(),
        "the broken file was consulted"
    );
}

fn aliases() -> TestResult<(tempfile::TempDir, Archive)> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let forge = super::builder()
        .record(super::paint(1, "Blue", "Blue", ""))
        .record(super::paint(1, "BlueAlias", "Blue", ""))
        .record(super::ship(
            2,
            "ACAS_First",
            "",
            "",
            vec![super::port("", "Blue", "Paints")],
        ))
        .record(super::ship(
            2,
            "ACAS_Second",
            "",
            "",
            vec![super::port("", "Blue", "Paints")],
        ))
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", forge))
        .write_to(&path)?;
    Ok((dir, Archive::open(path)?))
}

#[test]
fn exact_selection_keeps_duplicate_owners_and_physical_ship_links() -> TestResult {
    let (_dir, archive) = aliases()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let guid: Guid = "00000000-0000-0000-0000-000000000001".parse()?;
    let ambiguous = values.read_paint_compatibility(PaintSelection::Guid(guid), None)?;
    assert_eq!(
        ambiguous.paint_record_indices,
        [0, 1],
        "the GUID has two owners"
    );
    assert!(
        ambiguous.row.is_none() && ambiguous.fleet.is_none(),
        "an ambiguous GUID has no row"
    );
    let exact = PaintSelection::RecordIndex(1);
    let read = values.read_paint_compatibility(exact, None)?;
    let checked = parsed.read_paint_compatibility(exact, None)?;
    assert_eq!(read.paint_record_indices, [1], "exact physical owner");
    assert_eq!(
        read.ship_record_indices,
        [2, 3],
        "equal GUIDs stay in physical order"
    );
    assert!(
        matches!(read.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    sdk_marker_values::check(checked.row.as_slice(), read.row.as_slice())?;
    let mut visited = Vec::new();
    let summary =
        values.visit_paint_compatibility(CatalogRecordSelection::Guid(guid), None, |owner| {
            visited.push(owner.record_index());
            assert!(
                owner.ship_record_indices().eq([2, 3]),
                "both vehicle owners"
            );
            Ok::<_, CatalogError>(())
        })?;
    assert_eq!(visited, [0, 1], "same-GUID aliases in physical order");
    assert_eq!(summary.row_count, 2, "one callback per alias");
    let checked = parsed.read_paint_compatibility(PaintSelection::Guid(guid), None)?;
    assert_eq!(
        checked.status,
        PaintCompatibilityStatus::Ambiguous,
        "checked selection is unchanged"
    );
    Ok(())
}

fn unreadable_selectors() -> TestResult<(tempfile::TempDir, Archive)> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let unreadable = || TestValue::Raw(u32::MAX.to_le_bytes().to_vec());
    let forge = super::builder()
        .record(super::paint(1, "Blue", "Paint_Alpha", ""))
        .record(super::ship_with_selectors(
            2,
            "ACAS_Record",
            unreadable(),
            TestValue::text(""),
            vec![super::port("", "Paint_Alpha", "Paints")],
            "",
        ))
        .record(super::ship_with_selectors(
            3,
            "ACAS_Alpha",
            TestValue::text(super::ALPHA_XML),
            unreadable(),
            Vec::new(),
            "",
        ))
        .record(super::ship(4, "ACAS_Other", "", "", Vec::new()))
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", forge))
        .entry(TestEntry::stored(
            format!("{}ACAS_Alpha.xml", super::XML_DIR),
            super::vehicle_xml(),
        ))
        .write_to(&path)?;
    Ok((dir, Archive::open(path)?))
}

#[test]
fn unreadable_vehicle_selectors_keep_record_and_base_xml_ports() -> TestResult {
    let (_dir, archive) = unreadable_selectors()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let exact = values.read_paint_compatibility(PaintSelection::RecordIndex(0), None)?;
    assert_eq!(
        exact.ship_record_indices,
        [1, 2],
        "Record ports and base XML ports remain usable"
    );
    let fleet = exact.fleet.ok_or("exact fleet")?;
    assert_eq!(
        fleet.failed_vehicles,
        [1, 2],
        "a broken definition and modification each identify their Ship"
    );
    assert!(
        fleet.failed_entries.is_empty(),
        "both failures are in the Record selectors"
    );
    let summary = values.visit_paint_compatibility(CatalogRecordSelection::All, None, |owner| {
        assert!(
            owner.ship_record_indices().eq([1, 2]),
            "the visitor keeps both fits"
        );
        Ok::<_, CatalogError>(())
    })?;
    assert_eq!(summary.row_count, 1, "one Paint owner");
    assert_eq!(
        summary.fleet.ok_or("visitor fleet")?.failed_vehicles,
        fleet.failed_vehicles,
        "the visitor retains both selector failures"
    );
    Ok(())
}

fn compare_vehicle(path: &Path) -> TestResult {
    let archive = Archive::open_with(path, OpenOptions::new().recover(true))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let paint = PaintSelection::RecordIndex(0);
    let read = parsed.values_only().read_paint_compatibility(paint, None)?;
    let checked = parsed.read_paint_compatibility(paint, None)?;
    assert_eq!(
        read.ship_record_indices, checked.ship_record_indices,
        "fitting physical Ships"
    );
    let fleet = read.fleet.ok_or("fleet")?;
    let dependencies = checked.vehicle_dependencies.ok_or("checked fleet")?;
    assert_eq!(
        fleet.failed_entries,
        dependencies.failed_entries(),
        "lookup, read and projection outcomes"
    );
    sdk_marker_values::check(checked.row.as_slice(), read.row.as_slice())
}

#[test]
fn vehicle_and_patch_failures_preserve_other_ports() -> TestResult {
    for input in [
        VehicleLookupInput::Missing,
        VehicleLookupInput::Present { modification: " " },
        VehicleLookupInput::Malformed,
        VehicleLookupInput::Encrypted,
        VehicleLookupInput::Recovered,
    ] {
        let dir = tempfile::tempdir()?;
        compare_vehicle(&vehicle_lookup::write_vehicle_lookup_archive(
            dir.path(),
            input,
        )?)?;
    }
    for input in [
        ExplicitPatchInput::Missing,
        ExplicitPatchInput::Malformed,
        ExplicitPatchInput::Encrypted,
        ExplicitPatchInput::Recovered,
    ] {
        let dir = tempfile::tempdir()?;
        compare_vehicle(&vehicle_lookup::write_explicit_patch_archive(
            dir.path(),
            input,
        )?)?;
    }
    Ok(())
}

#[test]
fn cancellation_and_consumer_errors_stop_the_unassessed_visit() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        super::write_archive(dir.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let cancel = CancelToken::new();
    let mut called = 0;
    let all = PaintLinkSelection::Paints(CatalogRecordSelection::All);
    let stopped = values.visit_paint_links(all, Some(&cancel), |_| {
        called += 1;
        cancel.cancel();
        Ok::<_, CatalogError>(())
    });
    assert!(
        matches!(stopped, Err(CatalogError::Cancelled)),
        "no summary after cancellation"
    );
    assert_eq!(called, 1, "the visit stops after the cancelling callback");
    let exact = values.read_paint_compatibility(PaintSelection::RecordIndex(0), Some(&cancel));
    assert!(
        matches!(exact, Err(CatalogError::Cancelled)),
        "an exact read also checks cancellation"
    );
    let failed = values.visit_paint_links(all, None, |_| -> TestResult { Err("consumer".into()) });
    assert!(
        matches!(failed, Err(error) if error.to_string() == "consumer"),
        "original visitor error"
    );
    Ok(())
}
