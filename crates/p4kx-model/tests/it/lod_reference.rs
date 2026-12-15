// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{LodSelection, Model, TestResult, TestSubmesh, panel_model, read_file, set_frame};

fn panels(offset: f32, uv: [f32; 2]) -> Result<Model, Box<dyn std::error::Error>> {
    let source = panel_model(1, 0.0, 0.0)
        .with_submeshes(vec![
            TestSubmesh {
                material_id: 1,
                node: 0,
                first_index: 0,
                index_count: 6,
                first_vertex: 0,
                vertex_count: 11,
            },
            TestSubmesh {
                material_id: 1,
                node: 1,
                first_index: 6,
                index_count: 6,
                first_vertex: 4,
                vertex_count: 4,
            },
        ])
        .with_indices(vec![0, 1, 2, 0, 10, 3, 4, 5, 6, 4, 6, 7])
        .with_uv(10, [0.75, 0.75])
        .with_uv(2, uv);
    let mut bytes = source.cgf();
    let bounds = [-2., -2., -0.002, 2., 2., 0.002];
    let frame = |x| [[1., 0., 0., x], [0., 1., 0., 0.], [0., 0., 1., 0.]];
    set_frame(&mut bytes, 0, Some(frame(-10.)), bounds)?;
    set_frame(&mut bytes, 1, Some(frame(offset)), bounds)?;
    read_file(&source, bytes, "cube_lod2.cgfm", LodSelection::All)
}

#[test]
fn mirrored_frames_and_unique_uvs_confirm_a_different_triangulation() -> TestResult {
    let model = panels(10., [1., 1.])?;
    let [base, level] = model.lods.as_slice() else {
        return Err("levels".into());
    };
    let [raw, other] = base.meshes.as_slice() else {
        return Err("base".into());
    };
    let [aligned, reference] = level.meshes.as_slice() else {
        return Err("LOD2".into());
    };
    assert_ne!(raw.indices, reference.indices);
    assert_eq!(aligned.positions.len(), reference.positions.len() + 1);
    assert_eq!(aligned.indices, raw.indices);
    assert_eq!(aligned.uvs, raw.uvs);
    assert_eq!(aligned.source, raw.source);
    assert_eq!(reference.positions, other.positions);
    for (&[x, y, _], &[u, v, z]) in raw.positions.iter().zip(&aligned.positions) {
        assert!((u + x).abs() < 0.001);
        assert!((v + y).abs() < 0.001);
        assert!(z.abs() < 0.001);
    }
    Ok(())
}

#[test]
fn different_triangulations_require_mirrored_frames_and_complete_uv_support() -> TestResult {
    for model in [panels(10.02, [1., 1.])?, panels(10., [0.5, 0.5])?] {
        let [base, level] = model.lods.as_slice() else {
            return Err("levels".into());
        };
        let raw = base.meshes.first().ok_or("base")?;
        let kept = level.meshes.first().ok_or("LOD2")?;
        assert_eq!(raw.positions, kept.positions);
    }
    Ok(())
}

fn translated(second: f32, origin: f32) -> Result<Model, Box<dyn std::error::Error>> {
    let source = panel_model(1, 1., origin)
        .moved([0.0, 6.0, 0.0])
        .with_indices(vec![0, 1, 3, 1, 2, 3, 4, 5, 6, 4, 6, 7]);
    let mut bytes = source.cgf();
    set_frame(&mut bytes, 0, None, [-2., 9., -0.002, 2., 13., 0.002])?;
    set_frame(&mut bytes, 1, None, [-2., 4., -0.002, second, 8., 0.002])?;
    read_file(&source, bytes, "cube_lod2.cgfm", LodSelection::All)
}

#[test]
fn parallel_frames_and_shifted_mirror_planes_confirm_translation_only() -> TestResult {
    let model = translated(2., 1.)?;
    let [base, level] = model.lods.as_slice() else {
        return Err("levels".into());
    };
    let raw = base.meshes.first().ok_or("base")?;
    let aligned = level.meshes.first().ok_or("LOD2")?;
    assert_eq!(raw.normals, aligned.normals);
    assert_eq!(raw.indices, aligned.indices);
    assert_eq!(raw.source, aligned.source);
    assert_eq!(raw.uvs, aligned.uvs);
    for (&[x, y, _], &[u, v, z]) in raw.positions.iter().zip(&aligned.positions) {
        assert!((u - x).abs() < 0.001);
        assert!((v - (y + 5.)).abs() < 0.001);
        assert!(z.abs() < 0.001);
    }
    Ok(())
}

#[test]
fn translated_surfaces_require_the_same_local_placement_and_box_size() -> TestResult {
    for model in [translated(2., 1.01)?, translated(2.01, 1.)?] {
        let [base, level] = model.lods.as_slice() else {
            return Err("levels".into());
        };
        let raw = base.meshes.first().ok_or("base")?;
        let kept = level.meshes.first().ok_or("LOD2")?;
        assert_eq!(raw.positions, kept.positions);
    }
    Ok(())
}
