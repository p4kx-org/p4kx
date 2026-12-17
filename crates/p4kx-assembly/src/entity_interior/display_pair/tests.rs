// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::sync::Arc;

use p4kx_chunks::ChunkFile;
use p4kx_extraction::ArchiveMaterialRead;
use p4kx_model::{CompanionError, CompanionPath, MaterialStatus, Model, Transform};
use p4kx_testkit::{TestModel, TestNode};

use super::{ContainerPlacement, Interior, InteriorPartKind, missing_partner};
use crate::InteriorPart;

fn frame(y: f32, scale: f32) -> Transform {
    Transform {
        rows: [
            [scale, 0.0, 0.0, 0.0],
            [0.0, scale, 0.0, y],
            [0.0, 0.0, scale.abs(), 0.0],
        ],
    }
}

fn fixture() -> Result<Interior, Box<dyn Error>> {
    let node = |kind, parent| TestNode {
        name: format!("node_{kind}"),
        parent,
        local: Transform::IDENTITY.rows,
        kind,
    };
    let cube = TestModel::cube()
        .with_nodes(vec![node(2, None), node(0, Some(0))])
        .single_file();
    let file = ChunkFile::parse(cube.cgf())?;
    let mut companions =
        |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
    let model = Arc::new(Model::read("cube.cgf", &file, &mut companions)?);
    let materials = Arc::new(ArchiveMaterialRead::unobserved(MaterialStatus::Unnamed));
    let part = |name: &str, kind: InteriorPartKind, parent, local| InteriorPart {
        name: name.to_owned(),
        kind,
        parent,
        local,
        world: local,
        model_path: kind.has_model().then(|| format!("{name}.cgf")),
        model: kind.has_model().then(|| Arc::clone(&model)),
        model_archive_sources: Arc::default(),
        materials: Arc::clone(&materials),
        palette: None,
        light: None,
        light_placement: None,
    };
    let placed = |name, y, scale| part(name, InteriorPartKind::Model, Some(1), frame(y, scale));
    let screen = |y, scale| placed("ui_screen_16x9_a", y, scale);
    Ok(Interior {
        parts: vec![
            part(
                "room",
                InteriorPartKind::Container,
                None,
                Transform::IDENTITY,
            ),
            part(
                "stream",
                InteriorPartKind::Stream,
                Some(0),
                Transform::IDENTITY,
            ),
            screen(40.0, -1.0),
            screen(-0.5, 0.125),
            screen(0.5, -0.125),
            screen(7.5, 0.125),
            placed("cor_ceiling_vent_monitor_a", 0.0, 0.5),
            placed("cor_ceiling_vent_monitor_b", 8.0, 0.5),
        ],
        container_sources: Vec::new(),
        issues: Vec::new(),
        lod: 0,
        containers: 1,
        default_material: None,
    })
}

#[test]
fn only_a_vehicle_reuses_the_local_pair_and_keeps_the_same_sources() -> Result<(), Box<dyn Error>> {
    let mut room = fixture()?;
    let mut placement = ContainerPlacement {
        transform: Transform::IDENTITY,
        tile_owner: None,
        helper_node: None,
    };
    placement.align_displays(&mut room);
    let source = room
        .parts()
        .get(2)
        .ok_or("missing detached display")?
        .clone();
    assert_eq!(
        source.local,
        frame(40.0, -1.0),
        "standalone container moved"
    );
    placement.tile_owner = Some(placement.transform);
    placement.align_displays(&mut room);
    let repaired = room.parts().get(2).ok_or("missing repaired display")?;
    assert_eq!(repaired.local, frame(8.5, -0.125), "wrong slot or size");
    assert_eq!(
        repaired.world, repaired.local,
        "inconsistent stream placement"
    );
    assert_eq!(repaired.parent, source.parent, "changed parent");
    assert!(
        Arc::ptr_eq(&source.materials, &repaired.materials),
        "replaced material"
    );
    assert!(
        Arc::ptr_eq(
            &source.model_archive_sources,
            &repaired.model_archive_sources
        ),
        "replaced model sources"
    );
    assert!(
        missing_partner(&room).is_none(),
        "two complete pairs admit no further repair"
    );
    Ok(())
}

#[test]
fn incomplete_or_competing_evidence_never_moves_a_screen() -> Result<(), Box<dyn Error>> {
    let room = fixture()?;
    let mut crowded = room.clone();
    crowded
        .parts
        .push(room.parts().get(3).ok_or("missing anchor")?.clone());
    assert!(
        missing_partner(&crowded).is_none(),
        "ambiguous fifth display"
    );
    for (index, replacement, reason) in [
        (2, frame(40.0, 1.0), "wrong relative rotation"),
        (2, frame(40.0, -0.125), "small remote display"),
        (2, frame(4.0, -1.0), "nearby large display"),
        (4, frame(-0.5, -0.125), "overlapping partners"),
        (5, frame(7.5, 0.124), "different scale"),
        (5, frame(8.5, 0.125), "target outside mount"),
        (7, frame(0.0, 0.5), "overlapping mounts"),
    ] {
        let mut other = room.clone();
        let part = other.parts.get_mut(index).ok_or("missing part")?;
        part.local = replacement;
        part.world = replacement;
        assert!(missing_partner(&other).is_none(), "{reason}");
    }
    Ok(())
}
