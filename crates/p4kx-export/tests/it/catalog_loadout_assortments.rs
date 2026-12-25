// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{
    self, LoadoutAssortmentGroup, LoadoutAssortmentSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_export::{CatalogError, CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::{
    Archive, CancelToken, DataForgeEntry, ProvenanceMode, SourceValueState, SourcedValue,
};
use serde_json::Value;

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[path = "catalog_loadout_assortment_fixture.rs"]
mod fixture;
#[path = "catalog_loadout_assortment_values.rs"]
mod values;
use fixture::Case;

const ROWS: &str = "/definitions/loadoutAssortments/rows";

#[test]
fn public_assortment_markers_match_both_canonical_catalog_profiles() -> TestResult {
    for (origin, encrypted) in [(DcbOrigin::Plain, false), (DcbOrigin::Encrypted, true)] {
        let (_folder, archive) = common::open(&fixture::database(Case::Complete), origin)?;
        let actual = equipment::with_loadout_assortments(
            &archive,
            CatalogRecordSelection::All,
            None,
            |snapshot| -> TestResult<Value> {
                assert!(
                    matches!(snapshot.availability, DatasetAvailability::Available),
                    "the declared assortment family is available"
                );
                assert!(
                    snapshot.coverage.incomplete_fields.is_empty(),
                    "the complete fixture has no incomplete fields"
                );
                assert_marker_inventory(&snapshot.source_inventory);
                check_complete(&snapshot, encrypted)?;
                Ok(serde_json::to_value(snapshot.rows)?)
            },
        )??;
        for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
            assert_eq!(
                actual,
                catalog_marker_rows(&archive, &common::options(), mode)?,
                "all alternatives retain their original order, values and markers in {mode:?}"
            );
        }
    }
    Ok(())
}

fn catalog_marker_rows(
    archive: &Archive,
    options: &CatalogOptions<'_>,
    mode: ProvenanceMode,
) -> TestResult<Value> {
    let mut catalog: Value =
        serde_json::from_slice(build_catalog(archive, options.with_provenance_mode(mode))?.json())?;
    let schema = p4kx_export::catalog_schema_for(mode);
    jsonschema::validator_for(&schema)?
        .validate(&catalog)
        .map_err(|error| error.to_string())?;
    let body = if mode == ProvenanceMode::Full {
        proof::closure(&catalog)?;
        &mut catalog
    } else {
        catalog
            .get_mut("catalog")
            .ok_or("the marker catalog envelope")?
    };
    let mut rows = body
        .pointer_mut(ROWS)
        .ok_or("canonical assortment rows")?
        .take();
    if mode == ProvenanceMode::Full {
        project_full_value(&mut rows)?;
    }
    Ok(rows)
}

fn check_complete(snapshot: &LoadoutAssortmentSnapshot<'_>, encrypted: bool) -> TestResult {
    let [row] = snapshot.rows.as_slice() else {
        return Err("one original assortment".into());
    };
    assert_eq!(
        row.requirement.state(),
        SourceValueState::Null,
        "the stored null requirement stays null"
    );
    let [first, second] = row
        .grouped_loadouts
        .value()
        .ok_or("original groups")?
        .as_slice()
    else {
        return Err("two ordered original groups with a repeated name".into());
    };
    let first = first.value().ok_or("first original group")?;
    let second = second.value().ok_or("second original group")?;
    assert_eq!(
        first.group.value(),
        Some(&"Body"),
        "an undeclared original Enum option stays unchanged"
    );
    assert_eq!(
        first.group.value(),
        second.group.value(),
        "repeated group names survive"
    );
    check_first_group(first, encrypted)?;
    assert_eq!(
        second.loadouts.value().ok_or("second alternatives")?.len(),
        1,
        "the second group keeps its own alternatives"
    );
    Ok(())
}

fn check_first_group(first: &LoadoutAssortmentGroup<'_>, encrypted: bool) -> TestResult {
    assert_eq!(
        first
            .requirement
            .value()
            .ok_or("tag requirement")?
            .source_type()
            .value(),
        Some(&"SLoadoutRequirementTags"),
        "the first group retains its concrete tag requirement"
    );
    let loadouts = first.loadouts.value().ok_or("ordered alternatives")?;
    assert_eq!(loadouts.len(), 2, "every alternative remains available");
    for (slot, expected) in loadouts.iter().zip([
        "SItemPortLoadoutManualParams",
        "SItemPortLoadoutRandomGeneratedParams",
    ]) {
        let source = slot.value().ok_or("readable alternative")?;
        assert_eq!(
            source.source_type().value(),
            Some(&expected),
            "each alternative retains its subtype in source order"
        );
        assert_eq!(
            slot.origin().contains_encrypted_source(),
            Some(encrypted),
            "the alternative inherits its actual Archive marker"
        );
        assert!(
            !source.additional_fields().roots().is_empty(),
            "the full original branch is retained"
        );
    }
    Ok(())
}

#[test]
fn assortment_absent_fields_do_not_become_null_or_empty_values() -> TestResult {
    let (_folder, archive) =
        common::open(&fixture::database(Case::UndeclaredFields), DcbOrigin::Plain)?;
    equipment::with_loadout_assortments(
        &archive,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let [row] = snapshot.rows.as_slice() else {
                return Err("one original empty declaration".into());
            };
            assert_eq!(
                row.requirement.state(),
                SourceValueState::Absent,
                "an undeclared requirement stays absent"
            );
            assert_eq!(
                row.grouped_loadouts.state(),
                SourceValueState::Absent,
                "an undeclared group array stays absent"
            );
            assert!(
                snapshot.coverage.incomplete_fields.is_empty(),
                "absent declarations do not create incomplete coverage"
            );
            Ok(())
        },
    )??;
    Ok(())
}

#[test]
fn assortment_family_absence_and_declared_empty_selection_stay_distinct() -> TestResult {
    for declared in [false, true] {
        let (_folder, archive) = common::open(&fixture::empty(declared), DcbOrigin::Plain)?;
        equipment::with_loadout_assortments(
            &archive,
            CatalogRecordSelection::All,
            None,
            |snapshot| {
                assert!(
                    matches!(
                        (declared, snapshot.availability),
                        (false, DatasetAvailability::Absent)
                            | (true, DatasetAvailability::Available)
                    ),
                    "availability follows the family declaration in an empty selection"
                );
                assert!(
                    snapshot.rows.is_empty(),
                    "the empty selection contains no rows"
                );
            },
        )?;
    }
    Ok(())
}

#[test]
fn corrupt_nested_assortment_values_and_invalid_slots_are_incomplete() -> TestResult {
    for case in [
        Case::UnreadableNested,
        Case::InvalidSlots,
        Case::WrongGroupStorage,
    ] {
        let (_folder, archive) = common::open(&fixture::database(case), DcbOrigin::Encrypted)?;
        let expected = diagnostic_rows(&archive)?;
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
            .with_loadout_assortments(
                CatalogRecordSelection::RecordIndex(0),
                None,
                |snapshot| -> TestResult {
                    assert_marker_inventory(&snapshot.source_inventory);
                    assert_eq!(
                        snapshot.coverage.incomplete_fields,
                        [0],
                        "the selected original record reports incomplete fields"
                    );
                    assert!(
                        snapshot.coverage.unreadable_bodies.is_empty(),
                        "the record body remains available around its incomplete slots"
                    );
                    assert_eq!(
                        serde_json::to_value(&snapshot.rows)?,
                        expected,
                        "the selective SDK rows match both diagnostic Catalog profiles"
                    );
                    if matches!(case, Case::WrongGroupStorage) {
                        let group = snapshot.rows[0]
                            .grouped_loadouts
                            .value()
                            .ok_or("original groups")?[0]
                            .value()
                            .ok_or("original group")?;
                        assert_eq!(
                            group.group.state(),
                            SourceValueState::Invalid,
                            "String storage cannot satisfy the nominal Enum declaration"
                        );
                    }
                    if matches!(case, Case::InvalidSlots) {
                        check_slot_states(&snapshot)?;
                    }
                    Ok(())
                },
            )??;
    }
    Ok(())
}

fn diagnostic_rows(archive: &Archive) -> TestResult<Value> {
    assert!(
        matches!(
            build_catalog(archive, &common::options()),
            Err(CatalogError::IncompleteExport(_))
        ),
        "Normal mode refuses an incomplete assortment"
    );
    let mut options = common::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let expected = catalog_marker_rows(archive, &options, ProvenanceMode::Full)?;
    assert_eq!(
        expected,
        catalog_marker_rows(archive, &options, ProvenanceMode::MarkersOnly)?,
        "both diagnostic catalog profiles preserve damaged and invalid slots"
    );
    Ok(expected)
}

fn check_slot_states(snapshot: &LoadoutAssortmentSnapshot<'_>) -> TestResult {
    let row = snapshot.rows.first().ok_or("original assortment")?;
    let group = row
        .grouped_loadouts
        .value()
        .and_then(|groups| groups.first())
        .and_then(|slot| slot.value())
        .ok_or("original group")?;
    let slots = group.loadouts.value().ok_or("original alternative slots")?;
    assert_eq!(
        slots.iter().map(SourcedValue::state).collect::<Vec<_>>(),
        [
            SourceValueState::Present,
            SourceValueState::Null,
            SourceValueState::Unsupported,
            SourceValueState::Unreadable
        ],
        "each original slot survives, including an instance owned twice"
    );
    let first = slots
        .first()
        .and_then(|slot| slot.value())
        .ok_or("first original slot")?;
    assert_eq!(
        first.source_type().value(),
        Some(&"SItemPortLoadoutManualParams"),
        "the valid first slot retains its original subtype"
    );
    Ok(())
}

#[test]
fn cancelled_assortment_reads_never_invoke_the_consumer() -> TestResult {
    let (_folder, archive) = common::open(&fixture::database(Case::Complete), DcbOrigin::Plain)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut called = false;
    let result = equipment::with_loadout_assortments(
        &archive,
        CatalogRecordSelection::All,
        Some(&cancel),
        |_| called = true,
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "the selective query reports cancellation"
    );
    assert!(!called, "a cancelled query skips the consumer");
    Ok(())
}

#[test]
fn assortment_guid_and_physical_selections_preserve_the_same_original_row() -> TestResult {
    let (_folder, archive) = common::open(&fixture::database(Case::Complete), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut all = None;
    for selection in [
        CatalogRecordSelection::All,
        CatalogRecordSelection::Guid(common::guid(0x1048).parse()?),
        CatalogRecordSelection::RecordIndex(0),
    ] {
        let rows = equipment::with_loadout_assortments_from(
            &archive,
            &entry,
            selection,
            None,
            |snapshot| serde_json::to_value(snapshot.rows),
        )??;
        if let Some(expected) = &all {
            assert_eq!(
                &rows, expected,
                "same physical source rows in every matching selection"
            );
        } else {
            all = Some(rows);
        }
    }
    Ok(())
}

#[test]
fn assortment_group_schema_preserves_an_open_sourced_label() -> TestResult {
    for schema in [
        p4kx_export::catalog_schema(),
        p4kx_export::catalog_marker_schema(),
    ] {
        let group = proof::at(&schema, "/$defs/LoadoutAssortmentGroup/properties/group")?;
        assert_eq!(
            group.get("$ref"),
            Some(&Value::from("#/$defs/SourcedValueOfstring")),
            "both schema profiles use the sourced open label"
        );
        let value = proof::at(&schema, "/$defs/SourcedValueOfstring/properties/value")?;
        assert!(
            value.get("enum").is_none(),
            "original Enum options are an open source vocabulary"
        );
    }
    Ok(())
}
