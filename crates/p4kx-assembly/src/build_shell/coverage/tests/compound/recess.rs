// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::Mesh;

use super::{panel, section};
use crate::build_shell::coverage::recess;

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
            recess::Lining::Retained,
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
            recess::Lining::Retained,
            |id| id == 0,
            |id| id == 1,
        ),
        Some(false)
    );
    Ok(())
}

#[test]
fn a_replaced_lining_must_still_fill_the_same_recess() -> Result<(), Box<dyn Error>> {
    let cover = panel(0., 1., 0)?;
    let open = panel(0., 0.1, 0)?;
    let floor = panel(0., 0.5, 1)?;
    let inset = panel(0., 0.495, 1)?;
    let restores = |deck, reference, source| {
        recess::uncovered(
            &section(&cover, deck, 0.),
            &section(&floor, reference, 0.),
            source,
            |id| id == 0,
            |id| id == 1,
        )
    };
    let replaced = recess::Lining::Replaced;
    assert_eq!(restores(&open, &inset, replaced), Some(true));
    assert_eq!(
        restores(&open, &inset, recess::Lining::Retained),
        Some(false)
    );
    let blocked = panel(0., 0.497, 0)?;
    assert_eq!(restores(&blocked, &inset, replaced), Some(false));
    let shifted = panel(0., 0.45, 1)?;
    assert_eq!(restores(&open, &shifted, replaced), Some(false));
    Ok(())
}
