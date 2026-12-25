// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, EvidenceStatus};
use p4kx_testkit as testkit;

use super::{Case, DcbOrigin, TestResult, common, fixture};
use crate::sdk_marker_values;

#[test]
fn assortment_values_preserve_alternatives_and_invalid_pointer_slots() -> TestResult {
    for case in [
        Case::Complete,
        Case::UndeclaredFields,
        Case::UnreadableNested,
        Case::InvalidSlots,
        Case::WrongGroupStorage,
    ] {
        let (_folder, archive) = common::open(&fixture::database(case), DcbOrigin::Encrypted)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        compare(&parsed, CatalogRecordSelection::RecordIndex(0), 1)?;
        compare(&parsed, CatalogRecordSelection::RecordIndex(u32::MAX), 0)?;
    }
    Ok(())
}

#[test]
fn assortment_values_keep_guid_aliases_and_honor_cancellation() -> TestResult {
    let source = fixture::database(Case::Complete)
        .record(testkit::assortment_record(0x1048, "Alias", &[]))
        .record(testkit::assortment_record(0x1047, "Earlier", &[]));
    let (_folder, archive) = common::open(&source, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    compare(&parsed, CatalogRecordSelection::All, 3)?;
    compare(
        &parsed,
        CatalogRecordSelection::Guid(common::guid(0x1048).parse()?),
        2,
    )?;
    compare(&parsed, CatalogRecordSelection::RecordIndex(1), 1)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut called = false;
    let result = parsed.values_only().with_loadout_assortments(
        CatalogRecordSelection::All,
        Some(&cancel),
        |_| called = true,
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "assortment cancellation"
    );
    assert!(!called, "cancelled reads skip inspection");
    Ok(())
}

fn compare(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    count: usize,
) -> TestResult {
    parsed
        .values_only()
        .with_loadout_assortments(selection, None, |values| -> TestResult {
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "explicit opt-in"
            );
            assert!(
                matches!(values.availability, DatasetAvailability::Available),
                "declared assortments"
            );
            assert_eq!(values.rows.len(), count, "physical assortment selection");
            parsed.with_loadout_assortments(selection, None, |checked| -> TestResult {
                assert_eq!(
                    values.selection.unreadable_headers, checked.coverage.unreadable_headers,
                    "header failures"
                );
                assert_eq!(
                    values.selection.unreadable_bodies, checked.coverage.unreadable_bodies,
                    "body failures"
                );
                assert_eq!(
                    values.selection.skipped_leftovers, checked.coverage.skipped_leftovers,
                    "leftover exclusions"
                );
                sdk_marker_values::check(&checked.rows, &values.rows)
            })?
        })?
}
