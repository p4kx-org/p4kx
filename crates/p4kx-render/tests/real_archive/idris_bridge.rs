// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The bridge floor of a capital ship with a full-detail interior.

use std::error::Error;

use super::ship::{self, Ship};

const FLOOR: &str = "aegs_idris_bridge_floor";
const PILOT: &str = "hardpoint_seat_pilot_left";
const FRAME_HALF_WIDTH_METRES: f32 = 0.3;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn idris_m_bridge_floor_follows_the_interior_toggle() -> Result<(), Box<dyn Error>> {
    let vessel = Ship::with_interior("AEGS_Idris_M", 0)?;
    let pilot = vessel
        .assembly
        .part_at(PILOT)
        .ok_or("no pilot seat")?
        .world()
        .translation();
    let floor = vessel
        .scene
        .parts()
        .iter()
        .position(|part| part.is_interior() && part.name().rsplit('/').next() == Some(FLOOR))
        .ok_or("bridge floor absent from the source")?;
    let camera = ship::close_up(pilot, FRAME_HALF_WIDTH_METRES, 60.0, 80.0);
    for enabled in [true, false] {
        assert_eq!(
            vessel.draws(floor, &camera, enabled),
            enabled,
            "floor under pilot with interior={enabled}, skipped {:?}",
            vessel.scene.left()
        );
    }
    Ok(())
}
