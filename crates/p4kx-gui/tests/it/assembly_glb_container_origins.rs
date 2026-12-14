// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use p4kx_gui::{Language, PreviewTab, Unavailable, ViewerSupport, WorkTab};
use p4kx_testkit::{
    SOC_IDENTITY, TestContainer, TestEntry, TestModel, TestObjectContainer, TestSoc, check_glb,
};
use serde_json::Value;

use super::{TestResult, field_at, inventory_row};
use crate::interior_export::{export, select_socpak, summary};
use crate::interior_socpak_export::read_glb_origin;
use crate::viewing::{self, Site};

const ROOT: &str = r"Data\ObjectContainers\test\witness.socpak";
const DESCRIPTOR: &str = "witness.xml";

#[test]
fn the_interior_glb_keeps_each_selected_container_declaration_and_ancestor() -> TestResult {
    let clear = scene_bytes(Encryption::Clear)?;
    for mode in [Encryption::DescriptorAncestor, Encryption::OpenedTarget] {
        assert_eq!(
            scene_bytes(mode)?,
            clear,
            "encryption of a contributing input leaves the GLB bytes unchanged",
        );
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encryption {
    Clear,
    DescriptorAncestor,
    OpenedTarget,
}

fn scene_bytes(mode: Encryption) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let descriptor = TestObjectContainer::new("authored_name_is_unused")
        .child("nested", [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0])
        .raw_child(&[("name", "nested"), ("pos", "invalid")])
        .child("nested", [4.0, 5.0, 6.0], [1.0, 0.0, 0.0, 0.0])
        .stream("witness.soc")
        .xml();
    let entries = scene_entries(&descriptor, mode);
    let (folder, mut harness) = viewing::opened_at(
        Language::BritishEnglish,
        ViewerSupport::Unavailable(Unavailable::NoDevice),
        Site {
            entries,
            installation: false,
            key: true,
        },
        |builder| builder,
    )?;
    harness.state_mut().set_work_tab(WorkTab::Archive);
    harness.state_mut().set_preview_tab(PreviewTab::Hex);
    select_socpak(&mut harness, ROOT)?;
    harness.state_mut().begin_interior_export();
    let file = folder.path().join("interior-container-origins.glb");
    export(&mut harness, &file)?;
    let bytes = fs::read(file)?;
    let summary = summary(&harness)?;
    let rows = read_glb_origin(&summary, &bytes)?;
    assert_eq!(
        summary.glb_contains_encrypted_source(),
        (mode != Encryption::Clear).then_some(true),
        "the opened archive and descriptor lineage supply the summary marker",
    );
    let evidence = DeclarationEvidence {
        text: &descriptor,
        rows: &rows,
        mode,
    };
    check_scene(&bytes, &evidence)?;
    Ok(bytes)
}

fn scene_entries(descriptor: &str, mode: Encryption) -> Vec<TestEntry> {
    let nested = TestContainer::new().entry(TestEntry::stored(
        "nested.xml",
        TestObjectContainer::new("nested").xml(),
    ));
    let stream = TestSoc::new()
        .model("objects/test/cube.cgf")
        .object(0, SOC_IDENTITY);
    let container = TestContainer::new()
        .entry(TestEntry::stored(DESCRIPTOR, descriptor))
        .entry(TestEntry::stored(
            r"witness\witness.xml",
            "<ObjectContainer/>",
        ))
        .entry(TestEntry::stored("witness.soc", stream.bytes()));
    let container = if mode == Encryption::OpenedTarget {
        container
    } else {
        container.container("nested.socpak", &nested)
    };
    let root = TestEntry::stored(ROOT, container.build());
    let root = if mode == Encryption::DescriptorAncestor {
        root.encrypted()
    } else {
        root
    };
    let cube = TestModel::cube();
    let mut entries = vec![
        root,
        TestEntry::stored(r"Data\Objects\Test\cube.cgf", cube.cgf()),
        TestEntry::stored(r"Data\Objects\Test\cube.cgfm", cube.cgfm()),
        TestEntry::stored("unused.xml", "<ObjectContainer/>").encrypted(),
    ];
    if mode == Encryption::OpenedTarget {
        entries.push(TestEntry::stored("nested.socpak", nested.build()).encrypted());
    }
    entries
}

fn check_scene(bytes: &[u8], evidence: &DeclarationEvidence<'_>) -> TestResult {
    let scene = check_glb(bytes)?;
    let root = scene
        .document
        .nodes()
        .find(|node| node.name() == Some("witness"))
        .ok_or("emitted wrapper named from the actually opened Entry")?;
    let children: Vec<_> = root
        .children()
        .enumerate()
        .filter(|(_, node)| node.name() == Some("nested"))
        .collect();
    let [(first_slot, first), (second_slot, second)] = children.as_slice() else {
        return Err("only both accepted equal-name placements may emit wrappers".into());
    };
    assert!(
        *first_slot > 0 && *second_slot > *first_slot,
        "the preceding stream occupies a slot"
    );
    for (slot, node, source_text, expected) in [
        (*first_slot, first, "1,2,3", [1.0, 3.0, -2.0]),
        (*second_slot, second, "4,5,6", [4.0, 6.0, -5.0]),
    ] {
        check_membership(evidence, root.index(), slot, source_text)?;
        assert_eq!(
            node.transform().decomposed().0.map(f32::to_bits),
            expected.map(f32::to_bits),
            "actual GLB placement",
        );
        let translation = format!("/nodes/{}/translation", node.index());
        evidence.word(
            &translation,
            "conversion",
            "pos",
            &format!(r#"pos="{source_text}""#),
        )?;
        let name = format!("/nodes/{}/name", node.index());
        evidence.word(&name, "conversion", "name", r#"name="nested""#)?;
    }
    let rotation = format!("/nodes/{}/rotation", first.index());
    evidence.word(&rotation, "conversion", "rot", r#"rot="0,0,0,1""#)?;
    assert!(
        field_at(
            evidence.rows,
            &format!("/nodes/{}/rotation", second.index())
        )
        .is_err(),
        "the omitted identity rotation has no invented output address",
    );
    Ok(())
}

fn check_membership(
    evidence: &DeclarationEvidence<'_>,
    root: usize,
    slot: usize,
    position: &str,
) -> TestResult {
    let membership = format!("/nodes/{root}/children/{slot}");
    evidence.word(
        &membership,
        "selector",
        "child",
        &format!(r#"pos="{position}""#),
    )?;
    let field = field_at(evidence.rows, &membership)?;
    let selected = evidence.source_use(field, "selector", "path")?;
    let opened = evidence.source(selected)?;
    assert_eq!(
        opened.pointer("/path/value").and_then(Value::as_str),
        Some("nested.socpak"),
        "the relation also cites the successfully opened physical target",
    );
    let payload = field["sourceUsesRefs"]
        .as_array()
        .ok_or("membership source uses")?
        .iter()
        .map(|id| inventory_row(evidence.rows, "sourceUse", id))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .find(|used| {
            used["role"] == "conversion"
                && used["scope"] == "payload"
                && used.pointer("/location/type").and_then(Value::as_str) == Some("opaque")
                && used["source"] == selected["source"]
        });
    assert!(
        payload.is_some(),
        "admission also consumes the opened target payload"
    );
    Ok(())
}

struct DeclarationEvidence<'a> {
    text: &'a str,
    rows: &'a [Value],
    mode: Encryption,
}

impl DeclarationEvidence<'_> {
    fn word(&self, address: &str, role: &str, label: &str, spelling: &str) -> TestResult {
        let field = field_at(self.rows, address)?;
        assert_eq!(
            field["containsEncryptedSource"],
            Value::from((self.mode != Encryption::Clear).then_some(true)),
            "only bound contributors may supply the marker at {address}",
        );
        assert_eq!(
            field["sourceSetComplete"], false,
            "unobserved directory selection decisions keep {address} incomplete",
        );
        let used = self.source_use(field, role, label)?;
        self.check_selected_descriptor(used)?;
        let coordinate = |path| -> Result<usize, Box<dyn std::error::Error>> {
            Ok(used
                .pointer(path)
                .and_then(Value::as_str)
                .ok_or("text coordinate")?
                .parse()?)
        };
        let start = coordinate("/location/indices/0")?;
        let end = coordinate("/location/indices/1")?;
        let actual = self
            .text
            .get(start..end)
            .ok_or("original descriptor bytes")?;
        assert!(
            actual.contains(spelling),
            "{address} needs {spelling}, observed {actual}"
        );
        Ok(())
    }

    fn check_selected_descriptor(&self, used: &Value) -> TestResult {
        let source = self.source(used)?;
        assert_eq!(
            source.pointer("/path/value").and_then(Value::as_str),
            Some(DESCRIPTOR),
            "the first selected descriptor supplies this actual XML word",
        );
        assert_eq!(
            source["storedEncryption"], "unencrypted",
            "the descriptor is a plain ZIP member in either parent",
        );
        assert_eq!(
            source.pointer("/declarations/value"),
            Some(&serde_json::json!([])),
            "the plain ZIP member carries no CIG declaration"
        );
        assert_eq!(
            source
                .pointer("/zipLocalFlagsOffset/value")
                .and_then(Value::as_str),
            Some("6"),
            "the first local header's flag word"
        );
        let ancestors = source["ancestors"]
            .as_array()
            .ok_or("original ancestor chain")?;
        let [ancestor] = ancestors.as_slice() else {
            return Err("the actual one ancestor".into());
        };
        let parent = inventory_row(self.rows, "source", ancestor)?;
        assert_eq!(
            parent.pointer("/path/value").and_then(Value::as_str),
            Some(ROOT),
            "the physical ancestor provides any effective encryption",
        );
        let parent_encryption = if self.mode == Encryption::DescriptorAncestor {
            "encrypted"
        } else {
            "unencrypted"
        };
        assert_eq!(
            parent["storedEncryption"], parent_encryption,
            "the known outer P4K declaration belongs to the container Entry",
        );
        Ok(())
    }

    fn source_use(
        &self,
        field: &Value,
        role: &str,
        label: &str,
    ) -> Result<&Value, Box<dyn std::error::Error>> {
        let ids = field["sourceUsesRefs"]
            .as_array()
            .ok_or("field original uses")?;
        for id in ids {
            let used = inventory_row(self.rows, "sourceUse", id)?;
            if used["role"] == role
                && used.pointer("/location/field").and_then(Value::as_str) == Some(label)
            {
                return Ok(used);
            }
        }
        Err(format!("missing actual use {role} {label}").into())
    }

    fn source(&self, used: &Value) -> Result<&Value, Box<dyn std::error::Error>> {
        let id = used.get("source").ok_or("selected physical source")?;
        inventory_row(self.rows, "source", id)
    }
}
