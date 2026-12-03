// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{SourceLocation, SourceUseRole, SourceValue, Value};
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use super::super::entry_selection_input::EntrySelectionUse;
use super::AuthoredEntryPath;
use crate::build::original_input::OriginalCatalogInput;
use crate::build::original_input::test_support::{self, TestResult};
use crate::catalog_read::original::health_reference_receipt::{ReferenceFrame, ReferenceSite};
use crate::catalog_read::original::{
    EntryCapture, EntryDiagnosis, EntryPathCapture, OriginalDatum, OriginalFlowFields,
    OriginalValuePart,
};
use crate::entry_source::EntrySource;
use crate::export_ledger::SourceDisposition;
use crate::record_header_field::RecordHeaderField;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, ExportAccountingError, Kind, export_health_entries};

fn bytes() -> Vec<u8> {
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Owner"))
        .record(TestRecord::new(1, "Owner", "Owner.Source", "source.xml"))
        .build()
}

#[test]
fn foreign_genuine_record_selection_is_refused_before_capture() -> TestResult {
    test_support::with_input(&bytes(), |forge, input| {
        let record = forge.record(0).ok_or("the actual original Record")?;
        let tree = record.tree()?;
        assert!(
            tree.is_from(&record),
            "the original name is read from this physical Record"
        );
        assert_eq!(
            tree.name(),
            "Owner.Source",
            "the full original declaration is preserved"
        );
        let admission = RecordObservation::capture(input, &record)?;
        let scope = input.record_scope(&record, &tree)?;
        let frame = Arc::new(ReferenceFrame::read(input, &admission, &scope)?);
        frame.check_input(input)?;
        test_support::with_input(&bytes(), |_, other| {
            distinct_reports(&frame, input, other);
            let first_before = input.origins().uses.freeze()?;
            let other_before = other.origins().uses.freeze()?;
            let outcome = AuthoredEntryPath::captured(
                &EntryCapture::for_input(other),
                tree.name(),
                vec![EntrySelectionUse::record(
                    Arc::clone(&frame),
                    ReferenceSite::Header {
                        record_index: record.index(),
                        field: RecordHeaderField::RecordName,
                    },
                    SourceUseRole::Payload,
                )],
            );
            assert!(
                matches!(
                    outcome,
                    Err(CatalogError::Accounting(
                        ExportAccountingError::UnboundHealthSubject
                    ))
                ),
                "the common receiver must refuse a foreign actual frame at admission"
            );
            assert_eq!(
                input.origins().uses.freeze()?,
                first_before,
                "refusal adds no uses to the foreign inventory"
            );
            assert_eq!(
                other.origins().uses.freeze()?,
                other_before,
                "refusal adds no uses to the receiving inventory"
            );
            Ok(())
        })
    })
}

fn distinct_reports(
    frame: &ReferenceFrame,
    input: &OriginalCatalogInput<'_, '_>,
    other: &OriginalCatalogInput<'_, '_>,
) {
    assert!(
        !input
            .origins()
            .uses
            .is_same_inventory(&other.origins().uses),
        "the actual preparations have distinct original inventories"
    );
    assert!(
        matches!(
            frame.check_input(other),
            Err(ExportAccountingError::UnboundHealthSubject)
        ),
        "the existing genuine frame independently proves the foreign inventory"
    );
}

#[test]
fn genuine_own_record_selection_keeps_its_exact_original_name_use() -> TestResult {
    test_support::with_input(&bytes(), |forge, input| {
        let record = forge.record(0).ok_or("the actual original Record")?;
        let tree = record.tree()?;
        assert!(
            tree.is_from(&record),
            "the canonical read has its actual physical owner"
        );
        let admission = RecordObservation::capture(input, &record)?;
        let scope = input.record_scope(&record, &tree)?;
        let frame = Arc::new(ReferenceFrame::read(input, &admission, &scope)?);
        frame.check_input(input)?;
        let location = RecordHeaderField::RecordName.location(record.index());
        let path = AuthoredEntryPath::captured(
            &EntryCapture::for_input(input),
            tree.name(),
            vec![EntrySelectionUse::record(
                frame,
                ReferenceSite::Header {
                    record_index: record.index(),
                    field: RecordHeaderField::RecordName,
                },
                SourceUseRole::Payload,
            )],
        )?;
        path.check_input(input)?;
        let fact = path.retain()?;
        assert!(
            matches!(fact.value(), SourceValue::Present(text) if text.as_str() == tree.name()),
            "the retained text is the actual original Record name"
        );
        let (uses, complete) = fact.contributions();
        assert!(complete, "a genuine own selector is complete");
        assert_eq!(uses.len(), 1, "no unrelated source use is invented");
        let original = uses.first().ok_or("the actual original name use")?;
        assert_eq!(
            original.description().location(),
            &location,
            "the exact original header coordinate is kept"
        );
        assert_eq!(
            original.role(),
            SourceUseRole::Payload,
            "the original role remains distinct from selection/conversion"
        );
        Ok(())
    })
}

#[test]
fn independent_receipts_merge_without_changing_other_owners() -> TestResult {
    const NAME: &str = "Owner.Shared";
    let bytes = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Owner"))
        .record(TestRecord::new(1, "Owner", NAME, "first.xml"))
        .record(TestRecord::new(2, "Owner", NAME, "second.xml"))
        .build();
    test_support::with_input(&bytes, |forge, input| {
        let observe = |index| -> TestResult<_> {
            let record = forge.record(index).ok_or("actual source Record")?;
            let tree = record.tree()?;
            let scope = input.record_scope(&record, &tree)?;
            let admission = RecordObservation::capture(input, &record)?;
            let capture = EntryPathCapture::new(input, &admission, &scope)?;
            let path = capture.record_name(&tree)?;
            Ok(EntrySource::authored_missing(path).observation(
                Kind::LootContainers,
                SourceDisposition::ReadFailed,
                EntryDiagnosis::default(),
            ))
        };
        let first = observe(0)?;
        let other_owner = first.clone();
        let second = observe(1)?;
        let compiled = export_health_entries::compile(vec![first, second])?;
        let [merged] = compiled.sources.as_slice() else {
            return Err("one logical Entry failure".into());
        };
        let combined = merged.original()?.path_fact()?;
        let untouched = other_owner.original()?.path_fact()?;
        let locations = |fact: &OriginalDatum<_>| {
            let (uses, complete) = fact.contributions();
            assert!(complete, "each original selector set is complete");
            uses.iter()
                .map(|use_| use_.description().location().clone())
                .collect::<Vec<_>>()
        };
        let first_location = RecordHeaderField::RecordName.location(0);
        let second_location = RecordHeaderField::RecordName.location(1);
        assert_eq!(
            locations(&untouched).as_slice(),
            std::slice::from_ref(&first_location),
            "merging a receipt does not mutate its other owners"
        );
        assert_eq!(locations(&combined), [first_location, second_location]);
        Ok(())
    })
}

fn nested_path() -> Vec<u8> {
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Owner").field("body", TestType::Class("Body".to_owned())))
        .structure(TestStruct::new("Body").field("path", TestType::String))
        .record(
            TestRecord::new(1, "Owner", "Owner.Source", "source.xml").value(
                "body",
                TestValue::Struct(
                    TestInstance::new("Body").value("path", TestValue::text("file.xml")),
                ),
            ),
        )
        .build()
}

#[test]
fn record_text_roles_keep_their_order_and_exact_coordinates() -> TestResult {
    test_support::with_input(&nested_path(), |forge, input| {
        let record = forge.record(0).ok_or("the original Record")?;
        let tree = record.tree()?;
        let scope = input.record_scope(&record, &tree)?;
        let admission = RecordObservation::capture(input, &record)?;
        let fields = OriginalFlowFields::read(&scope, None)?;
        let leaf = fields
            .facts()
            .iter()
            .find(|fact| matches!(fact.value(), Value::String("file.xml")))
            .ok_or("the original text field")?;
        let ancestors = fields.ancestors(leaf)?;
        let [ancestor] = ancestors.as_slice() else {
            return Err("the original text is nested in one Struct".into());
        };
        let payload = leaf.location(OriginalValuePart::Value);
        let source_type = RecordHeaderField::SourceType.location(record.index());
        let field_name = ancestor.location(OriginalValuePart::FieldName);
        let concrete_type = ancestor.location(OriginalValuePart::ConcreteType);
        let text_name = leaf.location(OriginalValuePart::FieldName);
        let capture = EntryPathCapture::new(input, &admission, &scope)?;
        let path = capture.value_fact(fields.guard_parent(leaf)?, leaf, &ancestors)?;
        let converted = path
            .convert(&EntryCapture::for_input(input), |text| {
                Some(text.to_ascii_uppercase())
            })?
            .ok_or("the original text and its conversion")?;
        let fact = converted.retain()?;
        let (uses, complete) = fact.contributions();
        assert!(complete, "the admitted Record provides every source");
        assert!(
            matches!(fact.value(), SourceValue::Present(text) if text.as_str() == "FILE.XML"),
            "conversion preserves the interpreted text"
        );
        let actual: Vec<_> = uses
            .iter()
            .map(|used| (used.description().location(), used.role()))
            .collect();
        assert_eq!(
            actual,
            [
                (&payload, SourceUseRole::Payload),
                (&source_type, SourceUseRole::Selector),
                (&field_name, SourceUseRole::Selector),
                (&concrete_type, SourceUseRole::Selector),
                (&text_name, SourceUseRole::Selector),
                (&payload, SourceUseRole::Conversion),
            ],
            "the Full receipt preserves each original declaration and conversion use in order"
        );
        assert!(
            size_of::<EntrySelectionUse>() < size_of::<SourceLocation>(),
            "a deferred use fits in less space than a materialized coordinate"
        );
        Ok(())
    })
}
