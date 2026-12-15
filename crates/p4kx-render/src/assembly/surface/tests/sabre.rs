// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::model::{MaterialStatus, Model};
use p4kx_extraction::{Archive, ModelSource};
use p4kx_settings::ModelMaterials;

use super::piece;
use crate::BuildOptions;
use crate::assembly::SurfacePass;
use crate::assembly::surface;

const EMPTY_DISPLAY: u16 = 21;
const LADDER_DECAL: usize = 27;

fn resolve(model: &Model, materials: ModelMaterials) -> surface::ResolvedSurface {
    let mut part = piece(&model.materials);
    part.model = Some(model);
    let key = surface::surface_key(&part, EMPTY_DISPLAY);
    let options = BuildOptions {
        materials,
        textures: None,
    };
    surface::resolve_at(&part, key, &options, None, 1)
}

fn change_ladder_uv(model: &mut Model) -> Result<(), Box<dyn Error>> {
    let level = model
        .lods
        .iter_mut()
        .find(|lod| lod.level == 1)
        .ok_or("LOD1")?;
    assert_eq!(
        level
            .drawable_material_ids()
            .filter(|&id| id == EMPTY_DISPLAY)
            .count(),
        2
    );
    let (mesh, index) = level
        .meshes
        .iter_mut()
        .find_map(|mesh| {
            let range = mesh
                .submeshes
                .iter()
                .find(|r| r.material_id == EMPTY_DISPLAY)?;
            let index = *mesh.submesh_indices(range)?.first()?;
            Some((mesh, index))
        })
        .ok_or("original range")?;
    let uv = mesh
        .uvs
        .get_mut(usize::try_from(index)?)
        .ok_or("ladder UV")?;
    uv[0] += 0.125;
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn sabre_ladder_keeps_its_decal_and_raw_material_id() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    for variant in ["Firebird", "Peregrine"] {
        let path =
            format!("Data/Objects/Spaceships/Ships/AEGS/Sabre/{variant}/AEGS_Sabre_{variant}.cga");
        let mut model = ModelSource::from_archive(&archive, &path)?.into_model();
        let colours = resolve(&model, ModelMaterials::Colours);
        assert_eq!(
            colours.suppression.map(|reason| reason.slot),
            Some(LADDER_DECAL),
            "{variant} must not draw a solid white rectangle"
        );
        let label = resolve(&model, ModelMaterials::Textures)
            .surface
            .ok_or("ladder decal")?;
        assert_eq!(label.library_slot, Some(LADDER_DECAL));
        assert_eq!(label.pass, SurfacePass::Cutout);
        assert!(
            label
                .texture
                .is_some_and(|path| path.ends_with("diff_decals_diff.dds"))
        );
        let MaterialStatus::Loaded(library) = &mut model.materials else {
            return Err("missing Sabre material library".into());
        };
        let level = model.lods.iter().find(|lod| lod.level == 1).ok_or("LOD1")?;
        let original = library.materials[LADDER_DECAL].alpha_test;
        library.materials[LADDER_DECAL].alpha_test = 0.0;
        assert_eq!(
            p4kx_extraction::display_material_id(library, level, EMPTY_DISPLAY),
            EMPTY_DISPLAY,
            "a different decal must not be substituted"
        );
        library.materials[LADDER_DECAL].alpha_test = original;
        change_ladder_uv(&mut model)?;
        let changed = resolve(&model, ModelMaterials::Textures)
            .surface
            .ok_or("changed UI")?;
        assert_eq!(
            changed.library_slot,
            Some(usize::from(EMPTY_DISPLAY)),
            "partial match"
        );
    }
    Ok(())
}
