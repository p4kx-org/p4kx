// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::time::UNIX_EPOCH;

use p4kx_export::{ShipBaseOptions, build_ship_base_from};
use p4kx_extraction::{Archive, DataForgeEntry, FieldOrigin, FieldPath};
use p4kx_testkit::{
    ArchiveBuilder, TestCargoGridLayout, TestEntry, cargo_grid_facility_database_for,
};

use serde_json::Value;

use super::{TestResult, by_id, original_record_index, references};

#[test]
fn cargo_totals_share_their_exact_contributors() -> TestResult {
    let built = crate::ship_base_fixture::build(None)?;
    let scu_path = FieldPath::parse("/cargo/scu")?;
    let count_path = FieldPath::parse("/cargo/gridsWithIssue")?;
    let cells_path = FieldPath::parse("/cargo/cells")?;
    for name in ["ACME_Alpha", "ACME_Ground", "ACME_Mixed", "ACME_Unknown"] {
        let (ship, evidence) = built
            .rows_with_evidence()
            .find(|(ship, _)| ship.class_name == name)
            .ok_or("cargo fixture row")?;
        let fields = evidence.field_origins();
        let scu = fields.get(&scu_path).ok_or("installed capacity origin")?;
        let count = fields.get(&count_path).ok_or("issue count origin")?;
        assert_shared_origin(scu, count);
        assert_eq!(
            scu.contains_encrypted_source(),
            Some(true),
            "{name} retains the encrypted Record selectors"
        );
        if ship.cargo.grids.is_empty() {
            let split = evidence.cargo_by_use();
            assert_shared_origin(scu, fields.get(&cells_path).ok_or("cell count origin")?);
            assert_shared_origin(scu, split.freight_scu().origin());
            assert_shared_origin(scu, split.crafting_scu().origin());
            assert_shared_origin(scu, split.mining_scu().origin());
        } else if name == "ACME_Alpha" {
            assert!(
                !scu.source_set_complete(),
                "an unresolved attachment keeps the cargo survey incomplete"
            );
        }
    }
    Ok(())
}

fn assert_shared_origin(expected: &FieldOrigin, actual: &FieldOrigin) {
    assert_eq!(expected, actual, "contributors and completeness match");
    let references = expected.source_uses_refs();
    assert!(!references.is_empty(), "the original selectors are present");
    assert!(
        std::ptr::eq(references, actual.source_uses_refs()),
        "identical cargo evidence shares its contributor storage"
    );
}

#[test]
fn rejected_capacity_roles_retain_the_deciding_container_headers() -> TestResult {
    for layout in [
        TestCargoGridLayout::WrongContainerType,
        TestCargoGridLayout::AmbiguousContainer,
    ] {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("Data.p4k");
        let database = cargo_grid_facility_database_for(layout);
        ArchiveBuilder::new()
            .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
            .write_to(&path)?;
        let archive = Archive::open(path)?;
        let entry = DataForgeEntry::read(&archive)?;
        let forge = entry.open()?;
        let selected = original_record_index(&forge, "InventoryContainer.FixtureCargoStorage")?;
        let built = build_ship_base_from(&archive, &entry, &ShipBaseOptions::new(UNIX_EPOCH))?;
        let mut bytes = Vec::new();
        built.write_json(&mut bytes)?;
        let json: Value = serde_json::from_slice(&bytes)?;
        let uses = by_id(&json["provenance"], "uses")?;
        let split = &json["ships"][0]["cargoByUse"];
        assert_eq!(split["complete"], false);
        for amount in ["freightScu", "craftingScu", "miningScu"] {
            let field = &split[amount];
            assert_eq!(field["state"], "unreadable");
            let headers = references(field)?
                .into_iter()
                .filter_map(|id| {
                    let usage = uses.get(id)?;
                    let location = &usage["location"];
                    if usage["role"] != "selector"
                        || location["namespace"] != "dataforgeRecordHeader"
                    {
                        return None;
                    }
                    Some((
                        location["indices"][0].as_str()?,
                        location["field"].as_str()?,
                    ))
                })
                .collect::<BTreeSet<_>>();
            assert!(headers.contains(&(selected.as_str(), "sourceType")));
            assert!(headers.contains(&(selected.as_str(), "guid")));
            if layout == TestCargoGridLayout::AmbiguousContainer {
                let other = original_record_index(
                    &forge,
                    "InventoryContainer.FixtureCompetingCargoStorage",
                )?;
                assert!(headers.contains(&(other.as_str(), "guid")));
            }
        }
    }
    Ok(())
}

pub(super) fn verify_grid_guid_origin(
    row: &Value,
    uses: &BTreeMap<&str, &Value>,
    index: usize,
    grid_index: &str,
    container_index: &str,
) -> TestResult {
    let address = format!("/cargo/grids/{index}/guid");
    let origin = row["fieldOrigins"]
        .get(address.as_str())
        .ok_or("grid GUID origin")?;
    assert_eq!(
        origin.get("containsEncryptedSource"),
        Some(&Value::Null),
        "an unrelated encrypted vehicle file cannot mark grid identity"
    );
    assert_eq!(
        origin.get("sourceSetComplete").and_then(Value::as_bool),
        Some(false),
        "unobserved grid ancestry leaves the identity evidence incomplete"
    );
    let mut payload = false;
    let mut attachment = false;
    for reference in references(origin)? {
        let usage = uses.get(reference).ok_or("grid GUID source use")?;
        let namespace = usage.pointer("/location/namespace").and_then(Value::as_str);
        let field = usage.pointer("/location/field").and_then(Value::as_str);
        let record = usage.pointer("/location/indices/0").and_then(Value::as_str);
        let role = usage.get("role").and_then(Value::as_str);
        assert_ne!(
            record,
            Some(container_index),
            "the storage capacity's Record cannot supply grid identity"
        );
        if namespace == Some("dataforgeRecordHeader") && record == Some(grid_index) {
            payload |= field == Some("guid") && role == Some("payload");
            attachment |= field == Some("recordIndex") && role == Some("selector");
        }
    }
    assert!(
        payload,
        "the selected grid's own physical GUID supplies its output"
    );
    assert!(
        attachment,
        "the same physical grid was selected by the mount"
    );
    Ok(())
}

pub(super) fn verify_grid_mount_fields(
    row: &Value,
    uses: &BTreeMap<&str, &Value>,
    index: usize,
    grid_index: &str,
) -> TestResult {
    let grid = row
        .pointer(&format!("/cargo/grids/{index}"))
        .ok_or("selected CargoGrid")?;
    let port = grid.get("port").ok_or("selected CargoGrid port")?;
    let configuration_guid = grid.get("guid").ok_or("selected CargoGrid GUID")?;
    let (loadout_index, mount) = row
        .get("loadout")
        .and_then(Value::as_array)
        .ok_or("default Loadout")?
        .iter()
        .enumerate()
        .find(|(_, entry)| {
            entry.get("port") == Some(port) && entry.get("guid") == Some(configuration_guid)
        })
        .ok_or("matching CargoGrid mount")?;
    let fields = row.get("fieldOrigins").ok_or("ShipBase field origins")?;
    for field in ["port", "className"] {
        assert_eq!(
            mount.get(field).ok_or("Loadout mount field")?,
            grid.get(field).ok_or("CargoGrid mount field")?,
            "{field} belongs to the selected Loadout occurrence"
        );
        let loadout = format!("/loadout/{loadout_index}/{field}");
        let grid = format!("/cargo/grids/{index}/{field}");
        let expected = references(fields.get(loadout.as_str()).ok_or("Loadout field origin")?)?;
        let actual = references(fields.get(grid.as_str()).ok_or("cargo field origin")?)?;
        assert!(
            expected.iter().all(|reference| actual.contains(reference)),
            "{field} keeps the reference-bearing Loadout occurrence inputs"
        );
        assert!(
            has_header_use(&actual, uses, grid_index, "recordIndex", "selector"),
            "the selected grid Record is the terminal mount for {field}"
        );
        if field == "className" {
            assert!(
                has_header_use(&actual, uses, grid_index, "recordName", "conversion"),
                "the actual grid RecordName supplies the class name"
            );
        }
    }
    Ok(())
}

fn has_header_use(
    references: &[&str],
    uses: &BTreeMap<&str, &Value>,
    index: &str,
    field: &str,
    role: &str,
) -> bool {
    references
        .iter()
        .filter_map(|reference| uses.get(reference))
        .any(|usage| {
            usage.pointer("/location/namespace").and_then(Value::as_str)
                == Some("dataforgeRecordHeader")
                && usage.pointer("/location/indices/0").and_then(Value::as_str) == Some(index)
                && usage.pointer("/location/field").and_then(Value::as_str) == Some(field)
                && usage.get("role").and_then(Value::as_str) == Some(role)
        })
}

pub(super) fn verify_absent_container(row: &Value, uses: &BTreeMap<&str, &Value>) -> TestResult {
    const ADDRESS: &str = "/cargo/grids/0/container";
    assert_eq!(
        row.pointer(ADDRESS),
        Some(&Value::Null),
        "a grid without a storage declaration still emits a null container"
    );
    let origin = row["fieldOrigins"]
        .get(ADDRESS)
        .ok_or("null container origin")?;
    assert_eq!(
        origin.get("containsEncryptedSource"),
        Some(&Value::Null),
        "missing route coverage keeps an unencrypted grid's container marker unknown"
    );
    assert_eq!(
        origin.get("sourceSetComplete"),
        Some(&Value::Bool(false)),
        "the null result cannot certify the full mount route"
    );
    for reference in references(origin)? {
        let usage = uses.get(reference).ok_or("container source use")?;
        assert_ne!(
            usage.get("role").and_then(Value::as_str),
            Some("payload"),
            "an absent container has no payload, including a mount selector"
        );
    }
    Ok(())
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
