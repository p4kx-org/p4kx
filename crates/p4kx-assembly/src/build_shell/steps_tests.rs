// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the support brackets and mesh sources for both MPUV steps.

use std::error::Error;
use std::sync::Arc;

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
            let cabin = if entity == "ARGO_MPUV_1T" {
                "nose_steps"
            } else {
                "Nose"
            };
            check_sources(root, &models, level, entity == "ARGO_MPUV", cabin)?;
        }
    }
    Ok(())
}

fn check_sources(
    root: &Part,
    models: &ArchiveModels<'_>,
    level: u32,
    cargo: bool,
    cabin: &str,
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
    let mut entrances = 0;
    for (mesh, original) in lod.meshes.iter().zip(&selected.meshes) {
        let name = &model.nodes.get(mesh.node).ok_or("node")?.name;
        let origin = mesh.origin().ok_or("source")?;
        if name == super::CARGO_NODE {
            steps += 1;
            assert_eq!(origin.lod, 0);
            assert_eq!(super::matches(mesh, 0, lib), Some(()));
            assert_eq!(super::matches(original, level, lib), Some(()));
        } else if name == cabin && level == 3 {
            entrances += 1;
            assert_eq!(origin.lod, 2, "{path} {name}");
            assert!(super::supported(mesh, lib));
            assert!(!super::supported(original, lib));
        } else {
            assert!(mesh == original, "{path} {level} {name}");
        }
        if origin.lod != level {
            let reference = models.model(path, origin.lod)?;
            let fine = reference.model.lods.first().ok_or("reference level")?;
            assert!(fine.meshes.contains(mesh), "{path} {name}");
        }
        assert!(model.chunks.iter().any(|chunk| origin.matches_chunk(chunk)));
        let backing = root
            .model_archive_sources()
            .iter()
            .filter(|s| s.file() == origin.file && s.origin().is_some() && s.supplies(model));
        assert_eq!(backing.count(), 1, "{name}");
    }
    assert_eq!(steps, usize::from(cargo), "{path}");
    assert_eq!(entrances, usize::from(level == 3), "{path}");
    if cargo && level == 3 {
        let added = lod.vertex_count() - selected.vertex_count();
        let mut limited = root.clone();
        limited.model = Some(Arc::new(raw.model));
        limited.model_archive_sources = raw.archive_sources;
        check_shared_budget(limited, models, added - 1)?;
    }
    Ok(())
}

fn check_shared_budget(
    mut part: Part,
    models: &ArchiveModels<'_>,
    spare: usize,
) -> Result<(), Box<dyn Error>> {
    super::super::restore(Some(&mut part), models, spare)?;
    let model = part.model().ok_or("limited model")?;
    let lod = model.lods.first().ok_or("limited level")?;
    for (name, expected) in [(super::CARGO_NODE, 0), ("Nose", 3)] {
        let node = super::hierarchy::unique(model, name).ok_or("step")?;
        let mesh = super::pair::mesh(lod, node).ok_or("mesh")?;
        assert_eq!(mesh.origin().ok_or("origin")?.lod, expected, "{name}");
    }
    Ok(())
}

#[test]
fn rims_without_brackets_do_not_support_the_step() {
    let mut side = super::Side::default();
    let rim = [[2.28, 0.0, -1.22], [2.28, 1.8, -1.22], [2.0, 1.8, -1.22]];
    side.observe(rim, 1.0, &super::CARGO);
    assert!(side.matches(0));
    let bracket = |y| [[1.8, y, -1.22], [1.85, y, -1.04], [1.83, y, -1.04]];
    side.observe(bracket(0.35), 1.0, &super::CARGO);
    assert!(!side.matches(0));
    assert!(!side.matches(1));
    side.observe(bracket(1.37), 1.0, &super::CARGO);
    assert!(side.matches(1));
    side.observe(bracket(1.37), -1.0, &super::CARGO);
    assert!(side.matches(1));
}

#[test]
fn cabin_requires_both_brackets_under_the_plate() {
    let mut side = super::Side::default();
    let rim = [[1.19, 0.03, -1.13], [1.24, 1.0, -1.13], [1.35, 0.18, -1.13]];
    let bracket = |y| [[0.86, y, -1.18], [0.91, y, -0.88], [0.87, y, -0.88]];
    side.observe(rim, 1.0, &super::CABIN);
    assert!(side.matches(0));
    side.observe(bracket(0.17), 1.0, &super::CABIN);
    assert!(!side.matches(0));
    assert!(!side.supported());
    side.observe(bracket(0.82), -1.0, &super::CABIN);
    assert!(!side.supported());
    side.observe(bracket(0.82), 1.0, &super::CABIN);
    assert!(side.supported());
}
