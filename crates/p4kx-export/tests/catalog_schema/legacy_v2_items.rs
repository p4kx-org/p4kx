// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Trace Item presentation and selected statistics through their physical component owners.

use std::collections::BTreeSet;

use serde_json::Value;

use super::source;
use super::text_routes::{self, TextDomain, TextPresence};
use super::{Inventory, Result};
use crate::schema_navigation;

#[path = "legacy_v2_items_mining.rs"]
mod mining;
#[path = "legacy_v2_items_resources.rs"]
mod resources;

const ROOT: &str = "/items/[]";
const DEFINITION: &str = "/definitions/items/rows/[]";

struct Routes<'a> {
    schema: &'a Value,
    remaining: BTreeSet<&'a str>,
}

impl<'a> Routes<'a> {
    fn take(&mut self, field: &str) -> Result {
        if !self.remaining.remove(field) {
            return Err(format!("missing or duplicate released Item field {field}").into());
        }
        Ok(())
    }

    fn configuration(&self, table: &str) -> Result<&'a Value> {
        let row = format!("/configurations/{table}/rows/[]");
        for field in ["ownerRecordIndex", "componentOrdinal"] {
            super::check_shape(
                self.schema,
                &format!("{ROOT}/recordIndex/value"),
                self.schema,
                &format!("{row}/{field}/value"),
            )?;
        }
        schema_navigation::schema_at(self.schema, &row)
    }

    fn typed(&mut self, old: &str, node: &Value, target: &str, definition: &str) -> Result {
        self.take(old)?;
        check_type(self.schema, node, target, definition)
    }

    fn scalar(&mut self, old: &str, node: &Value, target: &str, kind: &str) -> Result {
        self.take(old)?;
        let actual = schema_navigation::schema_from(self.schema, node, target)?;
        assert_eq!(actual["type"], kind, "{old} -> {target}");
        Ok(())
    }

    fn text(&mut self, node: &Value, name: &str, domain: TextDomain) -> Result {
        for suffix in ["", "/key", "/en", "/de"] {
            self.take(&format!("/{name}{suffix}"))?;
        }
        text_routes::check_text_node(
            self.schema,
            node,
            DEFINITION,
            name,
            domain,
            TextPresence::Direct,
        )
    }
}

fn check_type(schema: &Value, node: &Value, target: &str, definition: &str) -> Result {
    let expected = schema
        .pointer(&format!("/$defs/{definition}"))
        .ok_or("Item payload")?;
    let actual = schema_navigation::schema_from(schema, node, target)?;
    assert_eq!(actual, expected, "{target} uses {definition}");
    Ok(())
}

#[test]
fn item_presentation_and_selected_statistics_have_physical_routes() -> Result {
    let old = super::released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let schema = p4kx_export::catalog_schema();
    super::check_shape(&old, "/items", &schema, "/items")?;
    super::check_shape(&old, ROOT, &schema, ROOT)?;
    let mut routes = Routes {
        schema: &schema,
        remaining: super::family_fields(&inventory, "items")?,
    };
    identity(&old, &mut routes)?;
    presentation(&mut routes)?;
    routes.take("/stats")?;
    assert!(
        schema_navigation::schema_at(&schema, ROOT)?
            .pointer("/properties/stats")
            .is_none(),
        "Item statistics are split across physical configuration tables"
    );
    resources::check(&mut routes)?;
    mining::check(&mut routes)?;
    assert!(
        routes
            .remaining
            .iter()
            .all(|field| field.starts_with("/stats/")),
        "all released Item presentation fields have a route"
    );
    assert_eq!(
        routes.remaining.len(),
        136,
        "unclassified Item statistic fields"
    );
    Ok(())
}

fn identity(old: &Value, routes: &mut Routes<'_>) -> Result {
    let schema = routes.schema;
    for field in [
        "/guid",
        "/className",
        "/recordPath",
        "/itemClass",
        "/playability",
    ] {
        routes.take(field)?;
        let path = format!("{ROOT}{field}");
        super::check_shape(old, &path, schema, &format!("{path}/value"))?;
    }
    for field in [
        "recordIndex",
        "guid",
        "className",
        "recordPath",
        "recordName",
        "fileName",
        "sourceType",
        "metadataTag",
    ] {
        assert_eq!(
            schema_navigation::schema_at(schema, &format!("{ROOT}/{field}"))?,
            schema_navigation::schema_at(schema, &format!("{DEFINITION}/{field}"))?,
            "shared Item header cell {field}"
        );
    }
    routes.take("/variantOf")?;
    super::check_shape(
        old,
        &format!("{ROOT}/variantOf"),
        schema,
        &format!("{ROOT}/variantOf/value/guid/value"),
    )?;
    let index = format!("{ROOT}/recordIndex/value");
    super::check_shape(
        schema,
        &index,
        schema,
        &format!("{ROOT}/variantOf/value/targetRecordIndex/value"),
    )?;
    let slot = format!("{DEFINITION}/components/value/[]/componentOrdinal/value");
    for family in ["attachment", "physics", "purchasable"] {
        let selected = format!("{ROOT}/selection/{family}ComponentOrdinal");
        schema_navigation::schema_at(schema, &format!("{selected}/state"))?;
        super::check_shape(schema, &slot, schema, &format!("{selected}/value"))?;
    }
    Ok(())
}

fn presentation(routes: &mut Routes<'_>) -> Result {
    let schema = routes.schema;
    let component =
        schema_navigation::schema_at(schema, &format!("{DEFINITION}/components/value/[]"))?;
    let attachment = source::variant(component, "kind", "attachment")?;
    let payload = schema_navigation::schema_from(schema, attachment, "value/value")?;
    for (old, path) in [
        ("/type", "itemType/value"),
        ("/subType", "itemSubtype/value"),
        ("/tags", "tags/value"),
    ] {
        routes.scalar(old, payload, path, "string")?;
    }
    for name in ["size", "grade"] {
        routes.typed(
            &format!("/{name}"),
            payload,
            &format!("{name}/value"),
            "ResourceNumber",
        )?;
    }
    let manufacturer = schema_navigation::schema_from(schema, payload, "manufacturer")?;
    let record = source::variant(manufacturer, "kind", "record")?;
    routes.typed(
        "/manufacturerGuid",
        record,
        "value/value/guid/value",
        "Guid",
    )?;
    source::check_paths(
        schema,
        record,
        &["value/value/status", "value/value/targetRecordIndex/value"],
    )?;
    let localization = schema_navigation::schema_from(schema, payload, "localization/value")?;
    routes.text(localization, "name", TextDomain::PublicName)?;
    routes.text(localization, "description", TextDomain::GameText)?;
    let purchase = source::variant(component, "kind", "purchasable")?;
    let purchase = schema_navigation::schema_from(schema, purchase, "value")?;
    routes.text(purchase, "displayType", TextDomain::GameText)?;
    let physics = source::variant(component, "kind", "physics")?;
    routes.typed(
        "/mass",
        physics,
        "value/value/mass/value",
        "ResourceFloat32",
    )
}
