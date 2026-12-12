// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Trace contract fields through physical generators, occurrences and projected text.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::text_routes::{TextDomain, TextPresence, check_string, check_text_route};
use super::{Inventory, Result, check_shape, family_fields, released_schema, schema_at};

const OLD: &str = "/contracts/[]";
const ROW: &str = "/projections/contracts/rows/[]";
const TITLES: &str = "/projections/missionTitles/rows/[]";
const GENERATOR: &str = "/definitions/contractGenerators/rows/[]";

#[test]
fn released_contract_fields_have_joins_or_matching_projection_payloads() -> Result {
    let old = released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let mut fields = family_fields(&inventory, "contracts")?;
    let schema = p4kx_export::catalog_schema();
    check_owner(&old, &schema, &mut fields)?;
    check_texts(&schema, &mut fields)?;
    for field in fields {
        let from = format!("{OLD}{field}");
        let to = format!("{ROW}{}", projected_path(field));
        if matches!(
            field,
            "/fixedRewards/[]/amount" | "/fixedRewards/[]/max" | "/reputationGains/[]/amount"
        ) {
            assert_eq!(schema_at(&old, &from)?["format"], "int64", "{from}");
            super::source::typed(&schema, &to, "ResourceInt64")?;
        } else if matches!(
            field,
            "/haulingOrders/[]/requirements/[]/options/[]/[]/minScu"
                | "/haulingOrders/[]/requirements/[]/options/[]/[]/maxScu"
                | "/haulingOrders/[]/requirements/[]/options/[]/[]/maxContainerSize"
        ) {
            let source = schema_at(&old, &from)?;
            let target = schema_at(&schema, &to)?;
            assert_eq!(source["type"], json!(["integer", "null"]), "{from}");
            assert_eq!(source["format"], "int64", "{from}");
            assert_eq!(target["type"], json!(["number", "null"]), "{to}");
            assert!(
                target.get("format").is_none(),
                "{to} accepts fractional SCU"
            );
        } else {
            check_shape(&old, &from, &schema, &to)?;
        }
    }
    check_shape(
        &old,
        &format!("{OLD}/requiredIntros/[]/introContracts/[]"),
        &schema,
        &format!("{ROW}/requiredIntros/value/[]/introContracts/value/[]/value"),
    )
}

fn check_owner(old: &Value, schema: &Value, fields: &mut BTreeSet<&str>) -> Result {
    for (field, name) in [("/recordGuid", "guid"), ("/recordPath", "recordPath")] {
        assert!(fields.remove(field), "released generator identity {field}");
        check_shape(
            old,
            &format!("{OLD}{field}"),
            schema,
            &format!("{GENERATOR}/{name}/value"),
        )?;
    }
    for (slot, target) in [
        ("inputRef", "inputRef"),
        ("recordIndex", "recordIndex/value"),
    ] {
        check_shape(
            schema,
            &format!("{ROW}/source/{slot}"),
            schema,
            &format!("{GENERATOR}/{target}"),
        )?;
    }
    for field in [
        "inputRef",
        "recordIndex",
        "handler",
        "contract",
        "subContract",
    ] {
        let left = schema_at(schema, &format!("{ROW}/source/{field}"))?;
        let right = schema_at(schema, &format!("{TITLES}/contract/{field}"))?;
        assert_eq!(left, right, "occurrence join on {field}");
    }
    Ok(())
}

fn check_texts(schema: &Value, fields: &mut BTreeSet<&str>) -> Result {
    for path in [
        "/contractor",
        "/missionType",
        "/faction/displayName",
        "/giverFaction/faction/displayName",
        "/offeredAt/locations/[]/place",
        "/pickupPlaces/[]/place",
        "/title",
        "/description",
    ] {
        for suffix in ["", "/key", "/en", "/de"] {
            assert!(
                fields.remove(format!("{path}{suffix}").as_str()),
                "missing {path}{suffix}"
            );
        }
        if matches!(path, "/title" | "/description") {
            let owner = format!("{TITLES}{path}");
            check_text_route(
                schema,
                &owner,
                "key",
                TextDomain::GameText,
                TextPresence::Direct,
            )?;
            check_string(schema, &format!("{owner}/translations/*/value"))?;
        } else {
            let (owner, field) = path.rsplit_once('/').ok_or("text path")?;
            let presence = if path == "/contractor" {
                TextPresence::Direct
            } else {
                TextPresence::OptionalCell
            };
            check_text_route(
                schema,
                &format!("{ROW}{owner}"),
                field,
                TextDomain::GameText,
                presence,
            )?;
        }
    }
    Ok(())
}

fn projected_path(field: &str) -> String {
    let path = field.trim_start_matches('/');
    let (root, suffix) = path.split_once('/').unwrap_or((path, ""));
    match root {
        "fixedRewards" | "reputationGains" | "requiredIntros" => {
            if suffix.is_empty() {
                format!("{field}/value")
            } else {
                format!("/{root}/value/{suffix}/value")
            }
        }
        "availableInPrison"
        | "canBeShared"
        | "canReacceptAfterAbandoning"
        | "canReacceptAfterFailing"
        | "hideInMobiGlas"
        | "illegal"
        | "maxPlayersPerInstance"
        | "onceOnly"
        | "cooldownLayers"
            if !suffix.is_empty() =>
        {
            format!("{field}/value")
        }
        "guid"
        | "subContractGuid"
        | "cooldownLayer"
        | "hasPersonalCooldown"
        | "personalCooldownTime"
        | "personalCooldownTimeVariation"
        | "abandonedCooldownTime"
        | "abandonedCooldownTimeVariation"
        | "timeToComplete"
        | "buyInAmount" => format!("{field}/value"),
        _ => field.to_owned(),
    }
}
