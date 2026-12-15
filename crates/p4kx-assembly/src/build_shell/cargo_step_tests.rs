// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the supporting brackets and their mesh sources across cargo detail levels.

use std::error::Error;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

use crate::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver, ModelProvider, Part,
};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn cargo_step_keeps_both_supports_and_preserves_other_sources() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for entity in ["ARGO_MPUV", "ARGO_MPUV_Transport", "ARGO_MPUV_1T"] {
        let record = resolver.entities().find(entity)?;
        let tree = resolver.resolve(&record)?;
        for level in 0..=3 {
            let options = AssemblyOptions::default().with_lod(level);
            let assembly = Assembly::build(&tree, &models, &options)?;
            let root = assembly.root().ok_or("root")?;
            check_sources(root, &models, level, entity == "ARGO_MPUV")?;
        }
    }
    Ok(())
}

fn check_sources(
    root: &Part,
    models: &ArchiveModels<'_>,
    level: u32,
    cargo: bool,
) -> Result<(), Box<dyn Error>> {
    let path = root.geometry().ok_or("path")?;
    let raw = models.model(path, level)?;
    let selected = raw.model.lods.first().ok_or("source level")?;
    let model = root.model().ok_or("model")?;
    let lod = model.lods.first().ok_or("assembly level")?;
    let lib = root.materials().library().ok_or("library")?;
    assert_eq!(lod.level, level, "{path}");
    assert_eq!(lod.meshes.len(), selected.meshes.len(), "{path}");
    let mut steps = 0;
    for (mesh, original) in lod.meshes.iter().zip(&selected.meshes) {
        let name = &model.nodes.get(mesh.node).ok_or("node")?.name;
        let origin = mesh.origin().ok_or("source")?;
        if name == super::CARGO_NODE {
            steps += 1;
            assert_eq!(origin.lod, 0);
            assert_eq!(super::matches(mesh, 0, lib), Some(()));
            assert_eq!(super::matches(original, level, lib), Some(()));
            let full = models.model(path, 0)?;
            let fine = full.model.lods.first().ok_or("original full level")?;
            assert!(fine.meshes.contains(mesh));
        } else {
            assert!(mesh == original, "{path} {level} {name}");
        }
        assert!(model.chunks.iter().any(|chunk| origin.matches_chunk(chunk)));
        let backing = root
            .model_archive_sources()
            .iter()
            .filter(|s| s.file() == origin.file && s.origin().is_some() && s.supplies(model));
        assert_eq!(backing.count(), 1, "{name}");
    }
    assert_eq!(steps, usize::from(cargo), "{path}");
    Ok(())
}

#[test]
fn rims_without_brackets_do_not_support_the_step() {
    let mut side = super::Side::default();
    let rim = [[2.28, 0.0, -1.22], [2.28, 1.8, -1.22], [2.0, 1.8, -1.22]];
    side.observe(rim, 1.0);
    assert!(side.matches(0));
    let bracket = |y| [[1.8, y, -1.22], [1.85, y, -1.04], [1.83, y, -1.04]];
    side.observe(bracket(0.35), 1.0);
    assert!(!side.matches(0));
    assert!(!side.matches(1));
    side.observe(bracket(1.37), 1.0);
    assert!(side.matches(1));
    side.observe(bracket(1.37), -1.0);
    assert!(side.matches(1));
}
