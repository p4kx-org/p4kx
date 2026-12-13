// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check released cargo and recovery declarations against their typed catalog destinations.

use serde_json::Value;

use super::{Result, source, text_routes};
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

const MANIFEST: &str = "/definitions/cargoManifests/rows/[]";
const ECONOMY: &str = "/configurations/itemRecoveryEconomy/rows/[]";
const OVERRIDES: &str = "/configurations/itemRecoveryOverrides/rows/[]";

fn number(schema: &Value, path: &str) -> Result {
    source::typed(schema, &format!("{path}/value"), "ResourceNumber")
}

fn reference(schema: &Value, path: &str) -> Result {
    source::typed(schema, &format!("{path}/value"), "CatalogRecordReference")?;
    source::typed(schema, &format!("{path}/value/guid/value"), "Guid")?;
    schema_navigation::schema_at(schema, &format!("{path}/value/status"))?;
    Ok(())
}

#[test]
fn released_manifests_have_typed_fill_and_spawn_destinations() -> Result {
    let released = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&released)?;
    let schema = p4kx_export::catalog_schema();
    let fill = format!("{MANIFEST}/cargoFillCapacity/value");
    let slot = format!("{fill}/resources/value/[]/value");
    let rule = format!("{MANIFEST}/cargoSpawnRules/value/[]/value");
    for path in super::family_fields(&inventory, "cargoManifests")? {
        match path {
            header if super::HEADER.contains(&header) => {
                text_routes::check_string(&schema, &format!("{MANIFEST}{header}/value"))?;
            }
            "/lockCargoGridsOnSpawn" => source::typed(
                &schema,
                &format!("{MANIFEST}{path}"),
                "SourcedValueOfboolean",
            )?,
            "/fillType" => text_routes::check_string(&schema, &format!("{fill}/sourceType/value"))?,
            "/minCapacityRange" | "/maxCapacityRange" => number(&schema, &format!("{fill}{path}"))?,
            "/resources" => source::typed(&schema, &slot, "CargoResourceSlot")?,
            resource if resource.starts_with("/resources/[]/") => {
                check_resource(&schema, &slot, resource)?;
            }
            "/spawnRules" => source::typed(&schema, &rule, "CargoSpawnRule")?,
            _ => check_rule(&schema, &rule, path)?,
        }
    }
    Ok(())
}

fn check_resource(schema: &Value, slot: &str, path: &str) -> Result {
    match path {
        "/resources/[]/minAllocation" => {
            number(schema, &format!("{slot}/minResourceAllocationPercentage"))
        }
        "/resources/[]/maxAllocation" => {
            number(schema, &format!("{slot}/maxResourceAllocationPercentage"))
        }
        "/resources/[]/resourceGuid" => {
            reference(schema, &format!("{slot}/resource"))?;
            reference(schema, &format!("{slot}/resources/value/resource"))
        }
        "/resources/[]/probability" => {
            number(schema, &format!("{slot}/probability"))?;
            number(schema, &format!("{slot}/resources/value/probability"))
        }
        _ => Err(format!("unmapped resource field {path}").into()),
    }
}

fn check_rule(schema: &Value, rule: &str, path: &str) -> Result {
    let algorithm = format!("{rule}/quantityAlgorithmType/value");
    match path {
        "/spawnRules/[]/kind" => {
            text_routes::check_string(schema, &format!("{rule}/sourceType/value"))
        }
        "/spawnRules/[]/entityGuids" => reference(schema, &format!("{rule}/entities/value/[]")),
        "/spawnRules/[]/resourceGuids" => reference(schema, &format!("{rule}/resources/value/[]")),
        "/spawnRules/[]/probability" => number(schema, &format!("{rule}/probability")),
        "/spawnRules/[]/quantityAlgorithm" => {
            text_routes::check_string(schema, &format!("{algorithm}/sourceType/value"))
        }
        "/spawnRules/[]/quantity" => number(schema, &format!("{algorithm}/quantity")),
        "/spawnRules/[]/proportion" => number(schema, &format!("{algorithm}/proportion")),
        _ => Err(format!("unmapped manifest field {path}").into()),
    }
}

#[test]
fn released_recovery_fields_follow_the_selected_policy() -> Result {
    let inventory = Inventory::collect(&legacy_v2_inventory::released_schema()?)?;
    let schema = p4kx_export::catalog_schema();
    for (key, owner) in [("guid", "ownerGuid"), ("recordIndex", "ownerRecordIndex")] {
        let source =
            schema_navigation::schema_at(&schema, &format!("{ECONOMY}/source/{key}/value"))?;
        let target = schema_navigation::schema_at(&schema, &format!("{OVERRIDES}/{owner}/value"))?;
        assert_eq!(source, target, "physical recovery join by {key}");
    }
    assert!(
        inventory
            .fields
            .iter()
            .any(|field| field.wire == "/itemRecovery"),
        "released recovery root"
    );
    for path in inventory
        .fields
        .iter()
        .filter_map(|field| field.wire.strip_prefix("/itemRecovery"))
        .filter(|path| path.starts_with('/'))
    {
        check_recovery(&schema, path)?;
    }
    Ok(())
}

fn check_recovery(schema: &Value, path: &str) -> Result {
    let economy = format!("{ECONOMY}/economyParams/value");
    let group = format!("{OVERRIDES}/overrides/value/[]/value");
    if super::HEADER.contains(&path) {
        text_routes::check_string(schema, &format!("{ECONOMY}/source{path}/value"))
    } else if path == "/escalatingClaimsParams" {
        source::typed(
            schema,
            &format!("{economy}{path}/value"),
            "RecoveryEscalating",
        )
    } else if let Some(member) = path.strip_prefix("/escalatingClaimsParams/") {
        number(
            schema,
            &format!("{economy}/escalatingClaimsParams/value/{member}"),
        )
    } else if path == "/overrides" {
        source::typed(schema, &group, "RecoveryOverride")
    } else if path == "/overrides/[]/classGuids" {
        reference(schema, &format!("{group}/classes/value/[]"))
    } else if let Some(member) = path.strip_prefix("/overrides/[]/") {
        number(schema, &format!("{group}/{member}"))
    } else {
        number(schema, &format!("{economy}/legacy{path}"))
    }
}
