// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Tests whether rigid arms or nacelles meet their common hull section.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::contact::Surface;
use super::{gatac, hierarchy, pair, supports};

const IRONCLAD: [&str; 2] = [
    "objects/spaceships/ships/drak/ironclad/drak_ironclad_ext.mtl",
    "objects/spaceships/ships/drak/ironclad/drak_ironclad_assault_ext.mtl",
];
const TYILUI: &str = "Objects/Spaceships/Ships/GAMA/tyilui/exterior/gama_tyilui_ext";

enum Skin {
    Stern(usize),
    Connection,
}

pub(super) struct Arms {
    roots: BTreeSet<usize>,
    plate: usize,
    skin: Skin,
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
            let body = hierarchy::unique(model, "body")?;
            let plate = hierarchy::child(model, body, "body_mid")?;
            Self {
                roots: [
                    hierarchy::child(model, plate, "vtol_nacelle_left")?,
                    hierarchy::child(model, plate, "vtol_nacelle_right")?,
                ]
                .into(),
                plate,
                skin: Skin::Stern(body),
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
            skin: Skin::Connection,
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
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        if !self.matches(model, fine, library, true) {
            return None;
        }
        self.roots.insert(self.plate);
        let cost = |nodes: &BTreeSet<usize>| supports::cost(nodes, model, coarse, fine, library);
        match self.skin {
            Skin::Stern(body) => supports::with_skin(self.roots, spare, cost, || {
                stern(model, coarse, fine, library, body)
            }),
            Skin::Connection => {
                let roots = self.roots.len();
                let plated = supports::with_skin(self.roots, spare, cost, || {
                    gatac::connection(model, coarse, fine, library)
                })?;
                if plated.len() == roots {
                    return Some(plated);
                }
                supports::with_skin(plated, spare, cost, || {
                    gatac::body(model, coarse, fine, library)
                })
            }
        }
    }
}

fn stern(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    body: usize,
) -> Option<BTreeSet<usize>> {
    let finish = |mesh: &Mesh, name| {
        mesh.submeshes
            .iter()
            .any(|s| s.index_count > 0 && pair::opaque(library, s.material_id) == Some(name))
    };
    let current = pair::mesh(coarse, body)?;
    let source = pair::mesh(fine, body)?;
    if current.origin()?.lod != coarse.level
        || model.nodes.get(body)?.is_helper()
        || finish(current, "Panel_LF_Tile_Yellow")
        || !finish(source, "Panel_LF_Tile_Yellow")
    {
        return None;
    }
    let panels = hierarchy::child(model, body, "body_pieces_dbrs")?;
    let mut nodes = BTreeSet::from([body]);
    for name in [
        "dbr_engine_fairing_018",
        "dbr_engine_fairing_043",
        "dbr_rear_lower_detatch_panel_004",
        "dbr_rear_lower_detatch_panel_003",
        "dbr_rear_lower_detatch_panel_01",
        "dbr_rear_lower_detatch_panel_02",
    ] {
        let id = hierarchy::child(model, panels, name)?;
        let panel = pair::mesh(fine, id)?;
        if model.nodes.get(id)?.is_helper()
            || pair::mesh(coarse, id).is_some()
            || !finish(panel, "Panel_LF_Paint_Secondary_A")
            || !finish(panel, "Damage_Internal_Structure")
        {
            return None;
        }
        nodes.insert(id);
    }
    Some(nodes)
}
