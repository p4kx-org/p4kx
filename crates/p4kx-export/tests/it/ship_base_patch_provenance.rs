// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{Archive, DataForgeEntry, RecordTree, Step, Value as OriginalValue};
use serde_json::{Value, json};

use crate::ship_base_fixture::{ALPHA_XML, write_archive};

use super::{TestResult, by_id, references};

const ADDRESS: &str = "/implementation/patchFile";
const PATCH: &str = "Modifications/ACME_Alpha_Heavy.xml";
const ATTRIBUTE: &str = r#"patchFile="Modifications/ACME_Alpha_Heavy""#;

#[test]
fn applied_explicit_patch_carries_its_original_path_and_current_record() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive =
        Archive::open_with_key(write_archive(dir.path())?, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let options = p4kx_export::ShipBaseOptions::new(std::time::UNIX_EPOCH);
    let built = p4kx_export::build_ship_base_from(&archive, &entry, &options)?;
    let mut bytes = Vec::new();
    built.write_json(&mut bytes)?;
    let report: Value = serde_json::from_slice(&bytes)?;
    let applied = ship(&report, "ACME_Beta")?;
    let unmodified = ship(&report, "ACME_Alpha")?;
    assert!(
        applied
            .pointer(ADDRESS)
            .and_then(Value::as_str)
            .is_some_and(|path| path.ends_with(PATCH)),
        "the legacy path still names the successfully applied patch"
    );
    assert!(
        unmodified["fieldOrigins"].get(ADDRESS).is_none(),
        "a ship without an applied patch cannot borrow its sibling's evidence"
    );
    let origin = applied["fieldOrigins"]
        .get(ADDRESS)
        .ok_or("explicit patch origin")?;
    assert_eq!(
        origin.get("sourceSetComplete"),
        Some(&Value::Bool(false)),
        "base-candidate and competing Modification inputs stay unproved"
    );
    assert_eq!(
        origin.get("containsEncryptedSource"),
        Some(&Value::Bool(true)),
        "the actual selected Record modification is encrypted"
    );
    let whole = report
        .get("provenance")
        .ok_or("physical source inventory")?;
    let uses = by_id(whole, "uses")?;
    let selected = references(origin)?
        .into_iter()
        .map(|id| uses.get(id).copied().ok_or("patch contributor"))
        .collect::<Result<Vec<_>, _>>()?;
    let owner = u32::try_from(applied["recordIndex"].as_u64().ok_or("original index")?)?;
    let tree = forge.record(owner).ok_or("original owner")?.tree()?;
    verify_record(&selected, owner, &tree)?;
    verify_xml(&selected, &by_id(whole, "sources")?)
}

fn ship<'rows>(document: &'rows Value, class: &str) -> TestResult<&'rows Value> {
    let rows = document["ships"].as_array().ok_or("standalone ships")?;
    rows.iter()
        .find(|row| row["className"].as_str() == Some(class))
        .ok_or_else(|| "selected standalone fixture ship".into())
}

fn verify_record(selected: &[&Value], owner: u32, tree: &RecordTree<'_>) -> TestResult {
    let mut authored = None;
    tree.root().visit_owned_values(|visit| {
        if matches!(
            visit.steps(),
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("modification")
            ]
        ) && matches!(visit.value(), OriginalValue::String("Heavy"))
        {
            authored = Some(visit.ordinal().to_string());
        }
    });
    let ordinal = authored.ok_or("authored modification operand")?;
    let coordinates = json!([owner.to_string(), ordinal]);
    assert!(
        selected.iter().any(|usage| {
            usage["role"] == "selector"
                && usage.pointer("/location/namespace").and_then(Value::as_str)
                    == Some("dataforgeValue")
                && usage.pointer("/location/indices") == Some(&coordinates)
        }),
        "the selected modification comes from its own physical Record field"
    );
    Ok(())
}

fn verify_xml(selected: &[&Value], sources: &BTreeMap<&str, &Value>) -> TestResult {
    let start = ALPHA_XML
        .find(ATTRIBUTE)
        .ok_or("test-authored patch attribute")?;
    let coordinates = json!([start.to_string(), (start + ATTRIBUTE.len()).to_string()]);
    for role in ["payload", "conversion"] {
        assert!(
            selected.iter().any(|usage| {
                usage["role"] == role
                    && usage.pointer("/location/namespace").and_then(Value::as_str)
                        == Some("textXmlAttribute")
                    && usage.pointer("/location/field").and_then(Value::as_str) == Some("patchFile")
                    && usage.pointer("/location/indices") == Some(&coordinates)
                    && source_has_suffix(usage, sources, "/ACME_Alpha.xml")
            }),
            "the original patch attribute is retained as {role} at its physical range"
        );
    }
    assert!(
        selected.iter().any(|usage| {
            usage["role"] == "selector"
                && usage.pointer("/location/namespace").and_then(Value::as_str)
                    == Some("loadoutFileRead")
                && usage.pointer("/location/field").and_then(Value::as_str) == Some("content")
                && source_has_suffix(usage, sources, PATCH)
        }),
        "the actual successful patch content contributes to the applied-path selection"
    );
    Ok(())
}

fn source_has_suffix(usage: &Value, sources: &BTreeMap<&str, &Value>, suffix: &str) -> bool {
    usage["source"]
        .as_str()
        .and_then(|id| sources.get(id))
        .and_then(|source| source.pointer("/path/value"))
        .and_then(Value::as_str)
        .is_some_and(|path| path.replace('\\', "/").ends_with(suffix))
}
