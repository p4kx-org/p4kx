// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataType, EvidenceMode, SourceUses, Value, ValueError};
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

use super::{ExampleBodyCapture, FieldFailureKind, ReferenceDatum};
use crate::build::original_input::test_support::{self, TestResult};
use crate::catalog_read::original::health_example_body::ExampleBody;
use crate::catalog_read::original::{
    OriginalFlowFields, OriginalValueEvent, OriginalValueFact, OriginalValueSite,
};
use crate::record_observation::RecordObservation;
use crate::{CatalogError, ExportAccountingError, HealthText};

fn bytes() -> Vec<u8> {
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Owner").field("flag", TestType::Bool))
        .record(
            TestRecord::new(0xEC11, "Owner", "Owner.Flag", "original/flag.xml")
                .value("flag", TestValue::Raw(vec![2])),
        )
        .build()
}

#[test]
fn a_second_genuine_read_of_the_same_record_cannot_replace_the_guard_capture_frame() -> TestResult {
    test_support::with_input(&bytes(), |forge, input| {
        let record = forge.record(0).ok_or("original owner")?;
        let tree = record.tree()?;
        let second = record.tree()?;
        assert!(
            tree.is_from(&record) && second.is_from(&record),
            "both real reads have the same physical owner"
        );
        assert_eq!(tree, second, "all visible values coincide");
        let admission = RecordObservation::capture(input, &record)?;
        let scope = input.record_scope(&record, &tree)?;
        let other = input.record_scope(&record, &second)?;
        assert!(
            !std::ptr::eq(&raw const scope, &raw const other),
            "two actual read frames remain distinct"
        );
        let capture = ExampleBodyCapture::new(input, &admission, &scope)?;
        let mut walk = scope.walk(None);
        let mut other_walk = other.walk(None);
        let Some(OriginalValueEvent::Value(site)) = walk.next_event()? else {
            return Err("original value site".into());
        };
        let Some(OriginalValueEvent::Value(other_site)) = other_walk.next_event()? else {
            return Err("second original value site".into());
        };
        assert_original(&site);
        assert_original(&other_site);
        let fact = site.fact();
        let foreign = other_site.fact();
        let receipt =
            capture.field_fact(tree.root(), &fact, &[], "flag", FieldFailureKind::Invalid)?;
        let before = input.origins().uses.freeze()?;
        assert!(
            matches!(
                capture.field_fact(
                    second.root(),
                    &foreign,
                    &[],
                    "flag",
                    FieldFailureKind::Invalid
                ),
                Err(CatalogError::Accounting(
                    ExportAccountingError::ConflictingSourceDatum
                ))
            ),
            "same-Record descriptors cannot substitute the actual captured read"
        );
        assert_eq!(
            before,
            input.origins().uses.freeze()?,
            "rejection materializes no foreign contribution"
        );
        receipt.check_description(Some("flag"), Some("Owner"), None)?;
        let mut clone = receipt.clone();
        clone.merge(receipt)?;
        Ok(())
    })
}

fn assert_original(site: &OriginalValueSite<'_, '_, '_, '_>) {
    assert_eq!(
        site.field().name(),
        "flag",
        "the original selected declaration"
    );
    assert_eq!(
        site.field().storage().data_type(),
        DataType::Bool,
        "actual boolean storage"
    );
    assert!(!site.field().storage().is_array(), "an original scalar");
    assert!(
        matches!(
            site.value(),
            Value::Error(ValueError::InvalidBool { byte: 2 })
        ),
        "the real decoder produces the invalid source fact"
    );
    assert_eq!(site.ordinal(), 0, "the actual original value occurrence");
    assert_eq!(site.parent_ordinal(), None, "the actual root field");
}

#[test]
fn unassessed_examples_keep_diagnostics_without_coordinate_recipes() -> TestResult {
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    test_support::with_field_sources(&bytes(), uses, |input| {
        let record = input.forge().record(0).ok_or("flag owner")?;
        let tree = record.tree()?;
        let scope = input.record_scope(&record, &tree)?;
        let admission = RecordObservation::project(input, &record)?;
        let capture = ExampleBodyCapture::new(input, &admission, &scope)?;
        let fields = OriginalFlowFields::read(&scope, None)?;
        let (_, fact) = fields.field(None, "flag")?.ok_or("malformed flag")?;
        let missing = fields.missing_field(tree.root(), "missing")?;
        let before = OriginalValueFact::observation_count();
        let recipes = [
            (
                "flag",
                capture.field_fact(tree.root(), fact, &[], "flag", FieldFailureKind::Invalid)?,
            ),
            ("missing", capture.missing_field(&missing)?),
        ];
        for (name, body) in recipes {
            body.check_description(Some(name), Some("Owner"), None)?;
            let ExampleBody::Captured {
                field, source_type, ..
            } = body.into_body()
            else {
                return Err("expected captured field".into());
            };
            assert_eq!(
                field,
                ReferenceDatum::unproved(HealthText::new(name)),
                "no path inputs"
            );
            assert_eq!(
                source_type,
                ReferenceDatum::unproved(HealthText::new("Owner")),
                "no type selector"
            );
        }
        assert_eq!(
            OriginalValueFact::observation_count(),
            before,
            "no optional field reads"
        );
        let other_scope = input.record_scope(&record, &tree)?;
        let other = OriginalFlowFields::read(&other_scope, None)?;
        let (_, foreign) = other.field(None, "flag")?.ok_or("other occurrence")?;
        let rejected =
            capture.field_fact(tree.root(), foreign, &[], "flag", FieldFailureKind::Invalid);
        assert!(
            matches!(
                rejected,
                Err(CatalogError::Accounting(
                    ExportAccountingError::ConflictingSourceDatum
                ))
            ),
            "scope validation stays mandatory"
        );
        Ok(())
    })
}
