// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::DataForge;
use serde_json::{Value, json};

use crate::ship_base_fixture::IDENTITY_LOADOUT_INCLUDE_XML;

use super::{TestResult, Uses, field_uses, placement, ship};

pub(super) fn verify(rows: &[Value], uses: &Uses<'_>, forge: &DataForge<'_>) -> TestResult {
    let record = ship(rows, "ACME_LoadoutIdentity")?;
    verify_record(uses, forge, record, 0, "ACME_LoadoutIdentity", None)?;
    verify_record(uses, forge, record, 4, "ACME_LoadoutIdentity", None)?;

    let mixed = ship(rows, "ACME_LoadoutRoute")?;
    verify_record(uses, forge, mixed, 1, "ACME_RouteParent", Some(true))?;

    let xml = ship(rows, "ACME_XmlLoadoutIdentity")?;
    verify_xml(uses, xml, 0)?;
    verify_xml(uses, xml, 1)
}

fn verify_record(
    uses: &Uses<'_>,
    forge: &DataForge<'_>,
    row: &Value,
    index: usize,
    class: &str,
    marker: Option<bool>,
) -> TestResult {
    let full_name = format!("EntityClassDefinition.{class}");
    let record = forge
        .records()
        .find(|record| record.name().is_ok_and(|name| name == full_name))
        .ok_or("original supplying Record")?;
    let raw_path = record.record_path()?;
    let entry = placement(row, index)?;
    let supplier = entry.get("suppliedBy").ok_or("selected loadout supplier")?;
    assert_eq!(
        supplier["kind"], "record",
        "the winning leaf comes from a Record"
    );
    assert_eq!(
        supplier["file"], raw_path,
        "the emitted value uses the original owner path"
    );
    let field = if entry["origin"] == "port_default" {
        "Components/SItemPortContainerComponentParams/Ports"
    } else {
        "Components/SEntityComponentDefaultLoadoutParams/loadout"
    };
    assert_eq!(
        supplier["field"], field,
        "the existing declaration field is preserved"
    );
    let file = field_uses(uses, row, index, "suppliedBy/file", marker)?;
    let physical_header = json!({
        "type": "subresource",
        "namespace": "dataforgeRecordHeader",
        "indices": [record.index().to_string()],
        "field": "fileName"
    });
    assert!(
        file.iter().any(|used| used["role"] == "conversion"
            && used["location"] == physical_header
            && used["effectiveEncryption"] == "unencrypted"),
        "the selected supplier is the Record that owns the winning name getter"
    );
    verify_declaration(uses, row, index, marker)
}

fn verify_xml(uses: &Uses<'_>, row: &Value, index: usize) -> TestResult {
    let entry = placement(row, index)?;
    let supplier = entry.get("suppliedBy").ok_or("selected loadout supplier")?;
    assert_eq!(
        supplier["kind"], "loadoutXml",
        "the selected leaf came from an XML operation"
    );
    assert_eq!(
        supplier["field"], "Loadout/Items",
        "the XML supplier retains the Items declaration"
    );
    let xml = roxmltree::Document::parse(IDENTITY_LOADOUT_INCLUDE_XML)?;
    let include = xml
        .descendants()
        .find(|node| node.has_tag_name("Include"))
        .ok_or("original supplier Include")?;
    let authored = include.attribute("loadout").ok_or("Include request")?;
    let path = supplier["file"].as_str().ok_or("XML supplier path")?;
    assert!(
        path.replace('\\', "/").ends_with(authored),
        "supplier uses the accepted Include path"
    );
    let request_location = json!({
        "type": "subresource",
        "namespace": "xml",
        "indices": [include.id().get().to_string()],
        "field": "@loadout"
    });
    let file = field_uses(uses, row, index, "suppliedBy/file", Some(true))?;
    assert!(
        file.iter().any(|used| used["role"] == "payload"
            && used["location"] == request_location
            && used["effectiveEncryption"] == "encrypted"),
        "the XML supplier path is the authored Include request"
    );
    verify_declaration(uses, row, index, Some(true))
}

fn verify_declaration(
    uses: &Uses<'_>,
    row: &Value,
    index: usize,
    marker: Option<bool>,
) -> TestResult {
    for field in ["suppliedBy/kind", "suppliedBy/field"] {
        let declaration = field_uses(uses, row, index, field, marker)?;
        assert!(
            declaration.iter().any(|used| used["role"] == "selector"),
            "the supplier designation is selected by the original declaration"
        );
        assert!(
            declaration.iter().all(|used| used["role"] != "payload"),
            "the supplier designation is derived from its selected branch"
        );
    }
    Ok(())
}
