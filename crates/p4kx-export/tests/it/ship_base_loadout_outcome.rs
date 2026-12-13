// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataForge, DataForgeError, Guid, Step, StructValue, Value as OriginalValue};
use serde_json::{Value, json};

use crate::ship_base_fixture::{IDENTITY_LOADOUT_INCLUDE_XML, IDENTITY_LOADOUT_XML};

use super::{
    OriginalLoadout, TestResult, Uses, dataforge_location, field_uses, placement, ship,
    xml_attribute_location,
};

pub(super) fn verify_record(
    row: &Value,
    uses: &Uses<'_>,
    forge: &DataForge<'_>,
    original: &OriginalLoadout,
) -> TestResult {
    let resolved = placement(row, 0)?;
    assert_eq!(
        resolved["origin"], "loadout",
        "the chosen loadout source is preserved"
    );
    assert!(
        resolved["unresolved"].is_null(),
        "the selected Record was resolved"
    );
    let outcome = field_uses(uses, row, 0, "unresolved", None)?;
    let [first, _] = &original.references;
    let location = dataforge_location(original.owner, first, "$value");
    assert!(
        outcome
            .iter()
            .any(|used| used["role"] == "selector" && used["location"] == location),
        "the resolved result tracks its own selected Reference"
    );

    let failure = placement(row, 3)?;
    assert!(
        failure["unresolved"].is_string(),
        "the authored dangling Reference still reports its reason"
    );
    let outcome = field_uses(uses, row, 3, "unresolved", None)?;
    let location = dataforge_location(original.owner, &original.dangling, "$error.guid");
    assert!(
        outcome
            .iter()
            .any(|used| used["role"] == "payload" && used["location"] == location),
        "the dangling reason uses the exact authored GUID parameter"
    );

    verify_default(row, uses, forge, original.owner)
}

fn verify_default(row: &Value, uses: &Uses<'_>, forge: &DataForge<'_>, owner: u32) -> TestResult {
    let entry = placement(row, 4)?;
    assert_eq!(
        entry["origin"], "port_default",
        "the chosen PortDefault value stays unchanged"
    );
    let record = forge
        .record(owner)
        .ok_or("original port definition owner")?;
    let tree = record.tree()?;
    let mut name = None;
    tree.root().visit_owned_values(|visit| {
        if matches!(
            visit.steps(),
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("Ports"),
                Step::Element(_),
                Step::Field("Name")
            ]
        ) && matches!(visit.value(), OriginalValue::String(value) if *value == "factory")
        {
            name = Some(visit.ordinal().to_string());
        }
    });
    let name = name.ok_or("original defined port name")?;
    let location = dataforge_location(owner, &name, "$value");
    let origin = field_uses(uses, row, 4, "origin", None)?;
    assert!(
        origin
            .iter()
            .any(|used| used["role"] == "selector" && used["location"] == location),
        "the PortDefault label uses its actual defined port selector"
    );
    Ok(())
}

pub(super) fn verify_xml(rows: &[Value], uses: &Uses<'_>) -> TestResult {
    let xml = roxmltree::Document::parse(IDENTITY_LOADOUT_XML)?;
    let part = xml
        .descendants()
        .find(|node| node.attribute("itemName") == Some("NoSuchXmlIdentityClass"))
        .ok_or("original unknown class field")?;
    let location = xml_attribute_location(part, "itemName")?;
    let parent = roxmltree::Document::parse(IDENTITY_LOADOUT_INCLUDE_XML)?;
    let include = parent
        .descendants()
        .find(|node| node.has_tag_name("Include"))
        .ok_or("original Include for the unknown class")?;
    let include = serde_json::json!({
        "type": "subresource",
        "namespace": "xml",
        "indices": [include.id().get().to_string()],
        "field": "@loadout"
    });

    let row = ship(rows, "ACME_XmlLoadoutIdentity")?;
    let unresolved = placement(row, 1)?;
    assert!(
        unresolved["unresolved"].is_string(),
        "the unknown class reason is preserved"
    );
    for field in ["origin", "unresolved"] {
        let evidence = field_uses(uses, row, 1, field, Some(true))?;
        assert!(
            evidence.iter().any(|used| used["role"] == "selector"
                && used["location"] == include
                && used["effectiveEncryption"] == "encrypted"),
            "{field} retains the actual encrypted Include of this occurrence"
        );
    }
    let evidence = field_uses(uses, row, 1, "unresolved", Some(true))?;
    assert!(
        evidence.iter().any(|used| used["role"] == "selector"
            && used["location"] == location
            && used["effectiveEncryption"] == "unencrypted"),
        "the reason retains the selected same-parse class getter"
    );
    Ok(())
}

pub(super) fn verify_non_entity(
    rows: &[Value],
    uses: &Uses<'_>,
    forge: &DataForge<'_>,
) -> TestResult {
    let row = ship(rows, "ACME_NonEntityLoadout")?;
    let owner = u32::try_from(row["recordIndex"].as_u64().ok_or("loadout owner")?)?;
    let tree = forge
        .record(owner)
        .ok_or("original rejected loadout owner")?
        .tree()?;
    let original = reference_operands(tree.root());
    let [(first, guid), (second, duplicate)] = original.as_slice() else {
        return Err("two actual Reference occurrences to the rejected type".into());
    };
    assert_eq!(guid, duplicate, "both physical tokens name the same target");
    let record = forge
        .record_by_guid(*guid)
        .ok_or("the actual rejected Record")?;
    let header = json!({
        "type": "subresource",
        "namespace": "dataforgeRecordHeader",
        "indices": [record.index().to_string()],
        "field": "sourceType"
    });
    for (index, (ordinal, other)) in [(first, second), (second, first)].into_iter().enumerate() {
        let choice = placement(row, index)?;
        assert_eq!(
            choice["unresolved"],
            format!(
                "the Record {guid} is a {}, not an Entity",
                record.type_name()?
            ),
            "the standalone text preserves the actual selected target and rejected type"
        );
        let witnesses = field_uses(uses, row, index, "unresolved", None)?;
        let caller = dataforge_location(owner, &ordinal.to_string(), "$value");
        let foreign = dataforge_location(owner, &other.to_string(), "$value");
        assert!(
            witnesses
                .iter()
                .any(|used| used["role"] == "payload" && used["location"] == caller),
            "the copied GUID comes from this physical Reference"
        );
        assert!(
            witnesses
                .iter()
                .any(|used| used["role"] == "conversion" && used["location"] == header),
            "the rejected type comes from the actual physical Record header"
        );
        assert!(
            witnesses.iter().all(|used| used["location"] != foreign),
            "a second authored Reference to the same rejected Record does not alias"
        );
    }
    Ok(())
}

pub(super) fn verify_unreadable_body(
    rows: &[Value],
    uses: &Uses<'_>,
    forge: &DataForge<'_>,
) -> TestResult {
    let row = ship(rows, "ACME_UnreadableBodyLoadout")?;
    let owner = u32::try_from(row["recordIndex"].as_u64().ok_or("loadout owner")?)?;
    let tree = forge.record(owner).ok_or("the original root")?.tree()?;
    let original = reference_operands(tree.root());
    let [(first, guid), (second, duplicate)] = original.as_slice() else {
        return Err("two readable Reference tokens to one invalid Record instance".into());
    };
    assert_eq!(guid, duplicate, "both physical tokens name the same body");
    let record = forge
        .record_by_guid(*guid)
        .ok_or("the original Reference target")?;
    let Err(error) = record.tree() else {
        return Err("the selected Record body must really fail canonical decoding".into());
    };
    assert!(
        matches!(error,
            DataForgeError::IndexOutOfRange { part: "Record", index, target: "instance", target_index }
            if index == record.index() as usize && target_index == u64::from(u16::MAX)
        ),
        "the original body failed at its root instance, at the exact physical index"
    );
    let attempted = json!({
        "type": "subresource",
        "namespace": "dataforgeRecordBody",
        "indices": [record.index().to_string()],
        "field": "body",
    });
    let reason = format!("the Record {guid} cannot be read: {error}");
    for (slot, (ordinal, other)) in [(first, second), (second, first)].into_iter().enumerate() {
        let choice = placement(row, slot)?;
        assert_eq!(
            choice["unresolved"], reason,
            "retain the canonical error text"
        );
        let evidence = field_uses(uses, row, slot, "unresolved", None)?;
        let caller = dataforge_location(owner, &ordinal.to_string(), "$value");
        let foreign = dataforge_location(owner, &other.to_string(), "$value");
        let pointer = format!("/loadout/{slot}/unresolved");
        let attempts = row["fieldReadAttempts"]
            .get(pointer.as_str())
            .and_then(Value::as_array)
            .ok_or("addressed failed body attempts")?;
        let [attempt_ref] = attempts.as_slice() else {
            return Err("one original failed body attempt".into());
        };
        let attempt_ref = attempt_ref.as_str().ok_or("failed read reference")?;
        let failed_read = uses.get(attempt_ref).ok_or("original failed read use")?;
        verify_body_attempt(&evidence, failed_read, &attempted, &caller, &foreign);
    }
    Ok(())
}

fn verify_body_attempt(
    evidence: &[&Value],
    failed_read: &Value,
    attempted: &Value,
    caller: &Value,
    foreign: &Value,
) {
    assert!(
        evidence
            .iter()
            .any(|used| used["role"] == "payload" && used["location"] == *caller),
        "the emitted reason retains the original GUID from its own Reference"
    );
    assert_eq!(
        failed_read["role"], "attempted",
        "retain the failed read role"
    );
    assert_eq!(
        failed_read["location"], *attempted,
        "address the selected physical body"
    );
    assert!(
        evidence.iter().all(|used| used["location"] != *foreign),
        "references to the same invalid Record do not share the caller operand"
    );
    assert!(
        evidence
            .iter()
            .all(|used| used["location"] != *attempted && used["role"] != "attempted"),
        "the failed body is outside the field contributor set"
    );
}

fn reference_operands(root: &StructValue<'_>) -> Vec<(usize, Guid)> {
    let mut original = Vec::new();
    root.visit_owned_values(|visit| {
        if matches!(
            visit.steps(),
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("loadout"),
                Step::Field("entries"),
                Step::Element(_),
                Step::Field("entityClassReference"),
            ]
        ) && let OriginalValue::Reference(reference) = visit.value()
        {
            original.push((visit.ordinal(), reference.guid()));
        }
    });
    original
}
