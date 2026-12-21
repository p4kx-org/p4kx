// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Model;

use super::uncover::part_indices;
use super::{BodyVariant, ClothingZones};

const LEFT: [&str; 2] = ["l_hand_zone", "l_arm05_zone"];
const RIGHT: [&str; 2] = ["r_hand_zone", "r_arm05_zone"];

/// Returns the uncovered hand and cuff when a paired mask belongs to a one-sided skin.
pub(super) fn free_wrist(
    body: &Model,
    variant: BodyVariant,
    worn: &Model,
    zones: &ClothingZones,
) -> Option<[&'static str; 2]> {
    if ![LEFT[0], RIGHT[0]]
        .into_iter()
        .all(|hand| zones.known_chunks().any(|chunk| chunk.zone() == hand))
    {
        return None;
    }
    let mut bounds = (f32::INFINITY, f32::NEG_INFINITY);
    for mesh in &worn.lods.first()?.meshes {
        mesh.influences.as_ref()?;
        for &[x, _, _] in &mesh.positions {
            if !x.is_finite() {
                return None;
            }
            bounds = (bounds.0.min(x), bounds.1.max(x));
        }
    }
    let names = variant.zone_names();
    let mut wrists = (f32::NEG_INFINITY, f32::INFINITY);
    for mesh in &body.lods.first()?.meshes {
        for part in &mesh.submeshes {
            let zone = *names.get(usize::from(part.node_id))?;
            if zone != LEFT[0] && zone != RIGHT[0] {
                continue;
            }
            for &index in part_indices(mesh, part).ok()? {
                let x = mesh.positions.get(usize::try_from(index).ok()?)?[0];
                if zone == LEFT[0] {
                    wrists.0 = wrists.0.max(x);
                } else {
                    wrists.1 = wrists.1.min(x);
                }
            }
        }
    }
    uncovered(wrists, bounds)
}

fn uncovered((left, right): (f32, f32), (min, max): (f32, f32)) -> Option<[&'static str; 2]> {
    // Bind-space X is negative on the left. Missing or ambiguous evidence keeps the authored mask.
    if !left.is_finite() || !right.is_finite() || left >= 0.0 || right <= 0.0 || min > max {
        return None;
    }
    match (min <= left, max >= right) {
        (true, false) => Some(RIGHT),
        (false, true) => Some(LEFT),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{LEFT, RIGHT, uncovered};

    #[test]
    fn only_a_one_sided_replacement_frees_the_opposite_hand_and_cuff() {
        let wrists = (-0.5, 0.5);
        assert_eq!(uncovered(wrists, (-0.2, 0.7)), Some(LEFT));
        assert_eq!(uncovered(wrists, (-0.7, 0.2)), Some(RIGHT));
        assert_eq!(uncovered(wrists, (-0.7, 0.7)), None);
        assert_eq!(uncovered(wrists, (-0.2, 0.2)), None);
        assert_eq!(uncovered((f32::NEG_INFINITY, 0.5), (-0.2, 0.7)), None);
    }
}
