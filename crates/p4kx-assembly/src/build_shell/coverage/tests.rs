// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_chunks::ChunkFile;
use p4kx_model::{CompanionError, CompanionPath, Mesh, Model, Transform};
use p4kx_testkit::TestModel;

use super::Comparison;

mod compound;
mod side;
mod upper;

fn plates(low: f32, high: f32) -> Result<Mesh, Box<dyn Error>> {
    let file = ChunkFile::parse(TestModel::cube().single_file().cgf())?;
    let mut companions =
        |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
    let mut model = Model::read("plates.cgf", &file, &mut companions)?;
    let mut mesh = model
        .lods
        .pop()
        .ok_or("missing level")?
        .meshes
        .pop()
        .ok_or("missing mesh")?;
    mesh.positions = [low, high]
        .into_iter()
        .flat_map(|z| [[0., 0., z], [1., 0., z], [1., 1., z], [0., 1., z]])
        .collect();
    mesh.indices = vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
    let [bottom, top] = mesh.submeshes.as_mut_slice() else {
        return Err("expected two mesh ranges".into());
    };
    bottom.index_count = 6;
    top.first_index = 6;
    top.index_count = 6;
    Ok(mesh)
}

#[test]
fn lined_panel_tests_both_faces_only_on_the_lining() -> Result<(), Box<dyn Error>> {
    let panel = |z| -> Result<Mesh, Box<dyn Error>> {
        let mut mesh = plates(0.0, z)?;
        let [paint, lining] = mesh.submeshes.as_mut_slice() else {
            return Err("paint and lining".into());
        };
        paint.material_id = 0;
        lining.material_id = 1;
        mesh.indices.get_mut(6..).ok_or("lining indices")?.reverse();
        Ok(mesh)
    };
    let exposed = panel(0.03)?;
    let inside = panel(-0.02)?;
    assert!(super::lined(&exposed, &inside, 0, 1));
    assert!(!super::lined(&inside, &exposed, 0, 1));
    assert!(!super::lined(&exposed, &exposed, 0, 1));
    assert!(!super::lined(&exposed, &panel(0.0)?, 0, 1));
    assert!(!super::lined(&exposed, &inside, 0, 2));
    Ok(())
}

#[test]
fn the_nearest_surface_on_either_side_counts_in_the_outer_frame() -> Result<(), Box<dyn Error>> {
    let mut shell = plates(0., 2.)?;
    let mut coarse = plates(0.25, 1.75)?;
    let mut fine = plates(0.75, 1.25)?;
    coarse.indices.reverse();
    for axis in [2, 1, 0] {
        let pair = [&shell, &coarse];
        let intact = [&shell, &fine];
        assert!(
            !super::restored(pair, intact, &Transform::IDENTITY, |_| true, |_| true),
            "both pairs are enclosed"
        );
        for shift in [-0.5, 0.5] {
            let mut frame = Transform::IDENTITY;
            frame.rows[axis][3] = shift;
            assert!(
                super::restored(pair, intact, &frame, |_| true, |_| true),
                "missed exposed side on axis {axis} at {shift}"
            );
            assert!(
                !super::restored(intact, pair, &frame, |_| true, |_| true),
                "the reverse substitution exposes the lining"
            );
        }
        for mesh in [&mut shell, &mut coarse, &mut fine] {
            for point in &mut mesh.positions {
                point.rotate_left(1);
            }
        }
    }
    Ok(())
}

#[test]
fn a_ramp_is_compared_at_the_ray_not_at_its_extreme_vertices() -> Result<(), Box<dyn Error>> {
    let shell = plates(0., 2.)?;
    let mut ramp = plates(0.5, 1.5)?;
    let fine = plates(0.5, 1.5)?;
    for [x, _, z] in &mut ramp.positions {
        if *z > 1.0 {
            *z += *x;
        }
    }
    let coarse = [&shell, &ramp];
    let reference = [&shell, &fine];
    assert!(
        super::restored(coarse, reference, &Transform::IDENTITY, |_| true, |_| true),
        "half the upper ramp protrudes"
    );
    let mut narrow = plates(0.5, 1.5)?;
    for [x, _, z] in &mut narrow.positions {
        if *z > 1.0 {
            *z = x.mul_add(0.55, *z);
        }
    }
    assert!(
        !super::restored(
            [&shell, &narrow],
            reference,
            &Transform::IDENTITY,
            |_| true,
            |_| true
        ),
        "a thin rim is inconclusive"
    );
    Ok(())
}

#[test]
fn missing_hits_and_depth_ties_never_establish_restoration() -> Result<(), Box<dyn Error>> {
    let shell = plates(0., 2.)?;
    let lining = plates(-0.2, 2.2)?;
    let mut fine = plates(0.5, 1.5)?;
    let coarse = [&shell, &lining];
    let tied = plates(-0.0001, 2.0001)?;
    assert!(
        !super::restored(
            coarse,
            [&shell, &tied],
            &Transform::IDENTITY,
            |_| true,
            |_| true
        ),
        "coincident faces are ambiguous"
    );
    assert!(
        !super::restored(
            [&shell, &tied],
            [&shell, &fine],
            &Transform::IDENTITY,
            |_| true,
            |_| true
        ),
        "rounding is not exposure"
    );
    let large = plates(0., 1000.)?;
    let almost_tied = plates(-0.02, 1000.02)?;
    let enclosed = plates(1., 999.)?;
    assert!(
        !super::restored(
            [&large, &almost_tied],
            [&large, &enclosed],
            &Transform::IDENTITY,
            |_| true,
            |_| true
        ),
        "depth tolerance must account for the original scale"
    );
    for [x, _, _] in &mut fine.positions {
        *x *= 0.0625;
    }
    assert!(
        !super::restored(
            coarse,
            [&shell, &fine],
            &Transform::IDENTITY,
            |_| true,
            |_| true
        ),
        "only 32 rays meet all surfaces"
    );
    Ok(())
}

#[test]
fn invalid_triangles_reject_the_whole_candidate() -> Result<(), Box<dyn Error>> {
    let shell = plates(0., 2.)?;
    let mut lining = plates(-0.2, 2.2)?;
    let fine = plates(0.5, 1.5)?;
    let intact = [&shell, &fine];
    let check = |mesh: &Mesh| {
        super::restored(
            [&shell, mesh],
            intact,
            &Transform::IDENTITY,
            |_| true,
            |_| true,
        )
    };
    assert!(check(&lining), "the intact fixture must qualify");
    lining.indices.push(0);
    lining.submeshes[1].index_count += 1;
    assert!(
        !check(&lining),
        "an incomplete triangle invalidates the probe"
    );
    lining.indices.extend([1, u32::MAX]);
    lining.submeshes[1].index_count += 2;
    assert!(!check(&lining), "outside the vertex stream");
    lining.indices.truncate(12);
    lining.submeshes[1].index_count = 6;
    lining.positions[0][1] = f32::NAN;
    assert!(
        !check(&lining),
        "non-finite coordinates invalidate the probe"
    );
    Ok(())
}

#[test]
fn sample_size_and_both_limits_on_residual_exposure_are_inclusive() {
    let proof = |rays, coarse, fine| {
        Comparison {
            rays,
            coarse,
            fine,
            exposed_before: coarse,
            exposed_after: fine,
        }
        .restored(super::Layout::Pair)
    };
    assert!(
        proof(64, 8, 2),
        "one quarter of the minimum exposed area remains"
    );
    assert!(
        proof(64, 16, 4),
        "one sixteenth of all rays remains exposed"
    );
    assert!(!proof(63, 16, 0), "insufficient coverage");
    assert!(!proof(64, 7, 0), "less than one eighth exposed");
    assert!(!proof(64, 8, 3), "insufficient relative improvement");
    assert!(!proof(64, 24, 5), "too much residual exposure");
}

#[test]
fn only_visible_paint_can_cover_the_selected_damage_slots() -> Result<(), Box<dyn Error>> {
    let shell = plates(0., 1.)?;
    let reference = plates(0., 2.)?;
    let lining = plates(0.25, 1.75)?;
    let lower = |id| id == shell.submeshes[0].material_id;
    let upper = |id| id == shell.submeshes[1].material_id;
    let coarse = [&shell, &lining];
    let fine = [&reference, &lining];
    assert!(
        super::restored(coarse, fine, &Transform::IDENTITY, |_| true, upper),
        "the upper lining is enclosed by the taller shell"
    );
    assert!(
        !super::restored(coarse, fine, &Transform::IDENTITY, lower, upper),
        "a hidden top plate cannot cover the lining"
    );
    assert!(
        !super::restored(coarse, fine, &Transform::IDENTITY, |_| true, lower),
        "the lower damage layer was already enclosed"
    );
    Ok(())
}

#[test]
fn an_insert_outside_both_shells_contributes_to_exposure() -> Result<(), Box<dyn Error>> {
    let shell = plates(0., 2.)?;
    let coarse = plates(-0.2, 1.75)?;
    let mut protruding = plates(0.25, 1.75)?;
    for [x, _, _] in &mut protruding.positions {
        *x *= 2.;
    }
    assert!(!super::restored(
        [&shell, &coarse],
        [&shell, &protruding],
        &Transform::IDENTITY,
        |_| true,
        |_| true,
    ));
    Ok(())
}

#[test]
fn a_narrow_strip_of_improved_depth_cannot_offset_new_holes() -> Result<(), Box<dyn Error>> {
    let shell = plates(0., 2.)?;
    let mut strip = plates(0., 2.)?;
    for [x, _, _] in &mut strip.positions {
        *x *= 0.125;
    }
    let protruding = plates(-0.2, 1.75)?;
    let enclosed = plates(0.25, 1.75)?;
    assert!(
        !super::restored(
            [&shell, &protruding],
            [&strip, &enclosed],
            &Transform::IDENTITY,
            |_| true,
            |_| true
        ),
        "64 common rays improve, but the uncovered lining becomes more visible"
    );
    Ok(())
}

fn layers(height: f32) -> Result<Mesh, Box<dyn Error>> {
    let mut mesh = plates(0., height)?;
    let [panel, lining] = mesh.submeshes.as_mut_slice() else {
        return Err("expected two mesh ranges".into());
    };
    panel.material_id = 0;
    lining.material_id = 1;
    Ok(mesh)
}

fn enclosed(a: &Mesh, b: &Mesh) -> bool {
    super::enclosed(a, b, std::iter::empty(), |i| i == 0, |i| i == 1)
}

#[test]
fn a_new_panel_cannot_expose_an_independent_insert() -> Result<(), Box<dyn Error>> {
    let coarse = layers(0.005)?;
    let mut fine = layers(-0.005)?;
    for [_, _, z] in &mut fine.positions {
        *z -= 0.006;
    }
    assert!(enclosed(&coarse, &fine));
    let child = layers(-0.003)?;
    assert!(!super::enclosed(
        &coarse,
        &fine,
        std::iter::once((&child, &Transform::IDENTITY)),
        |i| i == 0,
        |i| i == 1
    ));
    Ok(())
}

#[test]
fn displaced_paint_cannot_hide_a_combined_lining() -> Result<(), Box<dyn Error>> {
    let mut displaced = layers(-0.005)?;
    for [_, _, z] in &mut displaced.positions {
        *z += 1.0;
    }
    assert!(!enclosed(&layers(0.005)?, &displaced));
    Ok(())
}

#[test]
fn a_combined_shell_must_retain_its_footprint() -> Result<(), Box<dyn Error>> {
    let mut strip = layers(-0.005)?;
    for [x, _, _] in &mut strip.positions {
        *x /= 64.0;
    }
    assert!(!enclosed(&layers(0.005)?, &strip));
    Ok(())
}

#[test]
fn a_combined_shell_requires_a_nearby_outer_facing_lining() -> Result<(), Box<dyn Error>> {
    let coarse = layers(0.005)?;
    let fine = layers(-0.005)?;
    assert!(
        enclosed(&coarse, &fine),
        "the insert goes back below the panel"
    );
    assert!(
        !enclosed(&fine, &coarse),
        "a replacement must reduce exposure"
    );
    assert!(
        !enclosed(&layers(0.1)?, &fine),
        "the upper panel is separate"
    );
    assert!(
        !enclosed(&coarse, &layers(-0.1)?),
        "the lower panel is separate"
    );
    assert!(
        !enclosed(&layers(0.0001)?, &fine),
        "the surfaces coincide within tolerance"
    );
    let mut reversed = coarse;
    reversed.indices[6..].reverse();
    assert!(
        !enclosed(&reversed, &fine),
        "the insert faces away from the paint"
    );
    Ok(())
}
