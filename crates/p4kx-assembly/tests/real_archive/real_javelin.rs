// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Javelin exterior and interior bindings.

use std::error::Error;

use p4kx_assembly::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, Attachment, EntityInterior,
    InteriorOptions, LoadoutChanges, LoadoutResolver, Placement, WorldBox,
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

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn javelin_interior_and_copilot_use_their_archive_sources() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, real_archive_key().ok())?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge)
        .with_files(&files)
        .with_vehicle_appearance()
        .stopping_at_docked_vehicles();
    let record = resolver.entities().find("AEGS_Javelin")?;
    let tree = resolver.resolve(&record)?;
    let assembly = Assembly::build(
        &tree,
        &ArchiveModels::new(&archive),
        &AssemblyOptions::default(),
    )?;
    check_integrated_thrusters(&assembly);
    check_bridge_access(&assembly)?;
    check_support_engines(&assembly);
    let interior = EntityInterior::build(&archive, &assembly, &tree, &InteriorOptions::default())?;
    let lights = interior
        .containers()
        .iter()
        .filter(|c| c.reference().file().ends_with("ext_lights.socpak"))
        .map(|c| c.interior().lights())
        .collect::<Vec<_>>();
    assert_eq!(lights.len(), 1);
    assert!(lights.first().is_some_and(|&count| count > 0));
    check_floor(&interior)?;
    for name in [
        "cg_airlock_cap",
        "aegs_ev_shaft_wall_a",
        "eng_cor_floor_vent_2m_a",
        "cor_ceiling_sign_post_engine_rm",
    ] {
        let part = interior
            .containers()
            .iter()
            .flat_map(|c| c.interior().parts())
            .find(|p| p.name() == name)
            .ok_or_else(|| format!("missing {name}"))?;
        assert!(part.model().is_some(), "{name}");
        assert!(
            part.material_archive_origins().library().is_some(),
            "{name}"
        );
    }
    let display = |station| assembly.parts().iter().find(|p| p.path() == station);
    let pilot = display("hardpoint_dashboard_pilot/Display_HUD").ok_or("pilot")?;
    let copilot = display("hardpoint_dashboard_copilot/Display_HUD").ok_or("copilot")?;
    assert!(matches!(copilot.placement(), Placement::Helper(_)));
    for (a, b) in pilot
        .local()
        .translation()
        .into_iter()
        .zip(copilot.local().translation())
    {
        assert!((a - b).abs() < 0.001);
    }
    Ok(())
}

fn check_support_engines(assembly: &Assembly) {
    let mut placed = 0;
    let mut unanchored = 0;
    for part in assembly
        .parts()
        .iter()
        .filter(|part| part.class_name() == "AEGS_Javelin_Thruster_Main_02")
    {
        if matches!(part.placement(), Placement::Origin) && part.local().is_identity() {
            assert!(
                part.model().is_none(),
                "{} overlaps the habitation deck",
                part.path()
            );
            assert!(
                assembly
                    .issues()
                    .iter()
                    .any(|issue| issue.path() == part.path()
                        && issue.kind().code() == "engine_mount_missing"
                        && issue.kind().skips()),
                "missing mount reported for {}",
                part.path()
            );
            unanchored += 1;
        } else {
            assert!(
                part.model().is_some(),
                "mounted support engine at {}",
                part.path()
            );
            placed += 1;
        }
    }
    assert_eq!(placed, 8, "eight support engines on the tail");
    assert_eq!(unanchored, 2, "two unplaced nose engines");
}

fn check_bridge_access(assembly: &Assembly) -> Result<(), Box<dyn Error>> {
    for suffix in [
        "copilot",
        "captain",
        "dashboard_captain",
        "mid_left",
        "mid_right",
    ] {
        let path = format!("hardpoint_seataccess_{suffix}");
        let access = assembly
            .parts()
            .iter()
            .find(|part| part.path() == path)
            .ok_or_else(|| format!("missing {path}"))?;
        assert!(
            matches!(access.placement(), Placement::PortNode),
            "anchor for {path}"
        );
        let model = access
            .model()
            .ok_or_else(|| format!("no interaction model at {path}"))?;
        assert!(
            model
                .nodes
                .iter()
                .any(|node| node.name == "IP_SeatAccess_Pilot"),
            "interaction point at {path}"
        );
        assert!(
            model.lods.iter().all(|lod| lod.meshes.is_empty()),
            "no extra seat mesh at {path}"
        );
        assert!(
            assembly.issues().iter().any(|issue| issue.path() == path
                && issue.kind().code() == "vehicle_class_fallback"
                && !issue.kind().skips()),
            "source recorded at {path}"
        );
    }
    Ok(())
}

fn check_integrated_thrusters(assembly: &Assembly) {
    let integrated = assembly
        .issues()
        .iter()
        .filter(|issue| issue.kind().code() == "integrated_thruster")
        .collect::<Vec<_>>();
    assert_eq!(
        integrated.len(),
        16,
        "eight side and eight top or bottom grilles"
    );
    assert!(
        integrated.iter().all(|issue| !issue.kind().skips()),
        "integrated grilles remain visible"
    );
}

fn check_floor(interior: &EntityInterior) -> Result<(), Box<dyn Error>> {
    let floor = interior
        .containers()
        .iter()
        .flat_map(|container| container.interior().parts())
        .find(|part| {
            part.name() == "eng_cor_floor_vent_2m_a"
                && (part.local().translation()[0] - 8.375).abs() < 0.001
        })
        .ok_or("engine room floor")?;
    let mut bounds = None;
    WorldBox::grow_with_model(
        &mut bounds,
        floor.model().ok_or("floor mesh")?,
        floor.local(),
    );
    let bounds = bounds.ok_or("floor bounds")?;
    for (actual, expected) in [
        (bounds.min(), [8.375, 40.125, -11.092]),
        (bounds.max(), [10.375, 44.125, -10.844]),
    ] {
        for (coordinate, target) in actual.into_iter().zip(expected) {
            assert!((coordinate - target).abs() < 0.002, "{bounds:?}");
        }
    }
    Ok(())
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
