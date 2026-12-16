// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps a delta wing's split lining, center panels and landing doors with their skins.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::compound::{self, Outside};
use super::{hierarchy, pair, panels};

const EXTERIOR: &str = "objects/spaceships/ships/aegs/eclipse/aegs_eclipse";

pub(super) struct Delta {
    left: [usize; 2],
    center: [usize; 2],
    tips: [usize; 2],
    lower: [usize; 7],
}

fn paint(library: &MaterialLibrary, id: u16) -> bool {
    matches!(
        pair::opaque(library, id),
        Some(
            "paint_dark" | "paint_grey" | "paint_grey_dark" | "paint_nonetint_dark" | "white_bays"
        )
    )
}

fn lining(library: &MaterialLibrary, id: u16) -> bool {
    library.material(id).is_some_and(|mat| {
        matches!(
            mat.name.as_str(),
            "internal_structure_alpha" | "internal_structure"
        ) && mat.shader.eq_ignore_ascii_case("Illum")
            && pair::masked(mat)
    })
}

impl Delta {
    pub(super) fn find(model: &Model, library: &MaterialLibrary) -> Option<Self> {
        if !model.name.eq_ignore_ascii_case("AEGS_Eclipse.cga")
            || !library.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let root = hierarchy::unique(model, "AEGS_Eclipse")?;
        let body = hierarchy::child(model, root, "body")?;
        let right = hierarchy::child(model, body, "wing_right")?;
        let child = |parent, name| hierarchy::child(model, hierarchy::unique(model, parent)?, name);
        let left = hierarchy::child(model, body, "wing_left")?;
        let door = |side: &str| {
            let arm = hierarchy::unique(model, &format!("front_gearbay_arm_{side}"))?;
            hierarchy::child(model, arm, &format!("front_gearbay_door_{side}"))
        };
        Some(Self {
            left: [left, hierarchy::child(model, left, "wing_left_2D_dmg")?],
            center: [body, hierarchy::child(model, root, "nose")?],
            tips: [
                hierarchy::child(model, left, "wing_left_broken")?,
                hierarchy::child(model, right, "wing_right_broken")?,
            ],
            lower: [
                right,
                hierarchy::child(model, body, "tail")?,
                door("left")?,
                door("right")?,
                child("helper_tail_fin", "fins_tail")?,
                child("helper_nose_02", "helper_nose_00")?,
                child("ladder_door_mechanism", "ladder_door")?,
            ],
        })
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let mut selected = BTreeSet::new();
        // Only the left wing stores its backing on a child node.
        let mut panel = |node| {
            let section = panels::section(model, node, coarse, fine, library)?;
            let extra = section
                .fine
                .positions
                .len()
                .checked_sub(section.coarse.positions.len())?;
            spare = spare.checked_sub(extra)?;
            selected.insert(node).then_some(section)
        };
        let covered = |parts: &[_], side| {
            compound::outward(
                parts,
                |id| paint(library, id),
                |id| lining(library, id),
                side,
            )
        };
        let [wing, backing] = self.left;
        if !covered(&[panel(wing)?, panel(backing)?], Outside::Lower)? {
            return None;
        }
        for node in self.tips {
            if !covered(&[panel(node)?], Outside::Upper)? {
                return None;
            }
        }
        for node in self.lower {
            if !covered(&[panel(node)?], Outside::Lower)? {
                return None;
            }
        }
        let [body, nose] = self.center;
        covered(&[panel(body)?, panel(nose)?], Outside::Upper)?.then_some(selected)
    }
}
