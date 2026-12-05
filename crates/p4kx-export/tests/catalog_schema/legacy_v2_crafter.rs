// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verify crafting station routes separately from the released aggregate issue codes.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Result;
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

const STATION: &str = "/definitions/crafters/rows/[]";
const HOST: &str = "/projections/crafterHosts/rows/[]";

#[test]
fn station_fields_have_routes_except_the_aggregate_issue_list() -> Result {
    let released = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&released)?;
    let mut remaining = super::family_fields(&inventory, "crafters")?;
    let current = p4kx_export::catalog_schema();
    for (old, new) in station_routes() {
        assert!(
            remaining.remove(old.as_str()),
            "unexpected or duplicate station field {old}"
        );
        schema_navigation::schema_at(&current, &new)
            .map_err(|error| format!("{old} -> {new}: {error}"))?;
    }
    schema_navigation::schema_at(&current, &format!("{STATION}/recordIndex/value"))?;
    for path in [
        "shipRecordIndex/value",
        "crafter/targetRecordIndex/value",
        "mountPositions/[]/value",
    ] {
        schema_navigation::schema_at(&current, &format!("{HOST}/{path}"))?;
    }
    check_modifier_variants(&current)?;
    for field in ["/modifiers/[]/type", "/modifiers/[]/timeMultiplier"] {
        assert!(
            remaining.remove(field),
            "expected one released modifier field {field}"
        );
    }
    assert_eq!(
        remaining,
        BTreeSet::from(["/issues"]),
        "only the station-wide code list lacks an equivalent route"
    );
    Ok(())
}

fn station_routes() -> Vec<(String, String)> {
    let component = format!("{STATION}/component/value");
    let queue = format!("{component}/queues/value/[]/value");
    let modifier = format!("{component}/modifiers/value/[]/value");
    let mut routes = vec![
        ("/hostGuids".to_owned(), format!("{HOST}/shipGuid/value")),
        (
            "/queues/[]/processTypeAvailability".to_owned(),
            format!("{queue}/processTypeAvailability/value/[]/value"),
        ),
        (
            "/modifiers/[]/structName".to_owned(),
            format!("{modifier}/modifierType/value/sourceType/value"),
        ),
    ];
    for name in ["guid", "className", "recordPath"] {
        routes.push((format!("/{name}"), format!("{STATION}/{name}/value")));
    }
    for (old, new) in [
        ("type", "itemType"),
        ("subType", "itemSubtype"),
        ("size", "size"),
    ] {
        routes.push((
            format!("/{old}"),
            format!("{STATION}/attachment/value/attachDef/value/{new}/value"),
        ));
    }
    for name in [
        "baseCraftingTime",
        "maxJobsInHistory",
        "modifiers",
        "queues",
    ] {
        routes.push((format!("/{name}"), format!("{component}/{name}/value")));
    }
    for name in ["name", "maxJobsInProgress", "maxJobsWaiting"] {
        routes.push((
            format!("/queues/[]/{name}"),
            format!("{queue}/{name}/value"),
        ));
    }
    routes.extend(condition_routes(&queue, &modifier));
    routes
}

fn condition_routes(queue: &str, modifier: &str) -> Vec<(String, String)> {
    let mut routes = Vec::new();
    for (old, new, field) in [
        ("/queues/[]", queue, "blueprintCategoryAvailability"),
        ("/modifiers/[]", modifier, "condition"),
    ] {
        for (suffix, target) in [
            ("", ""),
            ("/kind", "/kind"),
            ("/structName", "/sourceType/value"),
            (
                "/blueprintCategoryGuids",
                "/categories/value/[]/value/guid/value",
            ),
        ] {
            routes.push((
                format!("{old}/{field}{suffix}"),
                format!("{new}/{field}/value{target}"),
            ));
        }
    }
    routes
}

fn check_modifier_variants(schema: &Value) -> Result {
    let path = format!("{STATION}/component/value/modifiers/value/[]/value/modifierType");
    schema_navigation::schema_at(schema, &format!("{path}/state"))?;
    schema_navigation::schema_at(schema, &format!("{path}/value/additionalFields"))?;
    let modifier = schema_navigation::schema_at(schema, &format!("{path}/value"))?;
    let variants = modifier
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or("modifier variants")?;
    let kinds: BTreeSet<_> = variants
        .iter()
        .map(|branch| {
            branch
                .pointer("/properties/kind/const")
                .and_then(Value::as_str)
                .ok_or("modifier kind")
        })
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;
    assert_eq!(kinds.len(), variants.len(), "unique modifier kinds");
    assert_eq!(
        kinds,
        BTreeSet::from(["time", "original"]),
        "concrete modifier kinds"
    );
    let time = variants
        .iter()
        .find(|branch| {
            branch
                .pointer("/properties/kind/const")
                .and_then(Value::as_str)
                == Some("time")
        })
        .ok_or("time modifier")?;
    let field = time
        .pointer("/properties/timeMultiplier")
        .ok_or("time multiplier")?;
    let multiplier = schema_navigation::resolve(schema, field)?;
    schema_navigation::present_value(multiplier).ok_or("sourced time multiplier")?;
    Ok(())
}
