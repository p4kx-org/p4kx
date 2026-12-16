// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::equipment::component_definitions::environment::{
    CanvasBindings, CanvasOperation,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ResourceFloat32,
};
use p4kx_extraction::{Archive, DataForgeEntry, SourceValueState, Step};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use super::component_parity::marker_parity;
use super::{Route, TestResult};
use crate::sdk_fixture_catalogs::FixtureCatalogs;

const BINDINGS: &str = "/configurations/canvasBindings";
const OWNERS: &str = "/configurations/uiOwners";
const CANVAS: &str = "BuildingBlocks_Canvas";
const WIDGET: &str = "BuildingBlocks_WidgetBase";
const NODE: &str = "BuildingBlocks_Node";
const VARIABLE: &str = "BuildingBlocks_BindingsBooleanVariable";
const OUTPUT: &str = "BuildingBlocks_BindingsBooleanField";
const PATH: &str = "BuildingBlocks_BindingsPathBase";
const ENTITY: &str = "EntityClassDefinition";
const UI_OWNER: &str = "UIOwnerEntityComponentParams";

fn canvas(input: TestType) -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .enumeration("Field", ["Active", "Visible"])
        .structure(
            TestStruct::new(CANVAS)
                .array("scene", TestType::StrongPointer(WIDGET.to_owned()))
                .array("library", TestType::StrongPointer(WIDGET.to_owned()))
                .array("operations", TestType::StrongPointer(NODE.to_owned())),
        )
        .structure(
            TestStruct::new(WIDGET)
                .field("name", TestType::String)
                .field("exportNode", TestType::Bool),
        )
        .structure(TestStruct::new(NODE))
        .structure(TestStruct::new(PATH).field("index", TestType::UInt32))
        .structure(
            TestStruct::new(VARIABLE)
                .parent(NODE)
                .field("binding", TestType::String)
                .field("inheritsNamespace", TestType::Bool)
                .field("isPulled", TestType::Bool)
                .field("isWatched", TestType::Bool)
                .array("path", TestType::StrongPointer(PATH.to_owned())),
        )
        .structure(
            TestStruct::new(OUTPUT)
                .parent(NODE)
                .field("field", TestType::Enum("Field".to_owned()))
                .field("widget", TestType::WeakPointer(WIDGET.to_owned()))
                .field("input", input)
                .field("priority", TestType::UInt32),
        )
}

fn widgets() -> TestValue {
    TestValue::Array(vec![
        TestValue::Null,
        TestValue::Struct(
            TestInstance::new(WIDGET)
                .named("panel")
                .value("name", TestValue::text("Panel"))
                .value("exportNode", TestValue::Bool(true)),
        ),
        TestValue::Struct(TestInstance::new(WIDGET).value("name", TestValue::text("Panel"))),
    ])
}

fn operations(input: TestValue) -> TestValue {
    let path = TestValue::Array(vec![
        TestValue::Null,
        TestValue::Struct(TestInstance::new(PATH).value("index", TestValue::UInt32(9))),
    ]);
    TestValue::Array(vec![
        TestValue::Null,
        TestValue::Struct(
            TestInstance::new(VARIABLE)
                .named("enabled")
                .value("binding", TestValue::text("example/expanded"))
                .value("inheritsNamespace", TestValue::Bool(true))
                .value("isPulled", TestValue::Bool(false))
                .value("isWatched", TestValue::Bool(true))
                .value("path", path),
        ),
        TestValue::Struct(
            TestInstance::new(OUTPUT)
                .value("input", input)
                .value("widget", TestValue::pointer("panel"))
                .value("field", TestValue::text("Visible"))
                .value("priority", TestValue::UInt32(7)),
        ),
        TestValue::Struct(TestInstance::new(OUTPUT).value("field", TestValue::text("Active"))),
    ])
}

fn fixture(input_type: TestType, input: TestValue) -> TestResult<(tempfile::TempDir, Archive)> {
    let library = TestInstance::new(WIDGET).value("name", TestValue::text("Button"));
    let owner = TestInstance::new(UI_OWNER).value("loadDistance", TestValue::Single(6.0));
    let bytes = canvas(input_type)
        .structure(TestStruct::new(UI_OWNER).field("loadDistance", TestType::Single))
        .structure(
            TestStruct::new(ENTITY)
                .array("Components", TestType::StrongPointer(UI_OWNER.to_owned())),
        )
        .record(
            TestRecord::new(1, CANVAS, "BuildingBlocks_Canvas.Example", "ui/example.xml")
                .value("scene", widgets())
                .value(
                    "library",
                    TestValue::Array(vec![TestValue::Struct(library)]),
                )
                .value("operations", operations(input)),
        )
        .record(
            TestRecord::new(
                2,
                ENTITY,
                "EntityClassDefinition.Terminal",
                "libs/foundry/records/entities/terminal.xml",
            )
            .value(
                "Components",
                TestValue::Array(vec![TestValue::Null, TestValue::Struct(owner)]),
            ),
        )
        .build();
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", bytes))
        .write_to(&path)?;
    Ok((dir, Archive::open(&path)?))
}

fn connected() -> TestResult<(tempfile::TempDir, Archive)> {
    fixture(
        TestType::WeakPointer(NODE.to_owned()),
        TestValue::pointer("enabled"),
    )
}

pub(super) fn read() -> TestResult<[Route; 2]> {
    let (_dir, archive) = connected()?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = FixtureCatalogs::build(&archive, &entry, CatalogOptions::new(UNIX_EPOCH))?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let all = CatalogRecordSelection::All;
    Ok([
        session.with_canvas_bindings(all, None, |snapshot| {
            marker_parity(BINDINGS, &snapshot, &catalog)?;
            Route::queried_rows(BINDINGS, snapshot.rows(), None)
        })??,
        session.with_ui_owners(all, None, |snapshot| {
            marker_parity(OWNERS, &snapshot, &catalog)?;
            Route::queried_rows(OWNERS, snapshot.rows(), None)
        })??,
    ])
}

#[test]
fn canvas_widgets_and_operations_preserve_slots_and_pointer_locations() -> TestResult {
    let (_dir, archive) = connected()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let selection = CatalogRecordSelection::RecordIndex(0);
    session.with_canvas_bindings(selection, None, |snapshot| -> TestResult {
        let [row] = snapshot.rows() else {
            return Err("expected one physical canvas".into());
        };
        assert_eq!(row.source().record_index().value(), Some(&0));
        let [empty, first, second] = row.scene().value().ok_or("scene")?.as_slice() else {
            return Err("expected three scene slots".into());
        };
        assert_eq!(empty.state(), SourceValueState::Null);
        let first = first.value().ok_or("first widget")?;
        let second = second.value().ok_or("second widget")?;
        assert_eq!(first.name().value(), Some(&"Panel"));
        assert_eq!(first.name().value(), second.name().value());
        assert_eq!(first.source_type().value(), Some(&WIDGET));
        assert_eq!(first.export_node().value(), Some(&true));
        assert_eq!(second.export_node().value(), Some(&false));
        let [library] = row.library().value().ok_or("library")?.as_slice() else {
            return Err("expected one library widget".into());
        };
        assert_eq!(
            library.value().ok_or("widget")?.name().value(),
            Some(&"Button")
        );
        check_operations(row)
    })?
}

fn check_operations(row: &CanvasBindings<'_>) -> TestResult {
    let [null, variable, output, unbound] =
        row.operations().value().ok_or("operations")?.as_slice()
    else {
        return Err("expected four operation slots".into());
    };
    assert_eq!(null.state(), SourceValueState::Null, "empty operation slot");
    check_variable(variable.value().ok_or("variable")?)?;
    assert_eq!(
        unbound.value().ok_or("field")?.input().state(),
        SourceValueState::Null,
        "an explicit null input remains distinct from an absent field"
    );
    let output = output.value().ok_or("field")?;
    check_output(output)
}

fn check_variable(variable: &CanvasOperation<'_>) -> TestResult {
    assert_eq!(
        variable.binding().value(),
        Some(&"example/expanded"),
        "binding path"
    );
    assert_eq!(
        variable.inherits_namespace().value(),
        Some(&true),
        "namespace inheritance"
    );
    assert_eq!(
        variable.is_pulled().value(),
        Some(&false),
        "explicit pull flag"
    );
    assert_eq!(variable.is_watched().value(), Some(&true), "watch flag");
    assert_eq!(
        variable.input().state(),
        SourceValueState::Absent,
        "variable has no input property"
    );
    let [none, index] = variable.path().value().ok_or("path")?.as_slice() else {
        return Err("expected two path slots".into());
    };
    assert_eq!(none.state(), SourceValueState::Null, "empty path step");
    assert_eq!(
        index.value().ok_or("step")?.source_type().value(),
        Some(&PATH),
        "concrete path step type"
    );
    Ok(())
}

fn check_output(output: &CanvasOperation<'_>) -> TestResult {
    assert_eq!(
        output.source().source_type().value(),
        Some(&OUTPUT),
        "output node type"
    );
    assert_eq!(
        output.source().additional_fields().roots().len(),
        1,
        "unmapped priority field"
    );
    assert_eq!(
        output.field().value(),
        Some(&"Visible"),
        "bound widget property"
    );
    let widget = output.widget().value().ok_or("widget pointer")?;
    let input = output.input().value().ok_or("operation pointer")?;
    assert_eq!(
        widget.instance_steps().ok_or("scene position")?,
        [Step::Field("scene"), Step::Element(1)],
        "widget position includes the empty scene slot"
    );
    assert_eq!(
        input.instance_steps().ok_or("input position")?,
        [Step::Field("operations"), Step::Element(1)],
        "input identifies the original operation slot"
    );
    Ok(())
}

#[test]
fn an_invalid_input_declaration_only_affects_the_bindings_query() -> TestResult {
    let (_dir, archive) = fixture(
        TestType::ReferenceTo(CANVAS.to_owned()),
        TestValue::Reference(1),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let selection = CatalogRecordSelection::RecordIndex(0);
    session.with_canvas_styles(selection, None, |snapshot| {
        assert_eq!(snapshot.coverage().incomplete_fields, [] as [u32; 0]);
    })?;
    session.with_canvas_bindings(selection, None, |snapshot| -> TestResult {
        assert_eq!(snapshot.coverage().incomplete_fields, [0]);
        let [row] = snapshot.rows() else {
            return Err("expected a binding row".into());
        };
        let [_, _, output, _] = row.operations().value().ok_or("operations")?.as_slice() else {
            return Err("expected four operation slots".into());
        };
        assert_eq!(
            output.value().ok_or("field")?.input().state(),
            SourceValueState::Unsupported
        );
        Ok(())
    })??;
    Ok(())
}

#[test]
fn ui_load_distance_preserves_the_physical_component_and_exact_value() -> TestResult {
    let (_dir, archive) = connected()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    session.with_ui_owners(
        CatalogRecordSelection::RecordIndex(1),
        None,
        |snapshot| -> TestResult {
            let [row] = snapshot.rows() else {
                return Err("expected one UI owner".into());
            };
            assert_eq!(row.owner().record_index().value(), Some(&1));
            assert_eq!(row.owner().component_ordinal().value(), Some(&1));
            assert_eq!(row.source_type().value(), Some(&UI_OWNER));
            assert_eq!(
                row.load_distance().value().map(ResourceFloat32::raw_bits),
                Some(6.0_f32.to_bits())
            );
            Ok(())
        },
    )??;
    Ok(())
}
