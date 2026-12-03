// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::component_definitions::JumpDriveDefinition;
use p4kx_export::catalog_queries::equipment::ship_systems::JumpDriveSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ResourceNumber,
};
use p4kx_extraction::{Archive, DataForgeEntry, SourceInventory};
use serde_json::Value;

use super::{DcbOrigin, ROWS, TestResult, common, database, proof};
use crate::canonical_header::json::assert_canonical;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

const TUNING_ROWS: &str = "/configurations/jumpDriveFlightTuning/rows";

#[test]
fn jump_drive_sdk_matches_scoped_markers_and_original_tuning_values() -> TestResult {
    for (origin, encrypted) in [(DcbOrigin::Plain, false), (DcbOrigin::Encrypted, true)] {
        let (_folder, archive) = common::open(&database(false), origin)?;
        let entry = DataForgeEntry::read(&archive)?;
        let catalogs = FixtureCatalogs::build(&archive, &entry, common::options())?;
        catalogs.assert_row_sources(&format!("{ROWS}/0"))?;
        catalogs.assert_payload(&format!("{ROWS}/0/alignmentRate"))?;
        for index in 0..2 {
            catalogs.assert_row_sources(&format!("{TUNING_ROWS}/{index}"))?;
            catalogs.assert_payload(&format!("{TUNING_ROWS}/{index}/fields/values/0/value"))?;
        }

        let [device] = proof::rows(&catalogs.markers, ROWS)? else {
            return Err("expected one original jump drive".into());
        };
        let [first, second] = proof::rows(&catalogs.markers, TUNING_ROWS)? else {
            return Err("expected both original flight-tuning Records".into());
        };
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        session.with_jump_drives(CatalogRecordSelection::RecordIndex(0), None, |snapshot| {
            check_device(&snapshot, device, encrypted)
        })??;
        session.with_jump_drive_flight_tuning(
            CatalogRecordSelection::All,
            None,
            |snapshot| {
                let [first_row, second_row] = snapshot.rows() else {
                    return Err("expected both original tuning rows in source order".into());
                };
                assert!(
                    snapshot.coverage().incomplete_fields.is_empty(),
                    "readable tuning fields have complete coverage"
                );
                let inventory = snapshot.source_inventory();
                check_definition(first_row, first, inventory, 1, encrypted)?;
                check_definition(second_row, second, inventory, 2, encrypted)
            },
        )??;
        check_preloaded_tuning(&archive, &entry, second, encrypted)?;
    }
    Ok(())
}

fn check_preloaded_tuning(
    archive: &Archive,
    entry: &DataForgeEntry,
    second: &Value,
    encrypted: bool,
) -> TestResult {
    let session = CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    session.with_jump_drive_flight_tuning(
        CatalogRecordSelection::RecordIndex(2),
        None,
        |snapshot| {
            let [row] = snapshot.rows() else {
                return Err("one exact original tuning Record".into());
            };
            check_definition(row, second, snapshot.source_inventory(), 2, encrypted)
        },
    )??;
    session.with_jump_drive_flight_tuning(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| {
            assert_marker_inventory(snapshot.source_inventory());
            assert!(
                snapshot.rows().is_empty(),
                "a device Record is not a flight-tuning owner"
            );
        },
    )?;
    Ok(())
}

fn check_device(snapshot: &JumpDriveSnapshot<'_>, expected: &Value, encrypted: bool) -> TestResult {
    let [row] = snapshot.rows() else {
        return Err("one physical jump drive component is expected".into());
    };
    assert_eq!(
        row.owner().component_ordinal().value(),
        Some(&0),
        "the physical component occurrence is preserved"
    );
    assert!(
        snapshot.coverage().incomplete_fields.is_empty(),
        "all required device fields were read"
    );
    let alignment = row.alignment_rate();
    assert!(
        matches!(alignment.value(), Some(ResourceNumber::Single(value)) if value.raw_bits() == 0),
        "the authored alignment rate is a stored Single"
    );
    assert_eq!(
        alignment.origin().contains_encrypted_source(),
        Some(encrypted),
        "the device value uses the selected Archive's DataForge"
    );
    assert_marker_inventory(snapshot.source_inventory());
    assert_canonical(row, expected, "jump drive values and markers")?;

    Ok(())
}

fn check_definition(
    row: &JumpDriveDefinition<'_>,
    expected: &Value,
    inventory: &SourceInventory,
    index: u32,
    encrypted: bool,
) -> TestResult {
    assert_eq!(
        row.source().record_index().value(),
        Some(&index),
        "the tuning query preserves the physical Record identity"
    );
    let [field] = row.fields().roots() else {
        return Err("expected the original tuning field".into());
    };
    assert_eq!(
        field.name().value(),
        Some(&"respoolTime"),
        "the tuning field remains directly addressable"
    );
    assert_eq!(
        field.name().origin().contains_encrypted_source(),
        Some(encrypted),
        "the field receipt identifies the selected DataForge source"
    );
    assert_marker_inventory(inventory);
    assert_canonical(row, expected, "flight-tuning values and markers")?;

    Ok(())
}
