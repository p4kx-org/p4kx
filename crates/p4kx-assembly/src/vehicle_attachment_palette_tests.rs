// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_dataforge::DataForge;
use p4kx_extraction::SourceLocation;
use p4kx_testkit::{
    self as testkit, DataForgeBuilder, TestEntity, TestLoadout, TestLoadoutEntry, TestPort,
};

use crate::geometry::PaletteReferenceSource;
use crate::{Attachment, EntityNode, Geometry, LoadoutResolver};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const BASE: u128 = 10;
const FINISH: u128 = 11;
const MODIFICATION: &str = "Touring";

fn door(variant_model: &str) -> TestEntity {
    TestEntity::new(2, "Door", "door.xml")
        .geometry("left.cga", Some("door.mtl"))
        .palette(BASE, "")
        .geometry_variant("touring", variant_model, None)
        .variant_palette(FINISH, "")
}

fn database(attachment: &TestEntity, flags: &str, modification: &str) -> Vec<u8> {
    let vehicle = TestEntity::new(1, "Vehicle", "vehicle.xml")
        .vehicle("vehicle.xml", modification)
        .geometry("hull.cga", None)
        .palette(FINISH, "")
        .port(TestPort::new("door").flags(flags))
        .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::class(
            "door", "Door",
        )]));
    let palette = |id, name, shade| {
        testkit::tint_palette_record(id, name, [[shade; 3]; 3], [255; 3], [100; 3])
    };
    testkit::entity_schema(DataForgeBuilder::new())
        .record(vehicle.record())
        .record(attachment.record())
        .record(palette(BASE, "base", 255))
        .record(palette(FINISH, "finish", 42))
        .build()
}

fn geometry(root: &EntityNode) -> TestResult<&Geometry> {
    let port = root.ports().first().ok_or("door port")?;
    let Attachment::Entity(door) = port.attachment() else {
        return Err("unresolved door".into());
    };
    door.geometry().ok_or_else(|| "door geometry".into())
}

#[test]
fn a_vehicle_modification_selects_an_attachment_palette_with_or_without_a_model() -> TestResult {
    check_palette(&door("right.cga"))?;
    check_palette(&door(""))
}

fn check_palette(attachment: &TestEntity) -> TestResult {
    let bytes = database(attachment, "uneditable", MODIFICATION);
    let forge = DataForge::open(&bytes)?;
    let mut resolver = LoadoutResolver::new(&forge);
    let root = resolver.entities().find("Vehicle")?;
    let source = resolver.resolve(&root)?;
    let selected = resolver.with_vehicle_appearance().resolve(&root)?;
    let drawn = geometry(&selected)?;
    let original = geometry(&source)?;
    assert_eq!(
        drawn.path(),
        "left.cga",
        "the opposite door has a distinct model"
    );
    assert_eq!(drawn.model_field(), original.model_field());
    assert_eq!(drawn.material_field(), original.material_field());
    assert_eq!(drawn.material(), Some("door.mtl"));
    let finish = drawn.palette().ok_or("attachment finish")?;
    assert_ne!(Some(finish), original.palette());
    assert_eq!(
        Some(finish),
        selected.geometry().and_then(Geometry::palette)
    );
    let chosen = finish.candidates().next().ok_or("selected palette")?;
    let PaletteReferenceSource::Named(Some(SourceLocation::DataForge { field, .. })) =
        &chosen.selector
    else {
        return Err("expected the attachment's original palette location".into());
    };
    assert!(
        field.ends_with(".Geometry.SubGeometry[0].Geometry.Palette.RootRecord"),
        "{field}"
    );
    Ok(())
}

#[test]
fn unmatched_ambiguous_or_port_selected_attachments_keep_their_own_palette() -> TestResult {
    let ambiguous = door("right.cga")
        .geometry_variant(MODIFICATION, "other.cga", None)
        .variant_palette(FINISH, "");
    let explicit = door("right.cga")
        .geometry_variant("left", "flagged.cga", None)
        .variant_palette(BASE, "");
    for (attachment, flags, modification) in [
        (door("right.cga"), "uneditable", ""),
        (door("right.cga"), "uneditable", "Sport"),
        (ambiguous, "uneditable", MODIFICATION),
        (explicit, "left", MODIFICATION),
        (
            door("right.cga").variant_palette(FINISH, "child"),
            "uneditable",
            MODIFICATION,
        ),
    ] {
        let bytes = database(&attachment, flags, modification);
        let forge = DataForge::open(&bytes)?;
        let mut resolver = LoadoutResolver::new(&forge);
        let root = resolver.entities().find("Vehicle")?;
        let source = resolver.resolve(&root)?;
        let selected = resolver.with_vehicle_appearance().resolve(&root)?;
        assert_eq!(
            geometry(&selected)?,
            geometry(&source)?,
            "{flags} / {modification}"
        );
    }
    Ok(())
}
