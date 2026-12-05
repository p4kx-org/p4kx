// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ResourceNumber,
};
use p4kx_extraction::{DataForgeEntry, SourceValueState};

use super::{DcbOrigin, Layout, ROWS, TestResult, common, fixture, proof};
use crate::canonical_header::json::assert_canonical;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[test]
fn quantum_sdk_keeps_physical_slots_and_marker_profiles() -> TestResult {
    for (mode, encryption) in [(DcbOrigin::Plain, false), (DcbOrigin::Encrypted, true)] {
        let (_folder, archive) = common::open(&fixture::database(Layout::Full), mode)?;
        let entry = DataForgeEntry::read(&archive)?;
        let catalogs = FixtureCatalogs::build(&archive, &entry, common::options())?;
        for index in 0..2 {
            catalogs.assert_row_sources(&format!("{ROWS}/{index}"))?;
            catalogs.assert_payload(&format!("{ROWS}/{index}/standard/value/stageOneAccelRate"))?;
        }

        let selection = CatalogRecordSelection::Guid(common::guid(fixture::OWNER).parse()?);
        CatalogQuerySession::from_entry(
            &archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_quantum_drives(selection, None, |snapshot| -> TestResult {
            let rows = snapshot.rows();
            let canonical = proof::rows(&catalogs.markers, ROWS)?;
            assert_eq!(rows.len(), 2, "both selected original component slots");
            assert_eq!(rows.len(), canonical.len());
            assert_eq!(snapshot.coverage().incomplete_fields, [] as [u32; 0]);
            assert_eq!(snapshot.requested_languages(), []);
            assert_marker_inventory(snapshot.source_inventory());
            for ((row, expected), slot) in rows.iter().zip(canonical).zip(1..=2) {
                assert_eq!(row.owner().record_index().value(), Some(&0));
                assert_eq!(row.owner().component_ordinal().value(), Some(&slot));
                let standard = row.standard().value().ok_or("original standard profile")?;
                assert!(matches!(
                    standard.stage_one_accel_rate().value(),
                    Some(ResourceNumber::Single(_)),
                ));
                assert_eq!(
                    standard
                        .stage_one_accel_rate()
                        .origin()
                        .contains_encrypted_source(),
                    Some(encryption),
                );
                assert_canonical(row, expected, "all quantum profiles and their markers")?;
            }
            Ok(())
        })??;
    }
    Ok(())
}

#[test]
fn quantum_sdk_keeps_an_invalid_profile_and_reports_incomplete_coverage() -> TestResult {
    let (_folder, archive) = common::open(
        &fixture::database(Layout::InvalidSpline),
        DcbOrigin::Encrypted,
    )?;
    let mut options = common::options();
    options.publication_mode = p4kx_export::CatalogPublicationMode::DiagnosticPartial;
    let entry = DataForgeEntry::read(&archive)?;
    let catalogs = FixtureCatalogs::build(&archive, &entry, options)?;
    catalogs.assert_row_sources(&format!("{ROWS}/0"))?;

    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_quantum_drives(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| -> TestResult {
            let [row] = snapshot.rows() else {
                return Err("one original quantum drive with an invalid spline slot".into());
            };
            assert_eq!(
                snapshot.coverage().incomplete_fields,
                [0],
                "the malformed field is attributed to its physical owner",
            );
            assert_eq!(
                row.spline().state(),
                SourceValueState::Invalid,
                "the original spline field has invalid storage"
            );
            assert_marker_inventory(snapshot.source_inventory());
            let [expected] = proof::rows(&catalogs.markers, ROWS)? else {
                return Err("one diagnostic quantum drive row".into());
            };
            assert_canonical(
                row,
                expected,
                "the diagnostic quantum profile and its markers",
            )
        },
    )??;
    Ok(())
}
