// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_chunks::ChunkFile;
use p4kx_model::{CompanionError, CompanionPath, Model};
use p4kx_testkit::{TestModel, TestNode};

use super::*;
use crate::{ContainerSource, offset_transform};

fn reference(position: [f32; 3]) -> ObjectContainerRef {
    ObjectContainerRef {
        file: "a.socpak".to_owned(),
        bone: String::new(),
        position,
        rotation: [0.0; 3],
        source: ContainerSource::Vehicle,
        coordinate: None,
    }
}

fn place_room(
    anchor: Transform,
    position: [f32; 3],
    rotation: [f32; 3],
) -> Result<Transform, Box<dyn Error>> {
    let node = TestNode {
        name: "room".to_owned(),
        parent: None,
        local: anchor.rows,
        kind: 2,
    };
    let hull = TestModel::cube().with_nodes(vec![node]).helpers_only();
    let file = ChunkFile::parse(hull.cgf())?;
    let mut companions =
        |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
    let model = Model::read("hull.cgf", &file, &mut companions)?;
    let mut room = reference(position);
    room.bone = "room".to_owned();
    room.rotation = rotation;
    let mut built = EntityInterior::default();
    let placement = built.place(INTERIOR_NODE, &room, Some(&model));
    assert!(built.issues.is_empty(), "{:?}", built.issues);
    assert_eq!(placement.tile_owner, Some(placement.transform));
    Ok(placement.transform)
}

#[test]
fn a_room_repeating_its_helpers_rotation_uses_the_helper_frame_once() -> Result<(), Box<dyn Error>>
{
    let rotation = [-108.387, 0.0, 0.0];
    let anchor = offset_transform([0.0; 3], [-108.387, 0.0, 0.0002]);
    assert_eq!(place_room(anchor, [0.0; 3], rotation)?, anchor);
    Ok(())
}

#[test]
fn a_distinct_room_offset_still_follows_its_helper() -> Result<(), Box<dyn Error>> {
    let rotation = [0.0, 90.0, 0.0];
    let anchor = offset_transform([0.0; 3], rotation);
    for (shift, angles) in [([0.001, 0.0, 0.0], rotation), ([0.0; 3], [0.0, 90.0, 0.1])] {
        assert_eq!(
            place_room(anchor, shift, angles)?,
            anchor.then(&offset_transform(shift, angles)),
        );
    }
    let shift = [0.01, 0.0, 0.0];
    let translated = offset_transform(shift, [0.0; 3]);
    assert_eq!(
        place_room(translated, shift, [0.0; 3])?,
        translated.then(&translated)
    );
    Ok(())
}

#[test]
fn a_non_finite_offset_is_the_identity_and_an_issue() {
    let mut built = EntityInterior::default();

    let placed = built.place(INTERIOR_NODE, &reference([f32::NAN, 0.0, 0.0]), None);

    assert!(placed.transform.is_identity());
    assert!(placed.tile_owner.is_none());
    assert_eq!(built.issues.len(), 1);
    assert_eq!(built.issues[0].kind.code(), "invalid_offset");
}

#[test]
fn an_assembly_without_parts_still_writes_the_interior_at_the_top() {
    let empty = Assembly {
        forge_origin: None,
        paint: None,
        parts: Vec::new(),
        issues: Vec::new(),
        lod: 0,
        interior: None,
        default_material: None,
        containers: Vec::new(),
    };
    let mut interior = EntityInterior::default();
    interior.add(
        0,
        "",
        &reference([0.0; 3]),
        Transform::IDENTITY,
        Interior {
            parts: Vec::new(),
            container_sources: Vec::new(),
            issues: Vec::new(),
            lod: 0,
            containers: 0,
            default_material: None,
        },
    );

    let assembly = empty.with_interior(interior);
    let mut scene = Scene::new();
    let written = assembly
        .interior()
        .map(|interior| interior.add_to_scene(&mut scene, 0, &mut |_, _| {}));

    assert!(matches!(written, Some(Ok(()))));
    let [group] = scene.nodes() else {
        panic!("{} nodes", scene.nodes().len());
    };
    assert_eq!(group.name, INTERIOR_NODE);
    assert_eq!(group.parent, None);
}
