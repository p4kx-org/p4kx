// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

use crate::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver, ModelProvider,
};

pub(super) fn hull(
    resolver: &mut LoadoutResolver<'_>,
    models: &ArchiveModels<'_>,
    ship: &str,
    lod: u32,
) -> Result<Assembly, Box<dyn Error>> {
    let record = resolver.entities().find(ship)?;
    let tree = resolver.resolve(&record)?;
    let mut changes = crate::LoadoutChanges::new();
    for port in tree.ports() {
        if !matches!(port.attachment(), crate::Attachment::Empty)
            && !port.name().eq_ignore_ascii_case("hardpoint_paint")
        {
            changes.set_excluded(port.name())?;
        }
    }
    let hull = resolver.resolve_with(&record, &changes)?;
    let assembly = Assembly::build(&hull, models, &AssemblyOptions::default().with_lod(lod))?;
    Ok(assembly)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn engine_markers_keep_their_nodes_but_not_the_boxes() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for ship in [
        "AEGS_Hammerhead_GS",
        "AEGS_Tiburon",
        "MISC_Prospector",
        "MISC_Prospector_BTALA",
        "MISC_Prospector_Collector_Indust",
    ] {
        for lod in 0..=3 {
            let assembly = hull(&mut resolver, &models, ship, lod)?;
            let root = assembly.root().ok_or("root")?;
            let source = models.model(root.geometry().ok_or("geometry")?, lod)?;
            let model = root.model().ok_or("model")?;
            assert_eq!(model.nodes, source.model.nodes);
            let meshes = &model.lods.first().ok_or("assembled shell")?.meshes;
            let source_meshes = &source.model.lods.first().ok_or("original")?.meshes;
            let mut retained = meshes.iter();
            let mut count = 0;
            for mesh in source_meshes {
                let name = &model.nodes.get(mesh.node).ok_or("node")?.name;
                if name.starts_with("dbr_engine_detach_main_")
                    || name.starts_with("dbr_MainThruster_")
                    || name.starts_with("dbr_RetroThruster_")
                {
                    assert_eq!(mesh.indices.len(), 36);
                    count += 1;
                } else {
                    assert!(retained.next() == Some(mesh), "{ship} LOD{lod} {name}");
                }
            }
            assert!(retained.next().is_none(), "{ship} LOD{lod}");
            let has_boxes = lod == 0 || (ship == "AEGS_Tiburon" && lod == 1);
            assert_eq!(count, if has_boxes { 4 } else { 0 }, "{ship} LOD{lod}");
        }
    }
    Ok(())
}

pub(super) const ASGARD_WINGS: &[&str] = &[
    "wing_upper_left",
    "mesh_wing_upper_left_flap",
    "mesh_wing_upper_left_detail",
    "dmg_wing_upper_left",
    "decal_wing_upper",
    "wing_upper_right",
    "mesh_wing_upper_right_flap",
    "mesh_wing_upper_right_detail",
    "dmg_wing_upper_right",
    "decal_wing_upper_right",
];

pub(super) const ASGARD_GROUPS: [&[&str]; 4] = [
    &["Tail"],
    &[
        "Engine_RL_Split",
        "DM_Engine_RL_Split",
        "Engine_RR_Split",
        "DM_Engine_RR_Split",
    ],
    &[
        "Engine_FL_Split",
        "DM_Engine_FL_Split",
        "Lights_Engine_FL_Split",
        "Engine_FR_Split",
        "DM_Engine_FR_Split",
        "Lights_Engine_FR_Split",
    ],
    &["Nose_Shell", "dmg_Nose"],
];

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn asgard_flaps_stay_above_both_wings() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let names = [ASGARD_WINGS, &ASGARD_GROUPS.concat()].concat();
    for ship in ["ANVL_Asgard", "ANVL_Asgard_Collector_Military"] {
        for lod in 0..=2 {
            let control = hull(&mut resolver, &models, ship, lod)?;
            let part = control.root().ok_or("control")?;
            let source = models.model(part.geometry().ok_or("geometry")?, lod)?;
            assert!(part.model() == Some(&source.model), "{ship} LOD{lod}");
        }
        let assembly = hull(&mut resolver, &models, ship, 3)?;
        super::check_sources(assembly.root().ok_or("root")?, &models, 3, &names)?;
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn prowler_covers_keep_their_grilles_inside_the_paint() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let assembly = hull(&mut resolver, &models, "ESPR_Prowler", 2)?;
    let root = assembly.root().ok_or("root")?;
    super::check_sources(
        root,
        &models,
        2,
        &[
            "lg_front_cover_right",
            "lg_front_cover_right_damage",
            "lg_front_cover_left",
            "lg_front_cover_left_damage",
        ],
    )?;
    for (ship, lod) in [
        ("ESPR_Prowler", 1),
        ("ESPR_Prowler", 3),
        ("ESPR_Prowler_Utility", 2),
    ] {
        let control = hull(&mut resolver, &models, ship, lod)?;
        let part = control.root().ok_or("control")?;
        let source = models.model(part.geometry().ok_or("geometry")?, lod)?;
        assert!(part.model() == Some(&source.model), "{ship} LOD{lod}");
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn mantis_wings_keep_the_original_outer_rails() -> Result<(), Box<dyn Error>> {
    use std::collections::BTreeMap;

    use super::source_checks;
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
        let expected = BTreeMap::from(names.map(|name| (name, fine)));
        source_checks::provenance(root, model, source, &expected)?;
        let library = root.materials().library().ok_or("library")?;
        let level = model.lods.first().ok_or("level")?;
        source_checks::budget(&raw.model, &original.model, level, library, &names)?;
        assert!(crate::build_shell::supports::find(model, level, library).is_none());
    }
    Ok(())
}

pub(super) const STINGRAY: &[&str] = &["body", "wing_left", "wing_right", "flap_component_bay"];

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn eclipse_wingtips_keep_paired_decals() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let nodes = [
        super::source_checks::ECLIPSE,
        &["wingtip_left", "wingtip_right"],
    ]
    .concat();
    for ship in ["AEGS_Eclipse", "AEGS_Eclipse_BIS2950"] {
        matched_sources(&mut resolver, &models, ship, &nodes)?;
    }
    Ok(())
}

const STARFARER_SHELL: &[&str] = &[
    "body",
    "body_guts",
    "nose",
    "nose_guts",
    "body_nose_connect",
    "body_nose_connect_guts",
    "leg_left",
    "leg_left_guts",
    "leg_right",
    "leg_right_guts",
    "spoiler_mid",
    "spoiler_mid_guts",
    "wing_back_left",
    "wing_back_left_guts_01",
    "wing_back_left_guts_02",
    "wing_back_right",
    "wing_back_right_guts_01",
    "wing_back_right_guts_02",
];

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn coarse_hull_surfaces_keep_matched_original_sources() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for (name, nodes) in [
        ("MISC_Starfarer", STARFARER_SHELL),
        ("KRIG_S65_Stingray", STINGRAY),
        ("KRIG_S65_Stingray_BALLISTIC", STINGRAY),
        (
            "ORIG_890Jump",
            &[
                "Body",
                "Body_Front",
                "Front",
                "DM_Body",
                "DM_Body_Front",
                "DM_Front",
            ][..],
        ),
    ] {
        matched_sources(&mut resolver, &models, name, nodes)?;
    }
    for (name, panels) in [
        (
            "RSI_Skylark",
            &[
                &["geo_body", "anim_component_bay_door_bottom"][..],
                &[
                    "anim_cockpit_rear_inner_lip",
                    "anim_cockpit_rear_center_plate",
                ],
                &["anim_lg_front_panel_left", "anim_lg_front_panel_right"],
                &["anim_weapon_cover_bottom"],
            ][..],
        ),
        (
            "RSI_Galaxy",
            &[&["geo_body", "geo_nose", "geo_rear"][..]][..],
        ),
    ] {
        let assembly = hull(&mut resolver, &models, name, 3)?;
        deck_sources(assembly.root().ok_or("hull")?, &models, panels)?;
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn marauder_upper_flaps_keep_the_stripe_over_the_lining() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let assembly = hull(&mut resolver, &models, "DRAK_Marauder", 3)?;
    let part = assembly.root().ok_or("hull")?;
    deck_sources(part, &models, &[&["flap_top_left", "flap_top_right"]])
}

pub(super) fn matched_sources(
    resolver: &mut LoadoutResolver<'_>,
    models: &ArchiveModels<'_>,
    name: &str,
    nodes: &[&str],
) -> Result<(), Box<dyn Error>> {
    use std::collections::BTreeMap;

    let assembly = hull(resolver, models, name, 3)?;
    let part = assembly.root().ok_or("hull")?;
    let path = part.geometry().ok_or("geometry")?;
    let raw = models.model(path, 3)?;
    let fine = models.model(path, 2)?;
    let source = raw.model.lods.first().ok_or("source")?;
    let reference = fine.model.lods.first().ok_or("reference")?;
    let model = part.model().ok_or("model")?;
    assert_eq!(model.nodes, raw.model.nodes);
    let expected = nodes
        .iter()
        .map(|&n| (n, reference))
        .collect::<BTreeMap<_, _>>();
    super::source_checks::provenance(part, model, source, &expected)?;
    let library = part.materials().library().ok_or("library")?;
    let level = model.lods.first().ok_or("level")?;
    super::source_checks::budget(&raw.model, &fine.model, level, library, nodes)?;
    let control = hull(resolver, models, name, 2)?;
    let root = control.root().ok_or("control")?;
    assert!(root.model() == Some(&fine.model), "{name} LOD2");
    Ok(())
}

pub(super) fn deck_sources(
    part: &crate::Part,
    models: &ArchiveModels<'_>,
    panels: &[&[&str]],
) -> Result<(), Box<dyn Error>> {
    use crate::build_shell::{self, hierarchy, supports};
    use p4kx_model::ModelFile;
    use std::collections::{BTreeMap, BTreeSet};

    let path = part.geometry().ok_or("path")?;
    let model = part.model().ok_or("model")?;
    let lib = part.materials().library().ok_or("materials")?;
    let raw = models.model(path, 3)?.model;
    let finer = models.model(path, 2)?.model;
    let detail = models.model(path, 1)?.model;
    let base = raw.lods.first().ok_or("base")?;
    let fine = finer.lods.first().ok_or("skin")?;
    let high = detail.lods.first().ok_or("details")?;
    let primary = build_shell::replacements(
        build_shell::candidates(&raw, lib),
        &raw,
        &detail,
        lib,
        ModelFile::LodGeometry(1),
        usize::MAX,
    );
    let mut expected = BTreeMap::new();
    for id in primary {
        expected.insert(raw.nodes.get(id).ok_or("primary")?.name.as_str(), high);
    }
    let select = |budget| {
        let (group, level) = supports::additional(&raw, base, lib)?;
        assert_eq!(level, fine.level);
        group.select(&raw, base, fine, lib, budget)
    };
    let mut nodes = BTreeSet::new();
    for &group in panels {
        let mut ids = BTreeSet::new();
        for &name in group {
            assert!(expected.insert(name, fine).is_none());
            ids.insert(hierarchy::unique(&raw, name).ok_or("panel")?);
        }
        nodes.extend(&ids);
        let meshes = fine.meshes.iter().filter(|mesh| nodes.contains(&mesh.node));
        let cost = super::source_checks::added_vertices(meshes, base, fine)?;
        assert_eq!(select(cost).as_ref(), Some(&nodes));
        let partial = select(cost.checked_sub(1).ok_or("partial budget")?).unwrap_or_default();
        assert!(partial.is_disjoint(&ids), "{group:?} must stay together");
    }
    assert_eq!(model.nodes, raw.nodes);
    super::source_checks::provenance(part, model, base, &expected)
}
