// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::{TestResult, basetool_catalog_schema, fixture};

const INVENTORIES: &str = "placements.locationInventories";

#[test]
fn v1_table_presence_selects_the_exact_scope_and_coverage_together() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let current = fixture()?;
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
