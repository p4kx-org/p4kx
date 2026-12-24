// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{EvidenceMode, SourceEvidenceError, SourceUses, SourceValueState};

use super::Observed;
use crate::CatalogError;
use crate::build::original_input::test_support::{self, TestResult};
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact};
use crate::record_observation::RecordObservation;
use crate::template_field_capture::{TemplateFieldCapture, fixture};

#[test]
fn values_only_preserves_failed_states_and_attempts_without_diagnostics() -> TestResult {
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    test_support::with_field_sources(&fixture::bytes(), uses, |input| {
        let record = input.forge().record(0).ok_or("guard owner")?;
        let tree = record.tree()?;
        fixture::original(&tree)?;
        let scope = input.record_scope(&record, &tree)?;
        let originals = OriginalFlowFields::read(&scope, None)?;
        let admission = RecordObservation::project(input, &record)?;
        let capture = TemplateFieldCapture::new(&originals, input, &admission)?;
        let numbers = RefCell::new(Vec::new());
        let fields = Observed::configuration(&originals, input, &capture, &numbers);
        let mut notes = Vec::new();
        let observations = OriginalValueFact::observation_count();
        let before = scope.sources().registered_use_count()?;
        let scalar = fields.string("value", &mut notes)?;
        let link = fields.record_link_to("value", "Owner", &mut notes)?;
        let nested = fields.owned("nested", &["Owner"], &mut notes, |_, _| Ok(()))?;
        assert_eq!(scalar.state(), SourceValueState::Invalid, "invalid scalar");
        assert_eq!(
            link.state(),
            SourceValueState::Unsupported,
            "wrong link declaration"
        );
        assert_eq!(
            nested.state(),
            SourceValueState::Unsupported,
            "unknown variant"
        );
        assert_eq!(
            OriginalValueFact::observation_count(),
            observations,
            "no optional field observations"
        );
        let bad = fields.boolean("bad", &mut notes)?;
        assert_eq!(bad.state(), SourceValueState::Unreadable, "malformed Bool");
        assert_eq!(
            scope.sources().registered_use_count()?,
            before + 1,
            "one attempted read"
        );
        assert!(notes.is_empty(), "field states need no diagnostic receipts");
        for text in ["value", "bad", "nested", "Mystery"] {
            assert!(
                !input
                    .origins()
                    .health_texts()
                    .contains_text_for_test(text)?,
                "no diagnostic text for {text}"
            );
        }
        Ok(())
    })
}

#[test]
fn values_only_rejects_an_equal_field_from_a_different_tree() -> TestResult {
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    test_support::with_field_sources(&fixture::bytes(), uses, |input| {
        let record = input.forge().record(0).ok_or("guard owner")?;
        let tree = record.tree()?;
        let scope = input.record_scope(&record, &tree)?;
        let originals = OriginalFlowFields::read(&scope, None)?;
        let other = record.tree()?;
        let other_scope = input.record_scope(&record, &other)?;
        let other_fields = OriginalFlowFields::read(&other_scope, None)?;
        let admission = RecordObservation::project(input, &record)?;
        let capture = TemplateFieldCapture::new(&other_fields, input, &admission)?;
        let numbers = RefCell::new(Vec::new());
        let fields = Observed::configuration(&originals, input, &capture, &numbers);
        let mut notes = Vec::new();
        assert!(
            matches!(
                fields.string("value", &mut notes),
                Err(CatalogError::SourceEvidence(
                    SourceEvidenceError::ForeignEvidence
                ))
            ),
            "an equal root from a second read cannot authorize the failed field"
        );
        assert!(notes.is_empty(), "foreign input is a fatal error");
        Ok(())
    })
}
