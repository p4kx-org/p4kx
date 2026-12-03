// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::InventoryVector3;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ItemPortSnapshot,
};
use p4kx_export::{CatalogError, CatalogPublicationMode, build_catalog};
use p4kx_extraction::{Archive, DataForgeEntry, SourceValueState, SourcedValue};
use serde_json::{Value, json};

use crate::canonical_header::wire::Wire;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

use super::{TestResult, common, proof};

#[path = "catalog_item_port_direction_fixture.rs"]
mod fixture;
use fixture::{Case, database};

const ROW: &str = "/configurations/itemPorts/rows/0";

#[test]
fn detach_direction_matches_original_bits_origins_and_canonical_rows() -> TestResult {
    for (origin, encrypted) in [
        (common::DcbOrigin::Plain, false),
        (common::DcbOrigin::Encrypted, true),
    ] {
        let (_folder, archive) = common::open(&database(Case::Complete), origin)?;
        compare(&archive, Case::Complete, encrypted)?;
    }
    Ok(())
}

#[test]
fn default_markers_keep_original_direction_and_coordinate_origins() -> TestResult {
    let (_folder, archive) = common::open(&database(Case::Complete), common::DcbOrigin::Encrypted)?;
    let catalog: Value =
        serde_json::from_slice(build_catalog(&archive, &common::options())?.json())?;
    jsonschema::validator_for(&p4kx_export::catalog_marker_schema())?
        .validate(&catalog)
        .map_err(|error| error.to_string())?;
    let expected = proof::at(&catalog, &format!("/catalog{ROW}"))?;
    let entry = DataForgeEntry::read(&archive)?;
    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_item_ports(CatalogRecordSelection::RecordIndex(0), None, |snapshot| {
        check_snapshot(&snapshot, expected, Case::Complete, true)
    })??;
    Ok(())
}

#[test]
fn detach_direction_distinguishes_absence_and_malformed_sources() -> TestResult {
    for case in [
        Case::Absent,
        Case::MissingAxis,
        Case::InvalidAxis,
        Case::UnreadableAxis,
        Case::NullPointer,
    ] {
        let (_folder, archive) = common::open(&database(case), common::DcbOrigin::Encrypted)?;
        compare(&archive, case, true)?;
    }
    Ok(())
}

fn compare(archive: &Archive, case: Case, encrypted: bool) -> TestResult {
    let catalog = canonical(archive, case)?;
    let original = proof::at(&catalog, ROW)?;
    if matches!(case, Case::Complete) {
        for axis in ["x", "y", "z"] {
            let path = format!("/ports/value/0/value/detachDirection/value/{axis}");
            let observations = proof::uses(&catalog, proof::at(original, &path)?)?;
            assert!(
                observations.iter().any(|used| used
                    .pointer("/location/namespace")
                    .and_then(Value::as_str)
                    == Some("dataforgeValue")
                    && used.pointer("/location/indices/0").and_then(Value::as_str) == Some("0")),
                "the {axis} component comes from the original owner Record"
            );
        }
    }
    let mut expected = original.clone();
    project_full_value(&mut expected)?;
    let validator = jsonschema::validator_for(&p4kx_export::catalog_schema())?;
    validator
        .validate(&catalog)
        .map_err(|error| error.to_string())?;
    let entry = DataForgeEntry::read(archive)?;
    CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_item_ports(CatalogRecordSelection::RecordIndex(0), None, |snapshot| {
        check_snapshot(&snapshot, &expected, case, encrypted)
    })??;
    proof::closure(&catalog)
}

fn canonical(archive: &Archive, case: Case) -> TestResult<Value> {
    let mut options = common::options();
    let strict = build_catalog(archive, options.with_full_provenance());
    if matches!(
        case,
        Case::InvalidAxis | Case::UnreadableAxis | Case::NullPointer
    ) {
        assert!(
            matches!(strict, Err(CatalogError::IncompleteExport(_))),
            "{case:?} prevents a complete export"
        );
        options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
        return Ok(serde_json::from_slice(
            build_catalog(archive, options.with_full_provenance())?.json(),
        )?);
    }
    Ok(serde_json::from_slice(strict?.json())?)
}

fn check_snapshot(
    snapshot: &ItemPortSnapshot<'_>,
    expected: &Value,
    case: Case,
    encrypted: bool,
) -> TestResult {
    assert_marker_inventory(&snapshot.source_inventory);
    let [container] = snapshot.rows.as_slice() else {
        return Err("one admitted original port-container component".into());
    };
    assert_eq!(
        serde_json::to_value(container)?,
        *expected,
        "canonical SDK row"
    );
    let [slot] = container
        .ports()
        .value()
        .ok_or("readable original slots")?
        .as_slice()
    else {
        return Err("one original port".into());
    };
    let port = slot.value().ok_or("readable original port")?;
    let direction = port.detach_direction();
    let wire = Wire::new(
        proof::at(expected, "/ports/value/0/value/detachDirection")?,
        &snapshot.source_inventory,
    );
    check_direction(direction, wire, case, encrypted)?;
    let expected_failures = usize::from(matches!(
        case,
        Case::InvalidAxis | Case::UnreadableAxis | Case::NullPointer
    ));
    assert_eq!(
        snapshot.coverage.incomplete_fields.len(),
        expected_failures,
        "{case:?} reports one coverage diagnostic only for malformed source data"
    );
    assert!(
        snapshot.coverage.unreadable_bodies.is_empty(),
        "the owner remains readable"
    );
    Ok(())
}

fn check_direction(
    direction: &SourcedValue<InventoryVector3<'_>>,
    wire: Wire<'_>,
    case: Case,
    encrypted: bool,
) -> TestResult {
    wire.cell(direction, |vector, wire| {
        wire.field("x")?
            .cell(vector.x(), |number, wire| wire.float32(number))?;
        wire.field("y")?
            .cell(vector.y(), |number, wire| wire.float32(number))?;
        wire.field("z")?
            .cell(vector.z(), |number, wire| wire.float32(number))?;
        assert_eq!(
            vector.x().value().ok_or("original x")?.raw_bits(),
            0x8000_0000,
            "the x coordinate retains negative zero"
        );
        assert_eq!(
            vector.y().value().ok_or("original y")?.raw_bits(),
            0x7fc0_1234,
            "the y coordinate retains the original NaN bits"
        );
        assert_eq!(
            vector.y().value().ok_or("original y")?.finite(),
            None,
            "NaN has no finite representation"
        );
        check_axes(vector, case, encrypted);
        Ok(())
    })?;
    let state = match case {
        Case::Absent => SourceValueState::Absent,
        Case::NullPointer => SourceValueState::Invalid,
        _ => SourceValueState::Present,
    };
    assert_eq!(direction.state(), state, "{case:?} original vector state");
    assert_eq!(
        direction.origin().contains_encrypted_source(),
        Some(encrypted),
        "the vector marker follows its complete original source"
    );
    Ok(())
}

fn check_axes(vector: &InventoryVector3<'_>, case: Case, encrypted: bool) {
    let expected_z = match case {
        Case::MissingAxis => SourceValueState::Absent,
        Case::InvalidAxis => SourceValueState::Invalid,
        Case::UnreadableAxis => SourceValueState::Unreadable,
        _ => SourceValueState::Present,
    };
    assert_eq!(vector.z().state(), expected_z, "{case:?} original z state");
    for axis in [vector.x(), vector.y(), vector.z()] {
        assert_eq!(
            axis.origin().contains_encrypted_source(),
            Some(encrypted),
            "each coordinate retains its original source marker"
        );
        assert!(
            axis.origin().source_uses_refs().is_empty(),
            "SDK coordinates expose their encryption markers"
        );
    }
    if let Some(z) = vector.z().value() {
        assert_eq!(z.raw_bits(), 0x3f40_0000, "original finite z bits");
        assert_eq!(z.finite(), Some(0.75), "original finite z value");
    }
}

#[test]
fn detach_direction_schema_uses_the_shared_sourced_vector_in_both_profiles() -> TestResult {
    for schema in [
        p4kx_export::catalog_schema(),
        p4kx_export::catalog_marker_schema(),
    ] {
        let definition = proof::at(&schema, "/$defs/ItemPort")?;
        assert_eq!(
            proof::at(definition, "/properties/detachDirection/$ref")?,
            &json!("#/$defs/SourcedValueOfInventoryVector3"),
            "the original vector retains the common source-state contract"
        );
        assert!(
            proof::rows(definition, "/required")?.contains(&json!("detachDirection")),
            "missing sources use an explicit cell instead of omitting the property"
        );
    }
    Ok(())
}
