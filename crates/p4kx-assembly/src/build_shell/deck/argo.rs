// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Restores the belly plate, side pods, lift housings and lower frame around the ARGO mounts.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::{Deck, installed};
use crate::build_shell::coverage::compound::{self, Outside};
use crate::build_shell::{coverage::finish, hierarchy, pair, panels};

struct Hull<'a> {
    model: &'a Model,
    coarse: &'a Lod,
    fine: &'a Lod,
    library: &'a MaterialLibrary,
}

impl<'a> Hull<'a> {
    fn section(&self, id: usize) -> Option<compound::Section<'a>> {
        panels::section(self.model, id, self.coarse, self.fine, self.library)
    }

    fn lining(&self, id: u16) -> bool {
        Deck::Roof.inner(self.library, id)
    }

    fn floor(&self, spare: usize) -> Option<(BTreeSet<usize>, usize)> {
        let front = hierarchy::unique(self.model, "Front")?;
        let node = hierarchy::child(self.model, front, "Front_Bot")?;
        let lining = hierarchy::child(self.model, front, "Dmg_Front")?;
        let panel = self.section(node)?;
        let remaining = spare.checked_sub(panel.extra_vertices()?)?;
        let backing = installed(self.model, lining, self.coarse, self.library)?;
        let skin = |id| {
            matches!(
                pair::opaque(self.library, id),
                Some(
                    "metal_glossy_black_low"
                        | "paint_secondary_lightgrey_low"
                        | "paint_secondary_darkgrey_low"
                )
            )
        };
        compound::backed(
            &[panel, backing],
            skin,
            |id| self.lining(id),
            Outside::Lower,
        )?
        .then_some(([node].into(), remaining))
    }

    fn pods(&self, spare: usize) -> Option<(BTreeSet<usize>, usize)> {
        let front = hierarchy::unique(self.model, "Front")?;
        let rear = hierarchy::child(self.model, front, "Rear")?;
        let node = hierarchy::child(self.model, rear, "Rear_Side_Pods")?;
        let lining = hierarchy::child(self.model, rear, "Dmg_Rear")?;
        let panel = self.section(node)?;
        let backing = self.section(lining)?;
        let remaining = spare
            .checked_sub(panel.extra_vertices()?)?
            .checked_sub(backing.extra_vertices()?)?;
        let parts = [panel, backing];
        let covered = compound::flanks(
            &parts,
            |id| pair::opaque(self.library, id).is_some(),
            |id| self.lining(id),
        )?;
        covered.then_some(([node, lining].into(), remaining))
    }

    fn cargo_grid(&self, spare: usize) -> Option<(BTreeSet<usize>, usize)> {
        let front = hierarchy::unique(self.model, "Front")?;
        let root = hierarchy::child(self.model, front, "argo_moth_cargo_grid")?;
        let node = hierarchy::child(self.model, root, "Object008")?;
        let grid = self.section(node)?;
        let remaining = spare.checked_sub(grid.extra_vertices()?)?;
        let covered = finish::lower_trim(
            &grid,
            |id| pair::opaque(self.library, id) == Some("paint_primary_orange_low"),
            |id| {
                self.library
                    .material(id)
                    .is_some_and(|m| m.name == "trims_1_structural" && pair::masked(m))
            },
            |id| pair::opaque(self.library, id).is_some(),
        )?;
        covered.then_some(([node].into(), remaining))
    }

    fn cradle(&self, spare: usize) -> Option<(BTreeSet<usize>, usize)> {
        let front = hierarchy::unique(self.model, "Front")?;
        let node = hierarchy::child(self.model, front, "Cage")?;
        let insert = hierarchy::child(self.model, node, "Cage_hiDef")?;
        let overlay = hierarchy::child(self.model, node, "Cage_Pom")?;
        let frame = self.section(node)?;
        let trim = self.section(overlay)?;
        let detail = pair::mesh(self.fine, insert)?;
        let painted = |mesh: &p4kx_model::Mesh| {
            mesh.submeshes.iter().any(|range| {
                pair::opaque(self.library, range.material_id)
                    == Some("paint_secondary_lightgrey_low")
            })
        };
        if pair::mesh(self.coarse, insert).is_some()
            || self.model.nodes.get(insert)?.is_helper()
            || detail.origin()?.lod != self.fine.level
            || !pair::usable(detail, self.library)
            || painted(frame.coarse)
            || !painted(frame.fine)
            || !painted(detail)
            || !trim.fine.submeshes.iter().all(|range| {
                self.library
                    .material(range.material_id)
                    .is_some_and(|m| m.name == "pom_decals")
            })
        {
            return None;
        }
        let remaining = spare
            .checked_sub(frame.extra_vertices()?)?
            .checked_sub(trim.extra_vertices()?)?
            .checked_sub(detail.positions.len())?;
        Some(([node, insert, overlay].into(), remaining))
    }

    fn forward(&self, mut spare: usize) -> Option<(BTreeSet<usize>, usize)> {
        let front = hierarchy::unique(self.model, "Front")?;
        let mut nodes = BTreeSet::new();
        let mut housing = |side: &str| {
            let name = format!("thruster_front_vtol_{}", side.to_ascii_lowercase());
            let joint = hierarchy::child(self.model, front, &format!("hardpoint_{name}_anim"))?;
            let node = hierarchy::child(self.model, joint, &name)?;
            let inner = hierarchy::child(self.model, node, &format!("DMG_vtol_Front{side}"))?;
            let parts = [self.section(node)?, self.section(inner)?];
            for part in &parts {
                spare = spare.checked_sub(part.extra_vertices()?)?;
                nodes.insert(part.coarse.node);
            }
            Some(parts)
        };
        let housings = [housing("Left")?, housing("Right")?];
        compound::paired(
            &housings,
            |id| pair::opaque(self.library, id).is_some(),
            |id| self.lining(id),
            [Outside::Left, Outside::Right],
        )?
        .then_some((nodes, spare))
    }
}

pub(in crate::build_shell) fn extend_mounts(
    selected: &mut BTreeSet<usize>,
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    mut spare: usize,
) {
    let roof = matches!(Deck::find(model), Some(Deck::Roof));
    if !roof && !model.name.eq_ignore_ascii_case("argo_moth.cga") {
        return;
    }
    let Some(source) = selected
        .first()
        .and_then(|&id| pair::mesh(fine, id)?.origin())
    else {
        return;
    };
    let same_source = |id| pair::mesh(fine, id).and_then(p4kx_model::Mesh::origin) == Some(source);
    if roof
        && let Some((panels, remaining)) = Deck::Roof.covered(model, coarse, fine, library, spare)
        && panels.iter().copied().all(same_source)
    {
        selected.extend(panels);
        spare = remaining;
    }
    let hull = Hull {
        model,
        coarse,
        fine,
        library,
    };
    let frame = if roof { Hull::cradle } else { Hull::cargo_grid };
    for group in [Hull::floor, Hull::pods, Hull::forward, frame] {
        if let Some((parts, remaining)) = group(&hull, spare)
            && parts.iter().copied().all(same_source)
        {
            selected.extend(parts);
            spare = remaining;
        }
    }
}
