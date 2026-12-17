// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Local-space recovery of rigid companion meshes against authored node bounds.

#[path = "lod_mirrored.rs"]
mod mirrored;
#[path = "lod_reference.rs"]
mod reference;

use std::error::Error;

use p4kx_chunks::{ChunkFile, ivo};
use p4kx_model::{CompanionError, CompanionPath, LodSelection, Model, NmcFrameField, NmcFrames};
use p4kx_testkit::{TestModel, TestNode, TestNormals, TestSkeleton, TestSubmesh};

type TestResult = Result<(), Box<dyn Error>>;
const ROTATED: [[f32; 4]; 3] = [
    [0.0, -1.0, 0.0, 10.0],
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];
const BOUNDS: [f32; 6] = [8.0, -2.0, 0.0, 12.0, 2.0, 4.0];

fn write_words(bytes: &mut [u8], offset: usize, words: &[f32]) -> TestResult {
    let field = bytes
        .get_mut(offset..offset + size_of_val(words))
        .ok_or("NMC field")?;
    for (out, value) in field.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        out.copy_from_slice(&value.to_le_bytes());
    }
    Ok(())
}

fn set_frame(
    bytes: &mut [u8],
    node: usize,
    matrix: Option<[[f32; 4]; 3]>,
    bounds: [f32; 6],
) -> TestResult {
    let file = ChunkFile::parse(&*bytes)?;
    let (index, chunk) = file.chunks_of(ivo::NODE_MESH_COMBO).next().ok_or("NMC")?;
    let frames = NmcFrames::read(file.chunk_data(index).ok_or("rows")?)?;
    let frame = frames.frame(node).ok_or("mesh node")?;
    let matrix_at =
        usize::try_from(chunk.offset() + frame.range(NmcFrameField::CompanionMatrix).start)?;
    let bounds_at = usize::try_from(chunk.offset() + frame.range(NmcFrameField::GeometryType).end)?;
    if let Some(matrix) = matrix {
        write_words(bytes, matrix_at, matrix.as_flattened())?;
    }
    write_words(bytes, bounds_at, &bounds)
}

fn read_file(
    cube: &TestModel,
    bytes: Vec<u8>,
    companion: &str,
    selection: LodSelection,
) -> Result<Model, Box<dyn Error>> {
    let file = ChunkFile::parse(bytes)?;
    let mut resolver = |request: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> {
        Ok(match request {
            CompanionPath::Sibling(name) if name == "cube.cgfm" || name == companion => {
                Some(cube.cgfm())
            }
            _ => None,
        })
    };
    Ok(Model::read_with(
        "cube.cgf",
        &file,
        &mut resolver,
        selection,
    )?)
}

fn read(
    cube: &TestModel,
    matrix: [[f32; 4]; 3],
    bounds: [f32; 6],
    selection: LodSelection,
) -> Result<Model, Box<dyn Error>> {
    let mut bytes = cube.cgf();
    set_frame(&mut bytes, 1, Some(matrix), bounds)?;
    read_file(cube, bytes, "cube_lod1.cgfm", selection)
}

#[test]
fn disjoint_lod_recovers_positions_normals_and_tangents_once() -> TestResult {
    let cube = TestModel::cube()
        .with_normals(TestNormals::Compressed)
        .with_mirrored_tangents();
    let model = read(&cube, ROTATED, BOUNDS, LodSelection::All)?;
    let [base, level] = model.lods.as_slice() else {
        return Err("two levels".into());
    };
    let source = base.meshes.first().ok_or("base")?;
    let mesh = level.meshes.first().ok_or("LOD1")?;
    let normals = source.normals.as_deref().ok_or("base normals")?;
    let tangents = source.tangents.as_deref().ok_or("base tangents")?;
    let expected: Vec<_> = source
        .positions
        .iter()
        .map(|&[x, y, z]| [10.0 - y, x, z])
        .collect();
    assert_eq!(mesh.positions, expected);
    let expected: Vec<_> = normals.iter().map(|&[x, y, z]| [-y, x, z]).collect();
    assert_eq!(mesh.normals.as_deref(), Some(expected.as_slice()));
    let expected: Vec<_> = tangents.iter().map(|&[x, y, z, w]| [-y, x, z, w]).collect();
    assert_eq!(mesh.tangents.as_deref(), Some(expected.as_slice()));
    assert_eq!(mesh.uvs, source.uvs);
    assert_eq!(mesh.indices, source.indices);
    assert_eq!(mesh.source, source.source);
    let approximate = [8.007, -2.0, 0.0, 12.0, 2.0, 4.0];
    let only = read(&cube, ROTATED, approximate, LodSelection::Only(1))?;
    assert_eq!(only.lods.first(), Some(level));
    assert_eq!(only.nodes, model.nodes);
    let fallback = read(&cube, ROTATED, BOUNDS, LodSelection::OnlyOrBase(2))?;
    assert_eq!(fallback.lods.first().ok_or("fallback")?.meshes, base.meshes);
    Ok(())
}

#[test]
fn weighted_vertices_stay_in_the_skeleton_frame() -> TestResult {
    let cube = TestModel::cube().with_skeleton(&TestSkeleton::two_bones());
    let vertices = cube.vertices().len();
    let skin = cube.with_bone_map(false, vec![vec![(0, 255)]; vertices]);
    let model = read(&skin, ROTATED, BOUNDS, LodSelection::All)?;
    let [base, level] = model.lods.as_slice() else {
        return Err("two levels".into());
    };
    let source = base.meshes.first().ok_or("base")?;
    let mesh = level.meshes.first().ok_or("LOD1")?;
    assert!(mesh.influences.is_some());
    assert_eq!(source.positions, mesh.positions);
    Ok(())
}

#[test]
fn ambiguous_or_non_rigid_frames_leave_the_lod_alone() -> TestResult {
    let [_, y, z] = ROTATED;
    for (matrix, bounds) in [
        (
            [[0.0, -1.0, 0.0, 3.0], y, z],
            [1.0, -2.0, 0.0, 5.0, 2.0, 4.0],
        ),
        (ROTATED, [8.0, -2.0, 0.0, 12.0, 2.0, 4.02]),
        (
            [[0.0, -2.0, 0.0, 10.0], y, z],
            [6.0, -2.0, 0.0, 14.0, 2.0, 4.0],
        ),
        ([[0.0, 1.0, 0.0, 10.0], y, z], BOUNDS),
        (ROTATED, [f32::NAN, -2.0, 0.0, 12.0, 2.0, 4.0]),
        (ROTATED, [0.0; 6]),
    ] {
        let model = read(&TestModel::cube(), matrix, bounds, LodSelection::All)?;
        let [base, level] = model.lods.as_slice() else {
            return Err("two levels".into());
        };
        let source = base.meshes.first().ok_or("base")?;
        let mesh = level.meshes.first().ok_or("LOD1")?;
        assert_eq!(source.positions, mesh.positions, "{matrix:?} {bounds:?}");
        assert_eq!(source.normals, mesh.normals);
        assert_eq!(source.tangents, mesh.tangents);
    }
    Ok(())
}

const PANEL_BOUNDS: [f32; 6] = [-2.0, -2.0, 0.008, 2.0, 2.0, 0.026];

fn panel_model(material_id: u16, upper: f32, lower: f32) -> TestModel {
    let node = |name: &str, z| TestNode {
        name: name.to_owned(),
        parent: None,
        local: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, z],
        ],
        kind: 0,
    };
    let face = |node: u16, material_id| TestSubmesh {
        material_id,
        node,
        first_index: u32::from(node) * 6,
        index_count: 6,
        first_vertex: u32::from(node) * 4,
        vertex_count: 4,
    };
    TestModel::cube()
        .with_nodes(vec![node("upper", upper), node("lower", lower)])
        .with_submeshes(vec![face(0, 1), face(1, material_id)])
}

fn panels(material_id: u16, second_bounds: [f32; 6], offset: f32) -> Result<Model, Box<dyn Error>> {
    let cube = panel_model(material_id, offset, 0.0);
    let mut bytes = cube.cgf();
    set_frame(&mut bytes, 0, None, PANEL_BOUNDS)?;
    set_frame(&mut bytes, 1, None, second_bounds)?;
    read_file(&cube, bytes, "cube_lod2.cgfm", LodSelection::Only(2))
}

#[test]
fn a_newly_corrected_mesh_is_not_an_independent_reference() -> TestResult {
    let cube = panel_model(1, -13.992, -10.0).moved([0.0, 0.0, 10.0]);
    let mut bytes = cube.cgf();
    let close = [-2.0, -2.0, 0.008, 2.0, 2.0, 0.017];
    set_frame(&mut bytes, 0, None, close)?;
    set_frame(&mut bytes, 1, None, PANEL_BOUNDS)?;
    let model = read_file(&cube, bytes, "cube_lod2.cgfm", LodSelection::Only(2))?;
    let [first, second] = model.lods.first().ok_or("level")?.meshes.as_slice() else {
        return Err("two panels".into());
    };
    assert!(
        first
            .positions
            .iter()
            .all(|[_, _, z]| (z - 0.008).abs() < 1e-5)
    );
    assert!(
        second
            .positions
            .iter()
            .all(|[_, _, z]| (z - 10.0).abs() < 1e-5)
    );
    Ok(())
}

#[test]
fn matching_geometry_confirms_a_simplified_panel_outside_the_face_tolerance() -> TestResult {
    let model = panels(1, PANEL_BOUNDS, -4.0)?;
    let [panel, reference] = model.lods.first().ok_or("level")?.meshes.as_slice() else {
        return Err("two panels".into());
    };
    assert!(
        panel
            .positions
            .iter()
            .all(|[_, _, z]| z.abs() < f32::EPSILON)
    );
    assert!(
        reference
            .positions
            .iter()
            .all(|[_, _, z]| z.abs() < f32::EPSILON)
    );
    Ok(())
}

#[test]
fn a_different_material_box_or_projected_shape_cannot_confirm_a_placement() -> TestResult {
    let oversized = [-2.5, -2.0, 0.008, 2.5, 2.0, 0.026];
    for model in [
        panels(2, PANEL_BOUNDS, -4.0)?,
        panels(1, oversized, -4.0)?,
        panels(1, PANEL_BOUNDS, -3.975)?,
    ] {
        let panel = model
            .lods
            .first()
            .and_then(|lod| lod.meshes.first())
            .ok_or("panel")?;
        assert!(
            panel
                .positions
                .iter()
                .all(|[_, _, z]| (z - 4.0).abs() < f32::EPSILON)
        );
    }
    Ok(())
}
