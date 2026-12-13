// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check the released reputation fields against physical definitions and the protected text registry.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Result;
use super::text_routes::{self, TextDomain, TextPresence};
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

const FACTIONS: &[(&str, &str)] = &[
    ("/isNpc", "isNpc/value"),
    (
        "/contextGuid",
        "reputationContextPropertiesUi/value/guid/value",
    ),
    ("/allyGuids", "allies/value/[]/value/guid/value"),
    ("/enemyGuids", "enemies/value/[]/value/guid/value"),
    ("/allied", "alliedParams/value"),
    (
        "/allied/scopeGuid",
        "alliedParams/value/scope/value/guid/value",
    ),
    (
        "/allied/standingGuid",
        "alliedParams/value/standing/value/guid/value",
    ),
    ("/hostility", "hostilityParams/value"),
    (
        "/hostility/scopeGuid",
        "hostilityParams/value/scope/value/guid/value",
    ),
    (
        "/hostility/standingGuid",
        "hostilityParams/value/standing/value/guid/value",
    ),
];

const CONTEXTS: &[(&str, &str)] = &[
    (
        "/primaryScopeGuid",
        "primaryScopeContext/value/scope/value/guid/value",
    ),
    (
        "/scopeGuids",
        "scopeContextList/value/[]/value/scope/value/guid/value",
    ),
];

const SCOPES: &[(&str, &str)] = &[
    ("/scopeName", "scopeName/value"),
    (
        "/initialReputation",
        "standingMap/value/initialReputation/value",
    ),
    (
        "/reputationCeiling",
        "standingMap/value/reputationCeiling/value",
    ),
    (
        "/standingGuids",
        "standingMap/value/standings/value/[]/value/guid/value",
    ),
];

const STANDINGS: &[(&str, &str)] = &[
    ("/minReputation", "minReputation/value"),
    ("/driftReputation", "driftReputation/value"),
    ("/driftTimeHours", "driftTimeHours/value/finite"),
    ("/gated", "gated/value"),
];

#[test]
fn released_reputation_fields_have_explicit_routes() -> Result {
    let inventory = Inventory::collect(&legacy_v2_inventory::released_schema()?)?;
    let schema = p4kx_export::catalog_schema();
    for (family, routes) in [
        ("factionReputations", FACTIONS),
        ("reputationContexts", CONTEXTS),
        ("reputationScopes", SCOPES),
        ("reputationStandings", STANDINGS),
    ] {
        let row = format!("/definitions/{family}/rows/[]");
        let mut remaining = super::family_fields(&inventory, family)?;
        for old in super::HEADER {
            claim(&mut remaining, old)?;
            text_routes::check_string(&schema, &format!("{row}{old}/value"))?;
        }
        for &(old, destination) in routes {
            claim(&mut remaining, old)?;
            let target = schema_navigation::schema_at(&schema, &format!("{row}/{destination}"))?;
            check_payload(&schema, old, target)?;
        }
        if family != "reputationContexts" {
            for field in [
                "/displayName",
                "/displayName/key",
                "/displayName/en",
                "/displayName/de",
            ] {
                claim(&mut remaining, field)?;
            }
            text_routes::check_text_route(
                &schema,
                &row,
                "displayName",
                TextDomain::GameText,
                TextPresence::Direct,
            )?;
        }
        if family == "factionReputations" {
            claim(&mut remaining, "/lawful")?;
            check_lawful_operand(&schema, &row)?;
        }
        if family == "reputationStandings" {
            text_routes::check_string(&schema, &format!("{row}/driftTimeHours/value/rawBits"))?;
        }
        assert!(
            remaining.is_empty(),
            "unmapped {family} fields: {remaining:?}"
        );
    }
    Ok(())
}

fn claim(remaining: &mut BTreeSet<&str>, field: &str) -> Result {
    if !remaining.remove(field) {
        return Err(format!("unknown or duplicate reputation field {field}").into());
    }
    Ok(())
}

fn check_payload(schema: &Value, old: &str, target: &Value) -> Result {
    let kind = target.get("type").and_then(Value::as_str);
    match old {
        "/initialReputation" | "/reputationCeiling" | "/minReputation" | "/driftReputation" => {
            let number = schema
                .pointer("/$defs/ResourceNumber")
                .ok_or("resource number")?;
            assert_eq!(target, number, "typed numeric payload for {old}");
        }
        "/driftTimeHours" => {
            let kinds = target
                .get("type")
                .and_then(Value::as_array)
                .ok_or("nullable hours")?;
            assert_eq!(kinds.len(), 2, "finite hours or null");
            for expected in ["number", "null"] {
                assert!(
                    kinds.iter().any(|value| value.as_str() == Some(expected)),
                    "missing {expected} for finite hours"
                );
            }
        }
        "/isNpc" | "/gated" => assert_eq!(kind, Some("boolean"), "{old}"),
        "/allied" | "/hostility" => assert_eq!(kind, Some("object"), "{old}"),
        "/scopeName" => assert_eq!(kind, Some("string"), "{old}"),
        _ => {
            assert_eq!(kind, Some("string"), "reference GUID for {old}");
            assert_eq!(
                target.get("format").and_then(Value::as_str),
                Some("uuid"),
                "{old}"
            );
        }
    }
    Ok(())
}

fn check_lawful_operand(schema: &Value, row: &str) -> Result {
    let property = format!("{row}/propertiesBb/value/[]/value");
    text_routes::check_string(schema, &format!("{property}/name/value"))?;
    let body = schema_navigation::schema_at(schema, &format!("{property}/dynamicProperty/value"))?;
    let boolean = body
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or("dynamic property variants")?
        .iter()
        .find(|branch| {
            branch
                .pointer("/properties/kind/const")
                .and_then(Value::as_str)
                == Some("boolean")
        })
        .ok_or("Boolean blackboard property")?;
    let cell = boolean
        .pointer("/properties/value")
        .ok_or("Boolean property cell")?;
    let value = schema_navigation::present_value(schema_navigation::resolve(schema, cell)?)
        .ok_or("present Boolean payload")?;
    assert_eq!(
        value.get("type").and_then(Value::as_str),
        Some("boolean"),
        "entityLawful value"
    );
    Ok(())
}
