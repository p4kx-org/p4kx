// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::model::{LayerCache, LodSelection, Model};
use p4kx_extraction::{Archive, GlbOptions, ModelSource, PathIndex, TextureVerdicts};
use p4kx_testkit::{check_glb, real_archive_key, real_archive_path};

const HULL: &str = "Data/Objects/Spaceships/Ships/ANVL/Pisces/anvl_pisces.cga";
const EXPEDITION: &str = "objects/spaceships/ships/anvl/pisces/anvl_pisces_ext_xl.mtl";
const PAINT: u16 = 40;
const TILE: u16 = 47;

fn check_panels(model: &Model, transferred: usize) -> Result<(), Box<dyn Error>> {
    let level = model.nearest_lod(1).ok_or("level")?;
    let mesh = level.meshes.first().ok_or("hull")?;
    let library = model.materials.library().ok_or("library")?;
    let mut bytes = Vec::new();
    p4kx_gltf::write_glb(model, &GlbOptions::default().with_lod(1), &mut bytes)?;
    let glb = check_glb(&bytes)?;
    let body = glb
        .document
        .nodes()
        .find(|node| node.name() == Some("Body"))
        .and_then(|node| node.mesh())
        .ok_or("body")?;
    let mut emitted = Vec::new();
    let mut panel_indices = 0;
    for primitive in body.primitives() {
        let indices = glb.indices(&primitive.indices().ok_or("indices")?);
        if primitive.material().name() == Some(&library.material(TILE).ok_or("tile")?.name) {
            panel_indices += indices.len();
        }
        emitted.extend(indices);
    }
    let mut expected = Vec::new();
    let mut tile_indices = 0;
    for range in &mesh.submeshes {
        if library
            .material(range.material_id)
            .is_some_and(|material| !material.hidden())
        {
            expected.extend_from_slice(mesh.submesh_indices(range).ok_or("body indices")?);
            if range.material_id == TILE {
                tile_indices += range.index_count;
            }
        }
    }
    assert!(emitted == expected, "index order and coverage");
    assert_eq!(
        panel_indices,
        tile_indices + transferred * 3,
        "the tile must cover only its matching side panels"
    );
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn expedition_side_panels_keep_their_tile_and_original_indices() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let index = PathIndex::new(&archive);
    let mut model = ModelSource::from_index_with(&index, HULL, LodSelection::Only(1))?.into_model();
    check_panels(&model, 0)?;
    model.materials = ModelSource::material_library(
        &index,
        HULL,
        EXPEDITION,
        &LayerCache::default(),
        &TextureVerdicts::new(),
    );
    check_panels(&model, 64)?;
    let mesh = model
        .lods
        .first_mut()
        .and_then(|lod| lod.meshes.first_mut())
        .ok_or("body")?;
    let paint = mesh
        .submeshes
        .iter()
        .find(|range| range.material_id == PAINT)
        .ok_or("paint")?;
    let vertex = *mesh
        .submesh_indices(paint)
        .and_then(|indices| indices.first())
        .ok_or("UV")?;
    mesh.uvs
        .get_mut(usize::try_from(vertex)?)
        .ok_or("paint UV")?[0] += 0.125;
    check_panels(&model, 0)
}
