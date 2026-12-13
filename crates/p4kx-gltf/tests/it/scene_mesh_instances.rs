// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, Transform};
use p4kx_testkit::gltf::scene::Node;
use p4kx_testkit::{
    CUBE_MESH_OFFSET, CheckedGlb, TestModel, TestMtl, TestMtlMaterial, TestNode, TestSubmesh,
};

use super::{LIBRARY, TestResult, companions, node_named, read, translation, write};
use crate::{rig, scene_support};

const NO_DRAW: u32 = 0x0400;

#[test]
fn a_reused_mesh_does_not_shift_the_next_mesh_or_fill_a_hidden_node() -> TestResult {
    let panel = |material_id, index_count| {
        read(&TestModel::cube().with_submeshes(vec![TestSubmesh {
            material_id,
            node: 1,
            first_index: 0,
            index_count,
            first_vertex: 0,
            vertex_count: 4,
        }]))
    };
    let triangle = panel(1, 3)?;
    let square = panel(2, 6)?;
    let filtered = panel(3, 3)?;
    let surfaces = materials();
    let placements = [
        ("first", 1.0, &triangle, Some((0, 3))),
        ("copy", 2.0, &triangle, Some((0, 3))),
        ("distinct", 3.0, &square, Some((1, 6))),
        ("filtered", 4.0, &filtered, None),
    ];
    let mut scene = Scene::new();
    for (name, y, model, _) in placements {
        scene.push(
            SceneNode::new(name, None, translation(0.0, y, 0.0))
                .with_part(ScenePart::new(model, &surfaces)),
        )?;
    }

    let (glb, summary) = write(&scene, GlbOptions::default())?;
    assert_eq!(glb.document.meshes().len(), 2, "two distinct panels");
    assert_eq!(summary.shared_meshes, 1, "one reused triangle");
    assert_eq!(summary.hidden_primitives, 1, "one filtered panel");
    for (name, y, _, expected) in placements {
        let mount = node_named(&glb, name)?;
        assert_eq!(mount.transform().decomposed().0, [0.0, 0.0, -y], "{name}");
        let node = mount
            .children()
            .flat_map(|root| root.children())
            .find(|child| child.name() == Some("cube_mesh"))
            .ok_or("missing geometry node")?;
        assert_eq!(node.transform().decomposed().0, CUBE_MESH_OFFSET, "{name}");
        let actual = if let Some(mesh) = node.mesh() {
            let mut primitives = mesh.primitives();
            assert_eq!(primitives.len(), 1, "one surface on {name}");
            let indices = primitives
                .next()
                .and_then(|primitive| primitive.indices())
                .ok_or("missing panel indices")?;
            Some((mesh.index(), indices.count()))
        } else {
            None
        };
        assert_eq!(actual, expected, "mesh index and index count for {name}");
    }
    Ok(())
}

#[test]
fn hidden_skinned_parent_keeps_its_placement_and_drawable_child() -> TestResult {
    let skeleton = rig::skeleton_model(&rig::body())?;
    let parent = rig::piece_model(&TestModel::two_bone_skin())?;
    let child = scene_support::read_cube()?;
    let file = TestMtl::single(&TestMtlMaterial::new("proxy").shader("NoDraw")).cryxml();
    let hidden = MaterialStatus::load(
        Some(LIBRARY),
        &mut companions(&TestModel::cube(), Some(file)),
    );
    let visible = MaterialStatus::Unnamed;
    let mut scene = Scene::new().with_skeleton(&skeleton.bones);
    let lift = scene.push(
        SceneNode::new("lift", None, translation(1.0, 2.0, 3.0))
            .with_part(ScenePart::new(&parent, &hidden)),
    )?;
    scene.push(
        SceneNode::new("platform", Some(lift), translation(0.0, 0.0, 4.0))
            .with_part(ScenePart::new(&child, &visible)),
    )?;

    let (glb, summary) = write(&scene, GlbOptions::default())?;
    assert!(
        summary.hidden_primitives > 0,
        "the parent had geometry before filtering"
    );
    assert_eq!(glb.document.skins().len(), 0, "no skin survives the filter");
    check_lift_hierarchy(&glb)
}

fn check_lift_hierarchy(glb: &CheckedGlb) -> TestResult {
    let lift = node_named(glb, "lift")?;
    assert_eq!(
        lift.transform().decomposed().0,
        [1.0, 3.0, -2.0],
        "lift placement"
    );
    let platform = node_named(glb, "platform")?;
    assert_eq!(
        platform.transform().decomposed().0,
        [0.0, 4.0, 0.0],
        "child placement"
    );
    assert!(
        lift.children().any(|node| node.index() == platform.index()),
        "the platform still follows the lift",
    );
    let mesh = platform
        .children()
        .flat_map(|root| root.children())
        .find_map(|node| node.mesh())
        .ok_or("drawable platform mesh below the child placement")?;
    assert_eq!(
        glb.document.meshes().len(),
        1,
        "only the platform has a mesh"
    );
    assert!(
        mesh.primitives().next().is_some(),
        "the mesh has drawable primitives"
    );
    assert!(
        lift.children().any(|node| node.index() != platform.index()
            && node.mesh().is_none()
            && node.skin().is_none()),
        "the filtered model remains a plain transform node",
    );
    Ok(())
}

#[test]
fn repeated_multipart_mounts_keep_their_own_meshes_and_drop_empty_primitives() -> TestResult {
    let weapon = read(&multipart((3, 6)))?;
    let other = read(&multipart((6, 3)))?;
    let materials = materials();
    let mut scene = Scene::new();
    let hull = scene.push(SceneNode::new("hull", None, Transform::IDENTITY))?;
    for (name, x, model) in [
        ("left", -2.0, &weapon),
        ("centre", 0.0, &other),
        ("right", 2.0, &weapon),
    ] {
        scene.push(
            SceneNode::new(name, Some(hull), translation(x, 0.0, 0.0))
                .with_part(ScenePart::new(model, &materials)),
        )?;
    }
    let (glb, summary) = write(&scene, GlbOptions::default())?;
    assert_eq!(
        summary.meshes, 4,
        "each of two distinct models owns two meshes"
    );
    assert_eq!(summary.shared_meshes, 2, "only duplicates share each mesh");
    let left = mount_meshes(&node_named(&glb, "left")?, [3, 6])?;
    let centre = mount_meshes(&node_named(&glb, "centre")?, [6, 3])?;
    let right = node_named(&glb, "right")?;
    assert_eq!(
        right.transform().decomposed().0,
        [2.0, 0.0, 0.0],
        "mesh sharing keeps the second mount at its own translation"
    );
    assert_eq!(mount_meshes(&right, [3, 6])?, left, "reuse by model node");
    assert_ne!(left[0], left[1], "body and barrel have distinct meshes");
    assert!(
        centre.into_iter().all(|index| !left.contains(&index)),
        "the middle placement has identical node names and different geometry"
    );
    Ok(())
}

fn multipart((body_indices, barrel_indices): (u32, u32)) -> TestModel {
    let nodes = ["model", "body", "barrel", "hidden"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| TestNode {
            name: name.to_owned(),
            parent: (index != 0).then_some(0),
            local: Transform::IDENTITY.rows,
            kind: if index == 0 { 2 } else { 0 },
        })
        .collect();
    let row = |node, first_index, index_count| TestSubmesh {
        material_id: node,
        node,
        first_index,
        index_count,
        first_vertex: 0,
        vertex_count: 24,
    };
    TestModel::cube().with_nodes(nodes).with_submeshes(vec![
        row(2, body_indices, barrel_indices),
        row(3, body_indices + barrel_indices, 3),
        row(1, 0, body_indices),
    ])
}

fn materials() -> MaterialStatus {
    let file = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        TestMtlMaterial::new("body"),
        TestMtlMaterial::new("barrel"),
        TestMtlMaterial::new("hidden").flags(NO_DRAW),
    ])
    .cryxml();
    MaterialStatus::load(
        Some(LIBRARY),
        &mut companions(&TestModel::cube(), Some(file)),
    )
}

fn mount_meshes(
    mount: &Node<'_>,
    [body, barrel]: [usize; 2],
) -> Result<[usize; 2], Box<dyn Error>> {
    let model = mount.children().next().ok_or("mounted model root")?;
    let node = |name| {
        model
            .children()
            .find(|node| node.name() == Some(name))
            .ok_or("mounted model child")
    };
    assert!(node("hidden")?.mesh().is_none(), "retain the meshless node");
    let index = |name, count| -> Result<usize, Box<dyn Error>> {
        let mesh = node(name)?.mesh().ok_or("mesh for drawable node")?;
        let mut primitives = mesh.primitives();
        assert_eq!(primitives.len(), 1, "one primitive in {name}");
        let indices = primitives
            .next()
            .and_then(|primitive| primitive.indices())
            .ok_or("primitive indices")?;
        assert_eq!(indices.count(), count, "geometry bound to {name}");
        Ok(mesh.index())
    };
    Ok([index("body", body)?, index("barrel", barrel)?])
}
