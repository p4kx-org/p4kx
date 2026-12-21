// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Mounted side turrets on the Javelin.

use std::error::Error;

use p4kx_assembly::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, Attachment, LoadoutChanges,
    LoadoutResolver, Placement,
};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn javelin_side_turrets_use_six_hull_mounts() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, real_archive_key().ok())?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge)
        .with_files(&files)
        .with_vehicle_appearance();
    let record = resolver.entities().find("AEGS_Javelin")?;
    let port = "hardpoint_turret_front_left_upper";
    let mut raw = LoadoutResolver::new(&forge).with_files(&files);
    if raw
        .entities()
        .by_class_name("AEGS_Javelin_Side_Turret_Front")
        .is_none()
    {
        let original = raw.resolve(&record)?;
        assert!(
            original
                .ports()
                .iter()
                .any(|p| p.name() == port && matches!(p.attachment(), Attachment::Unresolved(_)))
        );
    }
    let changed = resolver.resolve_changed(&record, &LoadoutChanges::new().exclude(port))?;
    assert!(
        !changed
            .node()
            .ports()
            .iter()
            .any(|p| p.name() == port && matches!(p.attachment(), Attachment::Entity(_)))
    );
    let tree = resolver.resolve(&record)?;
    let assembly = Assembly::build(
        &tree,
        &ArchiveModels::new(&archive),
        &AssemblyOptions::default(),
    )?;
    check_stations(&assembly)
}

fn check_stations(assembly: &Assembly) -> Result<(), Box<dyn Error>> {
    for (station, model) in [
        ("front", "turret.cga"),
        ("centre", "turret_middle.cga"),
        ("rear", "turret_rear.cga"),
    ] {
        for side in ["left", "right"] {
            let path = format!("hardpoint_turret_{station}_{side}_upper");
            let part = assembly
                .parts()
                .iter()
                .find(|part| part.path() == path)
                .ok_or_else(|| format!("missing {path}"))?;
            assert!(
                part.geometry().is_some_and(|file| file.ends_with(model)),
                "{path}"
            );
            assert!(part.model().is_some(), "{path}");
            assert!(
                matches!(part.placement(), Placement::Helper(_) | Placement::PortNode),
                "{path}"
            );
            check_weapons(assembly, &path)?;
            let interior = format!("{path}/hardpoint_interior");
            assert!(
                !assembly
                    .issues()
                    .iter()
                    .any(|issue| issue.path() == interior && issue.kind().skips()),
                "{interior}"
            );
        }
    }
    Ok(())
}

fn check_weapons(assembly: &Assembly, path: &str) -> Result<(), Box<dyn Error>> {
    for (port, helper) in [
        ("hardpoint_weapon_left", "turret_bl"),
        ("hardpoint_weapon_right", "turret_br"),
        ("hardpoint_gimbal_left", "turret_tl"),
        ("hardpoint_gimbal_right", "turret_tr"),
    ] {
        let mount = format!("{path}/{port}");
        let weapon = assembly
            .parts()
            .iter()
            .find(|part| part.path() == mount)
            .ok_or_else(|| format!("missing {mount}"))?;
        assert!(weapon.model().is_some(), "{mount}");
        assert!(
            matches!(weapon.placement(), Placement::Helper(name) if name == helper),
            "{mount}"
        );
    }
    Ok(())
}
