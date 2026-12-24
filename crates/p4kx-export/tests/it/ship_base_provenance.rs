// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::time::UNIX_EPOCH;

use p4kx_export::ShipBaseOptions;
use p4kx_extraction::{Archive, DataForge, DataForgeEntry, FieldPath};
use serde_json::Value;

use crate::ship_base_fixture::write_nested_vehicle_provenance_archive;

use super::TestResult;

#[path = "ship_base_cargo_identity.rs"]
mod cargo_identity;
#[path = "ship_base_implementation_provenance.rs"]
mod implementation;
#[path = "ship_base_loadout_provenance.rs"]
mod loadout;
#[path = "ship_base_patch_provenance.rs"]
mod patch;
#[path = "ship_base_size_provenance.rs"]
mod size;
#[path = "ship_base_threshold_provenance.rs"]
mod thresholds;

#[test]
fn standalone_formats_keep_legacy_values_and_independent_exact_origins() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = write_nested_vehicle_provenance_archive(directory.path())?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let container = archive
        .entries()
        .first()
        .ok_or("synthetic containing Entry")?;
    let inner = archive.open_container(container)?;
    let entry = DataForgeEntry::read(&inner)?;
    let forge = entry.open()?;
    let built =
        p4kx_export::build_ship_base_from(&inner, &entry, &ShipBaseOptions::new(UNIX_EPOCH))?;
    let mut bytes = Vec::new();
    built.write_json(&mut bytes)?;
    let json: Value = serde_json::from_slice(&bytes)?;
    let rows = json
        .get("ships")
        .and_then(Value::as_array)
        .ok_or("standalone rows")?;
    let whole = json
        .get("provenance")
        .ok_or("JSON aggregate evidence closure")?;
    bytes.clear();
    built.write_ndjson(&mut bytes)?;
    let lines = std::str::from_utf8(&bytes)?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<Vec<Value>, _>>()?;
    assert_eq!(
        rows.len(),
        lines.len(),
        "preserve one NDJSON line per written Ship"
    );
    for ((expected, mut line), legacy) in rows.iter().zip(lines).zip(built.ships()) {
        let object = line.as_object_mut().ok_or("standalone line object")?;
        let local = object
            .remove("provenance")
            .ok_or("NDJSON evidence closure")?;
        assert_eq!(
            &line, expected,
            "both writers use identical flat vehicle rows"
        );
        for (field, value) in serde_json::to_value(legacy)?
            .as_object()
            .ok_or("legacy Ship")?
        {
            assert_eq!(
                line.get(field),
                Some(value),
                "legacy address and value: {field}"
            );
        }
        verify_line(&line, &local, whole)?;
        verify_nested_ground_enclosure(&line, &local, whole)?;
    }
    verify_mixed(rows, whole, &forge)?;
    size::verify_size_origins(rows, whole, &forge)?;
    loadout::verify_loadout_origins(rows, whole, &forge)
}

#[test]
fn encrypted_capacity_is_marked_when_mount_ancestry_is_incomplete() -> TestResult {
    let built = crate::ship_base_fixture::build(None)?;
    let (_, evidence) = built
        .rows_with_evidence()
        .find(|(ship, _)| ship.class_name == "ACME_Alpha")
        .ok_or("vehicle with encrypted cargo inputs")?;
    let address = FieldPath::parse("/cargo/grids/0/scu")?;
    let origin = evidence
        .field_origins()
        .get(&address)
        .ok_or("encrypted grid capacity origin")?;
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "an encrypted capacity contributor proves the marker"
    );
    assert!(
        !origin.source_set_complete(),
        "unobserved ancestors leave the contributor set incomplete"
    );
    Ok(())
}

fn verify_mixed(rows: &[Value], whole: &Value, forge: &DataForge<'_>) -> TestResult {
    let first = rows
        .iter()
        .find(|row| row.get("className").and_then(Value::as_str) == Some("ACME_Alpha"))
        .ok_or("vehicle using encrypted XML")?;
    assert_eq!(
        first.pointer("/fieldOrigins/~1guid/containsEncryptedSource"),
        Some(&Value::Bool(false)),
        "the original DataForge identity remains clear"
    );
    assert_eq!(
        first.pointer("/fieldOrigins/~1mass~1kg/containsEncryptedSource"),
        Some(&Value::Bool(true)),
        "the selected encrypted vehicle XML contributes to the original numerical value"
    );
    verify_grid_capacity_origins(first, whole, forge)?;

    let missing = rows
        .iter()
        .find(|row| row.get("className").and_then(Value::as_str) == Some("ACME_NoContainer"))
        .ok_or("vehicle with a grid but no capacity source")?;
    assert_eq!(
        missing.pointer("/cargo/grids/0/scu"),
        Some(&Value::Null),
        "a missing InventoryContainer leaves capacity null"
    );
    cargo_identity::verify_absent_container(missing, &by_id(whole, "uses")?)?;
    let origin = missing
        .pointer("/fieldOrigins/~1cargo~1grids~10~1scu")
        .ok_or("unavailable grid capacity origin")?;
    assert_eq!(
        origin.get("containsEncryptedSource"),
        Some(&Value::Null),
        "an unavailable capacity without known encrypted contributors keeps the marker unknown"
    );
    assert_eq!(
        origin.get("sourceSetComplete").and_then(Value::as_bool),
        Some(false),
        "missing capacity operands keep the contribution set incomplete"
    );
    Ok(())
}

fn verify_grid_capacity_origins(row: &Value, whole: &Value, forge: &DataForge<'_>) -> TestResult {
    let uses = by_id(whole, "uses")?;
    let cases = [
        ("InventoryContainer.grid_open", "ACME_Grid_Open", 16.0, 3),
        ("InventoryContainer.grid_closed", "ACME_Grid_Closed", 2.5, 1),
    ];
    for (index, (container, grid, capacity, operand_count)) in cases.into_iter().enumerate() {
        let address = format!("/cargo/grids/{index}/scu");
        assert_eq!(
            row.pointer(&address).and_then(Value::as_f64),
            Some(capacity),
            "grid {index} keeps the capacity from its own container"
        );
        let origin = row["fieldOrigins"]
            .get(address.as_str())
            .ok_or("grid capacity origin")?;
        assert_eq!(
            origin.get("containsEncryptedSource"),
            Some(&Value::Null),
            "unproved mount ancestry leaves grid {index}'s marker unknown"
        );
        assert_eq!(
            origin.get("sourceSetComplete").and_then(Value::as_bool),
            Some(false),
            "unobserved grid {index} mount ancestry keeps the contribution set incomplete"
        );
        let container_index = original_record_index(forge, container)?;
        let grid_index = original_record_index(forge, &format!("EntityClassDefinition.{grid}"))?;
        verify_grid_source_uses(&uses, origin, &container_index, &grid_index, operand_count)?;
        cargo_identity::verify_grid_guid_origin(row, &uses, index, &grid_index, &container_index)?;
        cargo_identity::verify_grid_mount_fields(row, &uses, index, &grid_index)?;
    }
    Ok(())
}

fn verify_grid_source_uses(
    uses: &BTreeMap<&str, &Value>,
    origin: &Value,
    container_index: &str,
    grid_index: &str,
    operand_count: usize,
) -> TestResult {
    let mut conversions = 0;
    let mut has_storage_selector = false;
    let mut has_mount_selector = false;
    for reference in references(origin)? {
        let usage = uses.get(reference).ok_or("grid source use")?;
        let namespace = usage.pointer("/location/namespace").and_then(Value::as_str);
        let field = usage.pointer("/location/field").and_then(Value::as_str);
        let record = usage.pointer("/location/indices/0").and_then(Value::as_str);
        let role = usage.get("role").and_then(Value::as_str);
        if namespace == Some("dataforgeRecordHeader")
            && field == Some("recordIndex")
            && record == Some(grid_index)
            && role == Some("selector")
        {
            has_mount_selector = true;
        }
        if namespace != Some("dataforgeValue") || field != Some("$value") {
            continue;
        }
        match role {
            Some("conversion") => {
                assert_eq!(
                    record,
                    Some(container_index),
                    "capacity operand of grid Record {grid_index}"
                );
                conversions += 1;
            }
            Some("selector") if record == Some(grid_index) => {
                has_storage_selector = true;
            }
            _ => {}
        }
    }
    assert_eq!(
        conversions, operand_count,
        "capacity operands of grid Record {grid_index}"
    );
    assert!(
        has_storage_selector,
        "the selected grid supplies its own storage reference"
    );
    assert!(
        has_mount_selector,
        "the physical installed grid was selected"
    );
    Ok(())
}

fn original_record_index(
    forge: &DataForge<'_>,
    name: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let record = forge
        .records()
        .find(|record| record.name().is_ok_and(|found| found == name))
        .ok_or("original fixture Record")?;
    Ok(record.index().to_string())
}

fn verify_line(row: &Value, local: &Value, whole: &Value) -> TestResult {
    let local_uses = by_id(local, "uses")?;
    let mut refs = BTreeSet::new();
    let fields = row
        .get("fieldOrigins")
        .and_then(Value::as_object)
        .ok_or("field origins")?;
    for (address, origin) in fields {
        assert!(
            row.pointer(address).is_some(),
            "origin addresses an existing value: {address}"
        );
        refs.extend(references(origin)?);
    }
    include_read_attempts(row, &local_uses, &mut refs)?;
    for pointer in [
        "/playability",
        "/cargoByUse/freightScu",
        "/cargoByUse/craftingScu",
        "/cargoByUse/miningScu",
    ] {
        refs.extend(references(row.pointer(pointer).ok_or(pointer)?)?);
    }
    assert!(
        refs.iter().copied().eq(local_uses.keys().copied()),
        "selected uses match row references exactly"
    );
    let full_uses = by_id(whole, "uses")?;
    for (id, use_row) in &local_uses {
        assert_eq!(
            full_uses.get(id),
            Some(use_row),
            "the line keeps original observations"
        );
    }
    let full_sources = by_id(whole, "sources")?;
    let expected = reached_sources(&local_uses, &full_sources)?;
    let local_sources = by_id(local, "sources")?;
    assert_eq!(
        local_sources, expected,
        "line retains only original sources and ancestor closure"
    );
    Ok(())
}

fn verify_nested_ground_enclosure(row: &Value, local: &Value, whole: &Value) -> TestResult {
    if row.get("className").and_then(Value::as_str) == Some("ACME_Ground") {
        let local_sources = by_id(local, "sources")?;
        let full_sources = by_id(whole, "sources")?;
        assert!(
            local_sources.len() < full_sources.len(),
            "the physics-only row omits unrelated vehicle XML"
        );
        assert!(
            local_sources.len() >= 2,
            "the source closure includes the enclosing original Entry"
        );
    }
    Ok(())
}

fn include_read_attempts<'row>(
    row: &'row Value,
    local_uses: &BTreeMap<&str, &Value>,
    refs: &mut BTreeSet<&'row str>,
) -> TestResult {
    let Some(attempts) = row.get("fieldReadAttempts") else {
        return Ok(());
    };
    let attempts = attempts.as_object().ok_or("failed field reads object")?;
    for (address, references) in attempts {
        assert!(
            row.pointer(address).is_some(),
            "failed read addresses {address}"
        );
        let references = references.as_array().ok_or("failed read references")?;
        assert!(
            !references.is_empty(),
            "read attempts are nonempty at {address}"
        );
        let mut previous = None;
        for reference in references {
            let reference = reference.as_str().ok_or("failed read reference")?;
            assert!(
                previous.is_none_or(|last| last < reference),
                "distinct read attempts are ordered at {address}"
            );
            previous = Some(reference);
            let attempt = local_uses.get(reference).ok_or("original failed read")?;
            assert_eq!(attempt["role"], "attempted", "failed read at {address}");
            refs.insert(reference);
        }
    }
    Ok(())
}

fn references(origin: &Value) -> Result<Vec<&str>, Box<dyn std::error::Error>> {
    origin
        .get("sourceUsesRefs")
        .and_then(Value::as_array)
        .ok_or("value origin references")?
        .iter()
        .map(|value| value.as_str().ok_or_else(|| "reference ID".into()))
        .collect()
}

fn by_id<'wire>(
    document: &'wire Value,
    field: &str,
) -> Result<BTreeMap<&'wire str, &'wire Value>, Box<dyn std::error::Error>> {
    document
        .get(field)
        .and_then(Value::as_array)
        .ok_or("provenance rows")?
        .iter()
        .map(|row| Ok((row.get("id").and_then(Value::as_str).ok_or("row ID")?, row)))
        .collect()
}

fn reached_sources<'wire>(
    uses: &BTreeMap<&str, &'wire Value>,
    available: &BTreeMap<&'wire str, &'wire Value>,
) -> Result<BTreeMap<&'wire str, &'wire Value>, Box<dyn std::error::Error>> {
    let mut pending = uses
        .values()
        .copied()
        .map(|row| {
            row.get("source")
                .and_then(Value::as_str)
                .ok_or("original use source")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut reached = BTreeMap::new();
    while let Some(id) = pending.pop() {
        let source = available
            .get(id)
            .copied()
            .ok_or("resolvable original source")?;
        if reached.insert(id, source).is_none() {
            let ancestors = source
                .get("ancestors")
                .and_then(Value::as_array)
                .ok_or("original ancestor array")?;
            for ancestor in ancestors {
                pending.push(ancestor.as_str().ok_or("original ancestor ID")?);
            }
        }
    }
    Ok(reached)
}
