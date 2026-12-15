// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{Model, Transform};

use crate::flatten::Draft;
use crate::placement;
use crate::{Placement, PortTransform};

use super::PortOffset;

// The docking frames face each other along local Y and share their local Z axis.
const FACE_TO_FACE: Transform = Transform {
    rows: [
        [-1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ],
};

fn mating_port(path: &str) -> Option<&'static str> {
    let mut components = path.rsplit('/');
    if !components
        .next()?
        .eq_ignore_ascii_case("itemport_vehicle_attach")
    {
        return None;
    }
    let socket = components.next()?;
    ["hardpoint_docking_collar", "hardpoint_docking_port"]
        .into_iter()
        .find(|name| {
            socket
                .get(..name.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
                && matches!(socket.as_bytes().get(name.len()), None | Some(b'_'))
        })
}

pub(super) fn vehicle_offset(
    draft: &Draft<'_>,
    kind: &Placement,
    definition: &PortTransform,
    model: Option<&Model>,
) -> Option<PortOffset> {
    if !draft.node.is_docked_vehicle()
        || *kind != Placement::Origin
        || !definition.attachment().eq_ignore_ascii_case("Entity")
        || !definition.helper().is_empty()
        || !definition.offset_helper().is_empty()
        || definition
            .position()
            .iter()
            .any(|&component| component != 0.0)
        || definition
            .rotation()
            .iter()
            .any(|&component| component != 0.0)
    {
        return None;
    }
    let name = mating_port(&draft.path)?;
    let model = model?;
    let mut matches = model
        .nodes
        .iter()
        .filter(|node| node.name.eq_ignore_ascii_case(name));
    matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(match placement::item_offset_placement(Some(model), name) {
        Ok(Some(placement)) => PortOffset {
            transform: FACE_TO_FACE.then(&placement.inverse),
            node: Some(placement.node),
            issue: None,
        },
        Ok(None) => return None,
        Err(kind) => PortOffset {
            transform: Transform::IDENTITY,
            node: None,
            issue: Some(kind),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::{FACE_TO_FACE, mating_port};
    use crate::placement::offset_transform;

    #[test]
    fn only_a_vehicle_socket_selects_a_matching_docking_frame() {
        assert_eq!(
            mating_port("body/hardpoint_docking_collar_aux/itemport_vehicle_attach"),
            Some("hardpoint_docking_collar")
        );
        assert_eq!(
            mating_port("HARDPOINT_DOCKING_PORT/itemport_vehicle_attach"),
            Some("hardpoint_docking_port")
        );
        assert_eq!(
            mating_port("hardpoint_docking_portal/itemport_vehicle_attach"),
            None
        );
        assert_eq!(mating_port("hardpoint_docking_collar/cover"), None);
    }

    #[test]
    fn mating_frames_place_the_vehicle_origin_at_the_carrier_snap() {
        let carrier = offset_transform([0.0, -5.188_998, -1.391_556], [90.0, 180.0, 0.0]);
        let vehicle = offset_transform([0.0, -1.900_492, 0.898_597], [90.0, 0.0, 0.0]);
        let snap = offset_transform([0.0, -3.288_506, -2.290_153], [0.0; 3]);
        let pose = carrier
            .then(&FACE_TO_FACE)
            .then(&vehicle.inverse().expect("rigid"));
        for (actual, expected) in pose.rows.iter().flatten().zip(snap.rows.iter().flatten()) {
            assert!((actual - expected).abs() < 1e-5, "{pose:?}");
        }
    }
}
