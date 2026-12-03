// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::{
    FieldOrigin, InputScope, ProvenanceMode, SourceCoordinateOmission, SourceEvidenceError,
    SourceInput, SourceUseRole, SourceUses,
};

use super::{OriginRefs, TestResult, archive_scope, evidence};

#[test]
fn repeated_mount_contributors_retain_only_distinct_references() -> TestResult {
    const SELECTORS: usize = 512;
    const MOUNTS: usize = 256;

    let folder = tempfile::tempdir()?;
    let sources = SourceUses::with_compact_use_refs();
    let clear = archive_scope(folder.path(), &sources, false)?;
    let encrypted = archive_scope(folder.path(), &sources, true)?;
    let mut contributors = (0..SELECTORS)
        .map(|index| evidence(&clear, &format!("port[{index}]"), SourceUseRole::Selector))
        .collect::<TestResult<Vec<_>>>()?;
    let basis = sources.shared_origin(&contributors, true);
    let raw = evidence(&encrypted, "Flags", SourceUseRole::Payload)?;
    let normalized = evidence(&encrypted, "Flags", SourceUseRole::Conversion)?;
    let attempted = evidence(&encrypted, "Flags", SourceUseRole::Attempted)?;
    let opaque = sources.opaque_use(&normalized, SourceCoordinateOmission::Unavailable)?;
    let raw_origin = sources.origin_with_shared(&basis, std::slice::from_ref(&raw), true)?;
    let normalized_uses = [normalized, attempted, opaque];
    let normalized_origin = sources.origin_with_shared(&basis, &normalized_uses, false)?;
    contributors.push(raw);
    contributors.extend(normalized_uses);

    let expected = sources.origin(&contributors, false);
    let registered = serde_json::to_vec(&sources.freeze()?)?;
    let repeated = [&raw_origin, &normalized_origin].repeat(MOUNTS);
    verify_storage(&sources, &repeated, &expected)?;
    assert_eq!(
        serde_json::to_vec(&sources.freeze()?)?,
        registered,
        "the union neither changes nor removes any registered source or use"
    );
    assert!(
        raw_origin.fields.source_uses_refs.is_shared_unexpanded()
            && normalized_origin
                .fields
                .source_uses_refs
                .is_shared_unexpanded(),
        "the union never expands stored shared declaration bases"
    );
    Ok(())
}

fn verify_storage(
    sources: &SourceUses,
    repeated: &[&FieldOrigin],
    expected: &FieldOrigin,
) -> TestResult {
    let expected_bytes = serde_json::to_vec(expected)?;
    let incoming = repeated
        .iter()
        .map(|origin| origin.iter_source_use_refs().len())
        .sum::<usize>();
    for origin in unions(sources, repeated)? {
        assert_eq!(
            serde_json::to_vec(&origin)?,
            expected_bytes,
            "both collectors preserve roles, completeness, encryption and wire order"
        );
        let OriginRefs::Flat(retained) = &origin.fields.source_uses_refs else {
            return Err("independent unions must own an exact-length reference slice".into());
        };
        let distinct = Box::as_ref(retained);
        assert_eq!(
            distinct,
            expected.source_uses_refs(),
            "the boxed slice retains exactly one slot per distinct reference"
        );
        assert!(distinct.len() < incoming, "the fixture repeats references");
    }
    Ok(())
}

fn unions(sources: &SourceUses, repeated: &[&FieldOrigin]) -> TestResult<[FieldOrigin; 2]> {
    let mut input = repeated.iter().copied();
    Ok([
        sources.origin_with_origins(repeated.iter().copied(), true)?,
        sources.origin_with_origins(std::iter::from_fn(|| input.next()), true)?,
    ])
}

#[test]
fn repeated_marker_unions_keep_encryption_and_incomplete_coverage() -> TestResult {
    let folder = tempfile::tempdir()?;
    let sources = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly);
    let encrypted = archive_scope(folder.path(), &sources, true)?;
    let raw = evidence(&encrypted, "Flags", SourceUseRole::Payload)?;
    let complete = sources.origin(&[raw], true);
    let incomplete = sources.origin(&[], false);
    for origin in unions(&sources, &[&complete, &incomplete].repeat(256))? {
        assert!(!origin.source_set_complete(), "missing coverage survives");
        assert!(
            origin.source_uses_refs().is_empty(),
            "markers retain no IDs"
        );
        assert_eq!(
            serde_json::to_value(origin)?,
            serde_json::json!({"containsEncryptedSource": true}),
            "an encrypted contributor remains visible in both marker unions"
        );
    }
    Ok(())
}

#[test]
fn large_union_rejects_foreign_authority_after_the_reference_is_seen() -> TestResult {
    let local = SourceUses::with_compact_use_refs();
    let foreign = SourceUses::with_compact_use_refs();
    let left = local.observe(SourceInput::Unknown, InputScope::Payload)?;
    let right = foreign.observe(SourceInput::Unknown, InputScope::Payload)?;
    let left = evidence(&left, "Flags", SourceUseRole::Payload)?;
    let right = evidence(&right, "Flags", SourceUseRole::Payload)?;
    assert_eq!(
        left.reference(),
        right.reference(),
        "the test uses equal wire IDs from different registries"
    );
    let left = local.origin(&[left], true);
    let right = foreign.origin(&[right], true);
    let origins = (0..64).map(|_| &left).chain([&right]);
    assert!(
        matches!(
            local.origin_with_origins(origins, true),
            Err(SourceEvidenceError::ForeignEvidence)
        ),
        "a prior local reference does not admit a later foreign origin"
    );
    Ok(())
}
