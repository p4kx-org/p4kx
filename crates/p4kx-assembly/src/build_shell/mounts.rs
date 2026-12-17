// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches the landing struts and nacelles on both VTOL platforms.

use std::collections::BTreeSet;

use p4kx_model::{Lod, Model};

use super::{hierarchy, pair};

fn piston(model: &Model, parent: usize, part: &str) -> Option<(usize, usize)> {
    let joint = hierarchy::child(model, parent, &format!("{part}_Anim"))?;
    Some((joint, hierarchy::child(model, joint, part)?))
}

pub(super) fn find(model: &Model, coarse: &Lod) -> Option<BTreeSet<usize>> {
    let right = hierarchy::unique(model, "Vtol_Rear_Base_Right")?;
    let left = hierarchy::unique(model, "Vtol_Rear_Base_Left")?;
    let mut nodes = BTreeSet::new();
    for (side, base, pivot) in [
        ("Right", right, "Pivot_Base_Front_Right"),
        ("Left", left, "Piston_Pivot_Front_Left"),
    ] {
        let (front, front_base) = piston(model, base, &format!("Piston_Base_Front_{side}"))?;
        let (rear, rear_base) = piston(model, base, &format!("Piston_Base_Rear_{side}"))?;
        let mount = hierarchy::child(model, rear, &format!("vtol_rear_{side}_mount_Anim"))?;
        let parts = [
            front_base,
            rear_base,
            piston(model, front, pivot)?.1,
            piston(model, rear, &format!("Piston_Pivot_Rear_{side}"))?.1,
            piston(model, base, &format!("Base_Strut_{side}"))?.1,
            hierarchy::child(model, mount, &format!("Vtol_Platform_{side}"))?,
        ];
        if parts.iter().any(|&id| pair::mesh(coarse, id).is_some()) {
            return None;
        }
        // The simplified nacelle stops short of the platform even with the struts in place.
        let hinge = hierarchy::child(model, mount, &format!("vtol_rear_{side}_pivot"))?;
        let nacelle = hierarchy::child(model, hinge, &format!("Vtol_Rear_{side}"))?;
        pair::mesh(coarse, nacelle)?;
        nodes.extend(parts);
        nodes.insert(nacelle);
    }
    Some(nodes)
}
