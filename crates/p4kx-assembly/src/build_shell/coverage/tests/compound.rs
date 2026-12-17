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

fn skin(low: f32, high: f32) -> Result<Mesh, Box<dyn Error>> {
    let mut mesh = panel(low, high, 0)?;
    for triangle in mesh.indices.as_chunks_mut::<3>().0.iter_mut().take(2) {
        triangle.reverse();
    }
    Ok(mesh)
}

#[test]
fn decks_require_a_nearby_skin_and_preserve_the_other_side() -> Result<(), Box<dyn Error>> {
    use compound::Projection::{Top, TopAndBottom, TwoSidedTop};

    let lining = panel(0.01, 0.99, 1)?;
    let broken = skin(0.03, 0.97)?;
    let intact = skin(0., 1.)?;
    let top_only = skin(0.03, 1.)?;
    let bottom_only = skin(0., 0.97)?;
    let distant = skin(-0.5, 1.5)?;
    let recovered = |old, new, projection| {
        let sections = [section(old, new, 0.), section(&lining, &lining, 0.)];
        compound::decks(&sections, |id| id == 0, |id| id == 1, projection)
    };
    assert_eq!(recovered(&broken, &intact, TopAndBottom), Some(true));
    assert_eq!(recovered(&broken, &top_only, Top), Some(true));
    assert_eq!(recovered(&broken, &top_only, TopAndBottom), Some(false));
    assert_eq!(recovered(&bottom_only, &top_only, TwoSidedTop), Some(false));
    assert_eq!(recovered(&broken, &distant, Top), Some(false));
    assert_eq!(recovered(&intact, &intact, Top), Some(false));
    Ok(())
}

#[test]
fn moving_the_lining_alone_cannot_restore_a_deck() -> Result<(), Box<dyn Error>> {
    let shell = skin(0., 1.)?;
    let exposed = panel(0.01, 1.02, 1)?;
    let hidden = panel(0.01, 0.99, 1)?;
    let sections = [section(&shell, &shell, 0.), section(&exposed, &hidden, 0.)];
    assert_eq!(
        compound::decks(
            &sections,
            |id| id == 0,
            |id| id == 1,
            compound::Projection::Top
        ),
        Some(false)
    );
    Ok(())
}

#[test]
fn panel_sampling_is_independent_of_the_extent_of_the_shared_lining() -> Result<(), Box<dyn Error>>
{
    let shell = panel(0., 1., 0)?;
    let mut exposed = panel(-0.02, 0.98, 1)?;
    let mut hidden = panel(0.03, 1.03, 1)?;
    for mesh in [&mut exposed, &mut hidden] {
        mesh.positions.push([128., 128., 0.]);
    }
    let parts = [section(&shell, &shell, 0.), section(&exposed, &hidden, 0.)];
    let check =
        |parts| compound::backed(parts, |id| id == 0, |id| id == 1, compound::Outside::Lower);
    assert_eq!(check(&parts), Some(true));
    let reversed = [section(&exposed, &hidden, 0.), section(&shell, &shell, 0.)];
    assert_ne!(check(&reversed), Some(true));
    Ok(())
}

#[test]
fn outward_checks_the_requested_face_and_rejects_displaced_skin() -> Result<(), Box<dyn Error>> {
    use compound::Outside::{Lower, Upper};

    let shell = panel(0., 1., 0)?;
    let high = panel(0.03, 1.03, 1)?;
    let low = panel(-0.02, 0.98, 1)?;
    let check = |inside, outside, face, shift| {
        let panels = [section(&shell, &shell, 0.), section(inside, outside, shift)];
        compound::outward(&panels, |id| id == 0, |id| id == 1, face)
    };
    assert_eq!(check(&high, &low, Upper, 0.), Some(true));
    assert_eq!(check(&high, &low, Lower, 0.), Some(false));
    assert_eq!(check(&low, &high, Lower, 0.), Some(true));
    assert_eq!(check(&high, &high, Upper, 0.), Some(false));
    assert_eq!(check(&high, &low, Upper, 2.), Some(false));
    Ok(())
}

#[test]
fn outboard_face_tracks_the_side_of_a_vertical_panel() -> Result<(), Box<dyn Error>> {
    use compound::Outside::{Left, Right};

    let shell = panel(0., 1., 0)?;
    let high = panel(0.03, 1.03, 1)?;
    let low = panel(-0.02, 0.98, 1)?;
    let mut parts = [section(&shell, &shell, 0.), section(&high, &low, 0.)];
    for part in &mut parts {
        part.frame.rows.rotate_right(1);
    }
    let check = |face| compound::outward(&parts, |id| id == 0, |id| id == 1, face);
    assert_eq!(check(Right), Some(true));
    assert_eq!(check(Left), Some(false));
    Ok(())
}

#[test]
fn flank_coverage_requires_both_outboard_faces() -> Result<(), Box<dyn Error>> {
    use compound::Outside::{Left, Right};

    let shell = panel(0., 1., 0)?;
    let exposed = panel(-0.02, 1.02, 1)?;
    let hidden = panel(0.02, 0.98, 1)?;
    let left = panel(-0.02, 0.98, 1)?;
    let right = panel(0.02, 1.02, 1)?;
    let vertical = |lining| {
        let mut parts = [section(&shell, &shell, 0.), section(lining, &hidden, 0.)];
        for part in &mut parts {
            part.frame.rows.rotate_right(1);
        }
        parts
    };
    let skin = |id| id == 0;
    let backing = |id| id == 1;
    assert_eq!(
        compound::flanks(&vertical(&exposed), skin, backing),
        Some(true)
    );
    for lining in [&left, &right, &hidden] {
        assert_eq!(
            compound::flanks(&vertical(lining), skin, backing),
            Some(false)
        );
    }
    let parts = [vertical(&left), vertical(&right)];
    let check = |directions| compound::paired(&parts, skin, backing, directions);
    assert_eq!(check([Left, Right]), Some(true));
    assert_eq!(check([Right, Left]), Some(false));
    assert_eq!(check([Left, Left]), Some(false));
    Ok(())
}

#[test]
fn recess_requires_a_visible_back_wall_behind_the_rim() -> Result<(), Box<dyn Error>> {
    let cap = panel(-3., -2., 0)?;
    let mut inset = panel(0., 1., 1)?;
    let [_, rim] = inset.submeshes.as_mut_slice() else {
        return Err("wall and rim".into());
    };
    rim.material_id = 2;
    let test = |coarse: &Mesh, fine: &Mesh| {
        let mut opening = section(coarse, fine, 0.);
        opening.frame.rows.swap(1, 2);
        super::super::recess::open(&opening, |id| id == 2, |id| id == 0, |id| id == 1)
    };
    assert_eq!(test(&cap, &cap), None);
    inset.positions.truncate(4);
    inset
        .positions
        .extend([[0., 0., -1.], [1., 0., -1.], [1., 1., -2.], [0., 1., -2.]]);
    assert_eq!(test(&cap, &inset), Some(false));
    inset.positions.extend([[0., 0.1, -1.], [1., 0.9, -2.]]);
    inset.indices.truncate(6);
    inset.indices.extend([4, 5, 8, 6, 7, 9]);
    assert_eq!(test(&cap, &inset), Some(true));
    assert_eq!(test(&inset, &inset), Some(false));
    let shallow = panel(-1.5, 1., 0)?;
    assert_eq!(test(&shallow, &inset), Some(false));
    Ok(())
}

#[test]
fn overlay_needs_the_same_close_skin_underneath_in_both_levels() -> Result<(), Box<dyn Error>> {
    let patch = |depth| -> Result<Mesh, Box<dyn Error>> {
        let mut mesh = panel(depth, 0., 0)?;
        mesh.submeshes.first_mut().ok_or("tile")?.material_id = 1;
        Ok(mesh)
    };
    let covered = |current: &Mesh, target: &Mesh| {
        crate::build_shell::coverage::finish::covered_underside(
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
        crate::build_shell::coverage::finish::mirrored(
            &section(&original, candidate, 0.),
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
fn upper_finish_needs_both_reflected_levels_at_the_same_depth() -> Result<(), Box<dyn Error>> {
    let original = panel(0., 1., 0)?;
    let target = panel(0., 1., 1)?;
    let right = section(&original, &target, 1.);
    let confirmed = |coarse: &Mesh, fine: &Mesh| {
        crate::build_shell::coverage::finish::asymmetric(
            &right,
            &section(coarse, fine, -2.),
            |id| id == 0,
            |id| id == 1,
            |_| true,
        )
    };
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
fn overlapping_skin_masks_hidden_lining_at_the_seam() -> Result<(), Box<dyn Error>> {
    let hull = panel(0., 1., 0)?;
    let through = panel(-0.02, 0.9, 1)?;
    let recessed = panel(0.02, 0.9, 1)?;
    let cover = panel(-0.04, 0.9, 0)?;
    let visible = |offset| {
        compound::overlapped(
            [section(&hull, &hull, 0.), section(&through, &recessed, 0.)],
            section(&cover, &cover, offset),
            |id| id == 0,
            |id| id == 1,
            compound::Outside::Lower,
        )
    };
    assert_eq!(visible(0.), Some(false));
    assert_eq!(visible(0.5), Some(true));
    Ok(())
}

#[test]
fn port_finish_requires_the_same_exposed_stern_surface() -> Result<(), Box<dyn Error>> {
    let grey = panel(0., 1., 0)?;
    let matches = |target: &Mesh| {
        let mut part = section(&grey, target, 0.);
        part.frame.rows.rotate_right(1);
        crate::build_shell::coverage::finish::port_stern(
            &part,
            |id| id == 0,
            |id| id == 1,
            |_| true,
        )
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
        crate::build_shell::coverage::finish::lower_trim(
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
