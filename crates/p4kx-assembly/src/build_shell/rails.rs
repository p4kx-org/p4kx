// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the longitudinal span of the Mantis wing rails in hull coordinates.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{hierarchy, pair};
use crate::WorldBox;
use crate::world_box::{node_chain, transform_point};

const EXTERIOR: &str = "Objects/Spaceships/Ships/RSI/Mantis/RSI_Mantis";

// The rail runs forward from the outboard fairing. Distances are in metres.
const OUTBOARD: f32 = 8.0;
const ROOT: f32 = 6.0;
const TIP: f32 = 8.3;

fn reaches_tip(spans: &mut [(f32, f32)]) -> Option<bool> {
    if !spans.iter().any(|&(low, high)| low <= TIP && high >= TIP) {
        return None;
    }
    spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = ROOT;
    for &(low, high) in spans.iter() {
        if low > end {
            break;
        }
        end = end.max(high);
    }
    Some(end >= TIP)
}

fn continuous(model: &Model, mesh: &Mesh, library: &MaterialLibrary) -> Option<bool> {
    let world = node_chain(model, mesh.node)?;
    let point = |index: u32| {
        let local = mesh.positions.get(usize::try_from(index).ok()?)?;
        let p = transform_point(&world, *local);
        p.iter().all(|v| v.is_finite()).then_some(p)
    };
    let mut spans = Vec::new();
    for range in &mesh.submeshes {
        if pair::opaque(library, range.material_id) != Some("metal_dark") {
            continue;
        }
        let (faces, tail) = mesh.submesh_indices(range)?.as_chunks::<3>();
        if !tail.is_empty() {
            return None;
        }
        for &[a, b, c] in faces {
            let bounds = WorldBox::around([point(a)?, point(b)?, point(c)?])?;
            if bounds.min()[0] >= OUTBOARD || bounds.max()[0] <= -OUTBOARD {
                spans.push((bounds.min()[1], bounds.max()[1]));
            }
        }
    }
    reaches_tip(&mut spans)
}

pub(super) struct Rails([usize; 2]);

impl Rails {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !matches!(coarse.level, 2 | 3)
            || !model.name.eq_ignore_ascii_case("RSI_Mantis.cga")
            || !library.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let body = hierarchy::unique(model, "body_main")?;
        let wing = |name| {
            let node = hierarchy::child(model, body, name)?;
            let mesh = pair::mesh(coarse, node)?;
            (model.nodes.get(node)?.property("class") == Some("AnimatedJoint")
                && mesh.origin()?.lod == coarse.level
                && !continuous(model, mesh, library)?)
            .then_some(node)
        };
        Some(Self([wing("wing_left")?, wing("wing_right")?]))
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut spare: usize,
    ) -> Option<BTreeSet<usize>> {
        if fine.level != 1 {
            return None;
        }
        for node in self.0 {
            let current = pair::mesh(coarse, node)?;
            let original = pair::mesh(fine, node)?;
            spare = spare.checked_sub(
                original
                    .positions
                    .len()
                    .checked_sub(current.positions.len())?,
            )?;
            if !pair::intact(current, original, library) || !continuous(model, original, library)? {
                return None;
            }
        }
        Some(self.0.into())
    }
}

#[cfg(test)]
mod tests {
    use super::{ROOT, TIP, reaches_tip};

    #[test]
    fn rail_needs_the_tip_and_an_unbroken_run_from_the_root() {
        let middle = f32::midpoint(ROOT, TIP);
        assert_eq!(reaches_tip(&mut [(ROOT, middle)]), None);
        assert_eq!(reaches_tip(&mut [(middle, TIP)]), Some(false));
        assert_eq!(
            reaches_tip(&mut [(ROOT, middle), (middle.next_up(), TIP)]),
            Some(false)
        );
        assert_eq!(
            reaches_tip(&mut [(middle, TIP), (ROOT, middle)]),
            Some(true)
        );
    }
}
