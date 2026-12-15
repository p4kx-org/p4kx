// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The docked vehicle mates its port to the carrier in the assembled scene.

use std::error::Error;

use p4kx_assembly::{Part, PortPlacementField};
use p4kx_extraction::model::Transform;

use super::ship::Ship;

const TOLERANCE: f32 = 1.0e-4;

fn frame(part: &Part, name: &str) -> Option<Transform> {
    let model = part.model()?;
    let node = model.nodes.iter().position(|node| node.name == name)?;
    let local = model
        .node_ancestors(node)
        .fold(Transform::IDENTITY, |pose, (_, node)| {
            node.transform.then(&pose)
        });
    Some(part.world().then(&local))
}

fn check_pose(actual: &Transform, expected: &Transform, carrier: &str) {
    for (a, b) in actual
        .rows
        .iter()
        .flatten()
        .zip(expected.rows.iter().flatten())
    {
        assert!(
            (a - b).abs() < TOLERANCE,
            "{carrier}: {actual:?} vs {expected:?}"
        );
    }
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn constellation_vehicles_meet_at_their_docking_frames() -> Result<(), Box<dyn Error>> {
    let collar = "hardpoint_docking_collar_merlin";
    let vehicle = "hardpoint_docking_collar";
    let port = "hardpoint_docking_port";
    for (carrier, socket, mate) in [
        ("RSI_Constellation_Aquila_GS", collar, vehicle),
        ("RSI_Constellation_Phoenix_GS", collar, vehicle),
        ("RSI_Constellation_Mk5_Centaurus", port, port),
    ] {
        let ship = Ship::with_interior(carrier, 1)?;
        let hull = ship.assembly.root().ok_or("hull")?;
        let path = format!("{socket}/itemport_vehicle_attach");
        let docked = ship.assembly.part_at(&path).ok_or("docked ship")?;
        let source = docked.port_placement_source().ok_or("attachment source")?;
        assert!(
            source
                .fields()
                .any(|field| field == PortPlacementField::AttachmentType),
            "{carrier}"
        );
        assert!(
            !source
                .fields()
                .any(|field| field == PortPlacementField::ItemOffsetHelper),
            "{carrier}"
        );
        let mut target = frame(hull, socket).ok_or("carrier frame")?;
        for row in &mut target.rows {
            row[0] = -row[0];
            row[1] = -row[1];
        }
        check_pose(
            &frame(docked, mate).ok_or("vehicle frame")?,
            &target,
            carrier,
        );
        if socket == collar {
            let snap = frame(hull, "hardpoint_merlin_snap").ok_or("snap")?;
            check_pose(docked.world(), &snap, carrier);
        }
        assert!(
            ship.scene.parts().iter().any(|p| p.path() == path),
            "{carrier} snub"
        );
    }
    Ok(())
}
