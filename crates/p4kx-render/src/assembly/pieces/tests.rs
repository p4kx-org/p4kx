// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{
    ArchiveModels, Assembly, AssemblyOptions, EntityInterior, InteriorForge, InteriorOptions,
    InteriorWatch, LoadoutResolver,
};
use p4kx_extraction::{Archive, DataForgeEntry, GlbOptions};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::gltf::Node;
use p4kx_testkit::{
    ArchiveBuilder, ENTITY_CLASS_ROOM_CLASS, ENTITY_INTERIOR_CLASS, LANDING_GEAR_SHIP, check_glb,
    entity_class_room_entries, entity_interior_entries, landing_gear_entries,
};

use super::pieces_of;
use crate::assembly::{AssemblyScene, BuildOptions, Hooks};

type Matrix = [[f32; 4]; 4];

fn multiply(parent: &Matrix, child: &Matrix) -> Matrix {
    std::array::from_fn(|column| {
        std::array::from_fn(|row| {
            (0..4)
                .map(|k| parent[k][row] * child[column][k])
                .sum::<f32>()
        })
    })
}

fn apply(matrix: &Matrix, point: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| {
        matrix[3][row]
            + (0..3)
                .map(|column| matrix[column][row] * point[column])
                .sum::<f32>()
    })
}

fn collect(node: &Node<'_>, parent: &Matrix, out: &mut Vec<(String, Matrix)>) {
    let world = multiply(parent, &node.transform().matrix());
    out.push((node.name().unwrap_or_default().to_owned(), world));
    for child in node.children() {
        collect(&child, &world, out);
    }
}

fn y_up([x, y, z]: [f32; 3]) -> [f32; 3] {
    [x, z, -y]
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
}

fn sample(entries: Vec<p4kx_testkit::TestEntry>, class: &str) -> Assembly {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("Data.p4k");
    entries
        .into_iter()
        .fold(ArchiveBuilder::new(), ArchiveBuilder::entry)
        .write_to(&path)
        .expect("the Archive is written");
    let archive = Archive::open(&path).expect("the Archive opens");
    let entry = DataForgeEntry::read(&archive).expect("a DataForge");
    let forge = entry.open().expect("it opens");
    let mut resolver = LoadoutResolver::new(&forge);
    let record = resolver.entities().find(class).expect("the Entity");
    let tree = resolver.resolve(&record).expect("its Loadout");
    let models = ArchiveModels::new(&archive);
    let hull = Assembly::build(&tree, &models, &AssemblyOptions::default()).expect("the hull");
    let interior = EntityInterior::build(&archive, &hull, &tree, &InteriorOptions::default())
        .expect("the Interior");
    hull.with_interior(interior)
}

fn build_scene(assembly: &Assembly, materials: ModelMaterials) -> AssemblyScene {
    AssemblyScene::build(
        assembly,
        &BuildOptions {
            materials,
            textures: None,
        },
        &Hooks {
            cancelled: &|| false,
            progress: &|_| {},
        },
    )
    .expect("the scene")
}

#[test]
fn helper_only_models_keep_their_children_without_a_render_failure() {
    let assembly = sample(p4kx_testkit::static_relay_entries(), "TEST_Relay");
    let scene = build_scene(&assembly, ModelMaterials::Colours);
    assert_eq!(scene.parts().len(), 2);
    assert_eq!(scene.parts()[0].triangles(), 0);
    assert!(scene.parts()[1].triangles() > 0);
    assert_eq!(scene.parts()[1].parent(), Some(0));
    assert_eq!(scene.left().parts, 0);
}

#[test]
fn panels_and_fill_reach_the_room_and_leave_the_hull_unlit() {
    let assembly = sample(
        p4kx_testkit::entity_lit_room_entries(),
        p4kx_testkit::ENTITY_LIT_ROOM_CLASS,
    );
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let scene = build_scene(&assembly, mode);
        let mut found = [false; 2];
        for draw in scene.draws() {
            if scene.parts()[draw.part].is_interior() {
                assert!(draw.lighting[0][3] > 0.0);
                assert!(draw.lighting[4][3] > 0.0);
                found[0] = true;
            } else {
                assert_eq!(draw.lighting, [[0.0; 4]; 6]);
                found[1] = true;
            }
        }
        assert_eq!(found, [true; 2]);
    }
}

#[test]
fn a_piece_of_the_interior_lies_where_the_glb_node_of_its_part_lies() {
    let assembly = sample(entity_interior_entries(), ENTITY_INTERIOR_CLASS);
    let mut bytes = Vec::new();
    assembly
        .write_glb(&GlbOptions::default(), &mut bytes)
        .expect("the GLB");
    let glb = check_glb(&bytes).expect("a valid GLB");
    let mut nodes = Vec::new();
    let identity: Matrix = std::array::from_fn(|c| std::array::from_fn(|r| f32::from(c == r)));
    for scene in glb.document.scenes() {
        for root in scene.nodes() {
            collect(&root, &identity, &mut nodes);
        }
    }

    let pieces = pieces_of(&assembly);
    let sizes: Vec<usize> = assembly
        .interior()
        .expect("an Interior")
        .containers()
        .iter()
        .map(|container| container.interior().parts().len())
        .collect();
    let mut compared = 0;
    let mut start = pieces
        .iter()
        .filter(|piece| piece.interior_anchor.is_none())
        .count();
    for (at, size) in sizes.iter().enumerate().take(2) {
        let slice = &pieces[start..start + size];
        start += size;
        for piece in slice {
            let name = piece.name.trim_start_matches("Interior/");
            let same = |other: &&crate::assembly::pieces::Piece<'_>| {
                other.name.trim_start_matches("Interior/") == name
            };
            if piece.model.is_none() || slice.iter().filter(same).count() != 1 {
                continue;
            }
            let Some((_, matrix)) = nodes.iter().filter(|(node, _)| node == name).nth(at) else {
                continue;
            };
            compare(piece, matrix, name);
            compared += 1;
        }
    }
    assert!(compared >= 4, "{compared} parts with a node of their own");
    assert!(
        pieces
            .iter()
            .any(|piece| piece.interior_anchor.is_some() && piece.world[1][3].abs() > 1.0),
        "a placement that moves the rooms away from the hull's origin"
    );
}

fn class_room(with_forge: bool) -> Assembly {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("Data.p4k");
    entity_class_room_entries()
        .into_iter()
        .fold(ArchiveBuilder::new(), ArchiveBuilder::entry)
        .write_to(&path)
        .expect("the Archive is written");
    let archive = Archive::open(&path).expect("the Archive opens");
    let entry = DataForgeEntry::read(&archive).expect("a DataForge");
    let forge = entry.open().expect("it opens");
    let mut resolver = LoadoutResolver::new(&forge);
    let record = resolver
        .entities()
        .find(ENTITY_CLASS_ROOM_CLASS)
        .expect("the Entity");
    let tree = resolver.resolve(&record).expect("its Loadout");
    let models = ArchiveModels::new(&archive);
    let hull = Assembly::build(&tree, &models, &AssemblyOptions::default()).expect("the hull");
    let classes = InteriorForge::new(&forge);
    let interior = EntityInterior::build_with(
        &archive,
        &hull,
        &tree,
        &InteriorOptions::default(),
        &InteriorWatch::none(),
        with_forge.then_some(&classes),
    )
    .expect("the Interior");
    hull.with_interior(interior)
}

#[test]
fn the_pieces_and_the_picture_of_the_interior_take_the_palette_of_their_part() {
    let tinted = class_room(true);
    let plain = class_room(false);

    let pieces = pieces_of(&tinted);
    let door = pieces
        .iter()
        .find(|piece| piece.name == "Interior/door")
        .expect("the door");
    assert_eq!(
        door.palette.map(|palette| palette.name.as_str()),
        Some("p_door")
    );
    assert!(
        pieces_of(&plain)
            .iter()
            .all(|piece| piece.interior_anchor.is_none() || piece.palette.is_none())
    );
    let red = |scene: &AssemblyScene| {
        scene.items().iter().any(|item| {
            item.colour[..3]
                .iter()
                .zip([1.0, 0.0, 0.0])
                .all(|(a, b)| (a - b).abs() < 1e-3)
        })
    };
    let build = |assembly: &Assembly| build_scene(assembly, ModelMaterials::Colours);
    assert!(
        red(&build(&tinted)),
        "the door is drawn in the colour of p_door"
    );
    assert!(!red(&build(&plain)));
}

fn compare(piece: &crate::assembly::pieces::Piece<'_>, matrix: &Matrix, name: &str) {
    for probe in [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
        let viewer: [f32; 3] = std::array::from_fn(|row| {
            piece.world[row][3]
                + (0..3)
                    .map(|column| piece.world[row][column] * probe[column])
                    .sum::<f32>()
        });
        assert!(
            close(apply(matrix, y_up(probe)), y_up(viewer)),
            "{name} at {probe:?}: the file puts it at {:?}, the view at {:?}",
            apply(matrix, y_up(probe)),
            y_up(viewer)
        );
    }
}

#[test]
fn a_landing_gear_is_a_piece_below_its_entity_at_the_world_of_its_bone() {
    let dir = tempfile::tempdir().expect("a folder");
    let path = dir.path().join("Data.p4k");
    landing_gear_entries()
        .into_iter()
        .fold(ArchiveBuilder::new(), ArchiveBuilder::entry)
        .write_to(&path)
        .expect("the Archive is written");
    let archive = Archive::open(&path).expect("the Archive opens");
    let entry = DataForgeEntry::read(&archive).expect("a DataForge");
    let forge = entry.open().expect("it opens");
    let mut resolver = LoadoutResolver::new(&forge);
    let record = resolver
        .entities()
        .find(LANDING_GEAR_SHIP)
        .expect("the Entity");
    let tree = resolver.resolve(&record).expect("its Loadout");
    let models = ArchiveModels::new(&archive);
    let assembly =
        Assembly::build(&tree, &models, &AssemblyOptions::default()).expect("the Assembly");

    let pieces = pieces_of(&assembly);

    let gear = pieces
        .iter()
        .find(|piece| piece.name == "landing_gear/hardpoint_gear_front")
        .expect("the gear piece");
    assert_eq!(gear.parent, Some(0));
    assert!(gear.model.is_some(), "the gear is drawn");
    assert_eq!(gear.world[0][3], 5.0, "at the bone of the ship's model");
}

#[test]
fn repeated_containers_share_the_same_archive_mesh_at_distinct_placements() {
    let assembly = sample(entity_interior_entries(), ENTITY_INTERIOR_CLASS);
    let pieces = pieces_of(&assembly);
    let mut rooms = pieces
        .iter()
        .filter(|piece| piece.name == "Interior/lodded");
    let first = rooms.next().expect("a model in the first room");
    let second = rooms.next().expect("a model in the second room");
    assert_ne!(first.world, second.world);
    assert!(
        std::ptr::eq(
            first.model.expect("first room model"),
            second.model.expect("second room model"),
        ),
        "one shared upload for the same archive entry"
    );
}
