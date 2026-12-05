// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::error::Error;

use p4kx_extraction::Language;
use serde_json::Value;

use super::legacy_v2_inventory::{Inventory, released_schema};
use super::schema_navigation::{present_value, resolve, schema_at};

#[path = "legacy_v2_blueprint_pool.rs"]
mod blueprint_pool;
#[path = "legacy_v2_blueprints.rs"]
mod blueprints;
#[path = "legacy_v2_broker.rs"]
mod broker;
#[path = "legacy_v2_commodity.rs"]
mod commodity;
#[path = "legacy_v2_contracts.rs"]
mod contracts;
#[path = "legacy_v2_crafter.rs"]
mod crafter;
#[path = "legacy_v2_freight.rs"]
mod freight;
#[path = "legacy_v2_harvest.rs"]
mod harvest;
#[path = "legacy_v2_items.rs"]
mod items;
#[path = "legacy_v2_loadouts.rs"]
mod loadouts;
#[path = "legacy_v2_locations.rs"]
mod locations;
#[path = "legacy_v2_loot.rs"]
mod loot;
#[path = "legacy_v2_manufacturer.rs"]
mod manufacturer;
#[path = "legacy_v2_metadata.rs"]
mod metadata;
#[path = "legacy_v2_mining.rs"]
mod mining;
#[path = "legacy_v2_places.rs"]
mod places;
#[path = "legacy_v2_pools.rs"]
mod pools;
#[path = "legacy_v2_reputation.rs"]
mod reputation;
#[path = "legacy_v2_resources.rs"]
mod resources;
#[path = "legacy_v2_ships.rs"]
mod ships;
#[path = "legacy_v2_source.rs"]
mod source;
#[path = "legacy_v2_text_routes.rs"]
mod text_routes;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

const CATEGORY: &str = "blueprintCategories";
const PROPERTY: &str = "gameplayProperties";
const HEADER: &[&str] = &["/className", "/guid", "/recordPath"];
const NAME_FIELDS: &[&str] = &["/name", "/name/key", "/name/en", "/name/de"];

struct Mapping {
    old: &'static str,
    disposition: Disposition,
}

enum Disposition {
    SourcedHeader,
    PublicName,
    AuthoredKey,
    DisplayText(Language),
    RemovedEmptyName,
}

fn category_mappings() -> Vec<Mapping> {
    let mut fields = header_mappings();
    fields.extend(NAME_FIELDS.iter().map(|old| Mapping {
        old,
        disposition: Disposition::RemovedEmptyName,
    }));
    fields
}

fn property_mappings() -> Vec<Mapping> {
    let mut fields = header_mappings();
    fields.extend([
        Mapping {
            old: "/name",
            disposition: Disposition::PublicName,
        },
        Mapping {
            old: "/name/key",
            disposition: Disposition::AuthoredKey,
        },
        Mapping {
            old: "/name/en",
            disposition: Disposition::DisplayText(Language::English),
        },
        Mapping {
            old: "/name/de",
            disposition: Disposition::DisplayText(Language::German),
        },
    ]);
    fields
}

fn header_mappings() -> Vec<Mapping> {
    HEADER
        .iter()
        .map(|old| Mapping {
            old,
            disposition: Disposition::SourcedHeader,
        })
        .collect()
}

#[test]
fn released_v2_category_and_gameplay_property_fields_have_explicit_dispositions() -> Result {
    let old = released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let current = p4kx_export::catalog_schema();
    assert_eq!(old["properties"]["schemaVersion"]["const"], 2);
    for (family, rows) in [
        (CATEGORY, category_mappings()),
        (PROPERTY, property_mappings()),
    ] {
        let discovered = family_fields(&inventory, family)?;
        let classified: BTreeSet<_> = rows.iter().map(|row| row.old).collect();
        assert_eq!(
            classified.len(),
            rows.len(),
            "one migration disposition per {family} field"
        );
        assert_eq!(
            discovered, classified,
            "released {family} migration coverage"
        );
        for row in &rows {
            verify_destination(&current, family, row)?;
        }
    }
    Ok(())
}

#[test]
fn an_unclassified_released_field_is_reported_by_the_inventory() -> Result {
    let mut old = released_schema()?;
    old["$defs"]["BlueprintCategory"]["properties"]["fixtureAdditionalField"] =
        serde_json::json!({"type": "boolean"});
    let inventory = Inventory::collect(&old)?;
    let discovered = family_fields(&inventory, CATEGORY)?;
    let classified: BTreeSet<_> = category_mappings().into_iter().map(|row| row.old).collect();
    let unknown: Vec<_> = discovered.difference(&classified).copied().collect();
    assert_eq!(unknown, ["/fixtureAdditionalField"]);
    Ok(())
}

fn verify_destination(schema: &Value, family: &str, row: &Mapping) -> Result {
    let base = format!("/definitions/{family}/rows/[]");
    let location = match row.disposition {
        Disposition::SourcedHeader => format!("{base}{}/value", row.old),
        Disposition::PublicName => {
            schema_at(schema, "/texts/publicNames/[]/id/value")?;
            format!("{base}/propertyName/value")
        }
        Disposition::AuthoredKey => "/texts/publicNames/[]/key/value".to_owned(),
        Disposition::DisplayText(language) => {
            assert_eq!(
                row.old,
                format!("/name/{}", language.code()),
                "the old field maps to its own language"
            );
            "/texts/publicNames/[]/translations/value/*/displayText/value".to_owned()
        }
        Disposition::RemovedEmptyName => {
            let fields = schema_at(schema, &base)?;
            assert!(
                fields.pointer("/properties/name").is_none(),
                "the released category name had no authored source"
            );
            return Ok(());
        }
    };
    let destination = schema_at(schema, &location)?;
    assert_eq!(
        destination.get("type").and_then(Value::as_str),
        Some("string"),
        "{family}{} â†’ {location}",
        row.old
    );
    Ok(())
}

fn family_fields<'inventory>(
    inventory: &'inventory Inventory,
    family: &str,
) -> Result<BTreeSet<&'inventory str>> {
    let prefix = format!("/{family}/[]");
    let mut declared = BTreeSet::new();
    for field in &inventory.fields {
        if let Some(relative) = field
            .wire
            .strip_prefix(&prefix)
            .filter(|relative| relative.starts_with('/'))
            && !declared.insert(relative)
        {
            return Err(format!("migration needs schema addresses for {}", field.wire).into());
        }
    }
    Ok(declared)
}

fn check_shape(old: &Value, from: &str, current: &Value, to: &str) -> Result {
    let source = schema_at(old, from)?;
    let target = schema_at(current, to)?;
    assert_eq!(
        payload_kind(source)?,
        payload_kind(target)?,
        "{from} -> {to}"
    );
    for keyword in ["format", "pattern", "minItems", "maxItems", "minimum"] {
        assert_eq!(
            source.get(keyword),
            target.get(keyword),
            "{from} -> {to} ({keyword})"
        );
    }
    Ok(())
}

fn payload_kind(schema: &Value) -> Result<&str> {
    let kind = schema.get("type").ok_or("expected typed payload")?;
    if let Some(name) = kind.as_str() {
        return Ok(name);
    }
    let alternatives = kind.as_array().ok_or("expected nullable payload")?;
    let [left, right] = alternatives.as_slice() else {
        return Err("expected exactly one payload type and null".into());
    };
    match (left.as_str(), right.as_str()) {
        (Some("null"), Some(name)) | (Some(name), Some("null")) if name != "null" => Ok(name),
        _ => Err("expected exactly one payload type and null".into()),
    }
}
