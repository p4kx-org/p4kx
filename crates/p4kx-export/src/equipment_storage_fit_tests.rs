// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{StorageComparison, StorageFootprint, StorageOrientation, StorageSpace};

fn item(litres: u32) -> StorageFootprint {
    StorageFootprint {
        volume_micro_scu: Some(f64::from(litres) * 1_000.0),
        dimensions: Some([1.0; 3]),
    }
}

fn space(litres: u32) -> StorageSpace {
    StorageSpace {
        capacity_micro_scu: item(litres).volume_micro_scu,
        interior: Some([2.0; 3]),
        no_declared_exclusions: true,
    }
}

#[test]
fn complete_sets_count_only_the_supplied_parts() {
    for (parts, capacity, extra) in [
        (&[4, 9, 9, 4][..], 54, StorageComparison::Within),
        (&[10, 18, 18, 6][..], 54, StorageComparison::Exceeded),
        (&[18, 36, 36, 12][..], 105, StorageComparison::Exceeded),
        (&[90, 12][..], 105, StorageComparison::Exceeded),
        (&[136, 12][..], 150, StorageComparison::Exceeded),
    ] {
        let mut items: Vec<_> = parts.iter().copied().map(item).collect();
        let container = space(capacity);
        assert_eq!(
            container
                .check(&items, StorageOrientation::Fixed)
                .arithmetic(),
            StorageComparison::Within,
            "each supplied set is within the arithmetic limits"
        );
        items.push(item(7));
        assert_eq!(
            container.check(&items, StorageOrientation::Fixed).volume,
            extra,
            "a separate layer consumes its own space"
        );
    }
}

#[test]
fn invalid_caller_measurements_cannot_establish_a_fit() {
    let invalid = StorageFootprint {
        volume_micro_scu: Some(f64::NAN),
        dimensions: Some([1.0, -1.0, 1.0]),
    };
    let check = space(2).check(&[invalid], StorageOrientation::QuarterTurns);
    assert_eq!(check.volume, StorageComparison::Unknown, "invalid volume");
    assert_eq!(check.dimensions, StorageComparison::Unknown, "invalid axis");
    let mut container = space(2);
    container.capacity_micro_scu = Some(-1.0);
    container.interior = Some([f32::INFINITY; 3]);
    let check = container.check(&[item(2)], StorageOrientation::Fixed);
    assert_eq!(check.volume, StorageComparison::Unknown, "invalid capacity");
    assert_eq!(
        check.dimensions,
        StorageComparison::Unknown,
        "invalid interior"
    );
}

#[test]
fn orientation_exclusions_and_unknowns_remain_independent() {
    let mut container = space(2);
    container.interior = Some([3.0, 2.0, 1.0]);
    let mut long = item(2);
    long.dimensions = Some([1.0, 2.0, 3.0]);
    assert_eq!(
        container
            .check(&[long], StorageOrientation::Fixed)
            .dimensions,
        StorageComparison::Exceeded,
        "fixed axes exceed one side"
    );
    assert_eq!(
        container
            .check(&[long], StorageOrientation::QuarterTurns)
            .arithmetic(),
        StorageComparison::Within,
        "rotated lengths and exact volume fit"
    );
    container.no_declared_exclusions = false;
    assert_eq!(
        container
            .check(&[long], StorageOrientation::QuarterTurns)
            .arithmetic(),
        StorageComparison::Unknown,
        "unchecked exclusions prevent a positive result"
    );
    let unknown = StorageFootprint {
        dimensions: None,
        volume_micro_scu: None,
    };
    assert_eq!(
        container
            .check(&[unknown], StorageOrientation::Fixed)
            .volume,
        StorageComparison::Unknown,
        "missing volume stays unknown"
    );
    assert_eq!(
        container
            .check(&[unknown, item(3)], StorageOrientation::Fixed)
            .arithmetic(),
        StorageComparison::Exceeded,
        "a known excess survives incomplete inputs"
    );
}
