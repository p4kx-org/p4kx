// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check the released shop registry and the split between map definitions and placements.

use std::collections::BTreeSet;

use serde_json::Value;

use super::text_routes::{self, TextDomain, TextPresence};
use super::{Result, check_shape, family_fields};
use crate::legacy_v2_inventory::{self, Inventory};

const OBJECT: &str = "/definitions/starmapObjects/rows/[]";
const PLACEMENT: &str = "/placements/starmapPlacements/rows/[]";
const OBJECT_TYPE: &str = "/definitions/starmapTypes/rows/[]";

#[test]
fn shop_columns_keep_names_and_wrap_list_elements_individually() -> Result {
    let released = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&released)?;
    let current = p4kx_export::catalog_schema();
    let fields = family_fields(&inventory, "shops")?;
    for field in fields {
        let old = format!("/shops/[]{field}");
        let new = format!("{old}/value");
        check_shape(&released, &old, &current, &new)?;
        if matches!(field, "/containers" | "/itemGuids") {
            check_shape(
                &released,
                &format!("{old}/[]"),
                &current,
                &format!("{new}/[]/value"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn map_objects_keep_authored_parents_separate_from_placement_parents() -> Result {
    let released = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&released)?;
    let current = p4kx_export::catalog_schema();
    let mut remaining = family_fields(&inventory, "starmapObjects")?;
    for (field, owner, path) in [
        ("/guid", OBJECT, "guid"),
        ("/recordPath", OBJECT, "recordPath"),
        ("/className", OBJECT, "className"),
        ("/hideInStarmap", OBJECT, "hideInStarmap"),
        ("/parentGuid", OBJECT, "parent/value/guid"),
        ("/typeGuid", OBJECT, "type/value/guid"),
        ("/type", OBJECT_TYPE, "name"),
        ("/entityName", PLACEMENT, "entityName"),
        ("/system", PLACEMENT, "system"),
        ("/placedUnderGuid", PLACEMENT, "placedUnderGuid"),
        ("/position", PLACEMENT, "position"),
    ] {
        assert!(remaining.remove(field), "unknown or repeated field {field}");
        check_shape(
            &released,
            &format!("/starmapObjects/[]{field}"),
            &current,
            &format!("{owner}/{path}/value"),
        )?;
    }
    assert_eq!(
        remaining,
        BTreeSet::from(["/name", "/name/de", "/name/en", "/name/key"])
    );
    text_routes::check_text_route(
        &current,
        OBJECT,
        "name",
        TextDomain::GameText,
        TextPresence::Direct,
    )?;
    text_routes::check_string(&current, &format!("{OBJECT_TYPE}/className/value"))?;
    check_shape(
        &released,
        "/starmapObjects/[]/position/[]",
        &current,
        &format!("{PLACEMENT}/position/value/[]"),
    )?;
    check_joins(&current)
}

fn check_joins(current: &Value) -> Result {
    for (left, right) in [
        (
            format!("{OBJECT}/guid/value"),
            format!("{PLACEMENT}/objectGuid/value"),
        ),
        (
            format!("{OBJECT}/recordIndex/value"),
            format!("{PLACEMENT}/objectRecordIndex/value"),
        ),
        (
            format!("{OBJECT}/type/value/guid/value"),
            format!("{OBJECT_TYPE}/guid/value"),
        ),
        (
            format!("{OBJECT}/type/value/targetRecordIndex/value"),
            format!("{OBJECT_TYPE}/recordIndex/value"),
        ),
    ] {
        check_shape(current, &left, current, &right)?;
    }
    Ok(())
}
