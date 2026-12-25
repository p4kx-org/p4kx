// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::EvidenceMode;

use super::{Marker, StorageComparison, StorageFootprint, StorageOrientation, StorageSpace};

fn item(litres: u32) -> StorageFootprint {
    StorageFootprint::from_measurements(Some(f64::from(litres) * 1_000.0), Some([1.0; 3]))
}

fn space(litres: u32) -> StorageSpace {
    StorageSpace::from_measurements(item(litres).volume_micro_scu.value(), Some([2.0; 3]), true)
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
            container
                .check(&items, StorageOrientation::Fixed)
                .volume
                .value(),
            extra,
            "a separate layer consumes its own space"
        );
    }
}

#[test]
fn invalid_caller_measurements_cannot_establish_a_fit() {
    let invalid = StorageFootprint::from_measurements(Some(f64::NAN), Some([1.0, -1.0, 1.0]));
    let check = space(2).check(&[invalid], StorageOrientation::QuarterTurns);
    assert_eq!(
        check.volume.value(),
        StorageComparison::Unknown,
        "invalid volume"
    );
    assert_eq!(
        check.dimensions.value(),
        StorageComparison::Unknown,
        "invalid axis"
    );
    let container = StorageSpace::from_measurements(Some(-1.0), Some([f32::INFINITY; 3]), true);
    let check = container.check(&[item(2)], StorageOrientation::Fixed);
    assert_eq!(
        check.volume.value(),
        StorageComparison::Unknown,
        "invalid capacity"
    );
    assert_eq!(
        check.dimensions.value(),
        StorageComparison::Unknown,
        "invalid interior"
    );
}

#[test]
fn orientation_exclusions_and_unknowns_remain_independent() {
    let mut container = space(2);
    container.interior = Marker::UNKNOWN.bind(Some([3.0, 2.0, 1.0]));
    let mut long = item(2);
    long.dimensions = Marker::UNKNOWN.bind(Some([1.0, 2.0, 3.0]));
    assert_eq!(
        container
            .check(&[long], StorageOrientation::Fixed)
            .dimensions
            .value(),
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
    container.no_declared_exclusions = Marker::UNKNOWN.bind(false);
    assert_eq!(
        container
            .check(&[long], StorageOrientation::QuarterTurns)
            .arithmetic(),
        StorageComparison::Unknown,
        "unchecked exclusions prevent a positive result"
    );
    let unknown = StorageFootprint::from_measurements(None, None);
    assert_eq!(
        container
            .check(&[unknown], StorageOrientation::Fixed)
            .volume
            .value(),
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

fn marked_pair() -> (StorageSpace, StorageFootprint) {
    let encrypted = Marker::new(Some(true));
    let plain = Marker::new(Some(false));
    let mut container = space(2);
    container.capacity_micro_scu = plain.bind(Some(2_000.0));
    container.interior = plain.bind(Some([2.0; 3]));
    container.no_declared_exclusions = encrypted.bind(true);
    let piece = StorageFootprint {
        volume_micro_scu: plain.bind(Some(1_000.0)),
        dimensions: plain.bind(Some([1.0; 3])),
    };
    (container, piece)
}

#[test]
fn storage_comparisons_keep_independent_origins() -> Result<(), serde_json::Error> {
    use serde_json::json;

    let (container, piece) = marked_pair();
    let fits = container.check(&[piece], StorageOrientation::Fixed);
    assert_eq!(
        fits.arithmetic_field().contains_encrypted_source(),
        Some(true),
        "a positive result depends on the exclusion policy"
    );
    assert_eq!(
        serde_json::to_value(fits)?,
        json!({
            "volume": "within", "dimensions": "within", "uncheckedRestrictions": false,
            "fieldOrigins": {
                "/volume": {"containsEncryptedSource": false},
                "/dimensions": {"containsEncryptedSource": false},
                "/uncheckedRestrictions": {"containsEncryptedSource": true}
            }
        }),
        "the JSON companion separates the three decisions"
    );
    let exceeds = container.check(&[piece; 3], StorageOrientation::Fixed);
    assert_eq!(
        exceeds.arithmetic_field().contains_encrypted_source(),
        Some(false),
        "a known excess needs no exclusion policy"
    );
    Ok(())
}

#[test]
fn mixed_storage_assessment_follows_contributing_inputs() -> Result<(), serde_json::Error> {
    use serde_json::json;

    let (mut container, piece) = marked_pair();
    container.capacity_micro_scu = Marker::new(Some(true)).bind(Some(2_000.0));
    let mixed = StorageFootprint {
        volume_micro_scu: Marker::Unassessed.bind(piece.volume_micro_scu.value()),
        ..piece
    };
    let check = container.check(&[piece, mixed], StorageOrientation::Fixed);
    assert_eq!(
        check.arithmetic(),
        StorageComparison::Within,
        "exact capacity"
    );
    assert_eq!(
        check.arithmetic_field().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "an encrypted capacity cannot certify an unassessed volume"
    );
    assert_eq!(
        check.volume.contains_encrypted_source(),
        None,
        "no encryption claim"
    );
    assert_eq!(
        serde_json::to_value(check)?,
        json!({
            "volume": "within", "dimensions": "within", "uncheckedRestrictions": false,
            "fieldOrigins": {
                "/volume": {"evidence": "unassessed"},
                "/dimensions": {"containsEncryptedSource": false},
                "/uncheckedRestrictions": {"containsEncryptedSource": true}
            }
        }),
        "independent measurements retain their checked markers"
    );
    container.capacity_micro_scu = Marker::Unassessed.bind(Some(2_000.0));
    let reverse = container.check(&[piece], StorageOrientation::Fixed);
    assert_eq!(
        reverse.volume.evidence_mode(),
        EvidenceMode::ValuesOnly,
        "a checked volume cannot certify an unassessed capacity"
    );
    Ok(())
}

#[test]
fn early_storage_excess_ignores_only_unconsulted_inputs() {
    let (mut container, mut piece) = marked_pair();
    container.no_declared_exclusions = Marker::Unassessed.bind(true);
    piece.dimensions = Marker::Unassessed.bind(Some([3.0; 3]));
    let excess = container.check(&[piece; 3], StorageOrientation::Fixed);
    assert_eq!(
        excess.arithmetic(),
        StorageComparison::Exceeded,
        "volume excess"
    );
    assert_eq!(
        excess.dimensions.evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unchecked axes"
    );
    assert_eq!(
        excess.arithmetic_field().contains_encrypted_source(),
        Some(false),
        "volume alone proves excess without axes or exclusions"
    );
    let axis = container.check(&[piece], StorageOrientation::Fixed);
    assert_eq!(
        axis.arithmetic(),
        StorageComparison::Exceeded,
        "dimension excess"
    );
    assert_eq!(
        axis.arithmetic_field().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "the unassessed dimensions determine the result"
    );
    piece.volume_micro_scu = Marker::Unassessed.bind(Some(3_000.0));
    let volume = container.check(&[piece], StorageOrientation::Fixed);
    assert_eq!(
        volume.volume.value(),
        StorageComparison::Exceeded,
        "unassessed volume excess"
    );
    assert_eq!(
        volume.arithmetic_field().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "early exit retains unassessed volume"
    );
}

#[test]
fn partial_storage_inputs_keep_unknown_and_encrypted_evidence_separate() {
    let (container, piece) = marked_pair();
    let encrypted = Marker::new(Some(true));
    let external = StorageFootprint::from_measurements(None, Some([1.0; 3]));
    let unknown = container.check(&[piece, external], StorageOrientation::Fixed);
    assert_eq!(
        unknown.arithmetic_field().contains_encrypted_source(),
        None,
        "caller evidence remains unknown"
    );
    let mixed = StorageFootprint {
        dimensions: encrypted.bind(Some([1.0; 3])),
        ..piece
    };
    let check = container.check(&[external, mixed], StorageOrientation::Fixed);
    assert_eq!(
        check.dimensions.contains_encrypted_source(),
        Some(true),
        "encrypted input survives an unknown contributor"
    );
    assert_eq!(
        check.volume.contains_encrypted_source(),
        None,
        "unrelated encrypted axes cannot taint volume"
    );
    let empty = container.check(&[], StorageOrientation::Fixed);
    assert_eq!(
        empty.dimensions.contains_encrypted_source(),
        Some(false),
        "no axes contribute for an empty set"
    );
}

#[test]
fn storage_json_addresses_only_emitted_axes() -> Result<(), serde_json::Error> {
    use serde_json::json;

    let piece = serde_json::to_value(item(1))?;
    assert_eq!(
        piece,
        json!({
            "volumeMicroScu": 1000.0, "dimensions": [1.0, 1.0, 1.0],
            "fieldOrigins": {
                "/volumeMicroScu": {"containsEncryptedSource": null},
                "/dimensions": {"containsEncryptedSource": null},
                "/dimensions/0": {"containsEncryptedSource": null},
                "/dimensions/1": {"containsEncryptedSource": null},
                "/dimensions/2": {"containsEncryptedSource": null}
            }
        }),
        "caller measurements preserve the wire values and unknown origins"
    );
    let absent = serde_json::to_value(StorageSpace::from_measurements(None, None, false))?;
    assert_eq!(
        absent,
        json!({
            "capacityMicroScu": null, "interior": null, "noDeclaredExclusions": false,
            "fieldOrigins": {
                "/capacityMicroScu": {"containsEncryptedSource": null},
                "/interior": {"containsEncryptedSource": null},
                "/noDeclaredExclusions": {"containsEncryptedSource": null}
            }
        }),
        "absent dimensions have no synthetic children"
    );
    Ok(())
}
