// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Separates painted fan doors from the atlas on their reverse side.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::{hierarchy, pair, panels, split_panel, windscreen};

const LIBRARIES: [&str; 2] = [
    "objects/spaceships/ships/rsi/aurora_gs/rsi_aurora_cl",
    "objects/spaceships/ships/rsi/aurora_gs/rsi_aurora_se.mtl",
];
const PANES: [&str; 2] = ["glass_exterior", "glass_frosted"];

pub(super) struct Fairing {
    nose: usize,
}

fn doors(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let mut group = BTreeSet::new();
    for side in ["left", "right"] {
        for suffix in [
            "front_01_b",
            "front_02_b",
            "front_03_b",
            "rear_01_b",
            "rear_02",
            "rear_03_b",
            "rear_04_b",
        ] {
            let label = format!("door_fan_{side}_{suffix}");
            let hinge = hierarchy::unique(model, &format!("anim_{label}"))?;
            let door = hierarchy::child(model, hinge, &format!("mesh_{label}"))?;
            let part = panels::section(model, door, coarse, fine, library)?;
            let paint = match suffix {
                "front_02_b" | "front_03_b" => "bottom_wing_base_e",
                _ => "bottom_wing_edge_f",
            };
            if !split_panel::separates(part.coarse, part.fine, library, [paint, "atlas"]) {
                return None;
            }
            group.insert(door);
        }
    }
    Some(group)
}

impl Fairing {
    pub(super) fn find(model: &Model, level: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !model.name.eq_ignore_ascii_case("rsi_aurora_gs.cga")
            || !LIBRARIES
                .iter()
                .any(|name| library.path.eq_ignore_ascii_case(name))
        {
            return None;
        }
        let root = hierarchy::unique(model, "rsi_aurora_gs")?;
        let nose = hierarchy::child(model, root, "Nose")?;
        (pair::mesh(level, nose)?.origin()?.lod == level.level).then_some(Self { nose })
    }

    pub(super) fn restore(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut include: impl FnMut(BTreeSet<usize>),
    ) {
        if let Some(group) = doors(model, coarse, fine, library) {
            include(group);
        }
        if let Some(nose) = panels::section(model, self.nose, coarse, fine, library)
            && PANES.iter().all(|name| {
                !windscreen::has_pane(nose.coarse, library, name)
                    && windscreen::has_pane(nose.fine, library, name)
            })
        {
            include([self.nose].into());
        }
    }
}
