// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Restores the hull panels and paired thruster housings around the ARGO mounts.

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

#[derive(Clone, Copy)]
enum Row {
    Upper,
    Lower,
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

    fn aft(&self, row: Row, spare: usize) -> Option<(BTreeSet<usize>, usize)> {
        let front = hierarchy::unique(self.model, "Front")?;
        let rear = hierarchy::child(self.model, front, "Rear")?;
        let (tier, left_mount) = match row {
            Row::Upper => ("Top", "Thruster_Mount_Top_Left"),
            Row::Lower => ("Bot", "Thruster_Mount_Bot_Left_Anim"),
        };
        let housing = |side: &str, mount: &str| {
            let bracket = hierarchy::child(self.model, rear, &format!("Rear_Bracket_{side}"))?;
            let base = hierarchy::child(self.model, bracket, &format!("Vtol_Rear_Base_{side}"))?;
            let pivot = hierarchy::child(self.model, base, mount)?;
            let name = format!("Thruster_{tier}_{side}");
            let joint = hierarchy::child(self.model, pivot, &format!("{name}_Anim"))?;
            self.section(hierarchy::child(self.model, joint, &name)?)
        };
        let right = housing("Right", &format!("Thruster_Mount_{tier}_Right"))?;
        let left = housing("Left", left_mount)?;
        let remaining = spare
            .checked_sub(right.extra_vertices()?)?
            .checked_sub(left.extra_vertices()?)?;
        let surface = |id| pair::opaque(self.library, id);
        finish::reflected(
            &right,
            &left,
            finish::Area::Paired(Outside::Right),
            |id| surface(id) == Some("paint_secondary_darkgrey_low"),
            |id| surface(id) == Some("tertiary_paint"),
            |id| surface(id).is_some(),
        )?
        .then_some(([right.coarse.node, left.coarse.node].into(), remaining))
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
    let mut include = |group: Option<(BTreeSet<usize>, usize)>| {
        let (parts, remaining) = group?;
        if !parts.iter().copied().all(same_source) {
            return None;
        }
        selected.extend(parts);
        Some(remaining)
    };
    if roof {
        spare = include(Deck::Roof.covered(model, coarse, fine, library, spare)).unwrap_or(spare);
    }
    let hull = Hull {
        model,
        coarse,
        fine,
        library,
    };
    let frame = if roof { Hull::cradle } else { Hull::cargo_grid };
    for group in [Hull::floor, Hull::pods, Hull::forward, frame] {
        spare = include(group(&hull, spare)).unwrap_or(spare);
    }
    if roof {
        for row in [Row::Upper, Row::Lower] {
            spare = include(hull.aft(row, spare)).unwrap_or(spare);
        }
    }
}
