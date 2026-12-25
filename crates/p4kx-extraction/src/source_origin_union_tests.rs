// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::{
    InputScope, SourceEvidenceError, SourceInput, SourceLocation, SourceUseRole, SourceValue,
};

use super::SourceUses;

#[test]
fn original_use_union_rejects_a_foreign_physical_input() -> Result<(), SourceEvidenceError> {
    let owner = SourceUses::with_compact_coordinates();
    let other = SourceUses::with_compact_coordinates();
    let source = other
        .observe(SourceInput::Unknown, InputScope::Payload)?
        .at(
            SourceLocation::DataForge {
                record_index: 0,
                field: "value".into(),
            },
            SourceUseRole::Selector,
        )?;
    assert!(
        matches!(
            owner.shared_origin_from_uses([&source], true),
            Err(SourceEvidenceError::ForeignEvidence)
        ),
        "a compact coordinate cannot create original source identity in a different capture"
    );
    let empty_basis = owner.shared_origin_from_uses([], true)?;
    assert_eq!(
        owner.origin_with_shared_uses(&empty_basis, [&source], true),
        Err(SourceEvidenceError::ForeignEvidence),
        "a foreign local operand cannot be added to the summary"
    );
    assert_eq!(
        other.origin_with_shared_uses(&empty_basis, [], true),
        Err(SourceEvidenceError::ForeignEvidence),
        "a shared set cannot cross a physical source inventory"
    );
    Ok(())
}

#[test]
fn attempted_refs_require_original_inventory_and_attempt_role() -> Result<(), SourceEvidenceError> {
    let local = SourceUses::with_compact_use_refs();
    let other = SourceUses::with_compact_use_refs();
    let observe = |sources: &SourceUses, role| {
        sources
            .observe(SourceInput::Unknown, InputScope::Payload)?
            .at(
                SourceLocation::DataForge {
                    record_index: 0,
                    field: String::new(),
                },
                role,
            )
    };
    let local_attempt = observe(&local, SourceUseRole::Attempted)?;
    let foreign_attempt = observe(&other, SourceUseRole::Attempted)?;
    let local_payload = observe(&local, SourceUseRole::Payload)?;
    assert_eq!(
        local_attempt.reference(),
        foreign_attempt.reference(),
        "identical compact references can be minted by separate captures"
    );
    local.verify_attempted_uses(std::slice::from_ref(local_attempt.reference()))?;
    assert_eq!(
        local.verify_attempted_uses(std::slice::from_ref(foreign_attempt.reference())),
        Err(SourceEvidenceError::ForeignEvidence),
        "the same wire string does not prove actual capture identity"
    );
    assert_eq!(
        local.verify_attempted_uses(std::slice::from_ref(local_payload.reference())),
        Err(SourceEvidenceError::UnexpectedUseRole),
        "a successful payload cannot be relabeled as an attempted read"
    );
    Ok(())
}

#[test]
fn combined_origins_require_original_inventory_identity() -> Result<(), SourceEvidenceError> {
    let local = SourceUses::with_compact_use_refs();
    let other = SourceUses::with_compact_use_refs();
    let observe = |sources: &SourceUses, field: &str| {
        sources
            .observe(SourceInput::Unknown, InputScope::Payload)?
            .at(
                SourceLocation::Metadata {
                    field: field.into(),
                },
                SourceUseRole::Payload,
            )
    };
    let first = observe(&local, "a")?;
    let second = observe(&local, "b")?;
    let foreign = observe(&other, "a")?;
    assert_eq!(
        first.reference(),
        foreign.reference(),
        "the documents reuse a short reference"
    );
    let left = local.origin(std::slice::from_ref(&first), true);
    let right = local.origin(std::slice::from_ref(&second), false);
    let combined = local.value_with_origins(SourceValue::Present(5), &[&left, &right, &left])?;
    assert_eq!(
        combined.origin(),
        &local.origin(&[first, second], false),
        "combined origin has exactly the observed uses and completeness"
    );
    let foreign = other.origin(&[foreign], true);
    assert!(
        matches!(
            local.value_with_origins(SourceValue::Present(5), &[&foreign]),
            Err(SourceEvidenceError::ForeignEvidence)
        ),
        "equal wire references cannot restore authority for a foreign value"
    );
    Ok(())
}
