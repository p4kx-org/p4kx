// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::Cell;

use serde_json::json;

use super::SourceUses;
use crate::{
    EvidenceMode, FieldOrigin, InputScope, SourceEvidenceError, SourceInput, SourceLocation,
    SourceUseRole, SourceValue,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn coordinate() -> SourceLocation {
    SourceLocation::Metadata {
        field: "mass".into(),
    }
}

fn assert_skipped(origin: &FieldOrigin) -> TestResult {
    assert_eq!(origin.evidence_mode(), EvidenceMode::ValuesOnly);
    assert_eq!(origin.contains_encrypted_source(), None);
    assert!(!origin.source_set_complete());
    assert_eq!(origin.source_uses_refs(), []);
    assert_eq!(
        serde_json::to_value(origin)?,
        json!({"evidence":"unassessed"})
    );
    Ok(())
}

#[test]
fn skipped_coordinates_leave_payload_and_failures_intact() -> TestResult {
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    let scope = uses.observe(SourceInput::Unknown, InputScope::Payload)?;
    let checked = SourceUses::for_field_projection(EvidenceMode::default());
    let calls = Cell::new(0);
    let make = || {
        calls.set(calls.get() + 1);
        coordinate()
    };
    for input in [
        SourceValue::Present(0),
        SourceValue::Absent,
        SourceValue::Null,
        SourceValue::Unreadable,
        SourceValue::Invalid,
        SourceValue::Unsupported,
    ] {
        let control = checked.value(input.clone(), &[], false);
        let output = uses.value_at_with(&scope, make, SourceUseRole::Payload, input, true)?;
        assert_eq!(output.state(), control.state());
        assert_eq!(output.value(), control.value());
        assert_ne!(output.origin(), control.origin());
        assert_skipped(output.origin())?;
    }
    assert_eq!(calls.get(), 0);
    let attempt = uses.value_at_with(
        &scope,
        make,
        SourceUseRole::Attempted,
        SourceValue::Present(0),
        true,
    )?;
    assert_eq!(calls.get(), 1);
    assert_eq!(uses.registered_use_count()?, 1);
    assert_skipped(attempt.origin())?;
    Ok(())
}

#[test]
fn derived_fields_keep_their_own_inventory_identity() -> TestResult {
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    let scope = uses.observe(SourceInput::Unknown, InputScope::Payload)?;
    let payload = scope.at(coordinate(), SourceUseRole::Payload)?;
    let basis = uses.shared_origin(std::slice::from_ref(&payload), true);
    let bound = uses.value_with_shared_origin(SourceValue::Present(3), &basis, &[], true)?;
    let direct = uses.origin(std::slice::from_ref(&payload), true);
    let union = uses.add_value_origins(bound, &[&direct])?;
    assert_skipped(&direct)?;
    assert_skipped(union.origin())?;
    let shared = uses.shared_origin_from_uses([&payload], true)?;
    assert_skipped(&uses.origin_with_shared_uses(&shared, [&payload], true)?)?;
    let foreign = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    assert_eq!(
        foreign.origin_with_shared(&basis, &[], true),
        Err(SourceEvidenceError::ForeignEvidence)
    );
    assert_eq!(
        foreign.origin_with_origins([&direct], true),
        Err(SourceEvidenceError::ForeignEvidence)
    );
    assert_eq!(
        foreign.value_at(
            &scope,
            coordinate(),
            SourceUseRole::Payload,
            SourceValue::Present(0),
            true
        ),
        Err(SourceEvidenceError::ForeignEvidence)
    );
    Ok(())
}

#[test]
fn checked_companion_rejects_foreign_skipped_fields_before_completion() -> TestResult {
    use crate::{
        DecimalU64, FieldPath, OriginArtifactBinding, OriginCompanionRow, OriginOutputAddress,
    };
    let address = OriginOutputAddress::JsonField {
        path: FieldPath::parse("/mass")?,
    };
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    let origin = uses.origin(&[], true);
    for row in [
        OriginCompanionRow::Field {
            address: &address,
            origin: &origin,
        },
        OriginCompanionRow::ArtifactField {
            artifact: DecimalU64::new(0),
            address: &address,
            origin: &origin,
        },
    ] {
        assert!(serde_json::to_value(row).is_err());
    }
    let inventory = SourceUses::new().freeze()?;
    let mut bytes = Vec::new();
    assert!(
        crate::write_origin_companion(
            &mut bytes,
            &OriginArtifactBinding::Directory,
            &inventory,
            [(&address, &origin)]
        )
        .is_err()
    );
    assert!(!std::str::from_utf8(&bytes)?.contains(r#""type":"end""#));
    Ok(())
}

#[test]
fn checked_projection_cannot_record_attempts_in_skipped_inputs() -> TestResult {
    let checked = SourceUses::new();
    let skipped = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    let scope = skipped.observe(SourceInput::Unknown, InputScope::Payload)?;
    let called = Cell::new(false);
    let field = checked.value_at_with(
        &scope,
        || {
            called.set(true);
            coordinate()
        },
        SourceUseRole::Attempted,
        SourceValue::Present(0),
        true,
    );
    assert_eq!(field, Err(SourceEvidenceError::ForeignEvidence));
    assert!(!called.get());
    assert_eq!(skipped.registered_use_count()?, 0);
    Ok(())
}

#[test]
fn unassessed_reads_cannot_issue_inventories() -> TestResult {
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    assert!(matches!(
        uses.freeze(),
        Err(SourceEvidenceError::UnassessedInventory)
    ));
    assert!(matches!(
        uses.finish_with(|| Ok::<_, SourceEvidenceError>(())),
        Err(SourceEvidenceError::UnassessedInventory)
    ));
    assert!(matches!(
        uses.finish_with(|| Err(SourceEvidenceError::PoisonedEvidence)),
        Err(SourceEvidenceError::PoisonedEvidence)
    ));
    let scope = uses.observe(SourceInput::Unknown, InputScope::Payload)?;
    crate::source_evidence_error::lock(&uses.registry)?.seal();
    assert_eq!(
        uses.value_at(
            &scope,
            coordinate(),
            SourceUseRole::Payload,
            SourceValue::Present(1),
            true
        ),
        Err(SourceEvidenceError::SealedInventory)
    );
    Ok(())
}

#[test]
fn nested_and_parallel_requests_keep_their_policy() -> TestResult {
    let checked = SourceUses::for_field_projection(EvidenceMode::default());
    let scope = checked.observe(SourceInput::Unknown, InputScope::Payload)?;
    let skipped = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    let field = checked.value_at_with(
        &scope,
        || {
            let inner = skipped.origin(&[], true);
            assert_eq!(inner.evidence_mode(), EvidenceMode::ValuesOnly);
            coordinate()
        },
        SourceUseRole::Payload,
        SourceValue::Present(0),
        true,
    )?;
    assert_eq!(field.origin().evidence_mode(), EvidenceMode::Checked);
    assert_eq!(
        serde_json::to_value(field.origin())?,
        json!({"containsEncryptedSource":null})
    );
    std::thread::scope(|threads| {
        for request in [&checked, &skipped] {
            threads.spawn(move || {
                let origin = request.origin(&[], true);
                assert_eq!(origin.evidence_mode(), request.evidence_mode());
                assert_eq!(
                    origin.source_set_complete(),
                    request.evidence_mode() == EvidenceMode::Checked
                );
            });
        }
    });
    Ok(())
}
