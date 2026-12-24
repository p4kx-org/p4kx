// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::SourceUses;
use crate::{InputScope, SourceEvidenceError, SourceInput, SourceLocation, SourceUseRole};

#[test]
fn compact_use_refs_reuse_only_the_same_original_use() -> Result<(), SourceEvidenceError> {
    let sources = SourceUses::with_compact_use_refs();
    let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let at = |index| {
        scope.at(
            SourceLocation::Subresource {
                namespace: "synthetic".into(),
                indices: vec![index],
                field: "same".into(),
            },
            SourceUseRole::Payload,
        )
    };
    let first = at(0)?;
    let repeated = at(0)?;
    let second = at(1)?;
    assert_eq!(
        first.reference().as_str(),
        "u0",
        "short document-local reference"
    );
    assert_eq!(first.reference(), repeated.reference(), "same original use");
    assert_eq!(
        second.reference().as_str(),
        "u1",
        "a different original ordinal"
    );
    let inventory = sources.freeze()?;
    assert_eq!(
        inventory.uses().len(),
        2,
        "the two references resolve uniquely"
    );
    Ok(())
}

#[test]
fn interrupted_evidence_rejects_observation_registration_and_freeze() {
    let sources = SourceUses::new();
    let scope = sources
        .observe(SourceInput::Unknown, InputScope::Payload)
        .expect("initial scope");
    let unwound = std::thread::scope(|threads| {
        threads
            .spawn(|| {
                let _guard = sources.registry.lock().expect("initial registry lock");
                panic!("synthetic interrupted source-evidence mutation");
            })
            .join()
            .is_err()
    });
    assert!(
        unwound && sources.registry.is_poisoned(),
        "fixture poisons the real registry"
    );
    assert!(
        matches!(
            sources.observe(SourceInput::Unknown, InputScope::Payload),
            Err(SourceEvidenceError::PoisonedEvidence)
        ),
        "no input may enter poisoned evidence"
    );
    assert!(
        matches!(
            scope.at(
                SourceLocation::Metadata {
                    field: "path".into()
                },
                SourceUseRole::Payload
            ),
            Err(SourceEvidenceError::PoisonedEvidence)
        ),
        "no source use may enter poisoned evidence"
    );
    assert!(
        matches!(sources.freeze(), Err(SourceEvidenceError::PoisonedEvidence)),
        "poisoned evidence cannot become a published inventory"
    );
}
