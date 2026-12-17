// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Restores the painted Pulse housings with their printed surfaces and liners.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::lining;
use crate::build_shell::coverage::compound::{self, Outside};
use crate::build_shell::pair::{self, Pair};
use crate::build_shell::{hierarchy, panels};

enum Finish {
    Print,
    Housing(usize),
    Inset(Outside),
}

struct Cover {
    panel: Pair,
    detail: usize,
    finish: Finish,
}

impl Cover {
    fn named(
        model: &Model,
        parent: usize,
        exterior: &str,
        interior: &str,
        detail: &str,
        finish: Finish,
    ) -> Option<Self> {
        let panel = Pair::named(model, exterior, interior)?;
        let [shell, _] = panel.nodes();
        if model.nodes.get(shell)?.parent != Some(parent) {
            return None;
        }
        Some(Self {
            panel,
            detail: hierarchy::child(model, shell, detail)?,
            finish,
        })
    }

    fn housing(model: &Model, body: usize) -> Option<Self> {
        let joint = hierarchy::child(model, body, "component_housing")?;
        let shell = hierarchy::child(model, joint, "component_housing_mesh")?;
        let plug = hierarchy::child(model, shell, "component_housing_plug_mesh")?;
        Self::named(
            model,
            joint,
            "component_housing_mesh",
            "dmg_component_housing_mesh",
            "component_housing_sponsor",
            Finish::Housing(plug),
        )
    }

    fn upper(model: &Model, body: usize) -> Option<[Self; 2]> {
        let left = Self::named(
            model,
            body,
            "body_spoiler_upper_left_mesh",
            "dmg_body_spoiler_upper_mesh_a_debris",
            "body_spoiler_upper_left_sponsor",
            Finish::Print,
        )?;
        let right = Self::named(
            model,
            body,
            "body_spoiler_upper_right_mesh",
            "dmg_body_spoiler_upper_mesh_a",
            "body_spoiler_upper_right_sponsor",
            Finish::Print,
        )?;
        Some([left, right])
    }

    fn arms(model: &Model) -> Option<[Self; 2]> {
        // The circular paint inserts face the gap between the arms.
        let left = Self::named(
            model,
            hierarchy::unique(model, "arm_front_left")?,
            "arm_front_left_debris_a",
            "dmg_arm_front_left_debris_a",
            "arm_front_left_debris_a_panel",
            Finish::Inset(Outside::Right),
        )?;
        let right = Self::named(
            model,
            hierarchy::unique(model, "arm_front_right")?,
            "arm_front_right_debris_a",
            "dmg_arm_front_right_debris_a",
            "arm_front_right_debris_a_panel",
            Finish::Inset(Outside::Left),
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
        let detail = section(self.detail)?;
        let outside = match self.finish {
            Finish::Inset(side) => {
                if !detail.fine.submeshes.iter().any(|range| {
                    range.index_count > 0
                        && pair::opaque(library, range.material_id) == Some("tintable")
                }) {
                    return None;
                }
                side
            }
            Finish::Print | Finish::Housing(_) => {
                let [range] = detail.fine.submeshes.as_slice() else {
                    return None;
                };
                let material = library.material(range.material_id)?;
                if range.index_count == 0 || material.name != "sponsors" || !pair::masked(material)
                {
                    return None;
                }
                Outside::Upper
            }
        };
        let mut cost = detail.extra_vertices()?;
        for part in &parts {
            cost = cost.checked_add(part.extra_vertices()?)?;
        }
        if let Finish::Housing(node) = self.finish {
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
                |id| match pair::opaque(library, id) {
                    Some("tintable") => true,
                    Some("Panel_Tile_Paint_Dark_A") => matches!(self.finish, Finish::Inset(_)),
                    _ => false,
                },
                |id| lining(library, id),
                outside,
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
                selected.insert(cover.detail);
                if let Finish::Housing(plug) = cover.finish {
                    selected.insert(plug);
                }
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
        Finish::Print,
    ) {
        include(&[lower]);
    }
    if let Some(upper) = Cover::upper(model, body) {
        include(&upper);
    }
    if let Some(arms) = Cover::arms(model) {
        include(&arms);
    }
}
