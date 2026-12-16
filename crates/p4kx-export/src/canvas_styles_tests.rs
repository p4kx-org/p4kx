// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, OpenOptions, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue, test_key,
};
use serde_json::Value;

use super::{CanvasStyles, CanvasWidgetStyles, SOURCE_TYPE};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::{CatalogError, CatalogOptions, build_catalog};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const WIDGET_BASE: &str = "BuildingBlocks_WidgetBase";
const DISPLAY_WIDGET: &str = "BuildingBlocks_DisplayWidget";

#[test]
fn canvas_styles_preserve_scene_and_tag_slots_in_both_projections() -> TestResult {
    let widget = TestStruct::new(WIDGET_BASE)
        .field("name", TestType::String)
        .array("styleTags", TestType::ReferenceTo("Tag".to_owned()));
    let tags = vec![
        TestValue::Reference(2),
        TestValue::Null,
        TestValue::Reference(2),
    ];
    let scene = vec![
        TestValue::Null,
        TestValue::Struct(
            TestInstance::new(DISPLAY_WIDGET)
                .value("name", TestValue::text("Heading"))
                .value("styleTags", TestValue::Array(tags)),
        ),
        TestValue::Struct(TestInstance::new(WIDGET_BASE).value("name", TestValue::text("Panel"))),
    ];
    with_fixture(widget, scene, &[], |owner| {
        let [null, button, panel] = owner.scene().value().ok_or("scene")?.as_slice() else {
            return Err("expected all three scene slots".into());
        };
        assert_eq!(
            null.state(),
            SourceValueState::Null,
            "the null scene pointer keeps its slot"
        );
        let button = button.value().ok_or("derived widget")?;
        assert_eq!(
            button.name().value(),
            Some(&"Heading"),
            "the derived widget inherits its name"
        );
        verify_tag_slots(button)?;
        let projected = serde_json::to_value(button)?;
        let fields = projected.as_object().ok_or("style projection")?;
        assert!(
            fields.len() == 3
                && ["name", "styleTags", "inlineStyles"]
                    .iter()
                    .all(|key| fields.contains_key(*key)),
            "the projection excludes widget content"
        );
        let panel = panel.value().ok_or("base widget")?;
        assert!(
            panel
                .style_tags()
                .value()
                .ok_or("present array")?
                .is_empty(),
            "the base widget's present list has no slots"
        );
        Ok(())
    })
}

fn verify_tag_slots(button: &CanvasWidgetStyles<'_>) -> TestResult {
    let [first, empty, last] = button.style_tags().value().ok_or("style tags")?.as_slice() else {
        return Err("expected all three style slots".into());
    };
    for slot in [first, last] {
        assert_eq!(
            slot.value().ok_or("Tag")?.resolved_index(),
            Some(1),
            "duplicate links select the same Tag Record"
        );
    }
    assert_eq!(
        empty.state(),
        SourceValueState::Null,
        "an empty reference keeps its slot"
    );
    assert_eq!(
        empty.origin().contains_encrypted_source(),
        Some(true),
        "the null reference retains its origin"
    );
    Ok(())
}

#[test]
fn missing_style_field_stays_absent() -> TestResult {
    let scene = vec![TestValue::Struct(TestInstance::new(DISPLAY_WIDGET))];
    with_fixture(TestStruct::new(WIDGET_BASE), scene, &[], |owner| {
        let [slot] = owner.scene().value().ok_or("scene")?.as_slice() else {
            return Err("expected one scene slot".into());
        };
        let widget = slot.value().ok_or("widget")?;
        assert_eq!(
            widget.style_tags().state(),
            SourceValueState::Absent,
            "no style declaration exists"
        );
        assert_eq!(
            widget.name().state(),
            SourceValueState::Absent,
            "no name declaration exists"
        );
        Ok(())
    })
}

#[test]
fn wrong_name_and_tag_types_mark_the_canvas_incomplete() -> TestResult {
    let widget = TestStruct::new(WIDGET_BASE)
        .field("name", TestType::UInt32)
        .array("styleTags", TestType::ReferenceTo(SOURCE_TYPE.to_owned()));
    let scene = vec![TestValue::Struct(
        TestInstance::new(DISPLAY_WIDGET)
            .value("name", TestValue::UInt32(5))
            .value("styleTags", TestValue::Array(vec![TestValue::Reference(1)])),
    )];
    with_fixture(widget, scene, &[0], |owner| {
        let [slot] = owner.scene().value().ok_or("scene")?.as_slice() else {
            return Err("expected one scene slot".into());
        };
        let widget = slot.value().ok_or("widget")?;
        assert_eq!(
            widget.name().state(),
            SourceValueState::Invalid,
            "a numeric widget name cannot supply text"
        );
        assert_eq!(
            widget.style_tags().state(),
            SourceValueState::Unsupported,
            "a canvas reference cannot supply a Tag"
        );
        Ok(())
    })
}

fn with_fixture(
    widget: TestStruct,
    scene: Vec<TestValue>,
    incomplete: &[u32],
    verify: impl FnOnce(&CanvasStyles<'_>) -> TestResult,
) -> TestResult {
    let data = fixture(widget, scene);
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", data).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with(&path, OpenOptions::new().key(Some(test_key())))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let selected = session.with_canvas_styles(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| -> TestResult<_> {
            let [owner] = snapshot.rows() else {
                return Err("expected the selected canvas".into());
            };
            assert_eq!(
                owner.source().record_index().value(),
                Some(&0),
                "the owner is the selected physical Record"
            );
            assert_eq!(
                snapshot.coverage().incomplete_fields,
                incomplete,
                "only malformed fields mark the owner incomplete"
            );
            verify(owner)?;
            Ok(serde_json::to_value(owner)?)
        },
    )??;
    let result = build_catalog(
        &archive,
        CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
    );
    if incomplete.is_empty() {
        return verify_catalog(&result?, &selected);
    }
    let Err(CatalogError::IncompleteExport(refusal)) = result else {
        return Err("unexpected field types must prevent normal publication".into());
    };
    for path in ["scene[0].name", "scene[0].styleTags"] {
        assert!(
            refusal
                .health()
                .diagnostics()
                .iter()
                .flat_map(crate::ExportDiagnostic::examples)
                .any(|sample| sample.field_text().value() == Some(path)),
            "missing diagnostic for {path}"
        );
    }
    Ok(())
}

fn verify_catalog(catalog: &crate::BuiltCatalog, selected: &Value) -> TestResult {
    let mut json: Value = serde_json::from_slice(catalog.json())?;
    let rows = json
        .pointer_mut("/configurations/canvasStyles/rows")
        .and_then(Value::as_array_mut)
        .ok_or("canvas style table")?;
    let [row] = rows.as_mut_slice() else {
        return Err("expected one physical canvas".into());
    };
    let uses = row
        .pointer("/scene/sourceUsesRefs")
        .and_then(Value::as_array)
        .ok_or("scene provenance")?;
    assert!(
        !uses.is_empty()
            && uses.iter().all(|id| catalog
                .summary()
                .source_inventory()
                .iter_uses()
                .any(|used| id.as_str() == Some(used.id().as_str()))),
        "scene provenance references the Full Catalog inventory"
    );
    crate::marker_projection::project_full_value(row)?;
    assert_eq!(
        row, selected,
        "SDK and catalog agree on values, states and markers"
    );
    Ok(())
}

fn fixture(widget: TestStruct, scene: Vec<TestValue>) -> Vec<u8> {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(SOURCE_TYPE)
                .array("scene", TestType::StrongPointer(WIDGET_BASE.to_owned())),
        )
        .structure(widget)
        .structure(
            TestStruct::new(DISPLAY_WIDGET)
                .parent(WIDGET_BASE)
                .field("content", TestType::UInt32),
        )
        .structure(TestStruct::new("Tag"))
        .record(
            TestRecord::new(
                1,
                SOURCE_TYPE,
                "BuildingBlocks_Canvas.Panel",
                "ui/panel.xml",
            )
            .value("scene", TestValue::Array(scene)),
        )
        .record(TestRecord::new(2, "Tag", "Tag.Header", "tags.xml"))
        .build()
}
