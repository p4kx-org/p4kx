// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::time::UNIX_EPOCH;

use p4kx_extraction::Archive;
use serde_json::{Value, json};

use crate::ship_base_fixture::write_measurement_archive;

use super::{TestResult, by_id, has_site, owned_selector, resolve, ship};

const BASE: XmlDocument = XmlDocument {
    suffix: "/Implementations/Xml/ACME_Alpha.xml",
    text: r#"<Vehicle name="ACME_Alpha"><Parts>
  <Part name="baseHull" id="baseHull" class="Animated" mass="10" damageMax="100" detachRatio="&#x202C;0"/>
  <Part name="patched" id="patchTarget" class="Animated" mass="999" damageMax="999"/>
  <Part name="elem" id="elemTarget" class="Animated" mass="888" damageMax="888"/>
  <Part name="broken" id="brokenTarget" class="Animated" mass="0" damageMax="0"/>
</Parts><Modifications><Modification name="Heavy" patchFile="Modifications/ACME_Alpha_Heavy">
  <Elems>
    <Elem idRef="elemTarget" name="mass" value="6,5x"/>
    <Elem idRef="elemTarget" name="damageMax" value="60,5x"/>
  </Elems>
</Modification></Modifications></Vehicle>"#,
};

const PATCH: XmlDocument = XmlDocument {
    suffix: "/Implementations/Xml/Modifications/ACME_Alpha_Heavy.xml",
    text: r#"<Modifications>
  <Part name="patched" id="patchTarget" class="Animated" mass="20" damageMax="200"/>
  <Part name="broken" id="brokenTarget" class="Animated"
      mass="brokenMass" damageMax="brokenDamage" detachRatio="brokenRatio"/>
</Modifications>"#,
};

struct XmlDocument {
    suffix: &'static str,
    text: &'static str,
}

#[test]
fn standalone_vehicle_source_shares_bind_their_effective_occurrences() -> TestResult {
    check_views("ACME_Beta", |row, inventory| {
        assert_eq!(row["mass"]["kg"], json!(36.0), "effective mass");
        assert_eq!(row["hull"]["health"], json!(360.0), "effective hull health");
        check_shares(
            row,
            inventory,
            "/mass/sources",
            "mass",
            [r#"mass="10""#, r#"mass="20""#, r#"value="6,5x""#],
        )?;
        check_shares(
            row,
            inventory,
            "/hull/sources",
            "damageMax",
            [
                r#"damageMax="100""#,
                r#"damageMax="200""#,
                r#"value="60,5x""#,
            ],
        )
    })
}

#[test]
fn standalone_vehicle_numeric_diagnostics_bind_their_original_text() -> TestResult {
    check_views("ACME_Beta", |row, inventory| {
        check_unreadable(row, inventory, "/mass/unreadable/0", "mass", "brokenMass")?;
        check_unreadable(
            row,
            inventory,
            "/hull/unreadable/0",
            "detachRatio",
            "brokenRatio",
        )?;
        check_unreadable(
            row,
            inventory,
            "/hull/unreadable/1",
            "damageMax",
            "brokenDamage",
        )?;
        check_partial(row, inventory, "/mass/partial/0", "mass", "6,5x", 6.0)?;
        check_partial(
            row,
            inventory,
            "/hull/partial/0",
            "damageMax",
            "60,5x",
            60.0,
        )?;
        check_cleaned(row, inventory)
    })
}

#[test]
fn standalone_physics_mass_uses_its_own_record_source_share() -> TestResult {
    check_views("ACME_Ground", |row, inventory| {
        let address = "/mass/sources/0";
        let share = row.pointer(address).ok_or("physics source share")?;
        assert_eq!(share["kind"], "record", "physical mass is a Record value");
        assert_eq!(share["values"], 1, "one Physics mass supplies the value");
        assert_eq!(share["file"], row["recordPath"], "the same physical owner");
        check_source_members(row, inventory, address)?;
        let uses = resolve(&row["fieldOrigins"], "/mass/sources/0/values", inventory)?;
        let owner = row["recordIndex"]
            .as_u64()
            .ok_or("physical Physics Record")?
            .to_string();
        assert!(
            uses.iter().any(|usage| owned_selector(usage, &owner)
                || (usage["role"] == "conversion"
                    && usage["location"]["namespace"] == "dataforgeValue"
                    && usage.pointer("/location/indices/0").and_then(Value::as_str)
                        == Some(owner.as_str()))),
            "the one fallback value belongs to the actual Physics Record"
        );
        Ok(())
    })
}

fn check_views(class: &str, check: impl Fn(&Value, &Value) -> TestResult) -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = write_measurement_archive(directory.path(), BASE.text, PATCH.text)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let options = p4kx_export::ShipBaseOptions::new(UNIX_EPOCH);
    let built = p4kx_export::build_ship_base(&archive, &options)?;
    let mut bytes = Vec::new();
    built.write_json(&mut bytes)?;
    let document: Value = serde_json::from_slice(&bytes)?;
    let inventory = document.get("provenance").ok_or("JSON evidence closure")?;
    check(ship(&document, class)?, inventory)?;
    bytes.clear();
    built.write_ndjson(&mut bytes)?;
    for line in std::str::from_utf8(&bytes)?.lines() {
        let row: Value = serde_json::from_str(line)?;
        if row.get("className").and_then(Value::as_str) == Some(class) {
            let local = row.get("provenance").ok_or("local NDJSON inventory")?;
            super::super::verify_line(&row, local, inventory)?;
            return check(&row, local);
        }
    }
    Err(format!("missing NDJSON row for {class}").into())
}

fn check_shares(
    row: &Value,
    inventory: &Value,
    path: &str,
    attribute: &str,
    text: [&str; 3],
) -> TestResult {
    let entries = row
        .pointer(path)
        .and_then(Value::as_array)
        .ok_or("source shares")?;
    assert_eq!(
        entries.len(),
        3,
        "base, patch and modification all contribute"
    );
    let [base, patch_text, modified] = text;
    let operands = [
        (&BASE, "vehicleXml", attribute, base),
        (&PATCH, "patchXml", attribute, patch_text),
        (&BASE, "modification", "value", modified),
    ];
    let sources = by_id(inventory, "sources")?;
    for (index, (_, kind, _, _)) in operands.into_iter().enumerate() {
        let address = format!("{path}/{index}");
        let share = row.pointer(&address).ok_or("emitted source share")?;
        assert_eq!(share["kind"], kind, "effective source group at {address}");
        assert_eq!(share["values"], 1, "only one original summand at {address}");
        check_source_members(row, inventory, &address)?;
        let uses = resolve(
            &row["fieldOrigins"],
            &format!("{address}/values"),
            inventory,
        )?;
        for (supplier, (document, _, field, authored)) in operands.into_iter().enumerate() {
            assert_eq!(
                has_xml(
                    &uses,
                    &sources,
                    document,
                    authored,
                    field,
                    &["selector", "conversion"],
                )?,
                supplier == index,
                "{address} uses only its own original summand {authored}"
            );
        }
    }
    Ok(())
}

fn check_source_members(row: &Value, inventory: &Value, address: &str) -> TestResult {
    for name in ["kind", "file", "field", "values"] {
        let member = format!("{address}/{name}");
        let uses = resolve(&row["fieldOrigins"], &member, inventory)?;
        assert!(
            !uses.is_empty(),
            "the original input is resolvable at {member}"
        );
    }
    Ok(())
}

fn check_unreadable(
    row: &Value,
    inventory: &Value,
    address: &str,
    attribute: &str,
    raw: &str,
) -> TestResult {
    let entry = row.pointer(address).ok_or("unreadable number")?;
    assert_eq!(
        entry,
        &json!({"part":"broken","attribute":attribute,"raw":raw}),
        "raw malformed text remains visible at {address}"
    );
    let raw_path = format!("{address}/raw");
    let fields = row.get("fieldOrigins").ok_or("field origins")?;
    let encrypted = fields
        .get(&raw_path)
        .and_then(|origin| origin.get("containsEncryptedSource"))
        .and_then(Value::as_bool);
    assert_eq!(
        encrypted,
        Some(true),
        "an encrypted, successfully read diagnostic is marked at {raw_path}"
    );
    let read_attempt = row
        .get("fieldReadAttempts")
        .and_then(|attempts| attempts.get(&raw_path));
    assert!(
        read_attempt.is_none(),
        "numeric parsing does not imply a failed file read at {raw_path}"
    );
    for name in ["part", "attribute"] {
        let member = format!("{address}/{name}");
        assert!(
            !resolve(fields, &member, inventory)?.is_empty(),
            "the diagnostic member has an original contributor at {member}"
        );
    }
    check_xml(
        row,
        inventory,
        &raw_path,
        &PATCH,
        &format!(r#"{attribute}="{raw}""#),
        attribute,
        &["payload"],
    )
}

fn check_partial(
    row: &Value,
    inventory: &Value,
    address: &str,
    attribute: &str,
    raw: &str,
    read: f64,
) -> TestResult {
    assert_eq!(
        row.pointer(address),
        Some(&json!({"part":"elem","attribute":attribute,"raw":raw,"read":read})),
        "only the accepted numeric prefix is emitted at {address}"
    );
    let assignment = format!(r#"value="{raw}""#);
    for (name, role) in [("raw", "payload"), ("read", "conversion")] {
        check_xml(
            row,
            inventory,
            &format!("{address}/{name}"),
            &BASE,
            &assignment,
            "value",
            &[role],
        )?;
    }
    Ok(())
}

fn check_cleaned(row: &Value, inventory: &Value) -> TestResult {
    assert_eq!(
        row.pointer("/hull/cleaned").and_then(Value::as_u64),
        Some(1),
        "the zero detach ratio is cleaned"
    );
    assert_eq!(
        row.pointer("/hull/detach"),
        Some(&json!([])),
        "a zero ratio does not detach"
    );
    check_xml(
        row,
        inventory,
        "/hull/cleaned",
        &BASE,
        r#"detachRatio="&#x202C;0""#,
        "detachRatio",
        &["conversion"],
    )
}

fn check_xml(
    row: &Value,
    inventory: &Value,
    address: &str,
    document: &XmlDocument,
    authored: &str,
    field: &str,
    roles: &[&str],
) -> TestResult {
    let sources = by_id(inventory, "sources")?;
    let uses = resolve(&row["fieldOrigins"], address, inventory)?;
    assert!(
        has_xml(&uses, &sources, document, authored, field, roles)?,
        "the exact original {authored} in {} contributes at {address}",
        document.suffix
    );
    Ok(())
}

fn has_xml(
    uses: &[&Value],
    sources: &BTreeMap<&str, &Value>,
    document: &XmlDocument,
    authored: &str,
    field: &str,
    roles: &[&str],
) -> TestResult<bool> {
    let local: Vec<_> = uses
        .iter()
        .copied()
        .filter(|usage| {
            usage["source"]
                .as_str()
                .and_then(|id| sources.get(id))
                .and_then(|source| source.pointer("/path/value"))
                .and_then(Value::as_str)
                .is_some_and(|path| path.replace('\\', "/").ends_with(document.suffix))
        })
        .collect();
    let start = document
        .text
        .find(authored)
        .ok_or("authored XML attribute")?;
    let end = start + authored.len();
    Ok(roles
        .iter()
        .any(|role| has_site(&local, start..end, "textXmlAttribute", field, role)))
}
