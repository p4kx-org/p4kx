// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;
use std::time::UNIX_EPOCH;

use p4kx_extraction::Archive;
use serde_json::{Value, json};

use crate::ship_base_fixture::{ALPHA_XML, write_threshold_archive};

use super::{TestResult, by_id, references};

#[path = "ship_base_measurement_provenance.rs"]
mod measurements;

#[path = "ship_base_threshold_operands.rs"]
mod operands;

#[test]
fn standalone_thresholds_preserve_values_and_bind_selected_original_operands() -> TestResult {
    let directory = tempfile::tempdir()?;
    for encrypted in [false, true] {
        let path = write_threshold_archive(directory.path(), ALPHA_XML, encrypted)?;
        let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
        let options = p4kx_export::ShipBaseOptions::new(UNIX_EPOCH);
        let built = p4kx_export::build_ship_base(&archive, &options)?;
        let mut bytes = Vec::new();
        built.write_json(&mut bytes)?;
        let output: Value = serde_json::from_slice(&bytes)?;
        let base = ship(&output, "ACME_Alpha")?;
        assert_selected_thresholds(base, &output["provenance"], encrypted)?;
        if !encrypted {
            let modified = ship(&output, "ACME_Beta")?;
            assert_missing_patch(modified, base, &output["provenance"])?;
        }
        bytes.clear();
        built.write_ndjson(&mut bytes)?;
        let lines = std::str::from_utf8(&bytes)?
            .lines()
            .map(serde_json::from_str)
            .collect::<Result<Vec<Value>, _>>()?;
        let line = lines
            .iter()
            .find(|row| row["className"] == "ACME_Alpha")
            .ok_or("standalone threshold NDJSON row")?;
        assert_selected_thresholds(line, &line["provenance"], encrypted)?;
    }
    Ok(())
}

const RATIO_CASES: &str = r#"<Vehicle name="ACME_Alpha"><Parts>
  <Part name="missing" mass="10" damageMax="100" detachRatio="0.25">
    <DamageBehaviors><DamageBehavior><Group name="Destroy"/></DamageBehavior></DamageBehaviors>
    <Parts><Part name="invalid" damageMax="100" detachRatio="0.25">
      <DamageBehaviors><DamageBehavior damageRatioMin="bad"><Group name="Destroy"/></DamageBehavior></DamageBehaviors>
    </Part></Parts>
  </Part>
  <Part name="prefix" damageMax="100" detachRatio="0.25">
    <DamageBehaviors><DamageBehavior damageRatioMin="0.4pct"><Group name="Destroy"/></DamageBehavior></DamageBehaviors>
  </Part>
  <Part name="zero" damageMax="100" detachRatio="0.25">
    <DamageBehaviors><DamageBehavior damageRatioMin="0"><Group name="Destroy"/></DamageBehavior></DamageBehaviors>
  </Part>
  <Part name="skip" skipPart="1"><Parts>
    <Part name="skippedDescendant" mass="70" damageMax="100" detachRatio="0.25"/>
  </Parts></Part>
  <Part name="noDestroy" damageMax="100" detachRatio="0.25"/>
</Parts></Vehicle>"#;

#[test]
fn destruction_defaults_retain_exact_selection_without_changing_the_output_order() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = write_threshold_archive(directory.path(), RATIO_CASES, false)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let options = p4kx_export::ShipBaseOptions::new(UNIX_EPOCH);
    let built = p4kx_export::build_ship_base(&archive, &options)?;
    let mut bytes = Vec::new();
    built.write_json(&mut bytes)?;
    let output: Value = serde_json::from_slice(&bytes)?;
    let row = ship(&output, "ACME_Alpha")?;
    assert_eq!(row["mass"]["parts"], 1, "skipped subtree adds no mass");
    assert_eq!(row["hull"]["parts"], 5, "skipped subtree adds no health");
    assert_eq!(
        row["hull"]["destruction"]
            .as_array()
            .ok_or("destruction")?
            .len(),
        3,
        "three positive Destroy ratios supply a destruction threshold"
    );
    assert_eq!(
        row["hull"]["detach"].as_array().ok_or("detach")?.len(),
        1,
        "only the part without a Destroy behavior supplies a detach threshold"
    );
    assert_eq!(
        row["hull"]["detach"][0]["part"], "noDestroy",
        "ordinary detach part"
    );
    assert_eq!(
        row["hull"]["detach"][0]["damage"], 25.0,
        "ordinary detach damage"
    );
    assert_destruction_ratio_origins(row, &output["provenance"])
}

fn assert_destruction_ratio_origins(row: &Value, inventory: &Value) -> TestResult {
    let document = roxmltree::Document::parse(RATIO_CASES)?;
    for (index, (part, damage, role)) in [
        ("missing", 100.0, "selector"),
        ("invalid", 100.0, "selector"),
        ("prefix", 40.0, "conversion"),
    ]
    .into_iter()
    .enumerate()
    {
        let address = format!("/hull/destruction/{index}");
        let threshold = row.pointer(&address).ok_or("destruction threshold")?;
        assert_eq!(
            threshold["part"], part,
            "XML order determines destruction threshold {index}"
        );
        assert_eq!(
            threshold["damage"], damage,
            "effective destruction damage for {part}"
        );
        let behavior = document
            .descendants()
            .find(|node| node.has_tag_name("Part") && node.attribute("name") == Some(part))
            .and_then(|part| {
                part.children()
                    .find(|node| node.has_tag_name("DamageBehaviors"))
            })
            .and_then(|group| {
                group
                    .children()
                    .find(|node| node.has_tag_name("DamageBehavior"))
            })
            .ok_or("selected Destroy behavior")?;
        let uses = resolve(
            &row["fieldOrigins"],
            &format!("{address}/damage"),
            inventory,
        )?;
        let (range, namespace, field) = behavior.attribute_node("damageRatioMin").map_or_else(
            || (behavior.range(), "textXmlElement", "$attributes"),
            |ratio| (ratio.range(), "textXmlAttribute", "damageRatioMin"),
        );
        assert!(
            has_site(&uses, range, namespace, field, role),
            "{part} uses the exact original ratio or its checked absence as {role}"
        );
        if role == "selector" {
            assert!(
                uses.iter().all(|usage| usage["role"] != "conversion"
                    || usage.pointer("/location/field").and_then(Value::as_str)
                        != Some("damageRatioMin")),
                "{part} default has no authored numeric operand"
            );
        }
    }
    Ok(())
}

#[test]
fn applied_elem_replaces_patch_damage_and_physics_mass_counts_no_parts() -> TestResult {
    let built = crate::ship_base_fixture::build(None)?;
    let mut bytes = Vec::new();
    built.write_json(&mut bytes)?;
    let output: Value = serde_json::from_slice(&bytes)?;
    let beta = ship(&output, "ACME_Beta")?;
    assert!(
        beta["implementation"]["patchFile"].is_string(),
        "the original patch applies"
    );
    assert_eq!(
        beta["hull"]["detach"][0]["damage"], 37.5,
        "Elem supplies the effective operand"
    );
    let uses = resolve(
        &beta["fieldOrigins"],
        "/hull/detach/0/damage",
        &output["provenance"],
    )?;
    assert_attribute(&uses, r#"value="150""#, "value", "conversion")?;
    assert!(uses.iter().all(|usage| usage["role"] != "conversion"
        || usage["location"]["field"] != "damageMax"), "the overridden part value supplies no operand");

    let ground = ship(&output, "ACME_Ground")?;
    assert_eq!(
        ground["mass"]["basis"], "physics",
        "Physics supplies the fallback mass"
    );
    assert_eq!(
        ground["mass"]["parts"], 0,
        "fallback mass has no vehicle part inputs"
    );
    assert_eq!(
        ground["fieldOrigins"]["/mass/parts"], ground["fieldOrigins"]["/mass/basis"],
        "fallback part count uses the same source selection as its basis"
    );
    let uses = resolve(
        &ground["fieldOrigins"],
        "/mass/parts",
        &output["provenance"],
    )?;
    assert!(
        uses.iter().any(|usage| usage["role"] == "selector"
            && usage["location"]["namespace"] == "dataforgeValue"),
        "the fallback part count retains the DCB selection"
    );
    assert!(
        uses.iter().all(|usage| usage["role"] != "conversion"),
        "the fallback part count has no numeric mass operand"
    );
    Ok(())
}

fn ship<'output>(output: &'output Value, class: &str) -> TestResult<&'output Value> {
    output["ships"]
        .as_array()
        .ok_or("standalone ships")?
        .iter()
        .find(|row| row["className"] == class)
        .ok_or_else(|| format!("standalone ship {class}").into())
}

fn assert_part_counts(row: &Value, inventory: &Value, encrypted: bool) -> TestResult {
    let source_uses = by_id(inventory, "uses")?;
    for (address, count) in [("/mass/parts", 3), ("/hull/parts", 2)] {
        assert_eq!(
            row.pointer(address).and_then(Value::as_u64),
            Some(count),
            "the original count remains at {address}"
        );
        let origin = row["fieldOrigins"]
            .get(address)
            .ok_or("part count origin")?;
        assert_eq!(
            origin.get("containsEncryptedSource"),
            Some(&Value::Bool(encrypted)),
            "the original selector supplies the encryption marker to {address}"
        );
        let mut selectors = 0;
        for reference in references(origin)? {
            let usage = source_uses.get(reference).ok_or("part count source use")?;
            let role = usage.get("role").and_then(Value::as_str);
            selectors += usize::from(role == Some("selector"));
            assert_ne!(role, Some("conversion"), "{address} counts membership");
        }
        assert!(selectors > 0, "{address} records its membership decisions");
    }
    Ok(())
}

fn assert_selected_thresholds(row: &Value, inventory: &Value, encrypted: bool) -> TestResult {
    assert_part_counts(row, inventory, encrypted)?;
    let fields = row.get("fieldOrigins").ok_or("field origins")?;
    for (kind, part, health, damage, ratio) in [
        ("destruction", "hull", 500.0, 250.0, "damageRatioMin"),
        ("detach", "wing", 100.0, 25.0, "detachRatio"),
    ] {
        let address = format!("/hull/{kind}/0");
        assert_eq!(
            row.pointer(&address),
            Some(&json!({"part":part,"health":health,"damage":damage,"origin":"vehicleXml"})),
            "standalone {kind} values remain unchanged"
        );
        for field in ["part", "health", "damage", "origin"] {
            let path = format!("{address}/{field}");
            let proof = fields.get(&path).ok_or("individual threshold origin")?;
            assert_eq!(
                proof.get("containsEncryptedSource"),
                Some(&json!(encrypted)),
                "threshold field {path} follows its own original proof"
            );
        }
        operands::assert_fields(fields, inventory, &address, ratio)?;
    }
    let destruction = resolve(fields, "/hull/destruction/0/damage", inventory)?;
    assert_attribute(&destruction, r#"name="Unrelated""#, "name", "selector")?;
    assert_attribute(
        &destruction,
        r#"damageRatioMin="0.5""#,
        "damageRatioMin",
        "conversion",
    )?;
    assert_attribute(
        &destruction,
        r#"damageMax="500""#,
        "damageMax",
        "conversion",
    )?;
    assert!(
        !has_attribute(
            &destruction,
            r#"damageRatioMin="0.9""#,
            "damageRatioMin",
            "conversion"
        )?,
        "a later unselected Destroy behavior does not determine the threshold"
    );
    let detach = resolve(fields, "/hull/detach/0/damage", inventory)?;
    assert_attribute(
        &detach,
        r#"detachRatio="0.25""#,
        "detachRatio",
        "conversion",
    )
}

fn assert_missing_patch(row: &Value, other: &Value, inventory: &Value) -> TestResult {
    let address = "/hull/detach/0/damage";
    assert_eq!(
        row.pointer(address),
        Some(&json!(37.5)),
        "authored Elem still applies when its configured patch cannot be read"
    );
    let fields = &row["fieldOrigins"];
    assert_eq!(
        fields
            .get(address)
            .and_then(|origin| origin.get("containsEncryptedSource")),
        Some(&Value::Null),
        "a missing configured patch leaves the clear contributors incomplete"
    );
    let usages = resolve(fields, address, inventory)?;
    assert_attribute(&usages, r#"value="150""#, "value", "conversion")?;
    let owner = row["recordIndex"]
        .as_u64()
        .ok_or("selected physical Record")?
        .to_string();
    let sibling = other["recordIndex"]
        .as_u64()
        .ok_or("other physical Record")?
        .to_string();
    assert!(
        usages.iter().any(|usage| owned_selector(usage, &owner)),
        "the interpreted threshold selects its own physical Record"
    );
    assert!(
        usages.iter().all(|usage| !owned_selector(usage, &sibling)),
        "a sibling sharing the vehicle payload cannot supply the Record selector"
    );
    Ok(())
}

fn owned_selector(usage: &Value, owner: &str) -> bool {
    usage["role"] == "selector"
        && usage.pointer("/location/namespace").and_then(Value::as_str) == Some("dataforgeValue")
        && usage.pointer("/location/indices/0").and_then(Value::as_str) == Some(owner)
}

fn resolve<'inventory>(
    fields: &Value,
    path: &str,
    inventory: &'inventory Value,
) -> TestResult<Vec<&'inventory Value>> {
    let uses = by_id(inventory, "uses")?;
    references(fields.get(path).ok_or("threshold field origin")?)?
        .into_iter()
        .map(|id| {
            uses.get(id)
                .copied()
                .ok_or_else(|| "threshold contributor".into())
        })
        .collect()
}

fn assert_attribute(usages: &[&Value], authored: &str, field: &str, role: &str) -> TestResult {
    assert!(
        has_attribute(usages, authored, field, role)?,
        "original threshold attribute {authored} participates as {role}"
    );
    Ok(())
}

fn has_attribute(usages: &[&Value], authored: &str, field: &str, role: &str) -> TestResult<bool> {
    let start = ALPHA_XML
        .find(authored)
        .ok_or("authored threshold attribute")?;
    let range = start..start + authored.len();
    Ok(has_site(usages, range, "textXmlAttribute", field, role))
}

fn has_site(
    usages: &[&Value],
    range: Range<usize>,
    namespace: &str,
    field: &str,
    role: &str,
) -> bool {
    let coordinates = json!([range.start.to_string(), range.end.to_string()]);
    usages.iter().any(|usage| {
        usage["role"] == role
            && usage.pointer("/location/namespace").and_then(Value::as_str) == Some(namespace)
            && usage.pointer("/location/field").and_then(Value::as_str) == Some(field)
            && usage.pointer("/location/indices") == Some(&coordinates)
    })
}
