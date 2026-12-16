// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches rigid hull panels to the inner surfaces they should cover.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::bay::Bay;
use super::coverage::compound::Projection;
use super::{coverage::compound, hierarchy, pair, supports};
use crate::world_box;

#[derive(Clone, Copy, Debug)]
pub(super) enum Deck {
    Roof,
    Bay,
    Spine,
}

struct Group {
    panels: BTreeSet<usize>,
    fixed: BTreeSet<usize>,
}

pub(super) fn extend_roof(
    selected: &mut BTreeSet<usize>,
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) {
    let Some(roof @ Deck::Roof) = Deck::find(model) else {
        return;
    };
    let Some(source) = selected
        .first()
        .and_then(|&id| pair::mesh(fine, id)?.origin())
    else {
        return;
    };
    if let Some(panels) = roof.replacements(model, coarse, fine, library, spare)
        && panels
            .iter()
            .all(|&id| pair::mesh(fine, id).and_then(p4kx_model::Mesh::origin) == Some(source))
    {
        selected.extend(panels);
    }
}

impl Deck {
    pub(super) fn find(model: &Model) -> Option<Self> {
        [
            ("ARGO_MOLE.cga", Self::Roof),
            ("rsi_skylark.cga", Self::Bay),
            ("rsi_galaxy.cga", Self::Spine),
        ]
        .into_iter()
        .find_map(|(name, kind)| model.name.eq_ignore_ascii_case(name).then_some(kind))
    }

    fn nodes(self, model: &Model) -> Option<Group> {
        let child = |parent, name| hierarchy::child(model, parent, name);
        match self {
            Self::Roof => {
                let front = hierarchy::unique(model, "Front")?;
                let top = child(front, "Front_Top")?;
                let rear = child(front, "Rear")?;
                Some(Group {
                    panels: [front, top, rear].into(),
                    fixed: [child(front, "Dmg_Front")?, child(rear, "Dmg_Rear")?].into(),
                })
            }
            Self::Bay => {
                let body = hierarchy::unique(model, "geo_body")?;
                Some(Group {
                    panels: [body, child(body, "anim_component_bay_door_bottom")?].into(),
                    fixed: BTreeSet::new(),
                })
            }
            Self::Spine => {
                let body = hierarchy::unique(model, "geo_body")?;
                let rear = child(body, "geo_rear")?;
                let nose = child(body, "geo_nose")?;
                Some(Group {
                    panels: [body, nose, rear].into(),
                    fixed: [
                        child(nose, "dmg_cap_nose")?,
                        child(rear, "dmg_rear")?,
                        child(rear, "dmg_cap_rear")?,
                    ]
                    .into(),
                })
            }
        }
    }

    fn exterior(self, name: &str) -> bool {
        match self {
            Self::Roof => {
                name.starts_with("paint_")
                    || matches!(
                        name,
                        "metal_bare_low" | "trims_1_structural" | "tertiary_paint"
                    )
            }
            Self::Bay => name.starts_with("Metal_") || name.ends_with("_NoPanel"),
            Self::Spine => {
                name.starts_with("Panel_Clean_Paint_") || name.starts_with("Panel_LF_Paint_")
            }
        }
    }

    fn inner(self, lib: &MaterialLibrary, id: u16) -> bool {
        match self {
            Self::Roof => lib.material(id).is_some_and(|m| {
                m.name == "internal_pom" && m.flags.two_sided() && pair::masked(m)
            }),
            Self::Bay => pair::two_sided(lib, id, "Damage_Tile"),
            Self::Spine => pair::two_sided(lib, id, "Damage_Internal_Tile"),
        }
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        if (coarse.level, fine.level) != (3, 2) {
            return None;
        }
        let Group { mut panels, fixed } = self.nodes(model)?;
        let remaining =
            spare.checked_sub(supports::cost(&panels, model, coarse, fine, library)?)?;
        let sections = panels
            .iter()
            .chain(&fixed)
            .map(|&id| {
                let current = pair::mesh(coarse, id)?;
                if current.origin()?.lod != coarse.level
                    || model.nodes.get(id)?.is_helper()
                    || !pair::usable(current, library)
                {
                    return None;
                }
                let fine = if fixed.contains(&id) {
                    current
                } else {
                    pair::mesh(fine, id)?
                };
                Some(compound::Section {
                    coarse: current,
                    fine,
                    frame: world_box::node_chain(model, id)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let outer = |id| pair::opaque(library, id).is_some_and(|name| self.exterior(name));
        let inner = |id| self.inner(library, id);
        let projection = match self {
            Self::Roof => Projection::Top,
            Self::Bay => Projection::TopAndBottom,
            Self::Spine => Projection::TwoSidedTop,
        };
        let covered = compound::decks(&sections, outer, inner, projection)?;
        if !covered {
            return None;
        }
        if matches!(self, Self::Bay) {
            Bay {
                model,
                coarse,
                fine,
                library,
            }
            .extend(&mut panels, remaining);
        }
        Some(panels)
    }
}
