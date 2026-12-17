// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the articulated feet and their genuine geometry sources at coarse levels.

use std::error::Error;

use p4kx_assembly::{ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_model::ModelFile;
use p4kx_testkit::{real_archive_key, real_archive_path};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn coarse_levels_preserve_articulated_gear_sources() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for ship in ["ANVL_Gladiator", "ARGO_MPUV", "MISC_Hull_B"] {
        let record = resolver.entities().find(ship)?;
        let tree = resolver.resolve(&record)?;
        for level in [2, 3] {
            let options = AssemblyOptions::default().with_lod(level);
            let assembly = Assembly::build(&tree, &models, &options)?;
            check_gear_levels(&assembly, ship, level)?;
        }
    }
    Ok(())
}

fn check_gear_levels(assembly: &Assembly, ship: &str, level: u32) -> Result<(), Box<dyn Error>> {
    let mut levels = Vec::new();
    let mut centre = 0;
    let mut wings = 0;
    for part in assembly.parts() {
        if !part.is_landing_gear() {
            continue;
        }
        let model = part.model().ok_or("landing gear model")?;
        let [lod] = model.lods.as_slice() else {
            return Err("expected one gear level".into());
        };
        levels.push(lod.level);
        assert!(
            part.model_archive_sources()
                .iter()
                .any(|source| source.file() == ModelFile::LodGeometry(lod.level)),
            "missing geometry source for {}",
            model.name
        );
        assert!(
            lod.meshes.iter().all(|mesh| !mesh.indices.is_empty()
                && mesh.origin().is_some_and(|origin| origin.lod == lod.level)),
            "missing or mixed mesh sources for {}",
            model.name
        );
        if ship != "ANVL_Gladiator" {
            continue;
        }
        let mut hinges = 0;
        let mut ankles = 0;
        for mesh in &lod.meshes {
            let name = &model.nodes.get(mesh.node).ok_or("gear node")?.name;
            if name.ends_with("_thigh_hinge") {
                hinges += 1;
            }
            if name.contains("_ankle_") {
                ankles += 1;
            }
        }
        match (hinges, ankles) {
            (1, 0) => centre += 1,
            (0, 2) => wings += 1,
            _ => return Err(format!("incomplete joints on {}", model.name).into()),
        }
    }
    levels.sort_unstable();
    match ship {
        "ANVL_Gladiator" => {
            assert_eq!((centre, wings), (2, 2), "Gladiator joint pairs");
            assert_eq!(levels, [2; 4], "{ship} requested {level}");
        }
        "ARGO_MPUV" => assert_eq!(levels, [2; 3], "{ship} requested {level}"),
        "MISC_Hull_B" => assert_eq!(levels, [1, 1, 1, 1, 2], "{ship} requested {level}"),
        _ => return Err(format!("unexpected ship {ship}").into()),
    }
    Ok(())
}
