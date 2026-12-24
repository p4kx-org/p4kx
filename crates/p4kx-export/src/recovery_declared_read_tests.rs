// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EvidenceMode, SourceUses, SourceValueState};
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

use super::RecoveryReader;
use crate::build::original_input::test_support::{self, TestResult};
use crate::catalog_read::CatalogFields;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact};
use crate::record_observation::RecordObservation;
use crate::template_field_capture::TemplateFieldCapture;

fn recovery_fixture() -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Other").field("value", TestType::Bool))
        .structure(
            TestStruct::new("Owner")
                .field("economyParams", TestType::StrongPointer("Other".to_owned()))
                .array("overrides", TestType::Class("Other".to_owned())),
        )
        .record(
            TestRecord::new(1, "Owner", "Owner", "fixture/owner.xml")
                .value("economyParams", TestValue::Null)
                .value("overrides", TestValue::Array(Vec::new())),
        )
}

fn check_receipts(mode: EvidenceMode, count: usize, before: usize) {
    if mode == EvidenceMode::ValuesOnly {
        assert_eq!(count, 0, "no diagnostic receipts");
        assert_eq!(
            OriginalValueFact::observation_count(),
            before,
            "no declaration selectors"
        );
    } else {
        assert_eq!(count, 2, "one note for each rejected declaration");
        assert!(
            OriginalValueFact::observation_count() > before,
            "checked selectors"
        );
    }
}

#[test]
fn rejected_null_and_empty_recovery_declarations_keep_states_without_optional_notes() -> TestResult
{
    let bytes = recovery_fixture().build();
    for mode in [EvidenceMode::ValuesOnly, EvidenceMode::Checked] {
        let uses = SourceUses::for_field_projection(mode);
        test_support::with_field_sources(&bytes, uses, |input| {
            let record = input.forge().record(0).ok_or("recovery fixture owner")?;
            let tree = record.tree()?;
            let scope = input.record_scope(&record, &tree)?;
            let original = OriginalFlowFields::read(&scope, None)?;
            let admission = RecordObservation::project(input, &record)?;
            let capture = TemplateFieldCapture::new(&original, input, &admission)?;
            let context = input.record_context(&record)?;
            let reader = RecoveryReader {
                context: &context,
                capture: &capture,
                cancel: None,
                original: &original,
                input,
            };
            let fields = CatalogFields::for_projection(tree.root(), "", &context, &capture)?;
            let mut notes = Vec::new();
            let before = OriginalValueFact::observation_count();
            let economy = reader.owned_structure(
                &fields,
                "economyParams",
                "ItemRecoveryEconomyParams",
                &mut notes,
            )?;
            let overrides = reader.empty_class_target(
                &fields,
                "overrides",
                "ItemRecoveryOverrideGroupDef",
                &mut notes,
            )?;
            assert_eq!(
                economy.state(),
                SourceValueState::Unsupported,
                "wrong nullable target"
            );
            assert_eq!(
                overrides.state(),
                SourceValueState::Unsupported,
                "wrong empty array target"
            );
            check_receipts(mode, notes.len(), before);
            Ok(())
        })?;
    }
    Ok(())
}
