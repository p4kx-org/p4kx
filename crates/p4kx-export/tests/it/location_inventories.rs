// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub(super) mod fixture;

use p4kx_export::catalog_queries::starmap::{
    LocationInventory, LocationInventorySnapshot, with_location_inventories,
    with_location_inventories_from,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, DefinitionStatus,
};
use p4kx_extraction::{CancelToken, DataForgeEntry, SourceValueState};
use p4kx_testkit::{DataForgeBuilder, TestStruct, TestType};

use self::fixture::{FAMILY, OWNER, database, owner, with_owner};
use crate::commodity_v3_fixture::{DcbOrigin, TestResult, open};
use crate::sdk_fixture_catalogs::assert_marker_inventory;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;

#[test]
fn registrations_and_redirects_preserve_slots_flags_and_encryption() -> TestResult {
    for (origin, marker) in [
        (DcbOrigin::Plain, Some(false)),
        (DcbOrigin::Encrypted, Some(true)),
        (DcbOrigin::Unknown, None),
    ] {
        let (_folder, archive) = open(&database(&[20, 10, 20], &[(20, 10)]), origin)?;
        with_location_inventories(&archive, ALL, None, |snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            assert!(
                matches!(snapshot.selection(), CatalogRecordSelection::All),
                "the snapshot reports the supplied selection"
            );
            assert!(
                matches!(snapshot.availability(), DatasetAvailability::Available),
                "the inventory family is declared"
            );
            assert_eq!(
                snapshot.coverage(),
                &CatalogRecordCoverage::default(),
                "all selected source fields are readable"
            );
            let [row] = snapshot.rows() else {
                return Err("expected one owner".into());
            };
            assert_eq!(
                row.header().record_index().value(),
                Some(&0),
                "the declaration preserves its physical index"
            );
            let container = row
                .container_params()
                .value()
                .ok_or("missing configuration")?;
            assert_eq!(
                container.target_record_index().value(),
                Some(&1),
                "the configuration points to a separate Record"
            );
            assert_eq!(
                container.target_type().value().map(String::as_str),
                Some("InventoryContainer"),
                "the configuration is an inventory container"
            );
            check_registrations(row, marker)?;
            check_redirect(row, marker)
        })??;
    }
    Ok(())
}

fn check_registrations(row: &LocationInventory<'_>, marker: Option<bool>) -> TestResult {
    let slots = row.locations().value().ok_or("missing registrations")?;
    assert_eq!(slots.len(), 3, "repeated locations keep distinct slots");
    for (position, (slot, target)) in slots.iter().zip([3, 2, 3]).enumerate() {
        assert_eq!(
            slot.origin().contains_encrypted_source(),
            marker,
            "each original slot retains the input marker"
        );
        let place = slot.value().ok_or("missing registration")?;
        let link = place.location().value().ok_or("missing location")?;
        assert!(
            matches!(link.status(), DefinitionStatus::Present),
            "the location resolves"
        );
        assert_eq!(
            link.target_record_index().value(),
            Some(&target),
            "slot order follows the declaration"
        );
        assert_eq!(
            link.guid().origin().contains_encrypted_source(),
            marker,
            "the referenced GUID retains the input marker"
        );
        assert_eq!(
            place.visible_to_player().value(),
            Some(&(position == 0)),
            "visibility belongs to the slot"
        );
        assert_eq!(
            place.lawful().value(),
            Some(&(position != 0)),
            "lawfulness belongs to the slot"
        );
        assert_eq!(
            place.impound_location().value(),
            Some(&(position == 1)),
            "impound status belongs to the slot"
        );
        assert_eq!(
            place.lawful().origin().contains_encrypted_source(),
            marker,
            "the flag retains the input marker"
        );
    }

    Ok(())
}

fn check_redirect(row: &LocationInventory<'_>, marker: Option<bool>) -> TestResult {
    let [edge] = row
        .location_redirects()
        .value()
        .ok_or("missing redirects")?
        .as_slice()
    else {
        return Err("expected one redirect".into());
    };
    let edge = edge.value().ok_or("missing redirect")?;
    for (field, index) in [(edge.location(), 3), (edge.inventory_location(), 2)] {
        assert_eq!(
            field.origin().contains_encrypted_source(),
            marker,
            "each redirect endpoint retains the input marker"
        );
        assert_eq!(
            field
                .value()
                .and_then(|link| link.target_record_index().value()),
            Some(&index),
            "redirect direction follows the declaration"
        );
    }

    Ok(())
}

#[test]
fn missing_and_wrong_targets_keep_the_original_guid() -> TestResult {
    with_owner(
        database(&[10], &[(10, 99), (10, OWNER.try_into()?)]),
        |row| -> TestResult {
            let slots = row
                .location_redirects()
                .value()
                .ok_or("missing redirects")?;
            let [dangling, wrong] = slots.as_slice() else {
                return Err("expected two redirects".into());
            };
            let dangling = dangling
                .value()
                .and_then(|edge| edge.inventory_location().value())
                .ok_or("lost dangling reference")?;
            let wrong = wrong
                .value()
                .and_then(|edge| edge.inventory_location().value())
                .ok_or("lost wrong-type reference")?;
            assert!(
                matches!(dangling.status(), DefinitionStatus::Dangling),
                "a missing Record remains dangling"
            );
            assert_eq!(
                dangling.guid().value().map(ToString::to_string).as_deref(),
                Some("00000000-0000-0000-0000-000000000063"),
                "the unresolved target retains its original GUID"
            );
            assert!(
                dangling.target_record_index().value().is_none(),
                "a missing target has no physical index"
            );
            assert!(
                matches!(wrong.status(), DefinitionStatus::UnexpectedTargetType),
                "the target family must match"
            );
            assert_eq!(
                wrong.guid().value(),
                row.header().guid().value(),
                "wrong-type references retain their GUID"
            );
            Ok(())
        },
    )?
}

#[test]
fn explicit_empty_absent_and_malformed_arrays_remain_distinct() -> TestResult {
    with_owner(database(&[], &[]), |row| {
        assert!(
            row.locations().value().is_some_and(Vec::is_empty),
            "an explicit empty registration array stays present"
        );
        assert!(
            row.location_redirects().value().is_some_and(Vec::is_empty),
            "an explicit empty redirect array stays present"
        );
    })?;
    let malformed = DataForgeBuilder::new()
        .structure(TestStruct::new("Other"))
        .structure(TestStruct::new(FAMILY).array("locations", TestType::Class("Other".into())))
        .record(owner(OWNER));
    let (_folder, archive) = open(&malformed, DcbOrigin::Plain)?;
    with_location_inventories(&archive, ALL, None, |snapshot| -> TestResult {
        let row = snapshot.rows().first().ok_or("lost affected owner")?;
        assert_eq!(
            row.location_redirects().state(),
            SourceValueState::Absent,
            "the undeclared redirect array stays absent"
        );
        assert_eq!(
            row.locations().state(),
            SourceValueState::Unsupported,
            "even an empty array must declare the expected family"
        );
        assert_eq!(
            snapshot.coverage().incomplete_fields,
            [0],
            "coverage identifies the affected physical owner"
        );
        Ok(())
    })?
}

fn indices(snapshot: &LocationInventorySnapshot<'_>) -> Vec<Option<u32>> {
    snapshot
        .rows()
        .iter()
        .map(|row| row.header().record_index().value().copied())
        .collect()
}

#[test]
fn selection_addresses_physical_owners_and_reports_unreadable_bodies() -> TestResult {
    let db = database(&[], &[])
        .record(owner(OWNER))
        .record(owner(1))
        .record(owner(2).with_instance_index(u16::MAX));
    let (_folder, archive) = open(&db, DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let guid = entry.open()?.record(0).ok_or("missing owner")?.guid();
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let all = with_location_inventories_from(&archive, &entry, ALL, None, |snapshot| {
        assert_eq!(
            snapshot.coverage().unreadable_bodies,
            [4],
            "an unreadable owner is reported independently"
        );
        indices(&snapshot)
    })?;
    assert_eq!(
        all,
        [Some(3), Some(0), Some(2)],
        "rows sort by GUID and then physical index"
    );
    let matching = session.with_location_inventories(
        CatalogRecordSelection::Guid(guid),
        None,
        |snapshot| indices(&snapshot),
    )?;
    assert_eq!(
        matching,
        [Some(0), Some(2)],
        "duplicate GUIDs retain both owners"
    );
    let single = parsed.with_location_inventories(
        CatalogRecordSelection::RecordIndex(2),
        None,
        |snapshot| indices(&snapshot),
    )?;
    assert_eq!(
        single,
        [Some(2)],
        "physical selection distinguishes duplicates"
    );
    Ok(())
}

#[test]
fn non_owner_selection_keeps_family_availability() -> TestResult {
    let (_folder, archive) = open(&database(&[], &[]), DcbOrigin::Plain)?;
    with_location_inventories(
        &archive,
        CatalogRecordSelection::RecordIndex(1),
        None,
        |snapshot| {
            assert!(
                snapshot.rows().is_empty(),
                "selecting a configuration yields no declarations"
            );
            assert!(
                matches!(snapshot.availability(), DatasetAvailability::Available),
                "empty selection preserves family availability"
            );
        },
    )?;
    Ok(())
}

#[test]
fn absent_family_cancellation_and_foreign_entry_are_distinct() -> TestResult {
    let (_folder, archive) = open(&crate::commodity_v3_fixture::database(), DcbOrigin::Plain)?;
    with_location_inventories(&archive, ALL, None, |snapshot| {
        assert!(
            snapshot.rows().is_empty(),
            "an absent family has no declarations"
        );
        assert!(
            matches!(snapshot.availability(), DatasetAvailability::Absent),
            "absence differs from empty selection"
        );
    })?;
    let (_other_folder, other) = open(&database(&[1], &[]), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&other)?;
    assert!(
        with_location_inventories_from(&archive, &entry, ALL, None, |_| ()).is_err(),
        "a foreign Entry must fail"
    );
    let cancel = CancelToken::new();
    let result = with_location_inventories(&other, ALL, Some(&cancel), |_snapshot| cancel.cancel());
    assert!(
        result.is_err(),
        "cancellation inside the callback prevents publication"
    );
    let mut called = false;
    let cancelled =
        with_location_inventories(&other, ALL, Some(&cancel), |_snapshot| called = true);
    assert!(cancelled.is_err(), "a pre-cancelled query must fail");
    assert!(!called, "pre-cancellation skips the callback");
    Ok(())
}
