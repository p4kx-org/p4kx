// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::ItemWithDefaultMountsVisitSummary;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{Item, MountCounts};
use p4kx_extraction::SourceValueState;

use super::{CANDIDATE_INDEX, Fault, ITEM_PATH, NON_ITEM};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[test]
fn damaged_item_header_keeps_a_proven_empty_fleet() -> TestResult {
    let result = survey(ITEM_PATH, |item| {
        let field = item.default_mount_editability();
        assert_eq!(
            field.state(),
            SourceValueState::Present,
            "known empty fleet"
        );
        let value = field.value().ok_or("expected observed zero mounts")?;
        assert_eq!(value.counts, MountCounts::default(), "all counts are zero");
        assert_eq!(value.vehicle_record_count, 0, "no contributing vehicles");
        assert!(field.origin().source_set_complete(), "proven empty scope");
        assert_eq!(
            field.origin().contains_encrypted_source(),
            Some(true),
            "the encrypted Item identity still contributes"
        );
        Ok(())
    })?;
    assert_eq!(
        result.items.coverage.unreadable_headers,
        [CANDIDATE_INDEX],
        "the header can hide an Item"
    );
    assert!(
        result.fleet.coverage.unreadable_headers.is_empty(),
        "the readable Item path excludes vehicle ownership"
    );
    Ok(())
}

#[test]
fn damaged_ship_header_prevents_claiming_an_empty_fleet() -> TestResult {
    let path = "libs/foundry/records/entities/spaceships/fixture_header.xml";
    let result = survey(path, |item| {
        let field = item.default_mount_editability();
        assert_eq!(field.state(), SourceValueState::Unreadable, "unknown fleet");
        assert!(field.value().is_none(), "no observed zero counts");
        assert!(!field.origin().source_set_complete(), "unproved scope");
        assert_eq!(
            field.origin().contains_encrypted_source(),
            None,
            "encryption of unobserved mounts is unknown"
        );
        Ok(())
    })?;
    assert!(
        result.items.coverage.unreadable_headers.is_empty(),
        "the readable vehicle path excludes Item ownership"
    );
    assert_eq!(
        result.fleet.coverage.unreadable_headers,
        [CANDIDATE_INDEX],
        "the header can hide a vehicle"
    );
    Ok(())
}

fn survey(
    path: &str,
    check: impl Fn(&Item<'_>) -> TestResult,
) -> TestResult<ItemWithDefaultMountsVisitSummary> {
    let bytes = super::damaged_header(Fault::SourceType, NON_ITEM, path)?;
    let (_folder, archive) = common::open_bytes(bytes, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let all = CatalogRecordSelection::All;
    let mixed = session.visit_loadouts(all, None, |_| -> TestResult { Ok(()) })?;
    assert_eq!(
        mixed.coverage.unreadable_headers,
        [CANDIDATE_INDEX],
        "mixed admission still reports both kinds of possible owner"
    );
    let result = session.visit_items_with_default_mounts(all, None, |_, item| check(item))?;
    assert!(
        result.items.row_count > 0,
        "the readable Items were visited"
    );
    assert_eq!(result.fleet.owner_count, 0, "no admitted vehicle");
    assert_eq!(result.fleet.row_count, 0, "no emitted vehicle");
    assert_eq!(result.mounts.vehicle_records, 0, "no observed vehicle");
    let values = session
        .parsed(None)?
        .values_only()
        .visit_items_with_default_mounts(all, None, |_, item| -> TestResult {
            let state = item.default_mount_editability().state();
            let expected = if path == ITEM_PATH {
                SourceValueState::Present
            } else {
                SourceValueState::Unreadable
            };
            assert_eq!(state, expected, "damaged header still controls fleet scope");
            Ok(())
        })?;
    assert_eq!(
        values.items.row_count, result.items.row_count,
        "readable Items"
    );
    assert_eq!(
        values.items.selection.unreadable_headers, result.items.coverage.unreadable_headers,
        "unreadable Item candidates"
    );
    assert_eq!(
        values.fleet.selection.unreadable_headers, result.fleet.coverage.unreadable_headers,
        "unreadable vehicle candidates"
    );
    Ok(result)
}
