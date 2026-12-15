// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{LodSelection, Model, TestResult, panel_model, read_file, set_frame};

fn pair(material: u16, uv: [f32; 2]) -> Result<Model, Box<dyn std::error::Error>> {
    let source = panel_model(material, 1.0, 0.0)
        .moved([0.0, 6.0, 0.0])
        .with_uv(1, uv)
        .with_uv(3, [1.0, 0.0]);
    let mut bytes = source.cgf();
    set_frame(&mut bytes, 0, None, [-2.0, -8.0, -0.002, 2.0, -4.0, 0.002])?;
    set_frame(&mut bytes, 1, None, [-2.0, 4.0, -0.002, 2.0, 8.0, 0.002])?;
    read_file(&source, bytes, "cube_lod2.cgfm", LodSelection::All)
}

#[test]
fn mirrored_uvs_confirm_a_rigid_turn_without_replacing_the_mesh() -> TestResult {
    let model = pair(1, [0.0, 1.0])?;
    let [base, level] = model.lods.as_slice() else {
        return Err("levels".into());
    };
    let [raw, _] = base.meshes.as_slice() else {
        return Err("original".into());
    };
    let [aligned, reference] = level.meshes.as_slice() else {
        return Err("aligned".into());
    };
    for (&[x, y, _], &[u, v, z]) in raw.positions.iter().zip(&aligned.positions) {
        assert!((u - (y - 6.0)).abs() < 0.001);
        assert!((v - (x - 6.0)).abs() < 0.001);
        assert!(z.abs() < 0.001);
    }
    assert!(reference.positions.iter().all(|[_, y, _]| *y > 3.99));
    assert_eq!(raw.source, aligned.source);
    assert_eq!(raw.indices, aligned.indices);
    assert_eq!(raw.uvs, aligned.uvs);
    assert_ne!(raw.normals, aligned.normals);
    Ok(())
}

#[test]
fn the_opposite_box_alone_cannot_confirm_mismatched_materials_or_uvs() -> TestResult {
    for model in [pair(2, [0.0, 1.0])?, pair(1, [0.2, 0.7])?] {
        let [base, level] = model.lods.as_slice() else {
            return Err("levels".into());
        };
        let raw = base.meshes.first().ok_or("original")?;
        let kept = level.meshes.first().ok_or("unchanged")?;
        assert_eq!(raw.positions, kept.positions);
    }
    Ok(())
}
