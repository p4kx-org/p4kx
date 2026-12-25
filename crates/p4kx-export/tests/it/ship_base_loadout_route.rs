// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataForge, Step, Value as OriginalValue};
use serde_json::{Value, json};

use crate::ship_base_fixture::ROUTE_LOADOUT_XML;

use super::{TestResult, Uses, field_uses, placement, ship, xml_attribute_location};

pub(super) fn verify(rows: &[Value], uses: &Uses<'_>, forge: &DataForge<'_>) -> TestResult {
    let row = ship(rows, "ACME_LoadoutRoute")?;
    let xml = roxmltree::Document::parse(ROUTE_LOADOUT_XML)?;
    let parent = xml
        .descendants()
        .find(|part| part.has_tag_name("Item"))
        .ok_or("original route parent")?;
    let ancestor_name = xml_attribute_location(parent, "portName")?;
    let ancestor_target = xml_attribute_location(parent, "itemName")?;
    let local_name = record_field(forge, "ACME_RouteParent", "child", is_port_name)?;

    let child = placement(row, 1)?;
    assert_eq!(child["port"], "parent/child", "flattened child port path");
    assert_eq!(
        child["className"], "ACME_Gun",
        "child keeps the selected Entity class"
    );
    let path = field_uses(uses, row, 1, "port", Some(true))?;
    assert!(
        has_use(&path, "payload", &ancestor_name, "encrypted"),
        "parent name contributes to the port path"
    );
    assert!(
        has_use(&path, "payload", &local_name, "unencrypted"),
        "child name contributes to the port path"
    );
    for field in [
        "guid",
        "className",
        "unresolved",
        "origin",
        "suppliedBy/file",
        "suppliedBy/kind",
        "suppliedBy/field",
    ] {
        let origin = field_uses(uses, row, 1, field, Some(true))?;
        assert!(
            has_use(&origin, "selector", &ancestor_name, "encrypted"),
            "{field} keeps the original parent port name"
        );
        assert!(
            has_use(&origin, "selector", &ancestor_target, "encrypted"),
            "the selected parent Entity contributes"
        );
        assert!(
            has_use(&origin, "selector", &local_name, "unencrypted"),
            "{field} keeps the original child port name"
        );
        assert!(
            !has_use(&origin, "payload", &ancestor_target, "encrypted")
                && !has_use(&origin, "payload", &ancestor_name, "encrypted")
                && !has_use(&origin, "payload", &local_name, "unencrypted"),
            "route coordinates are only selectors of {field}"
        );
    }

    verify_dock(row, uses, forge, &ancestor_target)
}

fn verify_dock(
    row: &Value,
    uses: &Uses<'_>,
    forge: &DataForge<'_>,
    ancestor_target: &Value,
) -> TestResult {
    let dock = placement(row, 2)?;
    assert_eq!(dock["port"], "parent/dock", "flattened dock port path");
    assert_eq!(
        dock["dockedVehicle"], true,
        "selected SNUB is a docked vehicle"
    );
    let classification = record_field(forge, "ACME_Snub", "NOITEM_Vehicle_Snub", is_attach_type)?;
    let origin = field_uses(uses, row, 2, "dockedVehicle", Some(true))?;
    assert!(
        has_use(&origin, "selector", &classification, "unencrypted"),
        "the original AttachDef.Type selects the docking classification"
    );
    assert!(
        has_use(&origin, "selector", ancestor_target, "encrypted"),
        "the selected parent Entity contributes"
    );
    assert!(
        placement(row, 1)?.get("dockedVehicle").is_none(),
        "ordinary child omits the docking flag"
    );
    assert!(
        row["fieldOrigins"]
            .get("/loadout/1/dockedVehicle")
            .is_none(),
        "an omitted docking flag has no field origin"
    );
    Ok(())
}

fn has_use(uses: &[&Value], role: &str, location: &Value, encryption: &str) -> bool {
    uses.iter().any(|used| {
        used["role"] == role
            && &used["location"] == location
            && used["effectiveEncryption"] == encryption
    })
}

fn record_field(
    forge: &DataForge<'_>,
    class: &str,
    value: &str,
    matches_path: impl Fn(&[Step<'_>]) -> bool,
) -> TestResult<Value> {
    let full_name = format!("EntityClassDefinition.{class}");
    let record = forge
        .records()
        .find(|record| record.name().is_ok_and(|name| name == full_name))
        .ok_or("original route fixture record")?;
    let tree = record.tree()?;
    let mut ordinal = None;
    tree.root().visit_owned_values(|visit| {
        if matches_path(visit.steps())
            && matches!(
                visit.value(),
                OriginalValue::String(original)
                    | OriginalValue::Locale(original)
                    | OriginalValue::Enum(original) if *original == value
            )
        {
            ordinal = Some(visit.ordinal().to_string());
        }
    });
    Ok(json!({
        "type": "subresource",
        "namespace": "dataforgeValue",
        "indices": [record.index().to_string(), ordinal.ok_or("original route fixture field")?],
        "field": "$value"
    }))
}

fn is_port_name(steps: &[Step<'_>]) -> bool {
    matches!(
        steps,
        [
            Step::Field("Components"),
            Step::Element(_),
            Step::Field("loadout"),
            Step::Field("entries"),
            Step::Element(_),
            Step::Field("itemPortName")
        ]
    )
}

fn is_attach_type(steps: &[Step<'_>]) -> bool {
    matches!(
        steps,
        [
            Step::Field("Components"),
            Step::Element(_),
            Step::Field("AttachDef"),
            Step::Field("Type")
        ]
    )
}
