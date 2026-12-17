// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::model::Model;
use p4kx_extraction::{Archive, ModelSource};
use p4kx_settings::ModelMaterials;

use super::piece;
use crate::BuildOptions;
use crate::assembly::surface;

const TRIM: u16 = 23;
const PANEL: usize = 29;
const DOOR: &str = concat!(
    "Data/Objects/Spaceships/Ships/ORIG/890Jump/Interior/",
    "Atrium/EntranceHall/orig_890j_airlock_door002.cga"
);

fn slot(model: &Model, materials: ModelMaterials) -> Option<usize> {
    let mut part = piece(&model.materials);
    part.model = Some(model);
    let key = surface::surface_key(&part, TRIM);
    let options = BuildOptions {
        materials,
        textures: None,
    };
    surface::resolve_at(&part, key, &options, None, 1)
        .surface?
        .library_slot
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn airlock_trim_matches_the_detailed_panel_only_on_the_original_uvs() -> Result<(), Box<dyn Error>>
{
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let mut model = ModelSource::from_archive(&archive, DOOR)?.into_model();
    let panel = model
        .materials
        .library()
        .and_then(|library| library.materials.get(PANEL))
        .ok_or("airlock panel")?;
    assert_eq!(
        p4kx_extraction::base_colour_factor(panel).map(f32::to_bits),
        panel.diffuse.map(f32::to_bits),
        "untextured GLB needs the panel's own diffuse colour",
    );
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        assert_eq!(
            slot(&model, mode),
            Some(PANEL),
            "airlock surround in {mode:?}"
        );
    }
    let level = model
        .lods
        .iter_mut()
        .find(|lod| lod.level == 1)
        .ok_or("airlock LOD")?;
    let (mesh, first) = level
        .meshes
        .iter_mut()
        .find_map(|mesh| {
            let range = mesh.submeshes.iter().find(|s| s.material_id == TRIM)?;
            let first = *mesh.submesh_indices(range)?.first()?;
            Some((mesh, first))
        })
        .ok_or("airlock trim")?;
    let uv = mesh
        .uvs
        .get_mut(usize::try_from(first)?)
        .ok_or("airlock UV")?;
    uv[1] += 0.125;
    assert_eq!(
        slot(&model, ModelMaterials::Textures),
        Some(usize::from(TRIM)),
        "changed geometry keeps its original slot",
    );
    Ok(())
}
