// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::{Mesh, Transform};

use super::plates;
use crate::build_shell::coverage::upper;

#[test]
fn upper_panel_needs_overlapping_paint_above_the_skin() -> Result<(), Box<dyn Error>> {
    let flap = plates(-0.02, 0.)?;
    let mut skin = plates(-0.2, 0.02)?;
    for point in &mut skin.positions {
        point[0] += 4.;
        point[1] += 3.;
    }
    let mut frame = Transform::IDENTITY;
    frame.rows[0][3] = 4.;
    frame.rows[1][3] = 3.;
    let fixed = plates(-0.02, 0.04)?;
    let restores = |panel: &Mesh, material: u16| {
        upper::restored(
            [&flap, &skin],
            [panel, &skin],
            [&frame, &Transform::IDENTITY],
            |id| id == material,
            |_| true,
        )
    };
    let paint = flap.submeshes.last().ok_or("top")?.material_id;
    assert!(restores(&fixed, paint));
    assert!(!restores(&flap, paint));
    assert!(!restores(&plates(-0.03, 0.02)?, paint));
    assert!(!restores(&plates(-0.01, 0.)?, paint));
    assert!(!restores(&fixed, u16::MAX));
    let mut narrow = plates(-0.02, 0.04)?;
    for point in &mut narrow.positions {
        point[0] *= 0.8;
    }
    assert!(!restores(&narrow, paint));
    let mut displaced = fixed;
    for point in &mut displaced.positions {
        point[0] += 1.5;
    }
    assert!(!restores(&displaced, paint));
    Ok(())
}
