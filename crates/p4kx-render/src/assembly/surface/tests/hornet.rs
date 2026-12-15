// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::model::Model;
use p4kx_extraction::{Archive, ModelSource};
use p4kx_settings::ModelMaterials;

use crate::BuildOptions;
use crate::assembly::surface::{self, MaterialSuppressionReason};

const MODEL: &str = "Data/Objects/Spaceships/Ships/ANVL/Hornet/F7CM/ANVL_Hornet_F7CM.cga";
const DECAL: u16 = 29;

fn resolve(model: &Model, level: u32, materials: ModelMaterials) -> surface::ResolvedSurface {
    let mut part = super::piece(&model.materials);
    part.model = Some(model);
    let key = surface::surface_key(&part, DECAL);
    let options = BuildOptions {
        materials,
        textures: None,
    };
    surface::resolve_at(&part, key, &options, None, level)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn hornet_wing_decal_requires_the_exact_overlay_and_backing() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let mut model = ModelSource::from_archive(&archive, MODEL)?.into_model();
    for level in 0..=2 {
        for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
            let result = resolve(&model, level, mode);
            assert!(result.surface.is_none(), "LOD {level}, {mode:?}");
            let suppression = result.suppression.ok_or("wing decal")?;
            assert_eq!(suppression.slot, usize::from(DECAL));
            assert_eq!(suppression.reason, MaterialSuppressionReason::Decal);
        }
        let lod = model
            .lods
            .iter_mut()
            .find(|lod| lod.level == level)
            .ok_or("wing LOD")?;
        let mesh = lod
            .meshes
            .iter_mut()
            .find(|mesh| {
                mesh.submeshes
                    .iter()
                    .any(|range| range.material_id == DECAL)
            })
            .ok_or("wing mesh")?;
        let altered = match level {
            0 => DECAL,
            1 => 1,
            _ => 3,
        };
        let range = mesh
            .submeshes
            .iter()
            .find(|range| range.material_id == altered)
            .ok_or("wing range")?;
        let first = *mesh
            .submesh_indices(range)
            .and_then(|indices| indices.first())
            .ok_or("wing index")?;
        let uv = mesh.uvs.get_mut(usize::try_from(first)?).ok_or("wing UV")?;
        uv[0] += 0.125;
        let changed = resolve(&model, level, ModelMaterials::Textures);
        assert_eq!(
            changed.surface.and_then(|surface| surface.library_slot),
            Some(usize::from(DECAL)),
            "changed material range {altered}"
        );
    }
    Ok(())
}
