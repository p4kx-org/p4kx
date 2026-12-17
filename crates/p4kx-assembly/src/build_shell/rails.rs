// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the Mantis wing rails and the paired metal panels on its engines.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::coverage::compound::Outside;
use super::coverage::finish;
use super::{hierarchy, pair, panels};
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

fn body(model: &Model, library: &MaterialLibrary) -> Option<usize> {
    if !model.name.eq_ignore_ascii_case("RSI_Mantis.cga")
        || !library.path.eq_ignore_ascii_case(EXTERIOR)
    {
        return None;
    }
    hierarchy::unique(model, "body_main")
}

pub(super) struct EngineTips([usize; 2]);

impl EngineTips {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        let root = body(model, library)?;
        let tip = |side: &str| {
            let wing = hierarchy::child(model, root, &format!("wing_{side}"))?;
            let tail = hierarchy::child(model, wing, &format!("tail_wing_{side}"))?;
            let base = hierarchy::child(model, tail, &format!("engines_base_{side}"))?;
            let engine = hierarchy::child(model, base, &format!("engine_{side}"))?;
            (pair::mesh(coarse, engine)?.origin()?.lod == coarse.level).then_some(engine)
        };
        Some(Self([tip("right")?, tip("left")?]))
    }

    pub(super) fn restored(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<BTreeSet<usize>> {
        let [right, left] = self.0;
        let section = |node| panels::section(model, node, coarse, fine, library);
        finish::reflected(
            &section(right)?,
            &section(left)?,
            finish::Area::Paired(Outside::Upper),
            |id| pair::opaque(library, id) == Some("hull_a"),
            |id| pair::opaque(library, id) == Some("metal_med"),
            |id| pair::opaque(library, id).is_some(),
        )?
        .then_some(self.0.into())
    }
}

pub(super) struct Rails([usize; 2]);

impl Rails {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !matches!(coarse.level, 2 | 3) {
            return None;
        }
        let body = body(model, library)?;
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
