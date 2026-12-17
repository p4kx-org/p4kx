// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the painted aft panels on both sides of the Stingray's upper hull.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::coverage::compound::{self, Outside};
use super::panels::{self, Panels};
use super::{coverage, hierarchy, pair, supports};
use crate::world_box::{self, WorldBox};

#[cfg(test)]
mod tests;

const EXTERIOR: &str = "objects/spaceships/ships/krig/s65_stingray/krig_s65_stingray.mtl";

pub(super) struct Dorsal {
    node: usize,
    paint: u16,
    lining: [u16; 2],
}

fn surface(mesh: &Mesh, library: &MaterialLibrary, role: &str) -> Option<u16> {
    let mut ids = mesh.submeshes.iter().filter_map(|range| {
        let id = range.material_id;
        (range.index_count > 0 && pair::two_sided(library, id, role)).then_some(id)
    });
    let id = ids.next()?;
    (ids.all(|other| other == id)
        && library
            .material(id)?
            .shader
            .eq_ignore_ascii_case("HardSurface"))
    .then_some(id)
}

fn bay_cover(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) -> Option<usize> {
    let pivot = hierarchy::unique(model, "anim_flap_component_bay")?;
    let node = hierarchy::child(model, pivot, "flap_component_bay")?;
    let cover = panels::section(model, node, coarse, fine, library)?;
    if cover.extra_vertices()? > spare {
        return None;
    }
    let paint = surface(cover.coarse, library, "Panel_LF_Paint_Secondary_A")?;
    let underside = surface(cover.coarse, library, "metal_tilable_brown_matte")?;
    compound::outward(
        &[cover],
        |id| id == paint,
        |id| id == underside,
        Outside::Upper,
    )?
    .then_some(node)
}

impl Dorsal {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if coarse.level != 3
            || !model.name.eq_ignore_ascii_case("krig_s65_stingray.cga")
            || !library.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let node = hierarchy::unique(model, "body")?;
        let body = model.nodes.get(node)?;
        let mesh = pair::mesh(coarse, node)?;
        if body.is_helper()
            || body.property("class") != Some("AnimatedJoint")
            || body.property("detach") != Some("True")
            || mesh.origin()?.lod != coarse.level
            || !pair::usable(mesh, library)
        {
            return None;
        }
        Some(Self {
            node,
            paint: surface(mesh, library, "Panel_LF_Paint_Secondary_A")?,
            lining: [
                surface(mesh, library, "Panel_LF_Metal_A")?,
                surface(mesh, library, "Damage_Internal_Tile")?,
            ],
        })
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let body = panels::section(model, self.node, coarse, fine, library)?;
        let mut remaining = spare.checked_sub(body.extra_vertices()?)?;
        let (current, reference, frame) = (body.coarse, body.fine, body.frame);
        let points = current
            .positions
            .iter()
            .chain(&reference.positions)
            .map(|&point| world_box::transform_point(&frame, point));
        let hull = WorldBox::around(points)?;
        let [left, aft, bottom] = hull.min();
        let [right, fore, top] = hull.max();
        let center = left.midpoint(right);
        // The outboard quarters aft of midships exclude the exposed metal on the centerline.
        for edge in [left, right] {
            let bounds = WorldBox::around([
                [edge, aft, bottom],
                [edge.midpoint(center), aft.midpoint(fore), top],
            ])?;
            if !coverage::upper::restored_in(
                bounds,
                [current; 2],
                [reference; 2],
                [&frame; 2],
                |id| id == self.paint,
                |id| self.lining.contains(&id),
            ) {
                return None;
            }
        }
        let mut selected = BTreeSet::from([self.node]);
        if let Some(wings) =
            Panels::wings(model).and_then(|pair| pair.restored(model, coarse, fine, library))
            && let Some(cost) = supports::cost(&wings, model, coarse, fine, library)
            && cost <= remaining
        {
            remaining -= cost;
            selected.extend(wings);
        }
        selected.extend(bay_cover(model, coarse, fine, library, remaining));
        Some(selected)
    }
}
