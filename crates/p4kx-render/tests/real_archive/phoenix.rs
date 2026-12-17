// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The Phoenix GS carries its rear mount at the position specified by its port.

use std::error::Error;

use super::ship::{self, Ship};

const PORT: &str = "hardpoint_PDC";
const FRAME_HALF_WIDTH_METRES: f32 = 0.8;
const VIEWS_DEGREES: [(f32, f32); 3] = [(90.0, 4.0), (-105.0, 12.0), (140.0, 35.0)];

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn phoenix_gs_draws_the_mount_at_its_declared_pose() -> Result<(), Box<dyn Error>> {
    for lod in [0, 1] {
        let vessel = Ship::with_interior("RSI_Constellation_Phoenix_GS", lod)?;
        assert!(
            vessel.scene.interior_parts() > 0,
            "missing interior at LOD {lod}"
        );
        let port = vessel
            .tree
            .ports()
            .iter()
            .find(|port| port.name() == PORT)
            .and_then(|port| port.definition())
            .and_then(|definition| definition.transform())
            .ok_or("missing port transform")?;
        let declared = p4kx_assembly::offset_transform(port.position(), port.rotation());
        let mount = vessel.assembly.part_at(PORT).ok_or("missing mount")?;
        assert_eq!(mount.world(), &declared, "LOD {lod}");

        let scene_index = vessel
            .scene
            .parts()
            .iter()
            .position(|part| part.path() == PORT)
            .ok_or("mount absent from scene")?;
        for (azimuth, elevation) in VIEWS_DEGREES {
            let camera =
                ship::close_up(port.position(), FRAME_HALF_WIDTH_METRES, azimuth, elevation);
            for interior in [true, false] {
                assert!(
                    vessel.draws(scene_index, &camera, interior),
                    "LOD {lod}, interior={interior}, view {azimuth}°, {elevation}°"
                );
            }
        }
    }
    Ok(())
}
