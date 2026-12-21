// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Transform;

use super::InteriorPart;
use crate::WorldBox;

// Quantisation leaves up to six millimetres between the mirrored mesh edges.
const SEAM_TOLERANCE_M: f32 = 0.01;

/// Aligns the mirrored upper decks only when the port deck protrudes through the glazing.
pub(super) fn align(parts: &mut [InteriorPart]) {
    let Some(left) = unique(parts, "aegs_javelin_bridge_floor_b") else {
        return;
    };
    let Some(right) = unique(parts, "aegs_javelin_bridge_floor_a") else {
        return;
    };
    let Some(frame) = unique(parts, "aegs_javelin_bridge_frame") else {
        return;
    };
    if let Ok([left, right, frame]) = parts.get_disjoint_mut([left, right, frame])
        && fits(left, right, frame)
    {
        left.local = right.local;
        left.world = right.world;
    }
}

fn unique(parts: &[InteriorPart], name: &str) -> Option<usize> {
    let mut matches = parts
        .iter()
        .enumerate()
        .filter(|(_, part)| part.name().eq_ignore_ascii_case(name));
    let (index, _) = matches.next()?;
    matches.next().is_none().then_some(index)
}

fn bounds(part: &InteriorPart, transform: &Transform) -> Option<WorldBox> {
    let mut bounds = None;
    WorldBox::grow_with_model(&mut bounds, part.model()?, transform);
    bounds
}

fn fits(left: &InteriorPart, right: &InteriorPart, frame: &InteriorPart) -> bool {
    if left.parent.is_none()
        || left.parent != right.parent
        || left.parent != frame.parent
        || left.local == right.local
        || left
            .local
            .rows
            .iter()
            .zip(right.local.rows)
            .any(|(a, b)| a[..3] != b[..3])
    {
        return false;
    }
    let (Some(glazing), Some(deck), Some(current)) = (
        bounds(frame, frame.local()),
        bounds(right, right.local()),
        bounds(left, left.local()),
    ) else {
        return false;
    };
    if deck.max()[1] >= glazing.max()[1] || current.max()[1] <= glazing.max()[1] {
        return false;
    }
    // Both meshes encode their own side of the centre seam in the same model space.
    let Some(candidate) = bounds(left, right.local()) else {
        return false;
    };
    meets_at_seam(candidate, deck)
}

fn meets_at_seam(candidate: WorldBox, deck: WorldBox) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() <= SEAM_TOLERANCE_M;
    near(candidate.max()[0], deck.min()[0])
        && near(
            candidate.max()[0] - candidate.min()[0],
            deck.max()[0] - deck.min()[0],
        )
        && near(candidate.min()[1], deck.min()[1])
        && near(candidate.max()[1], deck.max()[1])
        && near(candidate.min()[2], deck.min()[2])
        && near(candidate.max()[2], deck.max()[2])
}

#[cfg(test)]
mod tests {
    use super::{WorldBox, meets_at_seam};

    #[test]
    fn only_a_matching_mirrored_deck_can_close_the_seam() -> Result<(), &'static str> {
        let deck = WorldBox::around([[0.0, 0.0, 0.0], [3.0, 4.0, 1.0]]).ok_or("deck")?;
        let half = |outer, inner, height| {
            WorldBox::around([[outer, 0.0, 0.0], [inner, 4.0, height]]).ok_or("half")
        };
        assert!(meets_at_seam(half(-3.0, -0.006, 1.0)?, deck));
        assert!(!meets_at_seam(half(-3.1, -0.1, 1.0)?, deck));
        assert!(!meets_at_seam(half(-2.5, 0.0, 1.0)?, deck));
        assert!(!meets_at_seam(half(-3.0, 0.0, 1.5)?, deck));
        Ok(())
    }
}
