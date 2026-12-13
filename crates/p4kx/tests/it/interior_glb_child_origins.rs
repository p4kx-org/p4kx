// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::fs;
use std::path::Path;

use p4kx_testkit::{
    ArchiveBuilder, SOC_IDENTITY, TestContainer, TestEntry, TestModel, TestObjectContainer,
    TestSoc, check_glb, test_key,
};
use serde_json::Value;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

const ROOT: &str = r"Data\ObjectContainers\test\witness.socpak";
const DESCRIPTOR: &str = "witness.xml";
const CHILD: &str = "nested.socpak";

#[test]
fn the_cli_glb_cites_the_nested_container_that_contributes_to_the_scene() -> Result {
    let directory = tempfile::tempdir()?;
    let description = TestObjectContainer::new("witness")
        .child("nested", [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0])
        .raw_child(&[("name", "nested"), ("pos", "invalid")])
        .xml();

    let clear = export(directory.path(), &description, false)?;
    let encrypted = export(directory.path(), &description, true)?;
    assert_eq!(
        clear, encrypted,
        "encryption metadata leaves the GLB bytes unchanged"
    );
    Ok(())
}

fn export(directory: &Path, description: &str, encrypted: bool) -> Result<Vec<u8>> {
    let archive = directory.join("Data.p4k");
    let file = directory.join("scene.glb");
    write_archive(&archive, description, encrypted)?;
    let output = p4kx_testkit::p4kx()?
        .args(["--json", "interior", "glb"])
        .arg(&archive)
        .args([ROOT, "--out"])
        .arg(&file)
        .args(["--key", &test_key().to_hex()])
        .output()?;
    assert!(
        output.status.success(),
        "the root-only CLI export succeeds: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let summary: Value = serde_json::from_slice(&output.stdout)?;
    let chain = summary
        .get("containers")
        .and_then(Value::as_array)
        .ok_or("report chain")?;
    assert_eq!(
        chain.as_slice(),
        &[Value::from(ROOT)],
        "the report still describes only the explicit chain"
    );
    let receipt = summary
        .get("originReceipt")
        .and_then(Value::as_str)
        .ok_or("report receipt")?;
    let rows = fs::read_to_string(receipt)?
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<Vec<Value>, _>>()?;
    let bytes = fs::read(&file)?;
    let payload = rows
        .iter()
        .find(|row| row.pointer("/address/type").and_then(Value::as_str) == Some("opaquePayload"))
        .ok_or("GLB payload origin")?;
    assert_origin(payload, encrypted, "GLB payload");
    check_fields(&bytes, &rows, description, encrypted)?;
    Ok(bytes)
}

fn write_archive(path: &Path, description: &str, encrypted: bool) -> Result {
    let root = TestContainer::new().entry(TestEntry::stored(DESCRIPTOR, description));
    let stream = TestSoc::new()
        .model("objects/test/cube.cgf")
        .object(0, SOC_IDENTITY);
    let nested = TestContainer::new()
        .entry(TestEntry::stored(
            "nested.xml",
            TestObjectContainer::new("nested")
                .stream("nested.soc")
                .xml(),
        ))
        .entry(TestEntry::stored("nested.soc", stream.bytes()));
    let mut entry = TestEntry::stored(CHILD, nested.build());
    if encrypted {
        entry = entry.encrypted();
    }
    let model = TestModel::cube();
    ArchiveBuilder::new()
        .entry(TestEntry::stored(ROOT, root.build()))
        .entry(entry)
        .entry(TestEntry::stored("unused.xml", "<ObjectContainer/>").encrypted())
        .entry(TestEntry::stored(
            r"Data\Objects\Test\cube.cgf",
            model.cgf(),
        ))
        .entry(TestEntry::stored(
            r"Data\Objects\Test\cube.cgfm",
            model.cgfm(),
        ))
        .write_to(path)?;
    Ok(())
}

fn check_fields(bytes: &[u8], rows: &[Value], description: &str, encrypted: bool) -> Result {
    let scene = check_glb(bytes)?;
    assert!(
        scene.document.meshes().next().is_some(),
        "the child SOC supplies actual geometry"
    );
    let root = scene
        .document
        .nodes()
        .find(|node| node.name() == Some("witness"))
        .ok_or("root wrapper")?;
    let children: Vec<_> = root
        .children()
        .enumerate()
        .filter(|(_, node)| node.name() == Some("nested"))
        .collect();
    let [(slot, child)] = children.as_slice() else {
        return Err("only the valid child declaration may emit a wrapper".into());
    };
    let membership = format!("/nodes/{}/children/{slot}", root.index());
    assert_eq!(
        child.transform().decomposed().0.map(f32::to_bits),
        [1.0_f32, 3.0, -2.0].map(f32::to_bits),
        "the accepted child supplies the emitted placement"
    );
    check_selected_child(rows, &membership, encrypted)?;
    check_declared_fields(rows, description, child.index(), &membership, encrypted)
}

fn check_selected_child(rows: &[Value], membership: &str, encrypted: bool) -> Result {
    let field = field_at(rows, membership, encrypted)?;
    let selected = original_use(rows, field, "selector", "path")?;
    let target = inventory(rows, "source", &selected["source"])?;
    assert_eq!(
        target.pointer("/path/value").and_then(Value::as_str),
        Some(CHILD),
        "the selected path use identifies the physically opened child"
    );
    assert_eq!(
        target["storedEncryption"],
        if encrypted {
            "encrypted"
        } else {
            "unencrypted"
        },
        "the marker is bound to the selected child's own declaration"
    );
    let mut consumed = false;
    for id in field["sourceUsesRefs"]
        .as_array()
        .ok_or("membership uses")?
    {
        let used = inventory(rows, "sourceUse", id)?;
        consumed |= used["source"] == selected["source"]
            && used["scope"] == "payload"
            && used["role"] == "conversion"
            && used.pointer("/location/type").and_then(Value::as_str) == Some("opaque");
    }
    assert!(consumed, "the admitted child also supplies a payload use");
    Ok(())
}

fn check_declared_fields(
    rows: &[Value],
    description: &str,
    child: usize,
    membership: &str,
    encrypted: bool,
) -> Result {
    for (address, role, label, word) in [
        (membership.to_owned(), "selector", "child", r#"pos="1,2,3""#),
        (
            format!("/nodes/{child}/name"),
            "conversion",
            "name",
            r#"name="nested""#,
        ),
        (
            format!("/nodes/{child}/translation"),
            "conversion",
            "pos",
            r#"pos="1,2,3""#,
        ),
        (
            format!("/nodes/{child}/rotation"),
            "conversion",
            "rot",
            r#"rot="0,0,0,1""#,
        ),
    ] {
        let field = field_at(rows, &address, encrypted)?;
        let used = original_use(rows, field, role, label)?;
        let source = inventory(rows, "source", &used["source"])?;
        assert_eq!(
            source.pointer("/path/value").and_then(Value::as_str),
            Some(DESCRIPTOR),
            "the original XML supplies {address}"
        );
        let offset = |index: usize| -> Result<usize> {
            Ok(used
                .pointer("/location/indices")
                .and_then(Value::as_array)
                .and_then(|offsets| offsets.get(index))
                .and_then(Value::as_str)
                .ok_or("original XML offset")?
                .parse()?)
        };
        let original = description
            .get(offset(0)?..offset(1)?)
            .ok_or("source range in the authored XML")?;
        assert!(
            original.contains(word),
            "the exact source range for {address} must contain {word}, got {original}"
        );
    }
    Ok(())
}

fn assert_origin(row: &Value, encrypted: bool, address: &str) {
    assert_eq!(
        row["containsEncryptedSource"],
        Value::from(encrypted.then_some(true)),
        "only the contributing encrypted child may mark {address}"
    );
    assert_eq!(
        row["sourceSetComplete"], false,
        "unobserved contributors leave {address} incomplete"
    );
}

fn field_at<'a>(rows: &'a [Value], address: &str, encrypted: bool) -> Result<&'a Value> {
    let row = rows
        .iter()
        .find(|row| row.pointer("/address/path").and_then(Value::as_str) == Some(address))
        .ok_or_else(|| format!("no receipt for emitted {address}"))?;
    assert_eq!(
        row.pointer("/address/type").and_then(Value::as_str),
        Some("glbJsonField"),
        "the source evidence addresses the actual GLB field {address}"
    );
    assert_origin(row, encrypted, address);
    Ok(row)
}

fn original_use<'a>(
    rows: &'a [Value],
    field: &Value,
    role: &str,
    label: &str,
) -> Result<&'a Value> {
    for id in field["sourceUsesRefs"]
        .as_array()
        .ok_or("field original uses")?
    {
        let used = inventory(rows, "sourceUse", id)?;
        if used["role"] == role
            && used.pointer("/location/field").and_then(Value::as_str) == Some(label)
        {
            return Ok(used);
        }
    }
    Err(format!("missing original use {role} {label}").into())
}

fn inventory<'a>(rows: &'a [Value], kind: &str, id: &Value) -> Result<&'a Value> {
    rows.iter()
        .filter_map(|row| row.get(kind))
        .find(|row| row.get("id") == Some(id))
        .ok_or_else(|| format!("no receipt inventory {kind} {id}").into())
}
