// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Restores the painted Pulse housings with their printed surfaces and liners.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::lining;
use crate::build_shell::coverage::compound::{self, Outside};
use crate::build_shell::pair::{self, Pair};
use crate::build_shell::{hierarchy, panels};

struct Cover {
    panel: Pair,
    sponsor: usize,
    plug: Option<usize>,
}

impl Cover {
    fn named(
        model: &Model,
        parent: usize,
        exterior: &str,
        interior: &str,
        sponsor: &str,
    ) -> Option<Self> {
        let panel = Pair::named(model, exterior, interior)?;
        let [shell, _] = panel.nodes();
        if model.nodes.get(shell)?.parent != Some(parent) {
            return None;
        }
        Some(Self {
            panel,
            sponsor: hierarchy::child(model, shell, sponsor)?,
            plug: None,
        })
    }

    fn housing(model: &Model, body: usize) -> Option<Self> {
        let joint = hierarchy::child(model, body, "component_housing")?;
        let mut cover = Self::named(
            model,
            joint,
            "component_housing_mesh",
            "dmg_component_housing_mesh",
            "component_housing_sponsor",
        )?;
        let [shell, _] = cover.panel.nodes();
        cover.plug = Some(hierarchy::child(
            model,
            shell,
            "component_housing_plug_mesh",
        )?);
        Some(cover)
    }

    fn upper(model: &Model, body: usize) -> Option<[Self; 2]> {
        let left = Self::named(
            model,
            body,
            "body_spoiler_upper_left_mesh",
            "dmg_body_spoiler_upper_mesh_a_debris",
            "body_spoiler_upper_left_sponsor",
        )?;
        let right = Self::named(
            model,
            body,
            "body_spoiler_upper_right_mesh",
            "dmg_body_spoiler_upper_mesh_a",
            "body_spoiler_upper_right_sponsor",
        )?;
        Some([left, right])
    }

    fn cost(
        &self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<usize> {
        let section = |node| panels::section(model, node, coarse, fine, library);
        let [shell, inner] = self.panel.nodes();
        let parts = [section(shell)?, section(inner)?];
        let print = section(self.sponsor)?;
        let [range] = print.fine.submeshes.as_slice() else {
            return None;
        };
        let material = library.material(range.material_id)?;
        if range.index_count == 0 || material.name != "sponsors" || !pair::masked(material) {
            return None;
        }
        let mut cost = print.extra_vertices()?;
        for part in &parts {
            cost = cost.checked_add(part.extra_vertices()?)?;
        }
        if let Some(node) = self.plug {
            let plug = pair::mesh(fine, node)?;
            let [surface] = plug.submeshes.as_slice() else {
                return None;
            };
            if pair::mesh(coarse, node).is_some()
                || model.nodes.get(node)?.is_helper()
                || plug.origin()?.lod != fine.level
                || !pair::usable(plug, library)
                || pair::opaque(library, surface.material_id) != Some("Panel_Tile_Paint_Dark_A")
            {
                return None;
            }
            cost = cost.checked_add(plug.positions.len())?;
        }
        (cost <= spare
            && compound::backed(
                &parts,
                |id| pair::opaque(library, id) == Some("tintable"),
                |id| lining(library, id),
                Outside::Upper,
            )?)
        .then_some(cost)
    }
}

pub(super) fn restore(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    mut spare: usize,
    selected: &mut BTreeSet<usize>,
) {
    let Some(body) = hierarchy::unique(model, "body") else {
        return;
    };
    let mut include = |group: &[Cover]| {
        let remaining = group.iter().try_fold(spare, |available, cover| {
            let cost = cover.cost(model, coarse, fine, library, available)?;
            available.checked_sub(cost)
        });
        if let Some(remaining) = remaining {
            for cover in group {
                selected.extend(cover.panel.nodes());
                selected.insert(cover.sponsor);
                selected.extend(cover.plug);
            }
            spare = remaining;
        }
    };
    if let Some(housing) = Cover::housing(model, body) {
        include(&[housing]);
    }
    if let Some(lower) = Cover::named(
        model,
        body,
        "body_spoiler_lower_mesh",
        "dmg_body_spoiler_lower_mesh",
        "body_spoiler_lower_sponsors",
    ) {
        include(&[lower]);
    }
    if let Some(upper) = Cover::upper(model, body) {
        include(&upper);
    }
}
