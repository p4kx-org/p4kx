// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verify dismantle process numbers and the physical inputs for the merged exclusion lists.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Result;
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

const PROCESS: &str = "/definitions/dismantleProcesses/rows/[]";
const GLOBAL: &str = "/configurations/craftingGlobal/rows/[]";

#[test]
fn dismantle_processes_retain_efficiency_and_derived_whole_seconds() -> Result {
    let inventory = Inventory::collect(&legacy_v2_inventory::released_schema()?)?;
    let mut remaining = super::super::family_fields(&inventory, "dismantleProcesses")?;
    let schema = p4kx_export::catalog_schema();
    super::headers(&schema, &mut remaining, PROCESS)?;
    let process = format!("{PROCESS}/blueprint/value/processSpecificData/value");
    for (field, number) in [
        ("efficiency", "ResourceNumber"),
        ("timeSeconds", "ResourceInt64"),
    ] {
        super::claim(&mut remaining, &format!("/{field}"))?;
        let payload = schema_navigation::schema_at(&schema, &format!("{process}/{field}/value"))?;
        let expected = schema
            .pointer(&format!("/$defs/{number}"))
            .ok_or("dismantle numeric type")?;
        assert_eq!(payload, expected, "dismantle field {field}");
    }
    for unit in ["days", "hours", "minutes", "seconds"] {
        schema_navigation::schema_at(
            &schema,
            &format!("{process}/dismantleTime/value/{unit}/value"),
        )?;
    }
    assert!(
        remaining.is_empty(),
        "unmapped dismantle fields {remaining:?}"
    );
    Ok(())
}

#[test]
fn merged_exclusions_have_separate_ordered_references_on_each_owner() -> Result {
    let inventory = Inventory::collect(&legacy_v2_inventory::released_schema()?)?;
    let mut remaining = BTreeSet::new();
    for field in &inventory.fields {
        if let Some(path) = field.wire.strip_prefix("/craftingGlobal/") {
            assert!(
                remaining.insert(path),
                "ambiguous released exclusion {path}"
            );
        }
    }
    let schema = p4kx_export::catalog_schema();
    schema_navigation::schema_at(&schema, &format!("{GLOBAL}/recordIndex/value"))?;
    for (old, new) in [
        (
            "dismantleExcludedItemGuids",
            "dismantleBlacklistEntityClasses",
        ),
        (
            "dismantleExcludedResourceGuids",
            "dismantleBlacklistResources",
        ),
    ] {
        super::claim(&mut remaining, old)?;
        let reference = format!("{GLOBAL}/{new}/value/[]/value");
        let guid = schema_navigation::schema_at(&schema, &format!("{reference}/guid/value"))?;
        assert_eq!(
            guid.get("format").and_then(Value::as_str),
            Some("uuid"),
            "exclusion {old}"
        );
        schema_navigation::schema_at(&schema, &format!("{reference}/targetRecordIndex/value"))?;
        schema_navigation::schema_at(&schema, &format!("{reference}/status"))?;
    }
    assert!(
        remaining.is_empty(),
        "unmapped global exclusions {remaining:?}"
    );
    Ok(())
}
