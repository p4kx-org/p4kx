// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the mirrored painted panels on the inner Freelancer wings.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use p4kx_model::{Lod, MaterialLibrary, Mesh};

use super::{flap, pair};

// The inner fairing occupies the same atlas strip on both wings.
const PANEL_U: RangeInclusive<f32> = 1.5..=2.4;

type Triangle = [[u32; 2]; 3];

#[derive(Default)]
struct Panel {
    faces: BTreeSet<Triangle>,
    dark: usize,
}

fn panel(mesh: &Mesh, library: &MaterialLibrary) -> Option<Panel> {
    if !pair::usable(mesh, library) {
        return None;
    }
    let mut panel = Panel::default();
    for role in [flap::GREEN_LIGHT, flap::GREEN_DARK] {
        for &[a, b, c] in flap::paint_faces(mesh, library, role)? {
            let uv = |index: u32| mesh.uvs.get(index as usize).copied();
            let corners = [uv(a)?, uv(b)?, uv(c)?];
            if corners.iter().all(|[u, _]| PANEL_U.contains(u)) {
                let mut key = corners.map(|point| point.map(f32::to_bits));
                key.sort_unstable();
                if !panel.faces.insert(key) {
                    return None;
                }
                panel.dark += usize::from(role == flap::GREEN_DARK);
            }
        }
    }
    Some(panel)
}

fn mirrored([right, left]: [usize; 2], level: &Lod, library: &MaterialLibrary) -> Option<Panel> {
    let right = panel(pair::mesh(level, right)?, library)?;
    let left = panel(pair::mesh(level, left)?, library)?;
    (left.dark == 0 && right.faces == left.faces).then_some(right)
}

pub(super) fn restored(
    wings: [usize; 2],
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> bool {
    library.path.eq_ignore_ascii_case(flap::EXTERIOR)
        && mirrored(wings, coarse, library)
            .is_some_and(|panel| panel.faces.len() == 12 && panel.dark == 3)
        && mirrored(wings, fine, library)
            .is_some_and(|panel| panel.faces.len() == 60 && panel.dark == 0)
}
