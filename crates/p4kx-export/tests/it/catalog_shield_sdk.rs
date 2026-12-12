// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ResourceNumber,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{DataForgeEntry, SourceValueState};

use super::{DcbOrigin, Layout, ROWS, TestResult, common, database, proof};
use crate::canonical_header::json::assert_canonical;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[test]
fn shield_sdk_matches_marker_rows_and_original_health_coordinates() -> TestResult {
    for (mode, encryption) in [(DcbOrigin::Plain, false), (DcbOrigin::Encrypted, true)] {
        let (_folder, archive) = common::open(&database(Layout::Full), mode)?;
        let entry = DataForgeEntry::read(&archive)?;
        let catalogs = FixtureCatalogs::build(&archive, &entry, common::options())?;
        catalogs.assert_row_sources(&format!("{ROWS}/0"))?;
        catalogs.assert_payload(&format!("{ROWS}/0/maxHealth"))?;

        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
            .with_shield_generators(
                CatalogRecordSelection::All,
                None,
                |snapshot| -> TestResult {
                    let [row] = snapshot.rows() else {
                        return Err("one canonical physical shield generator".into());
                    };
                    assert_eq!(snapshot.coverage().incomplete_fields, [] as [u32; 0]);
                    assert_eq!(snapshot.requested_languages(), []);
                    assert_eq!(row.owner().record_index().value(), Some(&0));
                    assert_eq!(row.owner().component_ordinal().value(), Some(&1));
                    let Some(ResourceNumber::Single(health)) = row.max_health().value() else {
                        return Err("original Float32 shield health".into());
                    };
                    assert_eq!(health.raw_bits(), 2048.0_f32.to_bits());
                    assert_eq!(
                        row.max_health().origin().contains_encrypted_source(),
                        Some(encryption),
                    );
                    let slots = row
                        .shield_resistance()
                        .value()
                        .ok_or("original resistance array")?;
                    assert_eq!(slots.len(), 7, "every original slot is retained");
                    assert!(!row.additional_fields().roots().is_empty());
                    let [expected] = proof::rows(&catalogs.markers, ROWS)? else {
                        return Err("one canonical shield generator row".into());
                    };
                    assert_marker_inventory(snapshot.source_inventory());
                    assert_canonical(row, expected, "all shield values and markers")
                },
            )??;
    }
    Ok(())
}

#[test]
fn shield_sdk_keeps_a_wrong_storage_cell_and_reports_owner_coverage() -> TestResult {
    let (_folder, archive) = common::open(&database(Layout::Invalid), DcbOrigin::Encrypted)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..common::options()
    };
    let entry = DataForgeEntry::read(&archive)?;
    let catalogs = FixtureCatalogs::build(&archive, &entry, options)?;
    catalogs.assert_row_sources(&format!("{ROWS}/0"))?;

    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    parsed.with_shield_generators(
        CatalogRecordSelection::RecordIndex(1),
        None,
        |snapshot| -> TestResult {
            assert!(
                snapshot.rows().is_empty(),
                "this owner has no shield component"
            );
            assert_marker_inventory(snapshot.source_inventory());
            assert!(matches!(
                snapshot.availability(),
                DatasetAvailability::Available
            ));
            Ok(())
        },
    )??;
    parsed.with_shield_generators(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| -> TestResult {
            let [row] = snapshot.rows() else {
                return Err("one original partial shield row".into());
            };
            assert_eq!(snapshot.coverage().incomplete_fields, [0]);
            assert_eq!(row.shield_resistance().state(), SourceValueState::Invalid);
            assert_marker_inventory(snapshot.source_inventory());
            assert_canonical(
                row,
                proof::at(&catalogs.markers, &format!("{ROWS}/0"))?,
                "invalid shield row and its retained markers",
            )
        },
    )??;
    Ok(())
}
