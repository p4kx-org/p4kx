// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_model::{MaterialLibrary, Mesh};
use p4kx_testkit::{real_archive_key, real_archive_path};

use super::super::freelancer::matching_panels;
use super::{check_sources, joints};
use crate::{ArchiveFiles, ArchiveModels, LoadoutResolver};

fn patch(paint: u16) -> Result<Mesh, Box<dyn Error>> {
    let mut level = super::support_model()?.lods.pop().ok_or("level")?;
    let mut mesh = level.meshes.pop().ok_or("panel")?;
    mesh.uvs = vec![[2.6, 0.9], [2.8, 0.9], [2.8, 0.7], [2.6, 0.7]];
    mesh.uvs.extend_from_within(..);
    mesh.uvs.extend([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    mesh.positions = mesh
        .uvs
        .iter()
        .enumerate()
        .map(|(i, &[u, v])| [if i < 4 { -1.0 } else { 1.0 }, u, v])
        .collect();
    mesh.indices = vec![0, 1, 2, 0, 2, 3, 6, 5, 4, 7, 6, 4, 8, 9, 10];
    let mut range = mesh.submeshes.pop().ok_or("paint")?;
    range.material_id = paint;
    range.first_index = 0;
    range.index_count = 12;
    mesh.submeshes = vec![range];
    range.material_id = 1 - paint;
    range.first_index = 12;
    range.index_count = 3;
    mesh.submeshes.push(range);
    Ok(mesh)
}

#[test]
fn only_matching_mirrored_atlas_panels_can_change_paint() -> Result<(), Box<dyn Error>> {
    let library = MaterialLibrary::parse(
        "panels.mtl",
        br#"<Material><SubMaterials>
        <Material Name="metal_paint_dupe" Shader="HardSurface"/>
        <Material Name="metal_painted_green_light" Shader="HardSurface"/>
        </SubMaterials></Material>"#,
    )?;
    let coarse = patch(0)?;
    let matches = |fine: &Mesh| matching_panels(&coarse, fine, &library);
    assert!(matches(&patch(1)?));
    assert!(!matches(&coarse));
    let mut one_side = patch(1)?;
    for point in &mut one_side.positions {
        let [x, _, _] = point;
        *x = 1.0;
    }
    assert!(!matches(&one_side));
    let mut other_uv = patch(1)?;
    for uv in &mut other_uv.uvs {
        let [_, v] = uv;
        *v += 0.1;
    }
    assert!(!matches(&other_uv));
    let mut duplicate = patch(1)?;
    duplicate.indices.copy_within(0..3, 3);
    assert!(!matches(&duplicate));
    let mut broken = patch(1)?;
    broken.non_finite_primary_uvs = 1;
    assert!(!matches(&broken));
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn freelancer_painted_panels_keep_their_source() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let assembly = joints::hull(&mut resolver, &models, "MISC_Freelancer", 3)?;
    let panels = [
        "WingFlap_Right",
        "Wingflap_Left",
        "Wing_Right",
        "Wing_Left",
        "Nose",
        "Body",
        "Tail",
    ];
    check_sources(assembly.root().ok_or("root")?, &models, 3, &panels)
}
