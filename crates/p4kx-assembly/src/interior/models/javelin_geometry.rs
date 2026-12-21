// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Transform;

const ROOT: &str = "objects/spaceships/ships/aegs/javelin/interior/";
const CORRIDOR: &str = "set_eng_corr/";
const HALF_TURN: Transform = Transform {
    rows: [
        [-1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ],
};

/// Returns a static counterpart only for missing placements with a matching footprint.
pub(super) fn counterpart(path: &str) -> Option<String> {
    let relative = path.strip_prefix(ROOT)?;
    match relative {
        "set_hab_corr/ui_screen_16x9_a_fleetweek.cgf" => Some(
            "objects/spaceships/ships/aegs/kit/mod/corridor/ui_screen_16x9_a_fleetweek.cgf".into(),
        ),
        "set_hab_corr/cor_ceiling_sign_post_engine_rm.cgf" => Some(format!(
            "{ROOT}set_hab_corr/cor_ceiling_sign_post_engine_rm_idris.cgf"
        )),
        _ => {
            let name = match relative.strip_prefix("set_eng_corr/dmg/eng_cor_floor_")? {
                "0375m.cgf" => "0375m",
                "vent_1m_a.cgf" | "vent_junc_1m.cgf" => "1m_a",
                "vent_2m_a.cgf" => "2m",
                "bulkhead_vent_a.cgf" => "bulkhead_a",
                _ => return None,
            };
            Some(format!("{ROOT}{CORRIDOR}eng_cor_floor_{name}.cgf"))
        }
    }
}

/// The intact slabs extend along local +Y and the damage placements expect −Y.
pub(super) fn orient(part: &mut super::InteriorPart, selected: &str) {
    if let Some(requested) = part.model_path()
        && requested != selected
        && selected
            .strip_prefix(ROOT)
            .is_some_and(|rest| rest.starts_with(CORRIDOR))
        && counterpart(requested).as_deref() == Some(selected)
    {
        part.local = part.local.then(&HALF_TURN);
        part.world = part.world.then(&HALF_TURN);
    }
}
