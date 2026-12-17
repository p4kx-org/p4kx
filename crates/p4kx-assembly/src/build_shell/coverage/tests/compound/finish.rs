// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::Mesh;

use super::{Section, panel, section};
use crate::build_shell::coverage::compound::Outside;
use crate::build_shell::coverage::finish;

#[test]
fn overlay_needs_the_same_close_skin_underneath_in_both_levels() -> Result<(), Box<dyn Error>> {
    let patch = |depth| -> Result<Mesh, Box<dyn Error>> {
        let mut mesh = panel(depth, 0., 0)?;
        mesh.submeshes.first_mut().ok_or("tile")?.material_id = 1;
        Ok(mesh)
    };
    let covered = |current: &Mesh, target: &Mesh| {
        finish::covered_underside(
            &section(current, target, 0.),
            |id| id == 1,
            |id| id == 0,
            |_| true,
        )
    };
    let protruding = patch(-0.005)?;
    let skin = panel(0., 1., 0)?;
    assert_eq!(covered(&protruding, &skin), Some(true));
    assert_eq!(covered(&protruding, &protruding), Some(false));
    assert_eq!(covered(&patch(0.005)?, &skin), Some(false));
    assert_eq!(covered(&patch(-0.1)?, &skin), Some(false));
    assert_eq!(covered(&panel(-0.005, 0., 1)?, &skin), Some(false));
    let recessed = panel(0.1, 1., 0)?;
    assert_eq!(covered(&protruding, &recessed), Some(false));
    Ok(())
}

#[test]
fn mirrored_finishes_require_two_visible_coincident_surfaces() -> Result<(), Box<dyn Error>> {
    let coat = |slot| -> Result<Mesh, Box<dyn Error>> {
        let mut mesh = panel(0., 1., slot)?;
        for p in &mut mesh.positions {
            p[0] -= 0.5;
        }
        Ok(mesh)
    };
    let original = coat(0)?;
    let matched = |candidate: &Mesh| {
        finish::mirrored(
            &section(&original, candidate, 0.),
            finish::DepthChange::Flush,
            |id| id == 0,
            |id| id == 1,
            |_| true,
        )
    };
    assert_eq!(matched(&coat(1)?), Some(true));
    assert_eq!(matched(&original), Some(false));
    let mut shifted = coat(1)?;
    for point in &mut shifted.positions {
        point[2] += 0.1;
    }
    assert_eq!(matched(&shifted), Some(false));
    let mut half = coat(1)?;
    for position in half.positions.iter_mut().take(4) {
        position[0] = position[0].max(0.);
    }
    assert_eq!(matched(&half), Some(false));
    let mut behind = coat(1)?;
    behind.submeshes.first_mut().ok_or("bottom")?.material_id = 2;
    assert_eq!(matched(&behind), Some(false));
    Ok(())
}

#[test]
fn mirrored_relief_needs_a_close_pair_across_the_hull_axis() -> Result<(), Box<dyn Error>> {
    let original = panel(0., 1., 0)?;
    let relief = |candidate: &Mesh, offset| {
        finish::mirrored(
            &section(&original, candidate, offset),
            finish::DepthChange::Raised,
            |id| id == 0,
            |id| id == 1,
            |_| true,
        )
    };
    let raised = panel(-0.02, 1., 1)?;
    assert_eq!(relief(&raised, -0.5), Some(true));
    assert_eq!(relief(&raised, -0.498), Some(true));
    assert_eq!(relief(&raised, -0.47), Some(false));
    for depth in [-0.1, -0.0005, 0., 0.02] {
        assert_eq!(relief(&panel(depth, 1., 1)?, -0.5), Some(false));
    }
    let mut one_side = raised;
    for point in &mut one_side.positions {
        point[0] *= 0.5;
    }
    assert_eq!(relief(&one_side, -0.5), Some(false));
    Ok(())
}

#[test]
fn mirrored_recess_requires_two_visible_inward_shifts_within_one_cell() -> Result<(), Box<dyn Error>>
{
    let coat = |depth, slot| -> Result<Mesh, Box<dyn Error>> {
        let mut mesh = panel(depth, 1., slot)?;
        for point in &mut mesh.positions {
            point[0] -= 0.5;
        }
        Ok(mesh)
    };
    let original = coat(0., 0)?;
    let inset = |mesh: &Mesh| {
        finish::mirrored(
            &section(&original, mesh, 0.),
            finish::DepthChange::Recessed,
            |id| id == 0,
            |id| id == 1,
            |_| true,
        )
    };
    assert_eq!(inset(&coat(0.03, 1)?), Some(true));
    let mut strip = coat(0.03, 1)?;
    for [x, y, _] in &mut strip.positions {
        *x *= 0.06;
        *y *= 0.1;
    }
    assert_eq!(inset(&strip), Some(true));
    for [_, y, _] in &mut strip.positions {
        *y *= 0.25;
    }
    assert_eq!(inset(&strip), Some(false));
    for depth in [-0.03, 0., 0.0005, 0.1] {
        assert_eq!(inset(&coat(depth, 1)?), Some(false), "depth {depth}");
    }
    let mut one_side = coat(0.03, 1)?;
    for point in one_side.positions.iter_mut().take(4) {
        point[0] = point[0].max(0.);
    }
    assert_eq!(inset(&one_side), Some(false));
    Ok(())
}

#[test]
fn decals_must_lie_above_the_paint_on_both_tips() -> Result<(), Box<dyn Error>> {
    let original = panel(0., 1., 0)?;
    let coat = |depth| -> Result<Mesh, Box<dyn Error>> {
        let mut mesh = panel(1., depth, 0)?;
        mesh.submeshes.last_mut().ok_or("decal")?.material_id = 1;
        Ok(mesh)
    };
    let raised = coat(1.0005)?;
    for (depth, expected) in [(1.0005, true), (1., false), (0.9995, false)] {
        let other = coat(depth)?;
        let exposed = finish::reflected(
            &section(&original, &raised, 1.),
            &section(&original, &other, -2.),
            finish::Area::TipDecals,
            |id| id == 0,
            |id| id == 1,
            |_| true,
        );
        assert_eq!(exposed, Some(expected));
    }
    Ok(())
}

#[test]
fn upper_finish_needs_both_reflected_levels_at_the_same_depth() -> Result<(), Box<dyn Error>> {
    let original = panel(0., 1., 0)?;
    let target = panel(0., 1., 1)?;
    let right = section(&original, &target, 1.);
    let compare = |coarse: &Mesh, fine: &Mesh, area| {
        finish::reflected(
            &right,
            &section(coarse, fine, -2.),
            area,
            |id| id == 0,
            |id| id == 1,
            |_| true,
        )
    };
    let paired = |a, b| compare(a, b, finish::Area::Paired(Outside::Upper));
    let confirmed = |a, b| compare(a, b, finish::Area::RightPanel(Outside::Upper));
    assert_eq!(paired(&original, &target), Some(true));
    assert_eq!(paired(&target, &target), Some(false));
    assert_eq!(paired(&original, &original), Some(false));
    let low = panel(0., 0.95, 0)?;
    let high = panel(0., 1.05, 1)?;
    assert_eq!(paired(&low, &high), Some(false));
    assert_eq!(confirmed(&target, &target), Some(true));
    assert_eq!(confirmed(&original, &target), Some(false));
    assert_eq!(confirmed(&target, &original), Some(false));
    let recessed = panel(0., 0.9, 1)?;
    assert_eq!(confirmed(&recessed, &recessed), Some(false));
    let mut hidden = panel(0., 1., 1)?;
    hidden.submeshes.last_mut().ok_or("top")?.material_id = 2;
    assert_eq!(confirmed(&hidden, &hidden), Some(false));
    Ok(())
}

#[test]
fn paired_paint_must_face_the_requested_side() -> Result<(), Box<dyn Error>> {
    let old = panel(0., 1., 0)?;
    let mut paint = panel(0., 1., 1)?;
    paint.submeshes.last_mut().ok_or("top")?.material_id = 0;
    let mut right = section(&old, &paint, 1.);
    let mut left = section(&old, &paint, -2.);
    let compare = |a: &Section<'_>, b: &Section<'_>, side| {
        finish::reflected(
            a,
            b,
            finish::Area::Paired(side),
            |id| id == 0,
            |id| id == 1,
            |_| true,
        )
    };
    assert_eq!(compare(&right, &left, Outside::Lower), Some(true));
    assert_eq!(compare(&right, &left, Outside::Upper), Some(false));
    right.frame.rows.rotate_right(1);
    left.frame = right.frame;
    let [lateral, ..] = &mut left.frame.rows;
    for value in lateral {
        *value = -*value;
    }
    assert_eq!(compare(&right, &left, Outside::Left), Some(true));
    assert_eq!(compare(&right, &left, Outside::Right), Some(false));
    Ok(())
}

#[test]
fn flush_upper_strip_excludes_underneath_and_offset_paint() -> Result<(), Box<dyn Error>> {
    let old = panel(0., 1., 0)?;
    let matches = |new: &Mesh| {
        finish::mirrored(
            &section(&old, new, -0.5),
            finish::DepthChange::FlushUpperStrip,
            |id| id == 0,
            |id| id == 1,
            |_| true,
        )
    };
    let mut paint = panel(0., 1., 1)?;
    assert_eq!(matches(&paint), Some(true));
    paint.submeshes.last_mut().ok_or("top")?.material_id = 0;
    assert_eq!(matches(&paint), Some(false));
    assert_eq!(matches(&panel(0., 1.02, 1)?), Some(false));
    Ok(())
}

#[test]
fn port_finish_requires_the_same_exposed_stern_surface() -> Result<(), Box<dyn Error>> {
    let grey = panel(0., 1., 0)?;
    let matches = |target: &Mesh| {
        let mut part = section(&grey, target, 0.);
        part.frame.rows.rotate_right(1);
        finish::port_stern(&part, |id| id == 0, |id| id == 1, |_| true)
    };
    let mut paint = panel(0., 1., 1)?;
    assert_eq!(matches(&paint), Some(true));
    assert_eq!(matches(&grey), Some(false));
    assert_eq!(matches(&panel(0.1, 1., 1)?), Some(false));
    paint.submeshes.first_mut().ok_or("port face")?.material_id = 2;
    assert_eq!(matches(&paint), Some(false));
    let mut bow = panel(0., 1., 1)?;
    for point in &mut bow.positions {
        point[0] += 0.5;
    }
    assert_eq!(matches(&bow), Some(false));
    Ok(())
}

#[test]
fn lower_trim_must_cover_the_exposed_paint_at_close_range() -> Result<(), Box<dyn Error>> {
    let paint = panel(0., 1., 0)?;
    let confirm = |coarse: &Mesh, fine: &Mesh| {
        finish::lower_trim(
            &section(coarse, fine, 0.),
            |id| id == 0,
            |id| id == 1,
            |id| id != 1,
        )
    };
    let mut trim = panel(-0.02, 1., 1)?;
    assert_eq!(confirm(&paint, &trim), Some(true));
    assert_eq!(confirm(&trim, &trim), Some(false));
    assert_eq!(confirm(&paint, &panel(0.02, 1., 1)?), Some(false));
    assert_eq!(confirm(&paint, &panel(-1., 1., 1)?), Some(false));
    for point in &mut trim.positions {
        point[0] /= 4.;
    }
    assert_eq!(confirm(&paint, &trim), Some(false));
    Ok(())
}
