// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Transform;

use crate::{Placement, PortTransform};

pub(super) fn compose(
    kind: &Placement,
    anchor: &Transform,
    definition: &PortTransform,
    declared: &Transform,
) -> Transform {
    let repeated = match (kind, definition.helper()) {
        (Placement::PortNode, "") => repeats_full_pose(anchor, declared),
        (Placement::PortNode, _) => {
            repeats_scaled_pose(anchor, declared)
                || (definition.attachment() == "Entity" && repeats_socket(anchor, declared))
        }
        _ => false,
    };
    if repeated {
        *declared
    } else {
        anchor.then(declared)
    }
}

/// A port-named node can mirror the declared pose with its translation at 1:100 scale.
fn repeats_scaled_pose(node: &Transform, declared: &Transform) -> bool {
    const TRANSLATION_SCALE: f32 = 0.01;
    const TOLERANCE: f32 = 1e-5;

    let mut scaled = *declared;
    for row in &mut scaled.rows {
        row[3] *= TRANSLATION_SCALE;
    }
    scaled
        .translation()
        .iter()
        .any(|value| value.abs() > TOLERANCE)
        && node
            .rows
            .iter()
            .flatten()
            .zip(scaled.rows.into_iter().flatten())
            .all(|(stored, expected)| (stored - expected).abs() <= TOLERANCE)
}

/// Unnamed helpers can store the node's full pose rounded independently in the port.
fn repeats_full_pose(node: &Transform, declared: &Transform) -> bool {
    const RELATIVE_TOLERANCE: f32 = 0.001;
    const MAX_ERROR_METRES: f32 = 0.02;
    const BASIS_TOLERANCE: f32 = 0.002;

    let extent = declared
        .translation()
        .into_iter()
        .map(f32::abs)
        .fold(0.0, f32::max);
    let tolerance = (extent * RELATIVE_TOLERANCE).min(MAX_ERROR_METRES);
    extent > 0.0
        && node
            .rows
            .iter()
            .zip(declared.rows)
            .all(|(stored, expected)| {
                (stored[3] - expected[3]).abs() <= tolerance
                    && stored[..3]
                        .iter()
                        .zip(expected)
                        .all(|(a, b)| (a - b).abs() <= BASIS_TOLERANCE)
            })
}

/// A translation-only socket can mark the same mount with clearance along one axis.
fn repeats_socket(node: &Transform, declared: &Transform) -> bool {
    const ALIGNMENT_METRES: f32 = 0.001;
    const MAX_CLEARANCE_METRES: f32 = 0.2;
    const RELATIVE_CLEARANCE: f32 = 0.01;

    let mut basis = *node;
    for row in &mut basis.rows {
        row[3] = 0.0;
    }
    if !basis.is_identity() {
        return false;
    }
    let position = declared.translation();
    let extent = position.into_iter().map(f32::abs).fold(0.0, f32::max);
    let clearance = (extent * RELATIVE_CLEARANCE).min(MAX_CLEARANCE_METRES);
    let mut aligned = 0;
    for (stored, expected) in node.translation().into_iter().zip(position) {
        let delta = (stored - expected).abs();
        if delta > clearance {
            return false;
        }
        if delta <= ALIGNMENT_METRES && expected.abs() > ALIGNMENT_METRES {
            aligned += 1;
        }
    }
    aligned >= 2
}

#[cfg(test)]
mod tests {
    use crate::placement;

    #[test]
    fn a_translation_only_socket_can_repeat_an_entity_position_with_axial_clearance() {
        let socket = placement::offset_transform([20.0, 9.1, -1.5], [0.0; 3]);
        let turn = [0.0, 0.0, 90.0];
        let declared = placement::offset_transform([20.0002, 9.0, -1.5001], turn);
        assert!(super::repeats_socket(&socket, &declared));
        let rotated = placement::offset_transform(socket.translation(), turn);
        assert!(!super::repeats_socket(&rotated, &declared));
        for position in [[20.0, 8.0, -1.5], [20.0, 9.0, -1.6], [0.0; 3]] {
            let other = placement::offset_transform(position, turn);
            assert!(!super::repeats_socket(&socket, &other));
        }
    }
}
