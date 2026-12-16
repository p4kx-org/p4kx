// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Primary UV bindings for two primitives sharing one surface.

use std::error::Error;

use p4kx_gltf::{GlbOptions, MaterialMode, Scene, SceneNode, ScenePart};
use p4kx_model::{Model, Transform};
use p4kx_testkit::{TestModel, gltf::Semantic};

use super::support::{plain, plate, plate_stub, textured};
use crate::rig::piece_model;
use crate::scene_support::{TestResult, library, write};

fn panels(repairs: &[usize]) -> Result<Model, Box<dyn Error>> {
    let mut cube = TestModel::cube();
    for &at in repairs {
        cube = cube.with_uv(at, [0.0, f32::NAN]);
    }
    let mut model = piece_model(&cube)?;
    let mesh = model
        .lods
        .first_mut()
        .and_then(|lod| lod.meshes.first_mut())
        .ok_or("cube mesh")?;
    let [caps, sides] = mesh.submeshes.as_mut_slice() else {
        return Err("expected two ranges".into());
    };
    sides.material_id = caps.material_id;
    Ok(model)
}

#[test]
fn repaired_primary_uvs_disable_bindings_only_on_affected_primitives() -> TestResult {
    const CAP: usize = 0;
    const SIDE: usize = 8;
    let status = library(&[plain("unused"), plate("paint")]);
    for (repairs, expected) in [
        (&[][..], [true, true]),
        (&[CAP], [false, true]),
        (&[SIDE], [true, false]),
        (&[CAP, SIDE], [false, false]),
    ] {
        let model = panels(repairs)?;
        let mut scene = Scene::new();
        scene.push(
            SceneNode::new("panel", None, Transform::IDENTITY)
                .with_part(ScenePart::new(&model, &status)),
        )?;
        for options in [textured(), GlbOptions::default().with_package_previews()] {
            let stub = plate_stub([200, 100, 50, 255], [128, 128, 255, 255], [255; 4])?;
            let (glb, summary) = write(&scene, &options, &stub)?;
            let mesh = glb.document.meshes().next().ok_or("panel mesh")?;
            assert_eq!(mesh.primitives().len(), 2);
            assert_eq!(summary.triangles, 12);
            for (primitive, mapped) in mesh.primitives().zip(expected) {
                assert_eq!(
                    primitive.get(&Semantic::TexCoords(0)).is_some(),
                    mapped,
                    "repairs {repairs:?}"
                );
                let material = primitive.material();
                let pbr = material.pbr_metallic_roughness();
                let bound = mapped && options.materials == MaterialMode::Textures;
                assert_eq!(pbr.base_color_texture().is_some(), bound);
                assert_eq!(pbr.metallic_roughness_texture().is_some(), bound);
                assert_eq!(material.normal_texture().is_some(), bound);
            }
            if !expected.contains(&true) {
                assert!(stub.calls().is_empty(), "no eligible range");
            }
        }
    }
    Ok(())
}
