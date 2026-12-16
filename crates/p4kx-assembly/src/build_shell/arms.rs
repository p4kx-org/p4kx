// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches the four hinged arms and their shared hull plate.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::contact::Surface;
use super::{hierarchy, pair};

const EXTERIOR: &str = "Objects/Spaceships/Ships/GAMA/tyilui/exterior/gama_tyilui_ext";

pub(super) struct Arms {
    roots: [usize; 4],
    plate: usize,
}

impl Arms {
    pub(super) fn detached(model: &Model, level: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !model.name.eq_ignore_ascii_case("gama_tyilui.cga")
            || !library.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let joint = |parent, name| hierarchy::child(model, hierarchy::unique(model, parent)?, name);
        let arms = Self {
            roots: [
                joint("anim_arm_top_left", "geo_arm_top_left")?,
                joint("anim_arm_top_right", "geo_arm_top_right")?,
                joint("anim_hinge_bottom_left", "geo_arm_bottom_left")?,
                joint("anim_hinge_bottom_right", "geo_arm_bottom_right")?,
            ],
            plate: joint("geo_connection_plating_a", "geo_surround_plating_a")?,
        };
        for node in arms.roots.into_iter().chain([arms.plate]) {
            if model.nodes.get(node)?.is_helper()
                || pair::mesh(level, node)?.origin()?.lod != level.level
            {
                return None;
            }
        }
        arms.matches(model, level, library, false).then_some(arms)
    }

    fn matches(
        &self,
        model: &Model,
        level: &Lod,
        library: &MaterialLibrary,
        attached: bool,
    ) -> bool {
        let surface = |node| Surface::read(model, pair::mesh(level, node)?, library);
        let Some(plate) = surface(self.plate) else {
            return false;
        };
        self.roots
            .iter()
            .all(|&node| surface(node).is_some_and(|arm| arm.intersects(&plate) == attached))
    }

    pub(super) fn restored(
        self,
        model: &Model,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<BTreeSet<usize>> {
        self.matches(model, fine, library, true)
            .then(|| self.roots.into_iter().chain([self.plate]).collect())
    }
}
