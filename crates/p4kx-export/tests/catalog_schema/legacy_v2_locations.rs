// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Trace released location, mission type and scenario fields through the catalog schema.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Result;
use super::text_routes::{self, TextDomain, TextPresence};
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

#[path = "legacy_v2_locations_query.rs"]
mod query;
#[path = "legacy_v2_locations_template.rs"]
mod template;

struct Routes<'a> {
    schema: &'a Value,
    remaining: BTreeSet<&'a str>,
}

impl<'a> Routes<'a> {
    fn with_header(
        schema: &'a Value,
        inventory: &'a Inventory,
        family: &str,
        row: &str,
    ) -> Result<Self> {
        let mut routes = Self {
            schema,
            remaining: super::family_fields(inventory, family)?,
        };
        for field in super::HEADER {
            routes.scalar(field, &format!("{row}{field}/value"), "string")?;
        }
        Ok(routes)
    }

    fn take(&mut self, old: &str) -> Result {
        if !self.remaining.remove(old) {
            return Err(format!("missing or duplicate released path {old}").into());
        }
        Ok(())
    }

    fn scalar(&mut self, old: &str, target: &str, kind: &str) -> Result {
        self.take(old)?;
        let node = schema_navigation::schema_at(self.schema, target)?;
        assert_eq!(
            node.get("type").and_then(Value::as_str),
            Some(kind),
            "{old} -> {target}"
        );
        Ok(())
    }

    fn reference(&mut self, old: &str, target: &str) -> Result {
        self.take(old)?;
        let reference = schema_navigation::schema_at(self.schema, target)?;
        let expected = self
            .schema
            .pointer("/$defs/CatalogRecordReference")
            .ok_or("record reference")?;
        assert_eq!(reference, expected, "{old} -> {target}");
        text_routes::check_string(self.schema, &format!("{target}/guid/value"))?;
        schema_navigation::schema_at(self.schema, &format!("{target}/status"))?;
        Ok(())
    }

    fn tag(&mut self, old: &str, target: &str) -> Result {
        self.scalar(old, &format!("{target}/path/value"), "string")?;
        text_routes::check_string(self.schema, &format!("{target}/danglingGuid/value"))
    }

    fn text(&mut self, old: &str, owner: &str, field: &str) -> Result {
        for suffix in ["", "/key", "/en", "/de"] {
            self.take(&format!("{old}{suffix}"))?;
        }
        text_routes::check_text_route(
            self.schema,
            owner,
            field,
            TextDomain::GameText,
            TextPresence::Direct,
        )
    }

    fn finish(self, family: &str) -> Result {
        if !self.remaining.is_empty() {
            return Err(format!("unmapped {family} fields: {:?}", self.remaining).into());
        }
        Ok(())
    }
}

#[test]
fn released_mission_definitions_and_scenarios_have_routes() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let schema = p4kx_export::catalog_schema();
    let row = "/definitions/missionLocalities/rows/[]";
    let mut locality = Routes::with_header(&schema, &inventory, "missionLocalities", row)?;
    locality.reference(
        "/starmapObjectGuids",
        &format!("{row}/availableLocations/value/[]/value"),
    )?;
    locality.finish("missionLocalities")?;

    let row = "/definitions/missionTypes/rows/[]";
    let mut mission_type = Routes::with_header(&schema, &inventory, "missionTypes", row)?;
    mission_type.text("/typeName", row, "typeName")?;
    mission_type.finish("missionTypes")?;
    location_templates(&schema, &inventory)?;
    scenarios(&schema, &inventory)
}

fn location_templates(schema: &Value, inventory: &Inventory) -> Result {
    let family = "missionLocationTemplates";
    let row = "/missionLocationTemplates/[]";
    let mut routes = Routes::with_header(schema, inventory, family, row)?;
    for name in ["disabled", "isSecurityNetworkHost"] {
        routes.scalar(
            &format!("/{name}"),
            &format!("{row}/{name}/value"),
            "boolean",
        )?;
    }
    routes.reference(
        "/entityClusterMemberGuid",
        &format!("{row}/entityClusterMember/value"),
    )?;
    let variant = format!("{row}/names/value/[]/value");
    routes.scalar("/names", &variant, "object")?;
    routes.text("/names/[]/displayName", &variant, "displayName")?;
    routes.tag("/names/[]/tag", &format!("{variant}/tag"))?;
    for name in ["tags", "aiSpawnTags"] {
        routes.tag(&format!("/{name}"), &format!("{row}/{name}/value/[]"))?;
    }
    for role in ["producesTags", "consumesTags"] {
        routes.scalar(
            &format!("/{role}"),
            &format!("{row}/{role}/value"),
            "object",
        )?;
        for polarity in ["positiveTags", "negativeTags"] {
            routes.tag(
                &format!("/{role}/{polarity}"),
                &format!("{row}/{role}/value/{polarity}/value/[]"),
            )?;
        }
    }
    routes.finish(family)
}

fn scenarios(schema: &Value, inventory: &Inventory) -> Result {
    let family = "contractScenarios";
    let row = "/contractScenarios/[]";
    let mut routes = Routes::with_header(schema, inventory, family, row)?;
    let faction = format!("{row}/factionRewardTiers/value/[]/value");
    let progression = format!("{faction}/progressions/value/[]/value");
    let tier = format!("{progression}/tiers/value/[]/value");
    let old_faction = "/factionRewardTiers/[]";
    let old_progression = format!("{old_faction}/progressions/[]");
    let old_tier = format!("{old_progression}/tiers/[]");
    routes.scalar("/factionRewardTiers", &faction, "object")?;
    routes.scalar(
        &format!("{old_faction}/progressions"),
        &progression,
        "object",
    )?;
    routes.scalar(&format!("{old_progression}/tiers"), &tier, "object")?;
    for (old, new, name, kind) in [
        (old_faction, &faction, "pointsAsPercent", "boolean"),
        (old_faction, &faction, "factionName", "string"),
        (&old_progression, &progression, "completionType", "string"),
        (&old_tier, &tier, "badgeToAward", "string"),
    ] {
        routes.scalar(
            &format!("{old}/{name}"),
            &format!("{new}/{name}/value"),
            kind,
        )?;
    }
    scenario_numbers(
        &mut routes,
        &old_progression,
        &progression,
        &old_tier,
        &tier,
    )?;
    for name in ["faction", "factionReputation"] {
        routes.reference(
            &format!("{old_faction}/{name}Guid"),
            &format!("{faction}/{name}/value"),
        )?;
    }
    routes.reference(
        &format!("{old_progression}/periodScenarioGuid"),
        &format!("{progression}/periodMissionScenario/value"),
    )?;
    routes.reference(
        &format!("{old_tier}/blueprintPoolGuids"),
        &format!("{tier}/blueprintPools/value/[]/value"),
    )?;
    routes.finish(family)
}

fn scenario_numbers(
    routes: &mut Routes<'_>,
    old_progression: &str,
    progression: &str,
    old_tier: &str,
    tier: &str,
) -> Result {
    for (old, new, name) in [
        (old_progression, progression, "minMultiplierThreshold"),
        (old_tier, tier, "minPoints"),
        (old_tier, tier, "globalPointsMultiplier"),
    ] {
        routes.take(&format!("{old}/{name}"))?;
        let number = schema_navigation::schema_at(routes.schema, &format!("{new}/{name}/value"))?;
        assert_eq!(
            number,
            routes
                .schema
                .pointer("/$defs/ResourceNumber")
                .ok_or("typed number")?,
            "{name}"
        );
    }
    Ok(())
}
