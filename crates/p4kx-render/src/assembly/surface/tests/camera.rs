// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::ArchiveModels;
use p4kx_extraction::{Archive, MissingSlotPreview, ModelSource};
use p4kx_settings::ModelMaterials;

use super::piece;
use crate::assembly::surface;
use crate::{BuildOptions, VIEW_TEXTURE_MIP};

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
        let path = format!(
            "Data/Objects/Spaceships/Ships/DRAK/Caterpillar/exteriors/DRAK_Caterpillar_Turret_{variant}.cga"
        );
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
