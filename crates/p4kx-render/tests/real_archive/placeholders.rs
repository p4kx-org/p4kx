// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Static previews retain the attachment hierarchy without drawing authoring proxies.

use std::error::Error;

use super::ship::Ship;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn painted_housings_keep_their_matching_inserts_and_archive_sources() -> Result<(), Box<dyn Error>>
{
    let ship = Ship::with_interior("RSI_Polaris", 3)?;
    let root = ship.assembly.parts().first().ok_or("root")?;
    let model = root.model().ok_or("model")?;
    let lod = model.lods.first().ok_or("LOD")?;
    assert_eq!(lod.level, 3);
    let check = |name: &str, level| -> Result<(), Box<dyn Error>> {
        let mesh = lod
            .meshes
            .iter()
            .find(|m| {
                model
                    .nodes
                    .get(m.node)
                    .is_some_and(|node| node.name == name)
            })
            .ok_or_else(|| format!("missing {name}"))?;
        let origin = mesh.origin().ok_or("mesh source")?;
        assert_eq!(origin.lod, level, "{name}");
        assert!(model.chunks.iter().any(|chunk| origin.matches_chunk(chunk)));
        let inputs = root.model_archive_sources().iter().filter(|input| {
            input.file() == origin.file && input.origin().is_some() && input.supplies(model)
        });
        assert_eq!(inputs.count(), 1, "{name}");
        Ok(())
    };
    for side in ["Left", "Right"] {
        let suffix = format!("Mesh_Thruster_Housing_Middle_{side}");
        for prefix in ["M_DET_", "DMG_DET_Rear_"] {
            check(&format!("{prefix}{suffix}"), 1)?;
        }
    }
    check("M_Body", 1)?;
    check("M_Rear", 1)?;
    check("M_Neck_Front", lod.level)?;
    check("M_Neck_Rear", lod.level)?;
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn landing_gear_uses_an_intact_primary_uv_set() -> Result<(), Box<dyn Error>> {
    let ship = Ship::with_interior("ORIG_400i", 1)?;
    for (name, level) in [("front", 0), ("left", 1), ("right", 1)] {
        let path = format!("landing_gear/hardpoint_landinggear_{name}");
        let part = ship.assembly.part_at(&path).ok_or("landing gear")?;
        let model = part.model().ok_or("gear model")?;
        let lod = model.lods.first().ok_or("LOD")?;
        assert_eq!(lod.level, level, "{path}");
        let [mesh] = lod.meshes.as_slice() else {
            return Err("expected one gear mesh".into());
        };
        assert_eq!(mesh.non_finite_primary_uvs, 0, "{path}");
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn dashboard_overlay_follows_the_instrument_without_moving_the_lamps() -> Result<(), Box<dyn Error>>
{
    let ship = Ship::with_interior("CNOU_HoverQuad", 1)?;
    let instrument = ship
        .assembly
        .part_at("hardpoint_dashboard_pilot")
        .ok_or("dashboard")?;
    let interior = ship.assembly.interior().ok_or("interior")?;
    let room = interior.containers().first().ok_or("room")?;
    let parts = room.interior().parts();
    let overlay = parts
        .iter()
        .find(|part| {
            part.name()
                .eq_ignore_ascii_case("cnou_hoverquad_dashboard_lights")
        })
        .ok_or("overlay")?;
    let lamp = parts
        .iter()
        .find(|part| part.name().eq_ignore_ascii_case("head_light_left"))
        .ok_or("headlight")?;
    let lamp_pose = room.placement().then(lamp.world());
    assert!(lamp_pose.translation()[1] > 1.9);
    let pose = room.placement().then(overlay.world());
    for (actual, expected) in pose
        .translation()
        .into_iter()
        .zip(instrument.local().translation())
    {
        assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
    }
    assert_eq!(ship.scene.bounds_of(true), ship.scene.bounds_of(false));
    assert!(ship.scene.parts().iter().any(|p| {
        p.name()
            .eq_ignore_ascii_case("Interior/cnou_hoverquad_dashboard_lights")
            && p.triangles() > 0
    }));
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn a_temp_box_without_a_material_is_only_an_attachment_anchor() -> Result<(), Box<dyn Error>> {
    let ship = Ship::with_interior("RSI_Scorpius_Antares", 1)?;
    let path = "hardpoint_turret_missile_camera";
    let part = ship.assembly.part_at(path).ok_or("camera")?;
    let model = part.model().ok_or("proxy")?;
    assert_eq!(model.nodes.first().ok_or("node")?.name, "TempBox");
    let drawn = ship
        .scene
        .parts()
        .iter()
        .find(|p| p.path() == path)
        .ok_or("anchor")?;
    assert_eq!(drawn.triangles(), 0);
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn remote_interior_ranges_do_not_displace_the_camera() -> Result<(), Box<dyn Error>> {
    for name in [
        "ANVL_Carrack",
        "GLSN_Basher",
        "AEGS_Hammerhead_GS",
        "ESPR_Prowler",
        "MISC_Fortune",
        "MISC_Starfarer",
        "ORIG_890Jump",
    ] {
        let ship = Ship::with_interior(name, 1)?;
        let scene = &ship.scene;
        if name == "ANVL_Carrack" {
            assert_eq!(scene.bounds_of(true).min, scene.bounds_of(false).min);
        } else {
            assert_eq!(scene.bounds_of(true), scene.bounds_of(false), "{name}");
        }
        let corrected = match name {
            "ANVL_Carrack" => Some("crk_med_bay_DoctorsOffice.cgf"),
            "ESPR_Prowler" => Some("ESPR_Prowler_Component_Housing_Right.cga"),
            "MISC_Fortune" => Some("misc_fortune_personal_storage.cga"),
            "MISC_Starfarer" => Some("misc_starfarer_fuel_module_balcony.cgf"),
            "ORIG_890Jump" => Some("orig_890j_cargobay.cgf"),
            _ => None,
        };
        if let Some(file) = corrected {
            let model = ship
                .assembly
                .interior()
                .ok_or("interior")?
                .containers()
                .iter()
                .flat_map(|room| room.interior().parts())
                .filter_map(|part| part.model())
                .find(|model| model.name.eq_ignore_ascii_case(file))
                .ok_or("interior model")?;
            assert_eq!(model.lods.first().ok_or("LOD")?.level, 0, "{file}");
        }
        if name == "MISC_Fortune" {
            let storage = scene
                .parts()
                .iter()
                .find(|part| part.name() == "Interior/Personal_Storage_Habitation")
                .ok_or("storage")?;
            assert!(storage.triangles() > 0);
        }
    }
    Ok(())
}
