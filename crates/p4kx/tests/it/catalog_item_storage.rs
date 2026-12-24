// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::equipment::{
    ItemDefinitionSelection, ItemStorageRow, StoragePathEnd, visit_item_storage,
};
use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};
use serde_json::{Value, json};

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

const LEFT: u128 = 1;
const RIGHT: u128 = 2;
const LEAF: u128 = 3;
const ITEM: u128 = 4;

fn references(ids: &[u128]) -> TestValue {
    TestValue::Array(ids.iter().copied().map(TestValue::Reference).collect())
}

fn database() -> Vec<u8> {
    let tag = |id, name: &str, children: &[u128]| {
        TestRecord::new(id, "Tag", format!("Tag.{name}"), format!("tags/{name}.xml"))
            .value("tagName", TestValue::text(name))
            .value("children", references(children))
    };
    let component = TestType::StrongPointer("DataForgeComponentParams".to_owned());
    let reference = TestType::ReferenceTo("Tag".to_owned());
    let physics = TestInstance::new("SEntityPhysicsControllerParams").value(
        "PhysType",
        TestValue::Struct(TestInstance::new("FixtureBody").value("Mass", TestValue::Single(3.5))),
    );
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new("Tag")
                .field("tagName", TestType::String)
                .array("children", reference.clone()),
        )
        .structure(TestStruct::new("TagDatabase").array("tags", reference.clone()))
        .structure(
            TestStruct::new("EntityClassDefinition")
                .array("tags", reference)
                .array("Components", component),
        )
        .structure(TestStruct::new("DataForgeComponentParams"))
        .structure(TestStruct::new("FixtureBody").field("Mass", TestType::Single))
        .structure(
            TestStruct::new("SEntityPhysicsControllerParams")
                .parent("DataForgeComponentParams")
                .field("PhysType", TestType::Class("FixtureBody".to_owned())),
        )
        .record(tag(LEFT, "Left", &[LEAF, LEAF]))
        .record(tag(RIGHT, "Right", &[LEAF]))
        .record(tag(LEAF, "Leaf", &[LEFT]))
        .record(
            TestRecord::new(5, "TagDatabase", "TagDatabase.Roots", "tags/roots.xml")
                .value("tags", references(&[LEFT, RIGHT])),
        )
        .record(
            TestRecord::new(
                ITEM,
                "EntityClassDefinition",
                "EntityClassDefinition.Item",
                "libs/foundry/records/entities/scitem/fixture/item.xml",
            )
            .value("tags", references(&[LEAF]))
            .value(
                "Components",
                TestValue::Array(vec![TestValue::Struct(physics)]),
            ),
        )
        .build()
}

fn assert_paths(row: &ItemStorageRow<'_, '_, '_, '_>) -> Result {
    let mut paths = Vec::new();
    row.visit_tag_paths::<Box<dyn Error>>(None, |end, nodes| {
        let names = nodes
            .iter()
            .rev()
            .map(|node| node.name.value().copied().unwrap_or("?"))
            .collect::<Vec<_>>()
            .join(".");
        paths.push((end, names));
        Ok(())
    })?;
    let expected = [
        (StoragePathEnd::ListedRoot, "Left.Leaf"),
        (StoragePathEnd::Cycle, "Leaf.Left.Leaf"),
        (StoragePathEnd::ListedRoot, "Left.Leaf"),
        (StoragePathEnd::Cycle, "Leaf.Left.Leaf"),
        (StoragePathEnd::ListedRoot, "Right.Leaf"),
    ];
    assert_eq!(
        paths,
        expected.map(|(end, name)| (end, name.to_owned())),
        "root membership, cycles and repeated branches"
    );
    Ok(())
}

#[test]
fn item_storage_matches_sdk_and_keeps_every_tag_parent() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let mut rows = Vec::new();
    let summary = visit_item_storage::<Box<dyn Error>>(
        &archive,
        ItemDefinitionSelection::Records(CatalogRecordSelection::All),
        None,
        |row| {
            assert_paths(row)?;
            rows.push(serde_json::to_value(row)?);
            Ok(())
        },
    )?;
    let [row] = rows.as_slice() else {
        return Err("expected one item".into());
    };
    let hierarchy = row
        .get("hierarchy")
        .and_then(Value::as_array)
        .ok_or("hierarchy")?;
    assert_eq!(
        hierarchy.len(),
        3,
        "all reachable nodes once despite a cycle"
    );
    let leaf = hierarchy
        .iter()
        .find(|tag| tag.get("direct") == Some(&json!(true)))
        .ok_or("direct tag")?;
    assert_eq!(
        leaf.get("parents").and_then(Value::as_array).map(Vec::len),
        Some(3),
        "two branches and repeated slots"
    );
    assert_eq!(
        row.pointer("/item/components/value/0/physics/value/mass/value/finite"),
        Some(&json!(3.5)),
        "physical mass"
    );
    assert_selection(&path, row)?;
    assert_output(&path, &json!({"rows":rows,"summary":summary}))
}

fn assert_selection(path: &std::path::Path, expected: &Value) -> Result {
    let selected = p4kx_testkit::p4kx()?
        .args([
            "catalog",
            "item-storage",
            "--guid",
            "00000000-0000-0000-0000-000000000004",
        ])
        .arg(path)
        .output()?;
    assert!(selected.status.success(), "{selected:?}");
    let value: Value = serde_json::from_slice(&selected.stdout)?;
    assert_eq!(
        value.pointer("/rows/0"),
        Some(expected),
        "selection keeps dependencies"
    );
    let empty = p4kx_testkit::p4kx()?
        .args(["catalog", "item-storage", "--record-index", "0"])
        .arg(path)
        .output()?;
    assert!(empty.status.success(), "{empty:?}");
    let value: Value = serde_json::from_slice(&empty.stdout)?;
    assert_eq!(
        value.get("rows"),
        Some(&json!([])),
        "a Tag is outside item selection"
    );
    Ok(())
}

fn assert_output(path: &std::path::Path, expected: &Value) -> Result {
    for compact in [true, false] {
        let mut command = p4kx_testkit::p4kx()?;
        command.args(["catalog", "item-storage"]).arg(path);
        if compact {
            command.arg("--json");
        }
        let output = command.output()?;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            &serde_json::from_slice::<Value>(&output.stdout)?,
            expected,
            "same response as the SDK"
        );
        if compact {
            assert_eq!(
                std::str::from_utf8(&output.stdout)?.lines().count(),
                1,
                "compact output"
            );
        }
    }
    Ok(())
}

#[test]
fn storage_values_keep_mass_and_tag_ancestry_for_a_selected_item() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()))
        .write_to(&path)?;
    let run = |index: &str| -> Result<Value> {
        let output = p4kx_testkit::p4kx()?
            .args(["catalog", "item-storage"])
            .arg(&path)
            .args([
                "--record-index",
                index,
                "--provenance",
                "values-only",
                "--json",
            ])
            .output()?;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(std::str::from_utf8(&output.stdout)?.lines().count(), 1);
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    let values = run("4")?;
    let row = &values["rows"][0];
    assert_eq!(row["evidence"], "unassessed");
    assert_eq!(row["hierarchy"].as_array().ok_or("Tag hierarchy")?.len(), 3);
    let mass = row
        .pointer("/item/components/value/0/physics/value/mass")
        .ok_or("mass")?;
    assert_eq!(mass["value"]["finite"], 3.5);
    assert_eq!(mass["evidence"], "unassessed");
    assert!(mass.get("containsEncryptedSource").is_none());
    let summary = &values["summary"];
    assert_eq!(summary["version"], 2);
    assert_eq!(summary["evidence"], "unassessed");
    assert_eq!(summary["items"]["rowCount"], 1);
    assert_eq!(summary["items"]["selection"]["unreadableBodies"], json!([]));
    assert!(summary["items"].get("coverage").is_none());
    assert!(summary["tags"].get("incompleteFields").is_none());
    let other = run("0")?;
    assert_eq!(other["rows"], json!([]), "a Tag is outside item selection");
    assert_eq!(other["summary"]["evidence"], "unassessed");
    Ok(())
}

#[test]
fn item_storage_rejects_full_provenance_before_opening() -> Result {
    let output = p4kx_testkit::p4kx()?
        .args([
            "catalog",
            "item-storage",
            "absent.p4k",
            "--provenance",
            "full",
        ])
        .output()?;
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty(), "no partial JSON");
    Ok(())
}
