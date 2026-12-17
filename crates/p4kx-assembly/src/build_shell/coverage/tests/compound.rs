// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

mod finish;

use std::error::Error;

use p4kx_model::{Mesh, Transform};

use super::plates;
use crate::build_shell::coverage::compound::{self, Section};
use crate::build_shell::coverage::{gap, glazing, recess};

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
fn missing_insert_requires_a_nearby_skin_and_the_same_outline() -> Result<(), Box<dyn Error>> {
    let patch = |width: f32, height: f32| -> Result<Mesh, Box<dyn Error>> {
        let mut mesh = plates(0., height)?;
        let [base, paint] = mesh.submeshes.as_mut_slice() else {
            return Err("base and paint".into());
        };
        base.material_id = 1;
        paint.material_id = 0;
        for point in mesh.positions.iter_mut().skip(4) {
            point[0] *= width;
        }
        Ok(mesh)
    };
    let partial = patch(0.3, 0.02)?;
    let complete = patch(1., 0.02)?;
    let fills = |old: &Mesh, new: &Mesh| {
        compound::covered_gap(section(old, new, 0.), |id| id == 0, |id| id == 1)
    };
    assert_eq!(fills(&partial, &complete), Some(true));
    assert_eq!(fills(&complete, &partial), Some(false));
    assert_eq!(fills(&partial, &partial), Some(false));
    assert_eq!(fills(&partial, &patch(1., 0.5)?), Some(false));
    assert_eq!(fills(&partial, &patch(3., 0.02)?), Some(false));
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
        recess::open(&opening, |id| id == 2, |id| id == 0, |id| id == 1)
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
fn the_window_needs_a_real_gap_across_the_shared_surface() -> Result<(), Box<dyn Error>> {
    let pane = |gap| -> Result<Mesh, Box<dyn Error>> {
        let mut mesh = plates(0., gap)?;
        let [inside, outside] = mesh.submeshes.as_mut_slice() else {
            return Err("pane ranges".into());
        };
        inside.material_id = 1;
        outside.material_id = 0;
        mesh.indices
            .get_mut(6..)
            .ok_or("outer pane")?
            .copy_from_slice(&[4, 5, 7, 5, 6, 7]);
        Ok(mesh)
    };
    let flat = pane(0.)?;
    let separated = pane(0.03)?;
    let flipped = pane(-0.02)?;
    let distant = pane(0.5)?;
    let restores = |a, b| glazing::separated(&section(a, b, 0.), |id| id == 0, |id| id == 1);
    assert_eq!(restores(&flat, &separated), Some(true));
    assert_eq!(restores(&flat, &flat), Some(false));
    assert_eq!(restores(&separated, &separated), Some(false));
    assert_eq!(restores(&flat, &flipped), Some(false));
    assert_eq!(restores(&flat, &distant), Some(false));
    Ok(())
}

#[test]
fn flap_accepts_small_depth_changes_only_for_a_restored_patch() -> Result<(), Box<dyn Error>> {
    let mut coarse = panel(0., 0.1, 0)?;
    for [x, _, _] in &mut coarse.positions {
        *x *= 0.75;
    }
    let fine = panel(0.02, 0.12, 0)?;
    let shifted = panel(0.2, 0.3, 0)?;
    let surface = section(&coarse, &fine, 0.);
    let skin = |id| id == 0;
    assert_eq!(gap::flap(&surface, skin), Some(true));
    assert_eq!(gap::deck(&surface, skin), Some(false));
    for (before, after) in [(&fine, &coarse), (&coarse, &shifted), (&fine, &fine)] {
        assert_eq!(gap::flap(&section(before, after, 0.), skin), Some(false));
    }
    Ok(())
}

#[test]
fn cutlass_recess_requires_an_exposed_and_stationary_lining() -> Result<(), Box<dyn Error>> {
    let cover = panel(0., 1., 0)?;
    let open = panel(0., 0.1, 0)?;
    let flush = panel(0., 0.5, 0)?;
    let floor = panel(0., 0.5, 1)?;
    let shifted = panel(0., 0.6, 1)?;
    let restores = |deck, reference, offset| {
        recess::uncovered(
            &section(&cover, deck, 0.),
            &section(&floor, reference, offset),
            |id| id == 0,
            |id| id == 1,
        )
    };
    assert_eq!(restores(&open, &floor, 0.), Some(true));
    assert_eq!(restores(&cover, &floor, 0.), Some(false));
    assert_eq!(restores(&flush, &floor, 0.), Some(false));
    assert_eq!(restores(&open, &shifted, 0.), Some(false));
    assert_eq!(restores(&open, &floor, 2.), Some(false));
    let mut blocked = panel(0.5, 0.75, 1)?;
    blocked.submeshes.last_mut().ok_or("top")?.material_id = 2;
    assert_eq!(restores(&open, &blocked, 0.), Some(false));
    assert_eq!(
        recess::uncovered(
            &section(&cover, &open, 0.),
            &section(&blocked, &floor, 0.),
            |id| id == 0,
            |id| id == 1,
        ),
        Some(false)
    );
    Ok(())
}

#[test]
fn a_deck_joint_requires_cover_over_the_same_lining() -> Result<(), Box<dyn Error>> {
    let lining = panel(0.01, 0.99, 1)?;
    let broken = skin(0.03, 0.97)?;
    let covered = skin(0.03, 1.)?;
    let restores = |a, b, offset| {
        let parts = [section(a, b, 0.), section(&lining, &lining, offset)];
        compound::upper_seam(&parts, |id| id == 0, |id| id == 1)
    };
    assert_eq!(restores(&broken, &covered, 0.), Some(true));
    assert_eq!(restores(&broken, &covered, 2.), Some(false));
    assert_eq!(restores(&covered, &broken, 0.), Some(false));
    Ok(())
}
