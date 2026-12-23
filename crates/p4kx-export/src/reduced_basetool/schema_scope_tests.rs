// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::{TestResult, basetool_catalog_schema, fixture};

const INVENTORIES: &str = "placements.locationInventories";

const SUPPLEMENTS: [&str; 2] = ["configurations.bombs", "definitions.jurisdictions"];

const LOADOUT: [&str; 5] = [
    "configurations.ifcs",
    "configurations.thrusters",
    "configurations.turretHealth",
    "declarations.resourceNetworkLinks",
    "definitions.resourceNetworkGlobals",
];

const ADDITIONS: [&str; 6] = [
    "configurations.ammoContainers",
    "configurations.explosives",
    "configurations.miningLasers",
    "configurations.missileConfigurations",
    "configurations.resourceContainers",
    "definitions.missionLocalities",
];

fn remove_table(catalog: &mut Value, path: &str) -> TestResult {
    let (parent, name) = path.split_once('.').ok_or("nested path")?;
    catalog[parent]
        .as_object_mut()
        .ok_or("section")?
        .remove(name)
        .ok_or("expected selected table")?;
    Ok(())
}

fn remove_manifests(catalog: &mut Value, path: &str) -> TestResult {
    catalog["exportHealth"]["scope"]
        .as_array_mut()
        .ok_or("scope")?
        .retain(|entry| entry != path);
    catalog["completeness"]
        .as_array_mut()
        .ok_or("coverage")?
        .retain(|entry| entry["path"] != path);
    Ok(())
}

fn remove(catalog: &mut Value, paths: &[&str]) -> TestResult {
    for path in paths {
        remove_table(catalog, path)?;
        remove_manifests(catalog, path)?;
    }
    Ok(())
}

fn legacy() -> TestResult<Value> {
    let mut document = fixture()?;
    let catalog = &mut document["catalog"];
    for paths in [&SUPPLEMENTS[..], &LOADOUT, &ADDITIONS] {
        remove(catalog, paths)?;
    }
    set_loadout_selection(catalog, "shipAndVehicleRoots")?;
    Ok(document)
}

fn set_loadout_selection(catalog: &mut Value, selection: &str) -> TestResult {
    let entry = catalog["completeness"]
        .as_array_mut()
        .ok_or("coverage")?
        .iter_mut()
        .find(|row| row["path"] == "loadouts")
        .ok_or("loadouts")?;
    entry["selection"] = json!(selection);
    Ok(())
}

#[test]
fn the_loadout_profile_stays_valid_without_the_supplements() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let catalog = &mut document["catalog"];
    remove(catalog, &SUPPLEMENTS)?;
    for (member, length) in [("/exportHealth/scope", 88), ("/completeness", 77)] {
        let entries = catalog.pointer(member).and_then(Value::as_array);
        assert_eq!(entries.map(Vec::len), Some(length), "{member}");
    }
    assert!(validator.is_valid(&document));
    set_loadout_selection(&mut document["catalog"], "shipAndVehicleRoots")?;
    assert!(!validator.is_valid(&document));
    Ok(())
}

#[test]
fn the_equipment_profile_keeps_all_loadouts_without_flight_or_power_tables() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    remove(&mut document["catalog"], &SUPPLEMENTS)?;
    remove(&mut document["catalog"], &LOADOUT)?;
    assert!(validator.is_valid(&document));
    set_loadout_selection(&mut document["catalog"], "shipAndVehicleRoots")?;
    assert!(!validator.is_valid(&document));
    Ok(())
}

#[test]
fn loadout_cells_require_sourced_flags_and_a_vector_only_for_manual_contacts() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let present = |value| json!({"state":"present","value":value,"containsEncryptedSource":true});
    let turret = json!({
        "ownerGuid": present(json!("00000000-0000-4000-8000-000000000001")),
        "ownerRecordIndex": present(json!(7)),
        "componentOrdinal": present(json!(0)),
        "allowVehiclePilot": present(json!(false))
    });
    let config = &mut document["catalog"]["configurations"];
    config["turretHealth"]["rows"] = json!([turret]);
    assert!(validator.is_valid(&document));
    let mut invalid = document.clone();
    invalid["catalog"]["configurations"]["turretHealth"]["rows"][0]["allowVehiclePilot"] =
        json!(false);
    assert!(!validator.is_valid(&invalid));
    for (variant, valid) in [("sdf", true), ("manual", false)] {
        let section = present(json!({"type":variant}));
        let radar = present(json!({"crossSectionParams":section}));
        document["catalog"]["ships"] = json!([{"radarProperties":radar}]);
        assert_eq!(validator.is_valid(&document), valid, "{variant}");
    }
    Ok(())
}

#[test]
fn legacy_profiles_require_ship_only_coverage() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = legacy()?;
    for (inventories, scope_len, coverage_len) in [(true, 77, 66), (false, 76, 65)] {
        let catalog = &mut document["catalog"];
        if !inventories {
            remove_table(catalog, INVENTORIES)?;
            remove_manifests(catalog, INVENTORIES)?;
        }
        let scope = catalog["exportHealth"]["scope"].as_array().ok_or("scope")?;
        let coverage = catalog["completeness"].as_array().ok_or("coverage")?;
        assert_eq!(scope.len(), scope_len, "legacy scope length");
        assert_eq!(coverage.len(), coverage_len, "legacy coverage length");
        assert!(validator.is_valid(&document), "legacy {scope_len} paths");
        let mut invalid = document.clone();
        set_loadout_selection(&mut invalid["catalog"], "all")?;
        assert!(
            !validator.is_valid(&invalid),
            "mixed legacy {scope_len} paths"
        );
    }
    Ok(())
}

#[test]
fn rejects_partial_extensions_and_mismatched_selection() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let document = fixture()?;
    let catalog = &document["catalog"];
    for (path, selection) in [
        ("configurations.ammoContainers", "all"),
        ("configurations.bombs", "bombItems"),
        ("configurations.explosives", "missileItems"),
        ("configurations.miningLasers", "miningLaserItems"),
        ("configurations.missileConfigurations", "all"),
        ("configurations.resourceContainers", "fuelTankOwners"),
        ("definitions.jurisdictions", "starmapObjectJurisdictions"),
        ("definitions.missionLocalities", "contractLocalities"),
        ("loadouts", "all"),
    ] {
        let row = catalog["completeness"]
            .as_array()
            .ok_or("coverage")?
            .iter()
            .find(|row| row["path"] == path)
            .ok_or("expected coverage entry")?;
        assert_eq!(row["selection"], selection, "selection for {path}");
    }
    for path in SUPPLEMENTS.into_iter().chain(ADDITIONS).chain(LOADOUT) {
        let mut missing = document.clone();
        remove_table(&mut missing["catalog"], path)?;
        assert!(!validator.is_valid(&missing), "missing {path}");
        remove_manifests(&mut missing["catalog"], path)?;
        assert!(!validator.is_valid(&missing), "partial extension {path}");
        let mut old = legacy()?;
        let (section, name) = path.split_once('.').ok_or("nested path")?;
        old["catalog"][section][name] = catalog[section][name].clone();
        assert!(
            !validator.is_valid(&old),
            "unexpected {path} in legacy scope"
        );
    }
    Ok(())
}

#[test]
fn v1_table_presence_selects_the_exact_scope_and_coverage_together() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let current = legacy()?;
    for table in [true, false] {
        for scope in [true, false] {
            for coverage in [true, false] {
                let mut document = current.clone();
                let catalog = &mut document["catalog"];
                if !table {
                    catalog["placements"]
                        .as_object_mut()
                        .ok_or("placements object")?
                        .remove("locationInventories")
                        .ok_or("inventory table")?;
                }
                if !scope {
                    catalog["exportHealth"]["scope"]
                        .as_array_mut()
                        .ok_or("scope array")?
                        .retain(|path| path != INVENTORIES);
                }
                if !coverage {
                    catalog["completeness"]
                        .as_array_mut()
                        .ok_or("coverage array")?
                        .retain(|entry| entry["path"] != INVENTORIES);
                }
                assert_eq!(
                    validator.is_valid(&document),
                    table == scope && table == coverage,
                    "v1 inventory table={table}, scope={scope}, coverage={coverage}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn v1_rejects_malformed_inventory_tables_and_out_of_order_manifests() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let document = fixture()?;
    for path in ["/catalog/exportHealth/scope", "/catalog/completeness"] {
        let mut malformed = document.clone();
        let entries = malformed
            .pointer_mut(path)
            .and_then(Value::as_array_mut)
            .ok_or("ordered manifest")?;
        entries.reverse();
        assert!(!validator.is_valid(&malformed), "incorrect order in {path}");
    }
    for invalid in [
        Value::Null,
        json!({}),
        json!({"availability":"absent","rows":[{}]}),
    ] {
        let mut malformed = document.clone();
        malformed["catalog"]["placements"]["locationInventories"] = invalid;
        assert!(!validator.is_valid(&malformed), "invalid inventory table");
    }
    Ok(())
}
