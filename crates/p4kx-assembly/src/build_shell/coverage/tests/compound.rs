// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::{Mesh, Transform};

use super::plates;
use crate::build_shell::coverage::compound::{self, Section};

fn panel(low: f32, high: f32, slot: u16) -> Result<Mesh, Box<dyn Error>> {
    let mut mesh = plates(low, high)?;
    for range in &mut mesh.submeshes {
        range.material_id = slot;
    }
    Ok(mesh)
}

fn section<'a>(coarse: &'a Mesh, fine: &'a Mesh, offset: f32) -> Section<'a> {
    let mut frame = Transform::IDENTITY;
    frame.rows[0][3] = offset;
    Section {
        coarse,
        fine,
        frame,
    }
}

fn restored(parts: &[Section<'_>]) -> Option<bool> {
    compound::restored(parts, |id| id == 0, |id| id == 1)
}

#[test]
fn shared_exterior_is_measured_in_the_common_frame() -> Result<(), Box<dyn Error>> {
    let shell = panel(0., 1., 0)?;
    let exposed = panel(0.03, 1.03, 1)?;
    let covered = panel(0.03, 0.97, 1)?;
    let mut parts = [
        section(&shell, &shell, 0.),
        section(&shell, &shell, 1.),
        section(&exposed, &covered, 1.),
    ];
    assert_eq!(restored(&parts), Some(true));
    let [_, _, inner] = &mut parts;
    *inner = section(&covered, &exposed, 1.);
    assert_eq!(restored(&parts), Some(false));
    let [_, _, inner] = &mut parts;
    *inner = section(&exposed, &covered, 2.);
    assert_eq!(restored(&parts), Some(false));
    Ok(())
}

#[test]
fn a_smaller_breakthrough_on_the_far_side_is_still_a_regression() -> Result<(), Box<dyn Error>> {
    let shell = panel(0., 1., 0)?;
    let exposed = panel(0.03, 1.03, 1)?;
    let covered = panel(0.03, 0.97, 1)?;
    let mut edge = panel(-0.02, 0.97, 1)?;
    for point in &mut edge.positions {
        point[0] /= 32.;
    }
    let parts = [
        section(&shell, &shell, 0.),
        section(&exposed, &covered, 0.),
        section(&covered, &edge, 0.),
    ];
    assert_eq!(restored(&parts), Some(false));
    Ok(())
}

#[test]
fn an_invalid_child_triangle_invalidates_the_whole_group() -> Result<(), Box<dyn Error>> {
    let shell = panel(0., 1., 0)?;
    let exposed = panel(0.03, 1.03, 1)?;
    let mut covered = panel(0.03, 0.97, 1)?;
    *covered.indices.first_mut().ok_or("triangle")? = u32::MAX;
    let parts = [section(&shell, &shell, 0.), section(&exposed, &covered, 0.)];
    assert_eq!(restored(&parts), None);
    Ok(())
}
