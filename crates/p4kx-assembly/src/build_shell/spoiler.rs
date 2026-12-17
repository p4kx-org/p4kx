// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks whether the spoiler and both adjoining shells retain distinct paint surfaces.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{hierarchy, panels, split_panel};

const EXTERIOR: &str = "objects/spaceships/ships/misc/starlite/misc_starlite_ext";
const PRIMARY: &str = "HS_Panel_Paint_Primary_A";
const SECONDARY: &str = "HS_Panel_Paint_Secondary_A";

pub(super) struct Spoiler {
    panel: usize,
    body: usize,
    sides: [usize; 2],
}

fn area(face: &split_panel::Triangle) -> f64 {
    let [a, b, c] = face.map(|point| point.map(|n| f64::from(f32::from_bits(n))));
    let [ax, ay, az] = a;
    let edge = |[x, y, z]: [f64; 3]| [x - ax, y - ay, z - az];
    let [bx, by, bz] = edge(b);
    let [cx, cy, cz] = edge(c);
    let normal = [
        by.mul_add(cz, -bz * cy),
        bz.mul_add(cx, -bx * cz),
        bx.mul_add(cy, -by * cx),
    ];
    normal.into_iter().map(|n| n * n).sum::<f64>().sqrt() / 2.0
}

// A finely tessellated border can have more matching triangles than an entire coarse panel.
fn overlap(mesh: &Mesh, lib: &MaterialLibrary) -> Option<f64> {
    let outer = split_panel::triangles(mesh, lib, PRIMARY)?;
    let inner = split_panel::triangles(mesh, lib, SECONDARY)?;
    Some(outer.intersection(&inner).map(area).sum())
}

impl Spoiler {
    pub(super) fn find(model: &Model, coarse: &Lod, lib: &MaterialLibrary) -> Option<Self> {
        if !matches!(coarse.level, 2 | 3)
            || !model.name.eq_ignore_ascii_case("misc_starlite.cga")
            || !lib.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let body = hierarchy::unique(model, "body")?;
        let left = hierarchy::child(model, body, "dbr_body_left")?;
        Some(Self {
            body,
            panel: hierarchy::child(model, left, "dbr_spoiler")?,
            sides: [left, hierarchy::child(model, body, "dbr_body_right")?],
        })
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        lib: &MaterialLibrary,
        mut spare: usize,
    ) -> Option<BTreeSet<usize>> {
        if fine.level != 1 {
            return None;
        }
        let [left, right] = self.sides;
        let nodes = [self.panel, self.body, left, right];
        for node in nodes {
            let skin = panels::rigid(model, node, coarse, fine, lib)?;
            spare = spare.checked_sub(skin.extra_vertices()?)?;
            let before = overlap(skin.coarse, lib)?;
            let after = overlap(skin.fine, lib)?;
            if before <= 0.0 || after > before / 2.0 || (node == self.panel && after > 0.0) {
                return None;
            }
        }
        Some(nodes.into())
    }
}

#[cfg(test)]
mod tests {
    use super::area;

    #[test]
    fn paint_area_is_independent_of_winding_and_subdivision() {
        let point = |p: [f32; 3]| p.map(f32::to_bits);
        let a = point([0., 0., 0.]);
        let b = point([1., 0., 0.]);
        let c = point([0., 0., 2.]);
        let d = point([0., 0., 1.]);
        assert!((area(&[a, b, c]) - 1.).abs() < f64::EPSILON);
        assert!((area(&[a, b, d]) + area(&[b, d, c]) - area(&[c, b, a])).abs() < f64::EPSILON);
        assert!(area(&[a, d, c]) < f64::EPSILON);
    }
}
