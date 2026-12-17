// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::Mesh;

use super::plates;
use crate::build_shell::coverage::side;

fn cladding(depth: f32) -> Result<Mesh, Box<dyn Error>> {
    let mut mesh = plates(0.0, depth)?;
    for point in &mut mesh.positions {
        point.rotate_right(1);
    }
    let [panel, frame] = mesh.submeshes.as_mut_slice() else {
        return Err("panel and frame".into());
    };
    panel.material_id = 0;
    frame.material_id = 1;
    mesh.indices.get_mut(6..).ok_or("frame")?.reverse();
    Ok(mesh)
}

#[test]
fn the_right_panel_must_cover_the_same_frame_at_close_range() -> Result<(), Box<dyn Error>> {
    let outside = cladding(0.005)?;
    let inside = cladding(-0.005)?;
    let fixed = |fine: &Mesh| side::restored(&outside, fine, |id| id == 0, |id| id == 1);
    assert!(fixed(&inside));
    assert!(!fixed(&outside));
    assert!(!fixed(&cladding(0.0)?));
    assert!(!fixed(&cladding(-0.1)?));
    assert!(!side::restored(
        &inside,
        &outside,
        |id| id == 0,
        |id| id == 1
    ));
    assert!(!side::restored(
        &outside,
        &inside,
        |id| id == 2,
        |id| id == 1
    ));
    assert!(!side::restored(
        &outside,
        &inside,
        |id| id == 0,
        |id| id == 2
    ));
    Ok(())
}

#[test]
fn a_smaller_or_displaced_panel_cannot_hide_exposed_structure() -> Result<(), Box<dyn Error>> {
    let outside = cladding(0.005)?;
    let mut inside = cladding(-0.005)?;
    let fixed = |fine: &Mesh| side::restored(&outside, fine, |id| id == 0, |id| id == 1);
    for position in inside.positions.iter_mut().take(4) {
        position[1] *= 0.5;
    }
    assert!(!fixed(&inside));
    let mut displaced = cladding(-0.005)?;
    for position in &mut displaced.positions {
        position[0] += 0.1;
    }
    assert!(!fixed(&displaced));
    Ok(())
}
