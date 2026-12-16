// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Tests whether rigid arms or nacelles meet their common hull section.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::contact::Surface;
use super::{hierarchy, pair};

const IRONCLAD: [&str; 2] = [
    "objects/spaceships/ships/drak/ironclad/drak_ironclad_ext.mtl",
    "objects/spaceships/ships/drak/ironclad/drak_ironclad_assault_ext.mtl",
];
const TYILUI: &str = "Objects/Spaceships/Ships/GAMA/tyilui/exterior/gama_tyilui_ext";

pub(super) struct Arms {
    roots: BTreeSet<usize>,
    plate: usize,
}

impl Arms {
    pub(super) fn detached(model: &Model, level: &Lod, library: &MaterialLibrary) -> Option<Self> {
        let arms = if model.name.eq_ignore_ascii_case("gama_tyilui.cga")
            && library.path.eq_ignore_ascii_case(TYILUI)
        {
            Self::hinges(model)?
        } else if model.name.eq_ignore_ascii_case("drak_ironclad.cga")
            && IRONCLAD
                .iter()
                .any(|path| library.path.eq_ignore_ascii_case(path))
        {
            let plate = hierarchy::child(model, hierarchy::unique(model, "body")?, "body_mid")?;
            Self {
                roots: [
                    hierarchy::child(model, plate, "vtol_nacelle_left")?,
                    hierarchy::child(model, plate, "vtol_nacelle_right")?,
                ]
                .into(),
                plate,
            }
        } else {
            return None;
        };
        for node in arms.roots.iter().copied().chain([arms.plate]) {
            if model.nodes.get(node)?.is_helper()
                || pair::mesh(level, node)?.origin()?.lod != level.level
            {
                return None;
            }
        }
        arms.matches(model, level, library, false).then_some(arms)
    }

    fn hinges(model: &Model) -> Option<Self> {
        let joint = |parent, name| hierarchy::child(model, hierarchy::unique(model, parent)?, name);
        Some(Self {
            roots: [
                joint("anim_arm_top_left", "geo_arm_top_left")?,
                joint("anim_arm_top_right", "geo_arm_top_right")?,
                joint("anim_hinge_bottom_left", "geo_arm_bottom_left")?,
                joint("anim_hinge_bottom_right", "geo_arm_bottom_right")?,
            ]
            .into(),
            plate: joint("geo_connection_plating_a", "geo_surround_plating_a")?,
        })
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
        mut self,
        model: &Model,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<BTreeSet<usize>> {
        if !self.matches(model, fine, library, true) {
            return None;
        }
        self.roots.insert(self.plate);
        Some(self.roots)
    }
}
