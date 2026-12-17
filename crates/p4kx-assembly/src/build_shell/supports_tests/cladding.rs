// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

use super::{joints::hull, source_checks};
use crate::build_shell::{hierarchy, pair, supports};
use crate::{ArchiveFiles, ArchiveModels, LoadoutResolver, ModelProvider};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn mantis_wings_keep_the_original_outer_rails_and_engine_finishes() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let names = ["wing_left", "wing_right"];
    for lod in [3, 2, 1, 0] {
        let assembly = hull(&mut resolver, &models, "RSI_Mantis", lod)?;
        let root = assembly.root().ok_or("root")?;
        let path = root.geometry().ok_or("path")?;
        let raw = models.model(path, lod)?;
        let original = models.model(path, 1)?;
        let source = raw.model.lods.first().ok_or("source")?;
        let fine = original.model.lods.first().ok_or("reference")?;
        let model = root.model().ok_or("model")?;
        if lod < 2 {
            assert_eq!(model, &raw.model);
            continue;
        }
        let mut expected = BTreeMap::from(names.map(|name| (name, fine)));
        let middle = models.model(path, 2)?;
        let panels = middle.model.lods.first().ok_or("panels")?;
        let engines = ["engine_left", "engine_right"];
        if lod == 3 {
            expected.extend(engines.map(|name| (name, panels)));
        }
        source_checks::provenance(root, model, source, &expected)?;
        let library = root.materials().library().ok_or("library")?;
        let level = model.lods.first().ok_or("level")?;
        source_checks::budget(&raw.model, &original.model, level, library, &names)?;
        assert!(supports::find(model, level, library).is_none());
        assert!(supports::additional(model, level, library).is_none());
        if lod == 3 {
            let pair = source_checks::required_nodes(&raw.model, &engines)?;
            let select = |budget| {
                let (group, reference) = supports::additional(&raw.model, source, library)?;
                assert_eq!(reference, panels.level);
                group.select(&raw.model, source, panels, library, budget)
            };
            source_checks::check_partial(source, panels, &pair, |n| select(n).unwrap_or_default())?;
        }
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn hull_a_bow_keeps_the_structure_under_the_painted_skin() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let ship = "MISC_Hull_A";
    for level in 0..=3 {
        let assembly = hull(&mut resolver, &models, ship, level)?;
        let part = assembly.root().ok_or("hull")?;
        let path = part.geometry().ok_or("hull path")?;
        let raw = models.model(path, level)?;
        let model = part.model().ok_or("model")?;
        if level < 2 {
            assert_eq!(model, &raw.model);
            continue;
        }
        let source = raw.model.lods.first().ok_or("source")?;
        let fine = models.model(path, 1)?;
        let middle = models.model(path, 2)?;
        let forward_section = fine.model.lods.first().ok_or("bow")?;
        let mut expected = BTreeMap::from([("nose", forward_section), ("body", forward_section)]);
        if level == 3 {
            let cargo = middle.model.lods.first().ok_or("cargo")?;
            expected.insert("tail_geo_ANIM", cargo);
        }
        assert_eq!(model.nodes, raw.model.nodes);
        source_checks::provenance(part, model, source, &expected)?;
        let lib = part.materials().library().ok_or("library")?;
        let lod = model.lods.first().ok_or("level")?;
        source_checks::budget(&raw.model, &fine.model, lod, lib, &["nose", "body"])?;
        if level == 3 {
            let select = |budget| {
                let (group, reference) = supports::additional(&raw.model, source, lib)?;
                let cargo = middle.model.lods.first()?;
                assert_eq!(reference, cargo.level);
                group.select(&raw.model, source, cargo, lib, budget)
            };
            let tail = hierarchy::unique(model, "tail_geo_ANIM").ok_or("tail")?;
            let nodes = BTreeSet::from([tail]);
            let cost = pair::mesh(lod, tail)
                .ok_or("stern")?
                .positions
                .len()
                .checked_sub(
                    pair::mesh(source, tail)
                        .ok_or("source stern")?
                        .positions
                        .len(),
                )
                .ok_or("vertices")?;
            assert!(select(cost.checked_sub(1).ok_or("cost")?).is_none());
            assert_eq!(select(cost), Some(nodes));
        }
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn coarse_hull_surfaces_keep_the_lining_under_the_skin() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for &(ship, names) in cases() {
        for level in [3, 0, 1, 2] {
            let assembly = hull(&mut resolver, &models, ship, level)?;
            let part = assembly.root().ok_or("hull")?;
            if level == 3 && !names.is_empty() {
                super::check_sources(part, &models, level, names)?;
            } else {
                let source = models.model(part.geometry().ok_or("geometry")?, level)?;
                assert!(part.model() == Some(&source.model), "{ship} LOD{level}");
            }
        }
    }
    Ok(())
}

fn cases() -> &'static [(&'static str, &'static [&'static str])] {
    const WINGS: &[&str] = &[
        "geo_guardian_mx_wing_top_left",
        "dmg_guardian_mx_wing_top_left",
        "geo_guardian_mx_wing_top_right",
        "dmg_guardian_mx_wing_top_right",
        "geo_flap_02_wing_top_left",
        "dmg_flap_02_wing_top_left",
        "geo_flap_02_wing_top_right",
        "dmg_flap_02_wing_top_right",
    ];
    const FINS: &[&str] = &[
        "Mesh_Wing_Bottom_Left",
        "DMG_Mesh_Wing_Bottom_Left",
        "Mesh_Wing_Bottom_Right",
        "DMG_Mesh_Wing_Bottom_Right",
        "Mesh_Wing_Top_Left",
        "DMG_Mesh_Wing_Top_Left",
        "Mesh_Wing_Top_Right",
        "DMG_Mesh_Wing_Top_Right",
    ];
    const TAIL: &[&str] = &[
        "dmg_body",
        "tail_top_fins_left",
        "tail_wing_left",
        "dmg_tail_wing_left",
        "tail_wing_left_break",
        "dmg_tail_wing_left_break",
        "tail_top_fins_right",
        "tail_wing_right",
        "dmg_tail_wing_right",
        "tail_wing_right_break",
        "dmg_tail_wing_right_break",
    ];
    &[
        ("ORIG_X1", TAIL),
        ("ORIG_X1_Force", TAIL),
        ("ORIG_X1_Velocity", TAIL),
        ("MISC_Fury_LX", FINS),
        ("MISC_Fury", &[]),
        ("MISC_Fury_Miru", &[]),
        ("MRAI_Guardian_MX", WINGS),
        ("MRAI_Guardian_MX_Collector_Military", WINGS),
        ("MRAI_Guardian", &[]),
        ("MRAI_Guardian_QI", &[]),
    ]
}
