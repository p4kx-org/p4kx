// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Validates missing cockpit and underside covers against their installed supports.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::contact::Surface;
use super::{hierarchy, pair, supports};

pub(super) struct Bay<'a> {
    pub(super) model: &'a Model,
    pub(super) coarse: &'a Lod,
    pub(super) fine: &'a Lod,
    pub(super) library: &'a MaterialLibrary,
}

impl Bay<'_> {
    fn panel(&self, id: usize, finish: &str) -> Option<Surface> {
        let mesh = pair::mesh(self.fine, id)?;
        if self.model.nodes.get(id)?.is_helper()
            || pair::mesh(self.coarse, id).is_some()
            || mesh.origin()?.lod != self.fine.level
            || !mesh.submeshes.iter().any(|s| {
                s.index_count > 0 && pair::opaque(self.library, s.material_id) == Some(finish)
            })
        {
            return None;
        }
        Surface::read(self.model, mesh, self.library)
    }

    fn underside(&self, body: usize, spare: usize) -> Option<usize> {
        let id = hierarchy::child(self.model, body, "anim_weapon_cover_bottom")?;
        let cost = supports::cost(
            &[id].into(),
            self.model,
            self.coarse,
            self.fine,
            self.library,
        )?;
        if cost > spare {
            return None;
        }
        let panel = self.panel(id, "Panel_LF_Matte_Grey")?;
        let hull = pair::mesh(self.fine, body)?;
        let frame = Surface::read(self.model, hull, self.library)?;
        frame.intersects(&panel).then_some(id)
    }

    fn covers(
        &self,
        anchor: usize,
        names: [&str; 2],
        installed: &BTreeSet<usize>,
        spare: usize,
    ) -> Option<(BTreeSet<usize>, usize)> {
        let [Some(first), Some(second)] =
            names.map(|name| hierarchy::child(self.model, anchor, name))
        else {
            return None;
        };
        let nodes = BTreeSet::from([first, second]);
        let cost = supports::cost(&nodes, self.model, self.coarse, self.fine, self.library)?;
        if cost > spare {
            return None;
        }
        let source = if installed.contains(&anchor) {
            self.fine
        } else {
            self.coarse
        };
        let parent = pair::mesh(source, anchor)?;
        let frame = Surface::read(self.model, parent, self.library)?;
        let cover = |id| {
            let panel = self.panel(id, "Metal_Mid")?;
            frame.intersects(&panel).then_some(panel)
        };
        cover(first)?
            .intersects(&cover(second)?)
            .then_some((nodes, cost))
    }

    pub(super) fn extend(&self, installed: &mut BTreeSet<usize>, mut spare: usize) {
        let Some(body) = hierarchy::unique(self.model, "geo_body") else {
            return;
        };
        let cockpit = hierarchy::child(self.model, body, "anim_cockpit_frame");
        let trim = [
            "anim_cockpit_rear_inner_lip",
            "anim_cockpit_rear_center_plate",
        ];
        let covers = ["anim_lg_front_panel_left", "anim_lg_front_panel_right"];
        for (parent, names) in [(cockpit, trim), (Some(body), covers)] {
            if let Some(parent) = parent
                && let Some((nodes, cost)) = self.covers(parent, names, installed, spare)
            {
                installed.extend(nodes);
                spare -= cost;
            }
        }
        if installed.contains(&body)
            && let Some(id) = self.underside(body, spare)
        {
            installed.insert(id);
        }
    }
}
