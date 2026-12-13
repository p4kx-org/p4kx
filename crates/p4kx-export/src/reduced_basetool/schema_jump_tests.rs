// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::TestResult;

fn unavailable(rows: Value) -> Value {
    let mut table = json!({
        "availability": "unavailable",
        "diagnostic": {"kind": "verifiedMissingContainerTargets", "occurrences": 2}
    });
    table["rows"] = rows;
    table
}

#[test]
fn accepts_surveyed_and_diagnosed_jump_inventories() -> TestResult {
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let mut document = super::fixture()?;
    for endpoints in [
        super::table("absent"),
        super::table("available"),
        json!({"availability": "available", "rows": [{"instanceId": 1}]}),
        unavailable(json!([])),
        unavailable(json!([{"instanceId": 1}, {"instanceId": 2}])),
    ] {
        let connections = if endpoints["availability"] == "unavailable" {
            unavailable(json!([]))
        } else {
            super::table("absent")
        };
        document["catalog"]["placements"]["jumpEndpoints"] = endpoints;
        document["catalog"]["projections"]["jumpConnections"] = connections;
        assert!(validator.is_valid(&document), "valid jump inventory");
    }
    Ok(())
}

#[test]
fn missing_jump_paths_preserve_repeats_and_require_relative_archive_paths() -> TestResult {
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let mut document = super::fixture()?;
    let mut table = unavailable(json!([]));
    let path = r"Data\ObjectContainers\A.socpak";
    table["diagnostic"]["missingContainerPaths"] = json!([path, path]);
    document["catalog"]["placements"]["jumpEndpoints"] = table.clone();
    document["catalog"]["projections"]["jumpConnections"] = unavailable(json!([]));
    assert!(!validator.is_valid(&document), "only endpoints name paths");
    document["catalog"]["projections"]["jumpConnections"] = table;
    assert!(validator.is_valid(&document), "one path per occurrence");
    for invalid in [
        Value::Null,
        json!([]),
        json!([""]),
        json!([42]),
        json!(["/root.socpak"]),
        json!([r"\\server\share\x"]),
        json!([r"D:\local.socpak"]),
        json!(["a/./b"]),
        json!([r"a\..\b"]),
        json!(["a//b"]),
        json!(["a/*"]),
        json!(["a\nb"]),
    ] {
        document["catalog"]["placements"]["jumpEndpoints"]["diagnostic"]["missingContainerPaths"] =
            invalid;
        assert!(!validator.is_valid(&document), "invalid missing paths");
    }
    document["catalog"]["placements"]["jumpEndpoints"] = unavailable(json!([]));
    assert!(
        !validator.is_valid(&document),
        "only connections name paths"
    );
    Ok(())
}

#[test]
fn rejects_invented_connections_and_nonzero_connection_coverage() -> TestResult {
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let mut document = super::fixture()?;
    for rows in [json!([]), json!([{}])] {
        document["catalog"]["projections"]["jumpConnections"] =
            json!({"availability": "available", "rows": rows});
        assert!(
            !validator.is_valid(&document),
            "invented connections {rows}"
        );
    }
    let mut document = super::fixture()?;
    let pointer = super::coverage_field("projections.jumpConnections", "rows")?;
    *document
        .pointer_mut(&pointer)
        .ok_or("connection coverage")? = json!(1);
    assert!(!validator.is_valid(&document), "positive connection count");
    Ok(())
}

#[test]
fn requires_matching_jump_availability_and_diagnostics() -> TestResult {
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let empty = || unavailable(json!([]));
    let mut diagnosed_available = empty();
    diagnosed_available["availability"] = json!("available");
    let mut diagnosed_absent = empty();
    diagnosed_absent["availability"] = json!("absent");
    let mut document = super::fixture()?;
    for (endpoints, connections) in [
        (diagnosed_available, empty()),
        (empty(), diagnosed_absent),
        (empty(), super::table("absent")),
        (super::table("available"), empty()),
        (super::table("absent"), empty()),
        (super::table("unavailable"), empty()),
        (empty(), super::table("unavailable")),
        (empty(), unavailable(json!([{}]))),
    ] {
        document["catalog"]["placements"]["jumpEndpoints"] = endpoints;
        document["catalog"]["projections"]["jumpConnections"] = connections;
        assert!(!validator.is_valid(&document), "invalid jump pair");
    }
    let mut document = super::fixture()?;
    document["catalog"]["placements"]["starmapPlacements"] = empty();
    assert!(!validator.is_valid(&document), "unrelated placement table");
    Ok(())
}

#[test]
fn requires_a_positive_count_and_known_jump_diagnostic_kind() -> TestResult {
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let mut document = super::fixture()?;
    document["catalog"]["placements"]["jumpEndpoints"] = unavailable(json!([]));
    document["catalog"]["projections"]["jumpConnections"] = unavailable(json!([]));
    assert!(validator.is_valid(&document), "valid diagnostic pair");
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
        for (section, dataset) in [
            ("placements", "jumpEndpoints"),
            ("projections", "jumpConnections"),
        ] {
            let valid = std::mem::replace(
                &mut document["catalog"][section][dataset]["diagnostic"],
                invalid.clone(),
            );
            assert!(
                !validator.is_valid(&document),
                "invalid {dataset} diagnostic {invalid}"
            );
            document["catalog"][section][dataset]["diagnostic"] = valid;
        }
    }
    Ok(())
}
