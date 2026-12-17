// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::error::Error;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

use super::{joints, joints::hull, source_checks};
use crate::{ArchiveFiles, ArchiveModels, LoadoutResolver, ModelProvider};

pub(super) const PULSE_GROUPS: [&[&str]; 5] = [
    &["nose", "dmg_body_front"],
    &[
        "component_housing_mesh",
        "dmg_component_housing_mesh",
        "component_housing_sponsor",
        "component_housing_plug_mesh",
    ],
    &[
        "body_spoiler_lower_mesh",
        "dmg_body_spoiler_lower_mesh",
        "body_spoiler_lower_sponsors",
    ],
    &[
        "body_spoiler_upper_left_mesh",
        "dmg_body_spoiler_upper_mesh_a_debris",
        "body_spoiler_upper_left_sponsor",
        "body_spoiler_upper_right_mesh",
        "dmg_body_spoiler_upper_mesh_a",
        "body_spoiler_upper_right_sponsor",
    ],
    &[
        "arm_front_left_debris_a",
        "dmg_arm_front_left_debris_a",
        "arm_front_left_debris_a_panel",
        "arm_front_right_debris_a",
        "dmg_arm_front_right_debris_a",
        "arm_front_right_debris_a_panel",
    ],
];

pub(super) const IRONCLAD: &[&str] = &[
    "body_mid",
    "vtol_nacelle_left",
    "vtol_nacelle_right",
    "body",
    "dbr_engine_fairing_018",
    "dbr_engine_fairing_043",
    "dbr_rear_lower_detatch_panel_004",
    "dbr_rear_lower_detatch_panel_003",
    "dbr_rear_lower_detatch_panel_01",
    "dbr_rear_lower_detatch_panel_02",
];

pub(super) const CUTLASS: &[&str] = &["Body", "Thruster_Main_Left", "Thruster_Main_Right"];

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn flight_panels_keep_their_coatings_and_supporting_surfaces() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let wings = ["body", "dbr_front_wing_left", "dbr_front_wing_right"];
    let pitbull = hull(&mut resolver, &models, "DRAK_Pitbull", 3)?;
    joints::deck_sources(pitbull.root().ok_or("root")?, &models, &[&wings])?;
    for ship in [
        "AEGS_Avenger_Stalker",
        "AEGS_Avenger_Titan",
        "AEGS_Avenger_Titan_Renegade",
        "AEGS_Avenger_Warlock",
    ] {
        check(&mut resolver, &models, ship, 3, 2, &["Nose"])?;
    }
    let covers = PULSE_GROUPS.concat();
    for ship in ["MRAI_Pulse", "MRAI_Pulse_LX", "MRAI_Pulse_Collector_Civ"] {
        check(&mut resolver, &models, ship, 3, 2, &covers)?;
        check(&mut resolver, &models, ship, 2, 1, &["body", "dmg_body"])?;
    }
    Ok(())
}

fn check(
    resolver: &mut LoadoutResolver<'_>,
    models: &ArchiveModels<'_>,
    ship: &str,
    level: u32,
    reference: u32,
    names: &[&str],
) -> Result<(), Box<dyn Error>> {
    let assembly = hull(resolver, models, ship, level)?;
    let part = assembly.root().ok_or("root")?;
    let path = part.geometry().ok_or("geometry")?;
    let raw = models.model(path, level)?;
    let finer = models.model(path, reference)?;
    let model = part.model().ok_or("model")?;
    assert_eq!(model.nodes, raw.model.nodes);
    let source = raw.model.lods.first().ok_or("source")?;
    let fine = finer.model.lods.first().ok_or("reference")?;
    let expected = names
        .iter()
        .map(|&name| (name, fine))
        .collect::<BTreeMap<_, _>>();
    source_checks::provenance(part, model, source, &expected)?;
    let lib = part.materials().library().ok_or("library")?;
    let lod = model.lods.first().ok_or("assembled hull")?;
    source_checks::budget(&raw.model, &finer.model, lod, lib, names)?;
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn cutlass_preserves_the_hull_openings_and_both_engine_recesses() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for (ship, nodes) in [
        ("DRAK_Cutlass_Blue", CUTLASS),
        ("DRAK_Cutlass_Red", CUTLASS),
        ("DRAK_Cutlass_Black", CUTLASS.get(1..).ok_or("fairings")?),
    ] {
        check(&mut resolver, &models, ship, 3, 2, nodes)?;
        let edition = format!("{ship}_BIS2950");
        if resolver.entities().by_class_name(&edition).is_some() {
            check(&mut resolver, &models, &edition, 3, 2, nodes)?;
        }
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn recessed_hull_surfaces_keep_the_original_sections() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let mut verify = |ship: &str, level, reference, names: &[&str]| {
        check(&mut resolver, &models, ship, level, reference, names)
    };
    verify("ORIG_m50", 1, 0, &["Body"])?;
    let underside = ["Pod", "Pod_damage", "Body_Panels_02", "Body_Damage"];
    verify("BANU_Defender", 3, 2, &underside)?;
    for ship in ["DRAK_Ironclad", "DRAK_Ironclad_Assault"] {
        verify(ship, 3, 2, IRONCLAD)?;
    }
    for ship in [
        "CRUS_Spirit_C1",
        "CRUS_Spirit_C1_Civilian",
        "CRUS_Spirit_A1",
    ] {
        for level in [2, 3] {
            verify(ship, level, 1, &["wing_base_left", "wing_base_right"])?;
        }
    }
    let doors = ["left", "right"]
        .into_iter()
        .flat_map(|side| {
            [
                "front_01_b",
                "front_02_b",
                "front_03_b",
                "rear_01_b",
                "rear_02",
                "rear_03_b",
                "rear_04_b",
            ]
            .map(|part| format!("mesh_door_fan_{side}_{part}"))
        })
        .collect::<Vec<_>>();
    let mut nodes = vec!["Nose"];
    nodes.extend(doors.iter().map(String::as_str));
    for variant in ["CL", "ES", "LN", "LX", "MR", "SE"] {
        verify(&format!("RSI_Aurora_GS_{variant}"), 3, 2, &nodes)?;
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn fuselage_keeps_both_linings_below_the_paint() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let nodes = ["nose", "damage_nose", "tail", "damage_tail"];
    for ship in ["ORIG_300i", "ORIG_315p", "ORIG_325a", "ORIG_350r"] {
        check(&mut resolver, &models, ship, 2, 1, &nodes)?;
        let assembly = hull(&mut resolver, &models, ship, 3)?;
        let part = assembly.root().ok_or("hull")?;
        let panels = [
            "wing_left_top",
            "damage_wing_left_top",
            "wing_right_top",
            "damage_wing_right_top",
        ];
        joints::deck_sources(part, &models, &[&panels])?;
        let path = part.geometry().ok_or("geometry")?;
        let raw = models.model(path, 3)?;
        let fine = models.model(path, 1)?;
        let model = part.model().ok_or("model")?;
        let lod = model.lods.first().ok_or("level")?;
        let lib = part.materials().library().ok_or("library")?;
        source_checks::budget(&raw.model, &fine.model, lod, lib, &nodes)?;
        for level in [0, 1] {
            let assembly = hull(&mut resolver, &models, ship, level)?;
            let part = assembly.root().ok_or("hull")?;
            let raw = models.model(part.geometry().ok_or("geometry")?, level)?;
            assert_eq!(part.model(), Some(&raw.model));
        }
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn separated_canopy_and_clad_pods_keep_their_source_meshes() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for level in [2, 3] {
        check(
            &mut resolver,
            &models,
            "ORIG_m80",
            level,
            1,
            &["canopy", "body", "nose"],
        )?;
    }
    let panels = ["nacelle_bottom_left", "nacelle_left", "nacelle_right"];
    for ship in [
        "RSI_Constellation_Phoenix_GS",
        "RSI_Constellation_Taurus_GS",
        "RSI_Constellation_Taurus_GS_Military",
    ] {
        check(&mut resolver, &models, ship, 3, 2, &panels)?;
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn spoiler_and_both_shells_separate_their_paint() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let sections = ["body", "dbr_body_left", "dbr_body_right", "dbr_spoiler"];
    for level in [2, 3] {
        check(&mut resolver, &models, "MISC_Starlite", level, 1, &sections)?;
    }
    Ok(())
}
