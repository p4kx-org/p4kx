// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check physical Loadout identity, recursive port payloads and resolution diagnostics.

use serde_json::Value;

use super::Result;
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

const ROOT: &str = "/loadouts/[]";
const PORT: &str = "/loadouts/[]/ports/[]";

#[test]
fn released_loadouts_preserve_every_port_level_and_diagnostic() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let current = p4kx_export::catalog_schema();
    let inventory = Inventory::collect(&old)?;
    let mut remaining = super::family_fields(&inventory, "loadouts")?;
    for path in ["/loadouts", ROOT, PORT] {
        super::check_shape(&old, path, &current, path)?;
    }
    for schema in [&old, &current] {
        let port = schema_navigation::schema_at(schema, PORT)?;
        let child = schema_navigation::schema_at(schema, &format!("{PORT}/ports/[]"))?;
        assert!(
            std::ptr::eq(port, child),
            "nested ports must resolve to the same declaration at every depth"
        );
    }
    for field in [
        "/issues",
        "/ports",
        "/ports/[]/ports",
        "/ports/[]/source",
        "/ports/[]/dockedVehicle",
        "/ports/[]/unresolved",
    ] {
        assert!(remaining.remove(field), "one plain route for {field}");
        let path = format!("{ROOT}{field}");
        super::check_shape(&old, &path, &current, &path)?;
        assert_eq!(
            schema_navigation::schema_at(&old, &path)?.get("type"),
            schema_navigation::schema_at(&current, &path)?.get("type"),
            "plain fields retain nullability at {path}"
        );
    }
    let issues = format!("{ROOT}/issues/[]");
    super::check_shape(&old, &issues, &current, &issues)?;
    check_sourced_fields(&old, &current, &mut remaining)?;
    assert!(
        remaining.is_empty(),
        "unmapped Loadout fields {remaining:?}"
    );
    check_physical_identity(&current)
}

fn check_sourced_fields(
    old: &Value,
    current: &Value,
    remaining: &mut std::collections::BTreeSet<&str>,
) -> Result {
    for field in [
        "/entityGuid",
        "/entityKind",
        "/ports/[]/displayNameKey",
        "/ports/[]/flags",
        "/ports/[]/itemClassName",
        "/ports/[]/itemGuid",
        "/ports/[]/maxSize",
        "/ports/[]/minSize",
        "/ports/[]/name",
        "/ports/[]/portTags",
        "/ports/[]/requiredTags",
        "/ports/[]/types",
        "/ports/[]/visibility",
    ] {
        assert!(remaining.remove(field), "one sourced route for {field}");
        let path = format!("{ROOT}{field}");
        check_cell(old, &path, current, &path)?;
    }
    for name in ["flags", "portTags", "requiredTags", "types"] {
        let path = format!("{PORT}/{name}");
        super::check_shape(
            old,
            &format!("{path}/[]"),
            current,
            &format!("{path}/value/[]"),
        )?;
    }
    for name in ["type", "subTypes"] {
        let field = format!("/ports/[]/types/[]/{name}");
        assert!(
            remaining.remove(field.as_str()),
            "one type route for {field}"
        );
        check_cell(
            old,
            &format!("{ROOT}{field}"),
            current,
            &format!("{PORT}/types/value/[]/{name}"),
        )?;
    }
    check_cell(
        old,
        &format!("{PORT}/types/[]/subTypes/[]"),
        current,
        &format!("{PORT}/types/value/[]/subTypes/value/[]"),
    )?;
    Ok(())
}

fn check_cell(old: &Value, from: &str, current: &Value, cell: &str) -> Result {
    schema_navigation::schema_at(current, &format!("{cell}/state"))?;
    schema_navigation::schema_at(current, &format!("{cell}/containsEncryptedSource"))?;
    super::check_shape(old, from, current, &format!("{cell}/value"))
}

fn check_physical_identity(schema: &Value) -> Result {
    let root_index = format!("{ROOT}/sourceRecordIndex/value");
    let position = "/placements/installedConfigurations/rows/[]/source/position/value";
    let index = schema_navigation::schema_at(schema, &root_index)?;
    assert_eq!(index["format"], "uint32", "physical owner Record index");
    for field in ["loadoutRecordIndex", "portOrdinals/[]"] {
        super::check_shape(schema, &root_index, schema, &format!("{position}/{field}"))?;
    }
    let attached = format!("{PORT}/sourceConstraints/attachedItem");
    super::check_shape(
        schema,
        &root_index,
        schema,
        &format!("{attached}/targetRecordIndex/value"),
    )?;
    super::check_shape(
        schema,
        &format!("{PORT}/itemGuid/value"),
        schema,
        &format!("{attached}/targetGuid/value"),
    )?;
    schema_navigation::schema_at(schema, &format!("{PORT}/sourceConstraints/portDefinition"))?;
    schema_navigation::schema_at(
        schema,
        &format!("{PORT}/fieldOrigins/~1dockedVehicle/containsEncryptedSource"),
    )?;
    Ok(())
}
