// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Trace Ship fields through sourced declarations and the physical cargo projection.

use serde_json::Value;

use super::source::{check_paths, typed};
use super::text_routes::{TextDomain, TextPresence, check_text_route};
use super::{Inventory, Result, check_shape, family_fields, released_schema, schema_at};
use crate::schema_navigation::schema_from;

const ROW: &str = "/ships/[]";
const FACTS: &str = "/projections/shipBaseFacts/rows/[]";

#[test]
fn ship_fields_keep_physical_identity_across_projections() -> Result {
    let old = released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let mut fields = family_fields(&inventory, "ships")?;
    let schema = p4kx_export::catalog_schema();
    check_names(&schema, &mut fields)?;
    assert!(
        fields.remove("/manufacturerGuid"),
        "released vehicle manufacturer"
    );
    check_vehicle_manufacturer(&schema)?;
    check_cargo_join(&schema)?;
    check_fields(&old, &schema, fields)
}

fn check_names(schema: &Value, fields: &mut std::collections::BTreeSet<&str>) -> Result {
    for (field, domain) in [
        ("name", TextDomain::PublicName),
        ("career", TextDomain::PublicName),
        ("role", TextDomain::PublicName),
        ("description", TextDomain::GameText),
    ] {
        for suffix in ["", "/key", "/en", "/de"] {
            assert!(
                fields.remove(format!("/{field}{suffix}").as_str()),
                "released text {field}{suffix}"
            );
        }
        check_text_route(schema, ROW, field, domain, TextPresence::Direct)?;
    }
    Ok(())
}

fn check_fields(old: &Value, schema: &Value, fields: std::collections::BTreeSet<&str>) -> Result {
    for field in fields {
        let from = format!("{ROW}{field}");
        match field {
            "/cargoScu" => check_shape(old, &from, schema, &format!("{FACTS}/cargo/scu/value"))?,
            "/cargoGridsWithIssue" => {
                assert_eq!(
                    schema_at(old, &from)?["format"],
                    "uint",
                    "released grid count is unsigned"
                );
                let count = schema_at(schema, &format!("{FACTS}/cargo/gridsWithIssue/value"))?;
                assert_eq!(
                    count["format"], "uint64",
                    "projected grid count has a fixed width"
                );
                assert_eq!(count["minimum"], 0, "an empty grid count remains valid");
            }
            "/variantOf" => {
                check_shape(
                    old,
                    &from,
                    schema,
                    &format!("{ROW}/variantOf/value/guid/value"),
                )?;
                schema_at(
                    schema,
                    &format!("{ROW}/variantOf/value/targetRecordIndex/value"),
                )?;
            }
            "/size" | "/crewSize" => typed(schema, &format!("{from}/value"), "ResourceNumber")?,
            "/insurance/restoreOnClaim" => check_shape(
                old,
                &from,
                schema,
                &format!("{ROW}/insurance/value/restoreOnClaim/value"),
            )?,
            _ if field.starts_with("/insurance/") => {
                let target = format!(
                    "{ROW}/insurance/value/shipInsuranceParams/value{}/value",
                    field.trim_start_matches("/insurance")
                );
                if field == "/insurance/shipEntityClassName" {
                    check_shape(old, &from, schema, &target)?;
                } else {
                    typed(schema, &target, "ResourceNumber")?;
                }
            }
            _ => check_shape(old, &from, schema, &format!("{from}/value"))?,
        }
    }
    Ok(())
}

fn check_cargo_join(schema: &Value) -> Result {
    for (owner, projected) in [("recordIndex", "shipRecordIndex"), ("guid", "shipGuid")] {
        check_shape(
            schema,
            &format!("{ROW}/{owner}/value"),
            schema,
            &format!("{FACTS}/{projected}/value"),
        )?;
    }
    Ok(())
}

fn check_vehicle_manufacturer(schema: &Value) -> Result {
    let name = format!("{ROW}/vehicleManufacturer/manufacturer/value");
    let value = schema_at(schema, &name)?;
    let variants = value["anyOf"]
        .as_array()
        .ok_or("manufacturer alternatives")?;
    let reference = variants
        .iter()
        .find(|v| v["$ref"] == "#/$defs/CatalogRecordReference")
        .ok_or("vehicle manufacturer reference")?;
    assert_eq!(
        schema_from(schema, reference, "guid/value")?["format"],
        "uuid",
        "the vehicle manufacturer reference retains its GUID"
    );
    let authored = variants
        .iter()
        .find(|v| v.pointer("/properties/authored").is_some())
        .ok_or("other original representation")?;
    check_paths(schema, authored, &["authored/roots", "authored/values"])
}
