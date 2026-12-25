// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{DataForge, Step, Value as OriginalValue, ValueError};
use serde_json::{Value, json};

use crate::ship_base_fixture::{IDENTITY_LOADOUT_INCLUDE_XML, IDENTITY_LOADOUT_XML};

use super::{TestResult, by_id, references};

#[path = "ship_base_loadout_outcome.rs"]
mod outcome;
#[path = "ship_base_loadout_route.rs"]
mod route;
#[path = "ship_base_loadout_supplier.rs"]
mod supplier;

type Uses<'a> = BTreeMap<&'a str, &'a Value>;

pub(super) fn verify_loadout_origins(
    rows: &[Value],
    whole: &Value,
    forge: &DataForge<'_>,
) -> TestResult {
    let uses = by_id(whole, "uses")?;
    let row = ship(rows, "ACME_LoadoutIdentity")?;
    let original = read_original_loadout(row, forge)?;
    verify_resolved(row, &uses, &original)?;
    verify_unresolved(row, &uses, &original)?;
    verify_port_default(row, &uses, &original)?;
    verify_xml_origins(rows, &uses)?;
    route::verify(rows, &uses, forge)?;
    supplier::verify(rows, &uses, forge)?;
    outcome::verify_record(row, &uses, forge, &original)?;
    outcome::verify_non_entity(rows, &uses, forge)?;
    outcome::verify_unreadable_body(rows, &uses, forge)?;
    outcome::verify_xml(rows, &uses)
}

struct OriginalLoadout {
    owner: u32,
    references: [String; 2],
    dangling: String,
    port_default: String,
    target_record: u32,
}

fn read_original_loadout(row: &Value, forge: &DataForge<'_>) -> TestResult<OriginalLoadout> {
    let owner = u32::try_from(row["recordIndex"].as_u64().ok_or("loadout owner")?)?;
    let tree = forge
        .record(owner)
        .ok_or("original loadout owner")?
        .tree()?;
    let mut declarations = Vec::new();
    let mut dangling = None;
    let mut port_default = None;
    tree.root().visit_owned_values(|visit| match visit.steps() {
        [
            Step::Field("Components"),
            Step::Element(_),
            Step::Field("loadout"),
            Step::Field("entries"),
            Step::Element(_),
            Step::Field("entityClassReference"),
        ] => match visit.value() {
            OriginalValue::Reference(_) => declarations.push(visit.ordinal().to_string()),
            OriginalValue::Error(ValueError::DanglingReference { .. }) => {
                dangling = Some(visit.ordinal().to_string());
            }
            _ => {}
        },
        [
            Step::Field("Components"),
            Step::Element(_),
            Step::Field("Ports"),
            Step::Element(_),
            Step::Field("defaultItem"),
            Step::Field("entityClass"),
        ] => port_default = Some(visit.ordinal().to_string()),
        _ => {}
    });
    let target = forge
        .records()
        .find(|record| {
            record
                .name()
                .is_ok_and(|name| name == "EntityClassDefinition.ACME_Gun")
        })
        .ok_or("original attached target")?;
    Ok(OriginalLoadout {
        owner,
        references: declarations
            .try_into()
            .map_err(|_| "two original authored References")?,
        dangling: dangling.ok_or("original failed Reference")?,
        port_default: port_default.ok_or("original default identity")?,
        target_record: target.index(),
    })
}

fn verify_resolved(row: &Value, uses: &Uses<'_>, original: &OriginalLoadout) -> TestResult {
    let header = json!({
        "type": "subresource",
        "namespace": "dataforgeRecordHeader",
        "indices": [original.target_record.to_string()],
        "field": "recordName"
    });
    for (index, (ordinal, port)) in original
        .references
        .iter()
        .zip(["first", "second"])
        .enumerate()
    {
        let choice = placement(row, index)?;
        assert_eq!(
            choice["port"], port,
            "placement retains authored port order"
        );
        assert_eq!(choice["className"], "ACME_Gun", "selected target class");
        assert!(choice["guid"].is_string(), "selected target GUID");
        let location = dataforge_location(original.owner, ordinal, "$value");
        let guid = field_uses(uses, row, index, "guid", None)?;
        let class = field_uses(uses, row, index, "className", None)?;
        let mut payloads = guid
            .iter()
            .copied()
            .filter(|used| used["role"] == "payload");
        let payload = payloads.next().ok_or("original GUID payload")?;
        assert!(payloads.next().is_none(), "one original GUID payload");
        assert_eq!(
            payload["location"], location,
            "distinct physical loadout occurrence"
        );
        assert!(
            class
                .iter()
                .any(|used| used["role"] == "selector" && used["location"] == location),
            "the Reference selects the target class name"
        );
        assert!(
            class
                .iter()
                .any(|used| used["role"] == "conversion" && used["location"] == header),
            "the resolved name comes from the selected Record header"
        );
    }
    assert_eq!(
        placement(row, 0)?["guid"],
        placement(row, 1)?["guid"],
        "two separate References select the same Entity"
    );
    Ok(())
}

fn verify_unresolved(row: &Value, uses: &Uses<'_>, original: &OriginalLoadout) -> TestResult {
    let missing = placement(row, 2)?;
    assert!(
        missing["guid"].is_null(),
        "an unknown class has no known GUID"
    );
    assert_eq!(
        missing["className"], "NoSuchIdentityClass",
        "authored unknown class"
    );
    assert!(
        missing["unresolved"].is_string(),
        "the unknown class is diagnosed"
    );
    field_uses(uses, row, 2, "guid", None)?;
    field_uses(uses, row, 2, "className", None)?;

    let failed = placement(row, 3)?;
    assert_eq!(
        failed["port"], "dangling",
        "authored dangling-reference port"
    );
    assert!(
        failed["guid"].is_string(),
        "retain the authored dangling GUID"
    );
    assert!(
        failed["className"].is_null(),
        "a dangling Reference identifies no class"
    );
    assert!(
        failed["unresolved"].is_string(),
        "the dangling Reference is diagnosed"
    );
    let location = dataforge_location(original.owner, &original.dangling, "$error.guid");
    let failed_guid = field_uses(uses, row, 3, "guid", None)?;
    assert!(
        failed_guid
            .iter()
            .any(|used| used["role"] == "payload" && used["location"] == location),
        "the physical error parameter supplies the authored GUID"
    );
    let missing_class = field_uses(uses, row, 3, "className", None)?;
    assert!(
        missing_class
            .iter()
            .any(|used| used["role"] == "selector" && used["location"] == location),
        "the same Reference selects the unavailable class"
    );
    assert!(
        missing_class.iter().all(|used| used["role"] != "payload"),
        "the missing class has no value payload"
    );
    Ok(())
}

fn verify_port_default(row: &Value, uses: &Uses<'_>, original: &OriginalLoadout) -> TestResult {
    let default = placement(row, 4)?;
    assert_eq!(default["port"], "factory", "authored default port");
    assert_eq!(
        default["origin"], "port_default",
        "the factory item is a port default"
    );
    assert_eq!(
        default["guid"],
        placement(row, 0)?["guid"],
        "the default selects the same Entity"
    );
    let guid = field_uses(uses, row, 4, "guid", None)?;
    let location = dataforge_location(original.owner, &original.port_default, "$value");
    assert!(
        guid.iter()
            .any(|used| used["role"] == "payload" && used["location"] == location),
        "port defaults retain the original defaultItem Reference"
    );
    Ok(())
}

fn dataforge_location(owner: u32, ordinal: &str, field: &str) -> Value {
    json!({
        "type": "subresource",
        "namespace": "dataforgeValue",
        "indices": [owner.to_string(), ordinal],
        "field": field
    })
}

fn verify_xml_origins(rows: &[Value], uses: &Uses<'_>) -> TestResult {
    let row = ship(rows, "ACME_XmlLoadoutIdentity")?;
    let parent = roxmltree::Document::parse(IDENTITY_LOADOUT_INCLUDE_XML)?;
    let include = parent
        .descendants()
        .find(|part| part.has_tag_name("Include"))
        .ok_or("original Include element")?;
    include
        .attribute("loadout")
        .ok_or("original Include attribute")?;
    let include_location = json!({
        "type": "subresource",
        "namespace": "xml",
        "indices": [include.id().get().to_string()],
        "field": "@loadout"
    });
    let xml = roxmltree::Document::parse(IDENTITY_LOADOUT_XML)?;
    for (index, part) in xml
        .descendants()
        .filter(|part| part.has_tag_name("Item"))
        .enumerate()
    {
        let port = part.attribute("portName").ok_or("original XML port")?;
        let class = part.attribute("itemName").ok_or("original XML target")?;
        let choice = placement(row, index)?;
        assert_eq!(choice["port"], port, "port from the selected XML item");
        assert_eq!(
            choice["className"], class,
            "class from the selected XML item"
        );
        let item_location = xml_attribute_location(part, "itemName")?;
        let class_uses = field_uses(uses, row, index, "className", Some(true))?;
        assert!(
            class_uses
                .iter()
                .any(|used| used["location"] == item_location),
            "class evidence retains the exact itemName coordinate"
        );
        verify_xml_guid(uses, row, index, &include_location, &item_location)?;
    }
    Ok(())
}

fn verify_xml_guid(
    uses: &Uses<'_>,
    row: &Value,
    index: usize,
    include: &Value,
    item: &Value,
) -> TestResult {
    let guid = field_uses(uses, row, index, "guid", Some(true))?;
    assert!(
        guid.iter().any(|used| used["role"] == "selector"
            && used["location"] == *include
            && used["effectiveEncryption"] == "encrypted"),
        "the encrypted parent Include selects the child occurrence"
    );
    assert!(
        guid.iter().any(|used| used["role"] == "selector"
            && used["location"] == *item
            && used["effectiveEncryption"] == "unencrypted"),
        "the clear child itemName supplies a separate selector"
    );
    let choice = placement(row, index)?;
    if index == 0 {
        assert!(
            choice["guid"].is_string(),
            "selected XML class resolves to a GUID"
        );
    } else {
        assert!(choice["guid"].is_null(), "unknown XML class has no GUID");
        assert!(
            choice["unresolved"].is_string(),
            "the unknown XML class is diagnosed"
        );
        assert!(
            guid.iter().all(|used| used["role"] != "payload"),
            "no GUID payload"
        );
    }
    Ok(())
}

fn xml_attribute_location(node: roxmltree::Node<'_, '_>, name: &str) -> TestResult<Value> {
    let attribute = node
        .attributes()
        .position(|attribute| attribute.name() == name)
        .ok_or("physical XML attribute")?;
    Ok(json!({
        "type": "subresource",
        "namespace": "xmlAttribute",
        "indices": [node.id().get().to_string(), attribute.to_string()],
        "field": format!("@{name}")
    }))
}

fn ship<'a>(rows: &'a [Value], name: &str) -> TestResult<&'a Value> {
    rows.iter()
        .find(|row| row["className"] == name)
        .ok_or_else(|| "standalone fixture Ship".into())
}

fn placement(row: &Value, index: usize) -> TestResult<&Value> {
    row["loadout"]
        .get(index)
        .ok_or_else(|| format!("loadout placement {index}").into())
}

fn field_uses<'a>(
    uses: &Uses<'a>,
    row: &Value,
    index: usize,
    field: &str,
    marker: Option<bool>,
) -> TestResult<Vec<&'a Value>> {
    let pointer = format!("/loadout/{index}/{field}");
    let origin = row["fieldOrigins"]
        .get(pointer.as_str())
        .ok_or("loadout field origin")?;
    assert_eq!(
        origin["containsEncryptedSource"],
        json!(marker),
        "{pointer}"
    );
    assert_eq!(origin["sourceSetComplete"], false, "{pointer}");
    let references = references(origin)?;
    assert!(
        references.is_sorted_by(|left, right| left < right),
        "source references are distinct and ordered at {pointer}"
    );
    references
        .into_iter()
        .map(|reference| {
            uses.get(reference)
                .copied()
                .ok_or_else(|| "original loadout use".into())
        })
        .collect()
}
