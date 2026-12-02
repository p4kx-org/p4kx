// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::{TestResult, basetool_catalog_schema, fixture, table};

#[test]
fn accepts_diagnosed_unavailable_jump_tables() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let diagnostic = json!({"kind": "verifiedMissingContainerTargets", "occurrences": 2});
    *document
        .pointer_mut("/catalog/placements/jumpEndpoints")
        .ok_or("fixture jump endpoints")? = json!({"availability": "unavailable", "rows": [{"instanceId": 1}, {"instanceId": 2}], "diagnostic": diagnostic});
    *document
        .pointer_mut("/catalog/projections/jumpConnections")
        .ok_or("fixture jump connections")? =
        json!({"availability": "unavailable", "rows": [], "diagnostic": diagnostic});
    assert!(
        validator.is_valid(&document),
        "observed endpoint rows are allowed"
    );
    *document
        .pointer_mut("/catalog/placements/jumpEndpoints/rows")
        .ok_or("fixture jump endpoint rows")? = json!([]);
    assert!(
        validator.is_valid(&document),
        "an unavailable inventory can have no observed endpoints"
    );
    Ok(())
}

#[test]
fn limits_jump_unavailability_to_diagnosed_endpoint_and_empty_connection_tables() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let document = fixture()?;
    let endpoints = "/catalog/placements/jumpEndpoints";
    let connections = "/catalog/projections/jumpConnections";
    let placements = "/catalog/placements/starmapPlacements";
    let diagnostic = json!({"kind": "verifiedMissingContainerTargets", "occurrences": 2});
    for (pointer, invalid) in [
        (endpoints, table("unavailable")),
        (connections, table("unavailable")),
        (placements, table("unavailable")),
        (
            placements,
            json!({"availability": "unavailable", "rows": [], "diagnostic": diagnostic}),
        ),
        (
            endpoints,
            json!({"availability": "available", "rows": [], "diagnostic": diagnostic}),
        ),
        (
            connections,
            json!({"availability": "absent", "rows": [], "diagnostic": diagnostic}),
        ),
        (
            connections,
            json!({"availability": "unavailable", "rows": [{}], "diagnostic": diagnostic}),
        ),
    ] {
        let mut malformed = document.clone();
        *malformed
            .pointer_mut(pointer)
            .ok_or("fixture placement table")? = invalid;
        assert!(
            !validator.is_valid(&malformed),
            "invalid availability and diagnostic combination at {pointer}"
        );
    }
    Ok(())
}

#[test]
fn requires_a_positive_count_and_known_jump_diagnostic_kind() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    for invalid in [
        Value::Null,
        json!({"kind": "verifiedMissingContainerTargets"}),
        json!({"occurrences": 1}),
        json!({"kind": "verifiedMissingContainerTargets", "occurrences": 0}),
        json!({"kind": "verifiedMissingContainerTargets", "occurrences": -1}),
        json!({"kind": "verifiedMissingContainerTargets", "occurrences": 1.5}),
        json!({"kind": "verifiedMissingContainerTargets", "occurrences": "1"}),
        json!({"kind": "unreadableContainers", "occurrences": 1}),
        json!({"kind": "verifiedMissingContainerTargets", "occurrences": 1, "extra": null}),
    ] {
        *document
            .pointer_mut("/catalog/placements/jumpEndpoints")
            .ok_or("fixture jump endpoints")? =
            json!({"availability": "unavailable", "rows": [], "diagnostic": invalid});
        assert!(
            !validator.is_valid(&document),
            "invalid jump diagnostic {invalid}"
        );
    }
    Ok(())
}
