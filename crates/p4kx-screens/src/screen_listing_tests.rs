// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::DataForge;
use p4kx_testkit::{
    DataForgeBuilder, TestCanvas, TestEntity, TestInstance, TestRecord, TestStruct, TestType,
    TestValue, entity_schema, screen_component, screens_schema,
};

use super::find;
use crate::assets::WidgetAssets;
use crate::{CanvasInput, ScreenComposer};

#[test]
fn physical_screen_lookup_selects_the_occurrence_and_preserves_canvas_status()
-> Result<(), Box<dyn std::error::Error>> {
    let bytes = screens_schema(entity_schema(DataForgeBuilder::new()))
        .record(TestEntity::new(1, "Empty", "entities/empty.xml").record())
        .record(
            TestEntity::new(1, "Panel", "entities/panel.xml")
                .component(screen_component(2))
                .record(),
        )
        .record(TestCanvas::new(2, "panel", 5.0, 4.0).record())
        .build();
    let forge = DataForge::open(&bytes)?;
    let mut composer = ScreenComposer::new(&forge);
    assert_eq!(
        composer
            .screens_of_record(0)?
            .ok_or("empty entity")?
            .listing()
            .screens,
        [],
        "the first physical alias has no canvas"
    );
    let target = composer.screens_of_record(1)?.ok_or("panel entity")?;
    assert_eq!(
        target.inputs().entity_record(),
        Some(1),
        "the selected alias owns the panel"
    );
    let [screen] = target.inputs().screens() else {
        return Err("one panel canvas".into());
    };
    assert!(
        matches!(
            screen.canvas,
            CanvasInput::Read {
                record_index: 2,
                ..
            }
        ),
        "the original reference resolves to the canvas record"
    );
    assert!(
        composer.screens_of_record(2)?.is_none(),
        "a canvas cannot become an entity root"
    );
    assert!(
        composer.screens_of_record(u32::MAX)?.is_none(),
        "an unknown selector cannot broaden the query"
    );
    Ok(())
}

#[test]
fn deep_owned_fields_still_supply_screen_references_and_asset_paths()
-> Result<(), Box<dyn std::error::Error>> {
    const DEPTH: usize = 96;
    const CANVAS: u128 = 0x2a8c_7d22_ee36_478c_8fa2_af44_b63f_c7a3;
    const MOVIE: &str = "Data/UI/synthetic/deep.gfx";
    let mut source = screens_schema(entity_schema(DataForgeBuilder::new()))
        .structure(
            TestStruct::new("Leaf")
                .field("moviePath", TestType::String)
                .field("canvas", TestType::Reference),
        )
        .record(TestCanvas::new(CANVAS, "deep", 9.0, 7.0).record());
    let mut nested = TestInstance::new("Leaf")
        .value("moviePath", TestValue::text(MOVIE))
        .value("canvas", TestValue::Reference(CANVAS));
    let mut type_name = "Leaf".to_owned();
    for depth in 0..DEPTH {
        let parent = format!("Owned{depth}");
        source =
            source.structure(TestStruct::new(&parent).field("child", TestType::Class(type_name)));
        nested = TestInstance::new(&parent).value("child", TestValue::Struct(nested));
        type_name = parent;
    }
    let bytes = source
        .structure(TestStruct::new("Owner").field("child", TestType::Class(type_name)))
        .record(
            TestRecord::new(CANVAS + 1, "Owner", "Owner.Sample", "synthetic/owner.xml")
                .value("child", TestValue::Struct(nested)),
        )
        .build();
    let forge = DataForge::open(&bytes)?;
    let record = forge
        .records_at_path("synthetic/owner")
        .next()
        .ok_or("owner")?;
    let tree = record.tree()?;

    let found = find(tree.root());
    assert_eq!(
        found.movies.first().map(|movie| movie.path.as_str()),
        Some(MOVIE)
    );
    assert_eq!(
        found.canvases.first().map(|canvas| canvas.field.as_str()),
        Some(format!("{}canvas", "child.".repeat(DEPTH + 1)).as_str()),
    );
    assert_eq!(found.canvases.len(), 1);
    let assets = WidgetAssets::scan(tree.root());
    assert_eq!(
        assets.movies.first().map(|asset| asset.value.as_str()),
        Some(MOVIE)
    );
    Ok(())
}
