// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, Filter, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::source_value_catalog::SourcePayload;
use crate::{CatalogOptions, build_catalog};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const CANVAS: &str = "BuildingBlocks_Canvas";
const STYLE: &str = "BuildingBlocks_Style";
const BRAND: &str = "BuildingBlocks_BrandStyles";
const DEFAULT: &str = "BuildingBlocks_DefaultStyles";
const ENTRY: &str = "BuildingBlocks_StyleEntry";
const LIST: &str = "BuildingBlocks_StyleConditionList";
const CONDITION: &str = "BuildingBlocks_StyleSelectorConditionBase";
const GROUP: &str = "SelectorGroup";
const MODIFIER: &str = "BuildingBlocks_FieldModifierBase";
const COLOR: &str = "BuildingBlocks_ColorBase";
const EXTERNAL: &str = "BuildingBlocks_ExternalColorReference";
const WIDGET: &str = "BuildingBlocks_WidgetBase";

#[test]
fn canvas_style_rules_link_shared_definitions_and_nested_conditions() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture()))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let filter = Filter::new("ui/panel");
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.filter = Some(&filter);
    let catalog: serde_json::Value =
        serde_json::from_slice(build_catalog(&archive, &options)?.json())?;
    let mut full: serde_json::Value =
        serde_json::from_slice(build_catalog(&archive, options.with_full_provenance())?.json())?;
    let canvas = canvas_row(&session)?;
    let (style, external) = shared_rows(&session)?;
    for (name, selected) in [
        ("canvasStyles", canvas),
        ("uiStyles", style),
        ("uiExternalColors", external),
    ] {
        let rows = &catalog["catalog"]["configurations"][name]["rows"];
        assert_eq!(rows, &serde_json::json!([selected]), "{name}");
        let sourced = &mut full["configurations"][name]["rows"];
        crate::marker_projection::project_full_value(sourced)?;
        assert_eq!(rows, sourced, "{name} must agree across provenance modes");
    }
    Ok(())
}

fn canvas_row(session: &CatalogQuerySession<'_>) -> TestResult<serde_json::Value> {
    session.with_canvas_styles(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| -> TestResult<_> {
            let [owner] = snapshot.rows() else {
                return Err("canvas".into());
            };
            let brands = owner.brand_styles().value().ok_or("brand styles")?;
            let [first, second] = brands.as_slice() else {
                return Err("two brands".into());
            };
            let brand = first.value().ok_or("brand")?;
            assert_eq!(
                brand
                    .brand_identifier()
                    .value()
                    .ok_or("identifier")?
                    .resolved_index(),
                Some(1)
            );
            assert_eq!(
                brand.styles().shared_styles().state(),
                SourceValueState::Null
            );
            assert_eq!(
                second
                    .value()
                    .ok_or("second")?
                    .styles()
                    .shared_styles()
                    .value()
                    .ok_or("shared style")?
                    .resolved_index(),
                Some(1)
            );
            let defaults = owner.default_styles().value().ok_or("defaults")?;
            let widget = owner
                .scene()
                .value()
                .ok_or("scene")?
                .first()
                .and_then(|slot| slot.value())
                .ok_or("widget")?;
            for entries in [
                brand.styles().entries(),
                defaults.entries(),
                widget.inline_styles(),
                owner.embedded_styles(),
            ] {
                let [entry] = entries.value().ok_or("entries")?.as_slice() else {
                    return Err("one entry".into());
                };
                verify_entry(entry.value().ok_or("entry")?)?;
            }
            Ok(serde_json::to_value(owner)?)
        },
    )?
}

fn shared_rows(
    session: &CatalogQuerySession<'_>,
) -> TestResult<(serde_json::Value, serde_json::Value)> {
    let style = session.with_ui_styles(
        CatalogRecordSelection::RecordIndex(1),
        None,
        |snapshot| -> TestResult<_> {
            let [row] = snapshot.rows() else {
                return Err("shared style".into());
            };
            let [slot] = row.color_styles().value().ok_or("color styles")?.as_slice() else {
                return Err("one color".into());
            };
            let arena = slot.value().ok_or("external color")?.additional_fields();
            let [node] = arena.values() else {
                return Err("color reference".into());
            };
            let Some(SourcePayload::RecordReference { value }) = node.value().value() else {
                return Err("color target".into());
            };
            assert_eq!(value.resolved_index(), Some(2));
            Ok(serde_json::to_value(row)?)
        },
    )??;
    let external = session.with_ui_external_colors(
        CatalogRecordSelection::RecordIndex(2),
        None,
        |snapshot| -> TestResult<_> {
            let [row] = snapshot.rows() else {
                return Err("external color".into());
            };
            assert_eq!(
                row.color().value().ok_or("color")?.source_type().value(),
                Some(&"Solid")
            );
            Ok(serde_json::to_value(row)?)
        },
    )??;
    Ok((style, external))
}

fn verify_entry(entry: &super::StyleEntry<'_>) -> TestResult {
    let [list] = entry.conditions_list().value().ok_or("lists")?.as_slice() else {
        return Err("one condition list".into());
    };
    let conditions = list
        .value()
        .ok_or("list")?
        .conditions()
        .value()
        .ok_or("conditions")?;
    let [null, group] = conditions.as_slice() else {
        return Err("two slots".into());
    };
    assert_eq!(null.state(), SourceValueState::Null);
    let group = group.value().ok_or("group")?;
    assert_eq!(group.source_type().value(), Some(&GROUP));
    let arena = group.additional_fields();
    let [root] = arena.roots() else {
        return Err("nested list".into());
    };
    let Some(SourcePayload::Array { elements }) = arena
        .value(root.value())
        .and_then(|node| node.value().value())
    else {
        return Err("nested children".into());
    };
    let [left, empty, right] = elements.as_slice() else {
        return Err("three children".into());
    };
    assert_eq!(
        arena.value(*empty).ok_or("empty slot")?.value().state(),
        SourceValueState::Null
    );
    for (index, kind) in [(left, "TagSelector"), (right, "TypeSelector")] {
        let Some(SourcePayload::Struct { source_type, .. }) =
            arena.value(*index).and_then(|node| node.value().value())
        else {
            return Err("selector".into());
        };
        assert_eq!(source_type.value(), Some(&kind));
    }
    let [modifier] = entry.modifiers().value().ok_or("modifiers")?.as_slice() else {
        return Err("one modifier".into());
    };
    assert!(modifier.value().ok_or("modifier")?.additional_fields().values().iter()
        .any(|node| matches!(node.value().value(), Some(SourcePayload::RecordReference { value }) if value.resolved_index() == Some(0))));
    Ok(())
}

fn instance(name: &str) -> TestValue {
    TestValue::Struct(TestInstance::new(name))
}

fn entry() -> TestValue {
    let group = TestInstance::new(GROUP).value(
        "conditions",
        TestValue::Array(vec![
            instance("TagSelector"),
            TestValue::Null,
            instance("TypeSelector"),
        ]),
    );
    let list = TestInstance::new(LIST).value(
        "conditions",
        TestValue::Array(vec![TestValue::Null, TestValue::Struct(group)]),
    );
    let target = TestInstance::new("Target").value("value", TestValue::Reference(1));
    let modifier = TestInstance::new(MODIFIER).value("field", TestValue::Struct(target));
    TestValue::Array(vec![TestValue::Struct(
        TestInstance::new(ENTRY)
            .value(
                "conditionsList",
                TestValue::Array(vec![TestValue::Struct(list)]),
            )
            .value(
                "modifiers",
                TestValue::Array(vec![TestValue::Struct(modifier)]),
            ),
    )])
}

fn canvas_types() -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(CANVAS)
                .array("brandStyles", TestType::Class(BRAND.to_owned()))
                .field("defaultStyles", TestType::Class(DEFAULT.to_owned()))
                .array("embeddedStyles", TestType::Class(ENTRY.to_owned()))
                .array("scene", TestType::StrongPointer(WIDGET.to_owned())),
        )
        .structure(TestStruct::new(WIDGET).array("inlineStyles", TestType::Class(ENTRY.to_owned())))
        .structure(
            TestStruct::new(BRAND)
                .field("brandIdentifier", TestType::ReferenceTo(STYLE.to_owned()))
                .field("sharedStyles", TestType::ReferenceTo(STYLE.to_owned()))
                .array("entries", TestType::Class(ENTRY.to_owned())),
        )
        .structure(TestStruct::new(DEFAULT).array("entries", TestType::Class(ENTRY.to_owned())))
        .structure(
            TestStruct::new(ENTRY)
                .array("conditionsList", TestType::Class(LIST.to_owned()))
                .array("modifiers", TestType::StrongPointer(MODIFIER.to_owned())),
        )
        .structure(
            TestStruct::new(LIST)
                .array("conditions", TestType::StrongPointer(CONDITION.to_owned())),
        )
        .structure(TestStruct::new(CONDITION))
        .structure(
            TestStruct::new(GROUP)
                .parent(CONDITION)
                .array("conditions", TestType::StrongPointer(CONDITION.to_owned())),
        )
        .structure(TestStruct::new("TagSelector").parent(CONDITION))
        .structure(TestStruct::new("TypeSelector").parent(CONDITION))
        .structure(
            TestStruct::new(MODIFIER).field("field", TestType::StrongPointer("Target".to_owned())),
        )
        .structure(
            TestStruct::new("Target").field("value", TestType::ReferenceTo(CANVAS.to_owned())),
        )
}

fn fixture() -> Vec<u8> {
    let base = canvas_types()
        .structure(
            TestStruct::new(STYLE).array("colorStyles", TestType::StrongPointer(COLOR.to_owned())),
        )
        .structure(TestStruct::new(COLOR))
        .structure(
            TestStruct::new("ColorRef")
                .parent(COLOR)
                .field("color", TestType::ReferenceTo(EXTERNAL.to_owned())),
        )
        .structure(
            TestStruct::new("Solid")
                .parent(COLOR)
                .field("red", TestType::UInt32),
        )
        .structure(
            TestStruct::new(EXTERNAL).field("color", TestType::StrongPointer(COLOR.to_owned())),
        );
    let brand = TestInstance::new(BRAND)
        .value("brandIdentifier", TestValue::Reference(2))
        .value("entries", entry());
    let shared = TestInstance::new(BRAND).value("sharedStyles", TestValue::Reference(2));
    let widget = TestInstance::new(WIDGET).value("inlineStyles", entry());
    let reference = TestInstance::new("ColorRef").value("color", TestValue::Reference(3));
    base.record(
        TestRecord::new(1, CANVAS, "Canvas.Panel", "ui/panel.xml")
            .value(
                "brandStyles",
                TestValue::Array(vec![TestValue::Struct(brand), TestValue::Struct(shared)]),
            )
            .value(
                "defaultStyles",
                TestValue::Struct(TestInstance::new(DEFAULT).value("entries", entry())),
            )
            .value("embeddedStyles", entry())
            .value("scene", TestValue::Array(vec![TestValue::Struct(widget)])),
    )
    .record(
        TestRecord::new(2, STYLE, "Style.Shared", "ui/style.xml").value(
            "colorStyles",
            TestValue::Array(vec![TestValue::Struct(reference)]),
        ),
    )
    .record(
        TestRecord::new(3, EXTERNAL, "Color.Accent", "ui/color.xml")
            .value("color", instance("Solid")),
    )
    .build()
}
