// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::{ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver};
use p4kx_extraction::model::Model;
use p4kx_extraction::{Archive, DataForgeEntry};

use super::{bounds, mirrored, placements};
use crate::fixtures::door_model;
use crate::scene::{IDENTITY, apply, world_transforms};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn origin_front_hinges_mirror_each_other() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for ship in ["ORIG_300i", "ORIG_315p", "ORIG_325a", "ORIG_350r"] {
        let tree = resolver.resolve(&resolver.entities().find(ship)?)?;
        let assembly = Assembly::build(&tree, &models, &AssemblyOptions::default().with_lod(1))?;
        let model = assembly
            .parts()
            .first()
            .and_then(|part| part.model())
            .ok_or("hull")?;
        let lod = model.nearest_lod(1).ok_or("hull LOD")?;
        let world = placements(&model.nodes, lod);
        let hinge = |side: &str| {
            let mesh = lod
                .meshes
                .iter()
                .find(|mesh| model.nodes[mesh.node].name == side)?;
            bounds(mesh, &world[mesh.node])
        };
        let left = hinge("lg_hinge_front_left").ok_or("missing left hinge")?;
        let right = hinge("lg_hinge_front_right").ok_or("missing right hinge")?;
        assert_eq!(lod.level, 1, "{ship}");
        assert!(mirrored(left, right), "{ship}: {left:?} vs {right:?}");
        assert!(left.min[1] > 4.0 && left.min[2] > -1.0, "{ship}: {left:?}");
    }
    Ok(())
}

fn paired_flaps() -> Model {
    let mut model = door_model();
    model.nodes.truncate(2);
    model.nodes[0].transform.rows = IDENTITY;
    let left = &mut model.nodes[1];
    left.parent = Some(0);
    left.name = "flap_left".into();
    left.transform.rows = [
        [1.0, 0.0, 0.0, -1.0],
        [0.0, 0.0, 1.0, 5.0],
        [0.0, -1.0, 0.0, 0.0],
    ];
    let mut right = left.clone();
    right.name = "flap_right".into();
    right.transform.rows = [
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0, 5.0],
        [0.0, 1.0, 0.0, 0.0],
    ];
    model.nodes.push(right);

    let lod = &mut model.lods[0];
    lod.level = 1;
    lod.meshes.truncate(1);
    let left = &mut lod.meshes[0];
    left.node = 1;
    let mut right = left.clone();
    right.node = 2;
    for (a, b) in left.positions.iter_mut().zip(&mut right.positions) {
        let [x, y, z] = *a;
        let [x, y, z] = [x * 0.125, y * 0.25, (z - 2.0) * 0.0625];
        *a = [x, 5.0 + y, -5.0 + z];
        *b = [-x, z, -y];
    }
    lod.meshes.push(right);
    model
}

#[test]
fn the_turn_includes_the_translation_and_only_moves_the_detached_mesh() {
    let model = paired_flaps();
    let world = placements(&model.nodes, &model.lods[0]);
    assert_eq!(world[0], IDENTITY);
    assert_eq!(world[2], model.nodes[2].transform.rows);
    let point = [0.25, 5.0, -5.0];
    assert_eq!(apply(&world[1], point), [-0.75, 5.0, 0.0]);
    assert_eq!(
        apply(&model.nodes[1].transform.rows, point),
        [-0.75, 0.0, -5.0]
    );
}

#[test]
fn preserve_unverified_pairs() {
    let unchanged = |mutate: fn(&mut Model)| {
        let mut model = paired_flaps();
        mutate(&mut model);
        assert_eq!(
            placements(&model.nodes, &model.lods[0]),
            world_transforms(&model.nodes)
        );
    };
    unchanged(|model| model.lods[0].level = 0);
    unchanged(|model| model.lods[0].meshes[1].influences = Some(Vec::new()));
    unchanged(|model| model.nodes[2].parent = None);
    unchanged(|model| model.nodes[2].transform.rows[1][3] += 0.1);
    unchanged(|model| model.nodes[2].transform.rows[2][1] = 2.0);
    unchanged(|model| model.lods[0].meshes[0].positions[0][2] += 1.0);
    unchanged(|model| {
        let mut duplicate = model.lods[0].meshes[1].clone();
        duplicate.node = model.nodes.len();
        model.nodes.push(model.nodes[2].clone());
        model.lods[0].meshes.push(duplicate);
    });
}

#[test]
fn a_pair_already_at_its_pivots_stays_in_place() {
    let mut model = paired_flaps();
    for point in &mut model.lods[0].meshes[0].positions {
        let [x, y, z] = *point;
        *point = [x, -z - 5.0, y - 5.0];
    }
    assert_eq!(
        placements(&model.nodes, &model.lods[0]),
        world_transforms(&model.nodes)
    );
}
