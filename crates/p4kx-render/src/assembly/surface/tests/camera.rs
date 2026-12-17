// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::ArchiveModels;
use p4kx_extraction::{
    Archive, ArchiveTextures, GlbOptions, MissingSlotPreview, ModelSource, PathIndex,
};
use p4kx_settings::ModelMaterials;

use super::piece;
use crate::assembly::surface;
use crate::{BuildOptions, VIEW_TEXTURE_MIP};

fn camera_path(variant: &str) -> String {
    format!(
        "Data/Objects/Spaceships/Ships/DRAK/Caterpillar/exteriors/DRAK_Caterpillar_Turret_{variant}.cga"
    )
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn camera_inserts_sample_only_matching_glow_maps() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let models = ArchiveModels::new(&archive);
    let textures = models.textures();
    for variant in ["Wing", "Command"] {
        let path = camera_path(variant);
        let model = ModelSource::from_archive(&archive, &path)?.into_model();
        let library = model.materials.library().ok_or("camera library")?;
        let mut part = piece(&model.materials);
        part.model = Some(&model);
        let key = surface::surface_key(&part, 54);
        for level in 0..=3 {
            let lod = model.nearest_lod(level).ok_or("camera LOD")?;
            assert_eq!(MissingSlotPreview::for_lod(library, lod, None), None);
            for mip in 0..=5 {
                let preview = MissingSlotPreview::for_lod(library, lod, Some((&textures, mip)));
                let Some(MissingSlotPreview::Colour([r, g, b])) = preview else {
                    panic!("{variant}, LOD {level}, mip {mip}")
                };
                assert!(r > g && r > b);
                if mip == VIEW_TEXTURE_MIP {
                    for materials in [ModelMaterials::Colours, ModelMaterials::Textures] {
                        let options = BuildOptions {
                            materials,
                            textures: Some(&textures),
                        };
                        let result = surface::resolve_at(&part, key, &options, None, level);
                        let surface = result.surface.ok_or("camera surface")?;
                        assert_eq!(
                            surface.colour.map(f32::to_bits),
                            [r, g, b, 1.0].map(f32::to_bits)
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn plain_camera_glbs_match_the_viewer_without_embedding_images() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let index = PathIndex::new(&archive);
    let textures = ArchiveTextures::new(&index);
    let dir = tempfile::tempdir()?;
    for variant in ["Wing", "Command"] {
        let path = camera_path(variant);
        let source = ModelSource::from_index(&index, &path)?;
        let model = source.model();
        let library = model.materials.library().ok_or("camera library")?;
        for level in 0..=3 {
            let lod = model.nearest_lod(level).ok_or("camera LOD")?;
            let preview =
                MissingSlotPreview::for_lod(library, lod, Some((&textures, VIEW_TEXTURE_MIP)));
            let Some(MissingSlotPreview::Colour(rgb)) = preview else {
                panic!("{variant}, LOD {level}")
            };
            let output = dir.path().join(format!("{variant}-{level}.glb"));
            source.write_glb_textured(&index, &GlbOptions::default().with_lod(level), &output)?;
            let glb = p4kx_testkit::check_glb(&std::fs::read(output)?)?;
            assert_eq!(glb.document.images().len(), 0);
            let material = glb
                .document
                .materials()
                .find(|m| m.name() == Some("default"))
                .ok_or("camera material")?;
            let factor = material.pbr_metallic_roughness().base_color_factor();
            assert!(
                factor[..3]
                    .iter()
                    .zip(rgb)
                    .all(|(a, b)| (a - b).abs() < 1e-6),
                "{variant} LOD {level}: {factor:?} vs {rgb:?}"
            );
        }
    }
    Ok(())
}
