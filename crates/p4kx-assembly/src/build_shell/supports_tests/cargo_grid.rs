// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::sync::Arc;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

use super::joints;
use crate::build_shell::{self, hierarchy, pair, supports};
use crate::{ArchiveFiles, ArchiveModels, LoadoutResolver, ModelProvider};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn cargo_grid_retains_its_paired_decals_and_existing_covers() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let assembly = joints::hull(&mut resolver, &models, "DRAK_Golem_OX", 3)?;
    let hull = assembly.root().ok_or("hull")?;
    let bed = "m_cargo_grid";
    let markings = "decpom_cargo_grid";
    joints::deck_sources(hull, &models, &[&[bed, markings]])?;
    let model = hull.model().ok_or("model")?;
    let lib = hull.materials().library().ok_or("materials")?;
    let level = model.lods.first().ok_or("assembled hull")?;
    assert!(supports::additional(model, level, lib).is_none());
    let path = hull.geometry().ok_or("path")?;
    let raw = models.model(path, level.level)?;
    let base = raw.model.lods.first().ok_or("base")?;
    let original = models.model(path, 2)?.model;
    let fine = original.lods.first().ok_or("grid")?;
    for name in ["Trim_Grate", "Decal_Glow_Unlinked"] {
        let mut opaque = lib.clone();
        let mask = opaque
            .materials
            .iter_mut()
            .find(|m| m.name == name)
            .ok_or("mask")?;
        mask.alpha_test = 0.0;
        let (candidate, _) = supports::additional(&raw.model, base, &opaque).ok_or("grid")?;
        assert!(
            candidate
                .select(&raw.model, base, fine, &opaque, usize::MAX)
                .is_none()
        );
    }
    let added = level
        .vertex_count()
        .checked_sub(base.vertex_count())
        .ok_or("growth")?;
    let mut limited = hull.clone();
    limited.model = Some(Arc::new(raw.model));
    limited.model_archive_sources = raw.archive_sources;
    build_shell::restore(
        Some(&mut limited),
        &models,
        added.checked_sub(1).ok_or("budget")?,
    )?;
    let result = limited.model().ok_or("limited model")?;
    let coarse = result.lods.first().ok_or("limited hull")?;
    for (name, expected) in [(bed, 3), (markings, 3), ("m_det_fr_cover", 1)] {
        let id = hierarchy::unique(result, name).ok_or("node")?;
        let mesh = pair::mesh(coarse, id).ok_or("mesh")?;
        assert_eq!(mesh.origin().ok_or("origin")?.lod, expected, "{name}");
    }
    Ok(())
}
