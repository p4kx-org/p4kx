// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, MissingSlotPreview, ModelSource};
use p4kx_settings::ModelMaterials;

use super::piece;
use crate::assembly::surface;

const LIFT: &str = concat!(
    "Data/Objects/Spaceships/Ships/AEGS/hammerhead_gs/Interior/cargo_room/",
    "aegs_hammerhead_gs_cargobay_lift.cga",
);
const PROJECTION: u16 = 39;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn only_the_verified_projection_is_transparent() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let mut model = ModelSource::from_archive(&archive, LIFT)?.into_model();
    let library = model.materials.library().ok_or("lift material library")?;
    let restored = library.material(PROJECTION).is_some();
    for level in [0, 1] {
        let lod = model.nearest_lod(level).ok_or("lift geometry")?;
        assert_eq!(lod.level, level);
        let preview = MissingSlotPreview::for_lod(library, lod, None);
        assert_eq!(
            preview,
            (!restored).then_some(MissingSlotPreview::Projection)
        );
        let mut lift = piece(&model.materials);
        lift.model = Some(&model);
        for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
            let draws = |id| {
                let key = surface::surface_key(&lift, id);
                surface::resolve_at(
                    &lift,
                    key,
                    &crate::BuildOptions {
                        materials: mode,
                        textures: None,
                    },
                    None,
                    level,
                )
                .surface
                .is_some()
            };
            assert!(!draws(PROJECTION), "empty projection at LOD {level}");
            assert!(draws(7), "physical frame at LOD {level}");
        }
    }
    if !restored {
        let lod = model.lods.first_mut().ok_or("lift mesh")?;
        change_uv(lod)?;
        assert_eq!(
            MissingSlotPreview::for_lod(library, lod, None),
            None,
            "changed UV"
        );
    }
    Ok(())
}

fn change_uv(lod: &mut p4kx_extraction::model::Lod) -> Result<(), Box<dyn Error>> {
    let mesh = lod
        .meshes
        .iter_mut()
        .find(|mesh| {
            mesh.submeshes
                .iter()
                .any(|range| range.material_id == PROJECTION)
        })
        .ok_or("screen")?;
    let range = mesh
        .submeshes
        .iter()
        .find(|range| range.material_id == PROJECTION)
        .ok_or("projection")?;
    let &index = mesh
        .submesh_indices(range)
        .and_then(|indices| indices.first())
        .ok_or("first projection vertex")?;
    let uv = mesh
        .uvs
        .get_mut(usize::try_from(index)?)
        .ok_or("projection UV")?;
    uv[0] += 0.125;
    Ok(())
}
