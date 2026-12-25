// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::{
    EvidenceMode, InputScope, ProvenanceMode, SourceCoordinateOmission, SourceEvidenceError,
    SourceInput, SourceUseRole, SourceUses,
};

use super::TestResult;

#[test]
fn shared_aggregate_matches_a_flat_union_in_both_profiles() -> TestResult {
    for mode in [ProvenanceMode::Full, ProvenanceMode::MarkersOnly] {
        let folder = tempfile::tempdir()?;
        let sources = SourceUses::with_provenance_mode(mode);
        let clear = super::archive_scope(folder.path(), &sources, false)?;
        let encrypted = super::archive_scope(folder.path(), &sources, true)?;
        let first = super::evidence(&clear, "first", SourceUseRole::Selector)?;
        let second = super::evidence(&clear, "second", SourceUseRole::Selector)?;
        let payload = super::evidence(&encrypted, "payload", SourceUseRole::Payload)?;
        let attempt = super::evidence(&encrypted, "attempt", SourceUseRole::Attempted)?;
        let opaque = sources.opaque_use(&first, SourceCoordinateOmission::Unavailable)?;
        let basis = sources.origin(&[second, first], true);
        let local = sources.origin(&[payload, attempt], true);
        let hidden = sources.origin(&[opaque], true);
        assert!(
            !hidden.source_set_complete(),
            "opaque sources weaken completeness"
        );
        for (base, extra) in [(&basis, &local), (&local, &hidden), (&hidden, &basis)] {
            for complete in [true, false] {
                let shared = sources.shared_origin_with_origins([base, base], complete)?;
                let flat = sources.origin_with_origins([extra, base], complete)?;
                for local in [[extra].as_slice(), &[extra, base]] {
                    let merged =
                        sources.origin_with_shared_origins(&shared, local.iter().copied(), true)?;
                    assert_eq!(merged, flat, "all marker and authority facts agree");
                    assert_eq!(
                        serde_json::to_vec(&merged)?,
                        serde_json::to_vec(&flat)?,
                        "an overlapping contribution is serialized once in wire order"
                    );
                    if mode == ProvenanceMode::Full {
                        assert!(
                            merged.fields.source_uses_refs.is_shared_unexpanded(),
                            "wire output borrows the shared selectors"
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn aggregate_members_preserve_authority_across_compaction() -> TestResult {
    let sources = SourceUses::with_compact_coordinates();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let base = sources.origin(
        &[super::evidence(&scope, "base", SourceUseRole::Selector)?],
        true,
    );
    let extra = sources.origin(
        &[super::evidence(&scope, "extra", SourceUseRole::Payload)?],
        true,
    );
    let expected = sources.origin_with_origins([&base, &extra], true)?;
    sources.compact_record_use_batch(|| Ok::<_, SourceEvidenceError>(()))?;
    assert_eq!(
        sources.packed_use_count()?,
        2,
        "both coordinates are packed"
    );
    let shared = sources.shared_origin_with_origins([&base], true)?;
    let actual = sources.origin_with_shared_origins(&shared, [&extra], true)?;
    let inventory = sources.finish_with(|| Ok::<_, SourceEvidenceError>(()))?;
    let selected = inventory.select_uses(actual.iter_source_use_refs())?;
    assert_eq!(actual, expected, "compaction preserves the aggregate");
    assert_eq!(
        selected.iter_uses().len(),
        2,
        "both originals remain selectable"
    );
    assert_eq!(
        sources.origin_with_shared_origins(&shared, [&extra], true),
        Err(SourceEvidenceError::SealedInventory),
        "a sealed capture cannot accept new unions"
    );
    Ok(())
}

#[test]
fn shared_contributors_cannot_cross_a_drained_batch() -> TestResult {
    let sources = SourceUses::with_batched_use_refs();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let handle = super::evidence(&scope, "base", SourceUseRole::Selector)?;
    let field = sources.origin(std::slice::from_ref(&handle), true);
    let aggregate = sources.shared_origin_with_origins([&field], true)?;
    let bound = sources.origin_with_shared_origins(&aggregate, [], true)?;
    assert_eq!(bound, field, "the current batch accepts its basis");
    sources.drain_use_batch(|_| Ok(()))?;
    let stale = sources.shared_origin(&[handle], true);
    let next = super::evidence(&scope, "base", SourceUseRole::Selector)?;
    let local = sources.origin(&[next], true);
    for basis in [&aggregate, &stale] {
        assert_eq!(
            sources.origin_with_shared_origins(basis, [&local], true),
            Err(SourceEvidenceError::ForeignEvidence),
            "re-observing a coordinate cannot restore a drained basis"
        );
    }
    Ok(())
}

#[test]
fn aggregate_sharing_preserves_opt_in_and_rejects_foreign_fields() -> TestResult {
    for evidence in [EvidenceMode::ValuesOnly, EvidenceMode::Checked] {
        let sources = SourceUses::for_field_projection(evidence);
        let other = SourceUses::for_field_projection(evidence);
        let field = sources.origin(&[], true);
        let foreign = other.origin(&[], true);
        let shared = sources.shared_origin_with_origins([&field], true)?;
        let local = sources.origin_with_shared_origins(&shared, [&field], false)?;
        assert_eq!(local.evidence_mode(), evidence, "keep the requested mode");
        assert!(!local.source_set_complete(), "local incompleteness wins");
        assert!(
            matches!(
                sources.shared_origin_with_origins([&foreign], true),
                Err(SourceEvidenceError::ForeignEvidence)
            ),
            "foreign origins cannot form a local basis"
        );
        for result in [
            other.origin_with_shared_origins(&shared, [&foreign], true),
            sources.origin_with_shared_origins(&shared, [&field, &foreign], true),
        ] {
            assert_eq!(
                result,
                Err(SourceEvidenceError::ForeignEvidence),
                "check every input"
            );
        }
    }
    Ok(())
}
