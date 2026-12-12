// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_extraction::{Record, RecordTree, Value as Original, ValueError};
use serde_json::{Value, json};

use crate::catalog_v3_consumer::source_values::marker_source_value;

use super::TestResult;

#[cfg(test)]
#[path = "starmap_definitions_compare_tests.rs"]
mod tests;

pub(super) fn physical_index(row: &Value) -> TestResult<u32> {
    Ok(u32::try_from(
        present(field(row, "recordIndex")?)?
            .as_u64()
            .ok_or("physical starmap definition index")?,
    )?)
}

pub(super) fn identity(record: &Record<'_>, row: &Value, source_type: &str) -> TestResult {
    require(
        record.type_name().ok() == Some(source_type),
        "original starmap type mismatch",
    )?;
    require(
        present(field(row, "guid")?)?.as_str() == Some(record.guid().to_string().as_str()),
        "original starmap GUID mismatch",
    )?;
    require(
        present(field(row, "recordPath")?)?.as_str() == Some(record.record_path()?),
        "original starmap path mismatch",
    )?;
    require(
        present(field(row, "sourceType")?)?.as_str() == Some(source_type),
        "starmap source type mismatch",
    )
}

pub(super) fn body(kind: Kind, tree: &RecordTree<'_>, row: &Value) -> TestResult<usize> {
    match kind {
        Kind::StarmapObjects => {
            verify_object(tree, row)?;
            Ok(0)
        }
        Kind::StarmapTypes => {
            for name in [
                "name",
                "spawnNavPoints",
                "showInMapSelectList",
                "validQuantumTravelDestination",
            ] {
                verify_scalar(tree.field(name), field(row, name)?)?;
            }
            Ok(0)
        }
        Kind::StarmapPresets => verify_preset(tree, row),
        Kind::StarmapAmenities => {
            verify_scalar(tree.field("icon"), field(row, "icon")?)?;
            verify_reference(tree.field("requiredEntity"), field(row, "requiredEntity")?)?;
            Ok(0)
        }
        Kind::ArMarkerConfigurations => verify_scalar(
            tree.field("allowScreenSpaceGrouping"),
            field(row, "allowScreenSpaceGrouping")?,
        ),
        _ => Err("unhandled starmap definition family".into()),
    }
}

fn verify_preset(tree: &RecordTree<'_>, row: &Value) -> TestResult<usize> {
    verify_reference(tree.field("type"), field(row, "type")?)?;
    let mut settings = 0;
    for (name, fields) in [
        ("visibilitySettings", &["hideInWorld", "blockTravel"][..]),
        (
            "displaySettings",
            &["size", "minimumDisplaySize", "navIcon"][..],
        ),
        (
            "quantumTravelData",
            &["arrivalRadius", "obstructionRadius"][..],
        ),
        (
            "locationParams",
            &["excludeFromLevelLoad", "exposeForPlayerCreatedMissions"][..],
        ),
        ("radarSettings", &["isScannable"][..]),
    ] {
        let Some(Original::Struct(original)) = tree.field(name) else {
            verify_state(tree.field(name), field(row, name)?)?;
            continue;
        };
        let block = present(field(row, name)?)?;
        for member in fields {
            settings += verify_scalar(original.field(member), field(block, member)?)?;
        }
    }
    Ok(settings)
}

fn verify_object(tree: &RecordTree<'_>, row: &Value) -> TestResult {
    for name in [
        "size",
        "minimumDisplaySize",
        "hideInStarmap",
        "hideInWorld",
        "blockTravel",
        "isScannable",
        "noAutoBodyRecovery",
    ] {
        verify_scalar(tree.field(name), field(row, name)?)?;
    }
    for name in [
        "type",
        "parent",
        "jurisdiction",
        "affiliation",
        "locationHierarchyTag",
    ] {
        verify_reference(tree.field(name), field(row, name)?)?;
    }
    verify_quantum_travel(
        tree.field("quantumTravelData"),
        field(row, "quantumTravelData")?,
    )?;
    let amenities = field(row, "amenities")?;
    let Some(Original::Array(original)) = tree.field("amenities") else {
        return verify_state(tree.field("amenities"), amenities);
    };
    let rows = present(amenities)?
        .as_array()
        .ok_or("ordered original amenity links")?;
    require(
        rows.len() == original.len(),
        "starmap amenity cardinality mismatch",
    )?;
    for (row, slot) in rows.iter().zip(original.iter()) {
        verify_reference(Some(slot), row)?;
    }
    Ok(())
}

fn verify_quantum_travel(source: Option<&Original<'_>>, row: &Value) -> TestResult {
    let Some(Original::Struct(original)) = source else {
        return verify_state(source, row);
    };
    let block = present(row)?;
    for name in [
        "obstructionRadius",
        "arrivalRadius",
        "adoptionRadius",
        "arrivalPointDetectionOffset",
        "subPointRadiusMultiplier",
    ] {
        verify_scalar(original.field(name), field(block, name)?)?;
    }
    Ok(())
}

fn verify_scalar(source: Option<&Original<'_>>, row: &Value) -> TestResult<usize> {
    let expected = match source {
        Some(Original::Bool(value)) => json!(value),
        Some(Original::String(value) | Original::Enum(value)) => json!(value),
        Some(Original::Single(value)) => {
            verify_float(
                row,
                &format!("{:08x}", value.to_bits()),
                &json!(value.is_finite().then_some(value)),
            )?;
            return Ok(1);
        }
        Some(Original::Double(value)) => {
            verify_float(
                row,
                &format!("{:016x}", value.to_bits()),
                &json!(value.is_finite().then_some(value)),
            )?;
            return Ok(1);
        }
        _ => return verify_state(source, row).map(|()| 0),
    };
    require(
        marker_source_value(row)? == Some(&expected),
        "starmap source scalar mismatch",
    )?;
    Ok(1)
}

fn verify_float(row: &Value, bits: &str, finite: &Value) -> TestResult {
    let payload = present(row)?;
    require(
        field(payload, "rawBits")? == &json!(bits),
        "starmap original IEEE bits mismatch",
    )?;
    require(
        field(payload, "finite")? == finite,
        "starmap original finite projection mismatch",
    )
}

fn verify_reference(source: Option<&Original<'_>>, row: &Value) -> TestResult {
    let guid = match source {
        Some(Original::Reference(target)) => target.guid(),
        Some(Original::Error(
            ValueError::DanglingReference { guid }
            | ValueError::UnexpectedReferenceType { guid, .. },
        )) => *guid,
        _ => return verify_state(source, row),
    };
    let link = present(row)?;
    require(
        marker_source_value(field(link, "guid")?)? == Some(&json!(guid.to_string())),
        "starmap original reference GUID mismatch",
    )
}

fn verify_state(source: Option<&Original<'_>>, row: &Value) -> TestResult {
    let expected = match source {
        None => "absent",
        Some(Original::Null) => "null",
        Some(Original::Error(_)) => "unreadable",
        Some(_) => "invalid",
    };
    require(
        marker_source_value(row)?.is_none(),
        "non-present starmap source has a payload",
    )?;
    require(
        field(row, "state")? == expected,
        "starmap original source state mismatch",
    )
}

fn present(carrier: &Value) -> TestResult<&Value> {
    marker_source_value(carrier)?.ok_or_else(|| "expected present starmap source value".into())
}

fn field<'row>(row: &'row Value, name: &str) -> TestResult<&'row Value> {
    row.get(name)
        .ok_or_else(|| format!("missing starmap field {name}").into())
}

pub(super) fn require(value: bool, reason: &'static str) -> TestResult {
    if value { Ok(()) } else { Err(reason.into()) }
}
