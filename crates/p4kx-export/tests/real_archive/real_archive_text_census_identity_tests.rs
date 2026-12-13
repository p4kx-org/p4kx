// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::{Kind, SCHEMA_VERSION};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::TestResult;
use crate::catalog_v3_consumer;

#[test]
fn text_census_binds_loose_planet_definitions_to_physical_entries() -> TestResult<()> {
    let kinds = [
        Kind::PlanetResources,
        Kind::Creatures,
        Kind::ClimateAssets,
        Kind::GeologyAssets,
        Kind::Ecosystems,
        Kind::GeologySets,
        Kind::GeologyTextureSets,
        Kind::Soils,
        Kind::SoilTextureSets,
        Kind::ShadingClasses,
    ];
    let mut definitions = Map::new();
    let mut sources = Vec::new();
    for (position, kind) in kinds.into_iter().enumerate() {
        let index = u32::try_from(position)?;
        let id = format!("fixture-entry-{index}");
        let path = format!(r"Data/Fixture\{kind}.json");
        let normalized = format!(r"data\fixture\{}.json", kind.name().to_ascii_lowercase());
        definitions.insert(
            kind.name().to_owned(),
            json!({"availability": "available", "rows": [{
                "identity": {
                    "inputRef": id,
                    "entryIndex": index,
                    "sourcePath": sourced("present", &path),
                    "normalizedPath": sourced("present", &normalized),
                },
                "guid": sourced("absent", Value::Null)
            }]}),
        );
        sources.push(json!({
            "id": id, "kind": "archiveEntry", "entryIndex": index,
            "path": sourced("present", &path)
        }));
    }
    let input = json!({
        "schemaVersion": SCHEMA_VERSION,
        "definitions": definitions,
        "provenance": {"sources": sources}
    });
    let catalog = project(&input)?;
    for kind in kinds {
        assert_eq!(
            catalog_v3_consumer::rows(&catalog, kind)?.len(),
            1,
            "{kind} binds its physical Entry independently of the nominal GUID",
        );
    }

    reject_a_foreign_ecosystem_entry(input)
}

fn reject_a_foreign_ecosystem_entry(mut input: Value) -> TestResult<()> {
    let index = input
        .pointer_mut("/definitions/ecosystems/rows/0/identity/entryIndex")
        .ok_or("projected ecosystem Entry index")?;
    *index = json!(100);
    let malformed = project(&input)?;
    let failure = catalog_v3_consumer::rows(&malformed, Kind::Ecosystems)
        .expect_err("a loose definition must match its physical Entry source");
    assert!(
        failure.to_string().contains("Entry position disagrees"),
        "reject a change to the Entry index even when the original path is preserved",
    );
    Ok(())
}

const GUID: &str = "00000000-0000-0000-0000-000000000001";

fn record_header(source_type: &str, index: u32) -> Value {
    json!({
        "guid": sourced("present", GUID),
        "recordName": sourced("present", format!("{source_type}.Fixture")),
        "className": sourced("present", "fixture"),
        "recordPath": sourced("present", "libs/foundry/records/fixture.xml"),
        "recordIndex": sourced("present", index),
        "sourceType": sourced("present", source_type),
        "fileName": sourced("present", "libs/foundry/records/fixture.xml"),
        "metadataTag": sourced("absent", Value::Null)
    })
}

#[test]
fn flat_text_rows_keep_order_and_complete_headers_even_for_equal_guids() -> TestResult<()> {
    let items = [
        record_header("EntityClassDefinition", 7),
        record_header("EntityClassDefinition", 3),
    ];
    let mut ship = record_header("EntityClassDefinition", 12);
    for field in ["name", "description", "role", "career"] {
        ship[field] = sourced("present", field);
    }
    let expected = json!({"items": items, "ships": [ship]});
    let mut input = expected.clone();
    for pointer in ["/items/0", "/items/1", "/ships/0"] {
        let row = input.pointer_mut(pointer).ok_or("flat record")?;
        row["unrelated"] = json!({"payload": ["unused".repeat(16_384)]});
    }
    let projected = project(&input)?;
    assert_eq!(projected, expected);
    for kind in [Kind::Items, Kind::Ships] {
        catalog_v3_consumer::rows(&projected, kind)?;
    }
    Ok(())
}

#[test]
fn flat_text_rows_reject_malformed_headers_and_invalid_discarded_json() -> TestResult<()> {
    for kind in [Kind::Items, Kind::Ships] {
        for rows in [Value::Null, json!({}), json!([null]), json!([{}])] {
            let input = json!({(kind.name()): rows});
            let projected = project(&input)?;
            assert_eq!(projected, input);
            assert!(catalog_v3_consumer::rows(&projected, kind).is_err());
        }
    }
    let paths = super::catalog_paths();
    for invalid in [
        br#"{"items":[{"unused":"\uD800"}]}"#.as_slice(),
        br#"{"ships":[{"unused":1e9999}]}"#.as_slice(),
    ] {
        assert!(paths.read(invalid).is_err());
    }
    Ok(())
}

fn station_catalog(table: &Value) -> TestResult<Value> {
    project(&json!({
        "schemaVersion": SCHEMA_VERSION,
        "definitions": {"crafters": table},
        "projections": {"crafterHosts": {"availability": "available", "rows": []}}
    }))
}

#[test]
fn text_census_checks_the_sourced_crafter_header() -> TestResult<()> {
    let rows = [
        record_header("EntityClassDefinition", 3),
        record_header("EntityClassDefinition", 7),
    ];
    let catalog = station_catalog(&json!({"availability": "available", "rows": rows}))?;
    assert_eq!(
        catalog_v3_consumer::rows(&catalog, Kind::Crafters)?.as_slice(),
        rows.as_slice(),
        "distinct station Records survive equal GUIDs and an empty host projection",
    );

    for (field, invalid) in [
        ("/guid", json!(GUID)),
        ("/guid/value", json!("invalid")),
        ("/recordIndex/value", json!(u64::from(u32::MAX) + 1)),
        ("/recordPath/containsEncryptedSource", json!("invalid")),
    ] {
        let mut row = record_header("EntityClassDefinition", 3);
        *row.pointer_mut(field).ok_or("station header field")? = invalid;
        let malformed = station_catalog(&json!({"availability": "available", "rows": [row]}))?;
        assert!(
            catalog_v3_consumer::rows(&malformed, Kind::Crafters).is_err(),
            "reject a malformed station header at {field}",
        );
    }
    Ok(())
}

#[test]
fn text_census_distinguishes_empty_crafters_from_missing_or_incomplete_tables() -> TestResult<()> {
    let empty = station_catalog(&json!({"availability": "available", "rows": []}))?;
    assert!(
        catalog_v3_consumer::rows(&empty, Kind::Crafters)?.is_empty(),
        "an explicitly available empty station table has no rows",
    );
    let missing = project(&json!({
        "crafters": [],
        "projections": {"crafterHosts": {"availability": "available", "rows": []}}
    }))?;
    assert!(
        catalog_v3_consumer::rows(&missing, Kind::Crafters).is_err(),
        "neither a root array nor a host projection supplies station definitions",
    );
    for invalid in [
        json!({"availability": "available"}),
        json!({"availability": "unavailable", "rows": []}),
        json!({"availability": "absent", "rows": [record_header("EntityClassDefinition", 3)]}),
    ] {
        assert!(
            catalog_v3_consumer::rows(&station_catalog(&invalid)?, Kind::Crafters).is_err(),
            "reject inconsistent or incomplete station tables",
        );
    }
    Ok(())
}

#[test]
fn text_census_checks_the_sourced_mission_scenario_header() -> TestResult<()> {
    let mut scenario = record_header("MissionScenario", 3);
    scenario["authoredFields"] = json!({"roots": [], "values": []});
    let input = json!({
        "schemaVersion": SCHEMA_VERSION,
        "definitions": {"missionScenarios": {"availability": "available", "rows": [scenario]}}
    });
    let catalog = project(&input)?;
    let rows = catalog_v3_consumer::rows(&catalog, Kind::MissionScenarios)?;
    let row = rows.first().ok_or("projected Mission Scenario")?;
    assert_eq!(
        catalog_v3_consumer::identity(row, Kind::MissionScenarios)?,
        GUID,
        "the nominal identity comes from the independently sourced Record GUID",
    );

    for (field, invalid) in [
        ("guid", json!(GUID)),
        ("recordIndex/value", json!(u64::from(u32::MAX) + 1)),
    ] {
        let mut broken = input.clone();
        let path = format!("/definitions/missionScenarios/rows/0/{field}");
        *broken
            .pointer_mut(&path)
            .ok_or("fixture Record header field")? = invalid;
        let malformed = project(&broken)?;
        assert!(
            catalog_v3_consumer::rows(&malformed, Kind::MissionScenarios).is_err(),
            "reject a malformed sourced {field}",
        );
    }
    Ok(())
}

fn project(catalog: &Value) -> TestResult<Value> {
    let encoded = serde_json::to_vec(catalog)?;
    Ok(super::catalog_paths().read(encoded.as_slice())?)
}

fn sourced(state: &str, value: impl Serialize) -> Value {
    json!({
        "state": state,
        "value": value,
        "containsEncryptedSource": false,
        "sourceSetComplete": true,
        "sourceUsesRefs": ["fixture-use"],
    })
}
