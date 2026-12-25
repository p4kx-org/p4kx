// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::{
    FieldOrigin, InputScope, SourceEvidenceError, SourceInput, SourceUseRef, SourceUseRole,
    SourceUses,
};

use super::TestResult;

#[test]
fn field_selection_visits_one_basis_and_preserves_ordered_evidence() -> TestResult {
    let sources = SourceUses::with_compact_coordinates();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let first = super::evidence(&scope, "first", SourceUseRole::Selector)?;
    let last = super::evidence(&scope, "last", SourceUseRole::Selector)?;
    let shared = sources.shared_origin(&[last, first], true);
    let basis = sources.origin_with_shared(&shared, &[], true)?;
    let left = super::evidence(&scope, "left", SourceUseRole::Payload)?;
    let right = super::evidence(&scope, "right", SourceUseRole::Payload)?;
    let left = sources.origin_with_shared(&shared, &[left], true)?;
    let right = sources.origin_with_shared(&shared, &[right], false)?;
    let single = sources.origin(
        &[super::evidence(&scope, "single", SourceUseRole::Payload)?],
        true,
    );
    let failed = super::evidence(&scope, "failed", SourceUseRole::Attempted)?;
    let attempts = [failed.reference(), failed.reference()];
    let origins = [&left, &single, &basis, &right, &right];
    let inventory = sources.finish_with(|| Ok::<_, SourceEvidenceError>(()))?;
    let all = origins
        .into_iter()
        .flat_map(FieldOrigin::iter_source_use_refs);
    let expected = inventory.select_uses(all.chain(attempts))?;
    let selected = inventory.select_field_uses(origins, attempts)?;
    assert_eq!(
        FieldOrigin::selection_refs(origins).count(),
        6,
        "visit both basis IDs once, the single ID and all three field additions"
    );
    assert_eq!(
        serde_json::to_vec(&selected)?,
        serde_json::to_vec(&expected)?,
        "all selected uses, attempts and sources retain their identifier order"
    );
    for field in [&left, &right] {
        assert!(
            field.fields.source_uses_refs.is_shared_unexpanded(),
            "selection leaves the shared field's slice cache empty"
        );
    }
    Ok(())
}

#[test]
fn equal_identifiers_cannot_authorise_another_basis_or_addition() -> TestResult {
    let sources = SourceUses::new();
    let foreign = SourceUses::new();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let other = foreign.observe(SourceInput::Unknown, InputScope::Payload)?;
    let selector = super::evidence(&scope, "basis", SourceUseRole::Selector)?;
    let payload = super::evidence(&scope, "extra", SourceUseRole::Payload)?;
    let other_selector = super::evidence(&other, "basis", SourceUseRole::Selector)?;
    let other_payload = super::evidence(&other, "extra", SourceUseRole::Payload)?;
    let shared = sources.shared_origin(&[selector], true);
    let other_shared = foreign.shared_origin(&[other_selector], true);
    let basis = sources.origin_with_shared(&shared, &[], true)?;
    let other_basis = foreign.origin_with_shared(&other_shared, &[], true)?;
    let extended = sources.origin_with_shared(&shared, &[payload], true)?;
    // The public constructor filters out foreign additions before selection.
    let other_extension = FieldOrigin::with_shared(&shared, [&other_payload], true);
    let inventory = sources.freeze()?;
    for (valid, invalid) in [(&basis, &other_basis), (&extended, &other_extension)] {
        assert_eq!(valid, invalid, "the identifiers have identical wire text");
        assert!(
            matches!(
                inventory.select_field_uses([valid, invalid], []),
                Err(SourceEvidenceError::ForeignEvidence)
            ),
            "selection checks changed allocations and every addition"
        );
    }
    Ok(())
}

#[test]
fn field_selection_checks_decoded_fields_and_every_read_attempt() -> TestResult {
    let sources = SourceUses::new();
    let foreign = SourceUses::new();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let other = foreign.observe(SourceInput::Unknown, InputScope::Payload)?;
    let used = super::evidence(&scope, "payload", SourceUseRole::Payload)?;
    let decoded = SourceUseRef::decoded(used.reference().as_str().into());
    let field = sources.origin(&[used], true);
    let wire = FieldOrigin::from_wire(None, vec![decoded], true)?;
    let failed = super::evidence(&scope, "failed", SourceUseRole::Attempted)?;
    let foreign_attempt = super::evidence(&other, "failed", SourceUseRole::Attempted)?;
    let decoded_attempt = SourceUseRef::decoded(failed.reference().as_str().into());
    let inventory = sources.freeze()?;
    assert!(
        matches!(
            inventory.select_field_uses([&field, &wire], []),
            Err(SourceEvidenceError::ForeignEvidence)
        ),
        "a matching field cannot authorise decoded identifiers"
    );
    for invalid in [foreign_attempt.reference(), &decoded_attempt] {
        assert_eq!(
            invalid,
            failed.reference(),
            "the attempted use has matching text"
        );
        assert!(
            matches!(
                inventory.select_field_uses([&field], [failed.reference(), invalid]),
                Err(SourceEvidenceError::ForeignEvidence)
            ),
            "every read attempt needs its original authority"
        );
    }
    Ok(())
}
