// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, ProvenanceMode, SourceEvidenceError};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::walk_fixture;
use crate::build::original_input::test_support::{self, TestResult};
use crate::catalog_read::original::OriginalFlowFields;
use crate::export_diagnostic::ExportSourceRole;
use crate::export_field_walk;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, ExportAccountingError, Kind};

#[test]
fn inspected_fields_match_separate_walks_and_ledger_receipts() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("inspected.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data\\Game2.dcb",
            walk_fixture::database(),
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        test_support::with_archive_input_with_mode(&archive, mode, |forge, input| {
            let record = forge.record(0).ok_or("owner")?;
            let tree = record.tree()?;
            let admission = RecordObservation::capture(input, &record)?;
            let scope = input.record_scope(&record, &tree)?;
            for role in [ExportSourceRole::Selected, ExportSourceRole::Dependency] {
                let expected = export_field_walk::inspect_observed(
                    Some(input),
                    &tree,
                    &admission,
                    Some(Kind::Contracts),
                    role,
                    None,
                )?;
                let fields = OriginalFlowFields::read(&scope, None)?;
                let inventory = scope.sources().freeze()?;
                let actual = export_field_walk::with_inspected_fields(
                    input,
                    &tree,
                    &admission,
                    Kind::Contracts,
                    role,
                    None,
                    |ledger, indexed| {
                        assert_eq!(
                            indexed.facts().len(),
                            fields.facts().len(),
                            "all occurrences survive"
                        );
                        for fact in fields.facts() {
                            let found = indexed.fact(fact.value())?;
                            assert_eq!(found.ordinal(), fact.ordinal(), "physical order is stable");
                            assert_eq!(
                                indexed.span(found)?,
                                fields.span(fact)?,
                                "nested spans agree"
                            );
                            assert_eq!(
                                indexed.logical_path(found)?,
                                fields.logical_path(fact)?,
                                "original paths agree"
                            );
                        }
                        Ok(ledger)
                    },
                )?;
                assert_eq!(
                    actual.field_inspections, expected.field_inspections,
                    "the same diagnostic examples and references are retained"
                );
                let mut original = expected.field_inspections;
                let [inspection] = original.as_mut_slice() else {
                    return Err("expected one complete inspection".into());
                };
                for duplicate in actual.field_inspections {
                    inspection.merge(duplicate)?;
                }
                assert_eq!(
                    scope.sources().freeze()?,
                    inventory,
                    "the joined walk registers no extra evidence"
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn inspected_fields_reject_foreign_trees_before_cancellation() -> TestResult {
    test_support::with_input(&walk_fixture::database(), |forge, input| {
        let record = forge.record(0).ok_or("owner")?;
        let admission = RecordObservation::capture(input, &record)?;
        let foreign = forge.record(1).ok_or("different owner")?.tree()?;
        let tree = record.tree()?;
        let cancel = CancelToken::new();
        cancel.cancel();
        let inspect = |tree| {
            export_field_walk::with_inspected_fields(
                input,
                tree,
                &admission,
                Kind::Contracts,
                ExportSourceRole::Selected,
                Some(&cancel),
                |_, _| Ok(()),
            )
        };
        assert!(
            matches!(
                inspect(&foreign),
                Err(CatalogError::SourceEvidence(
                    SourceEvidenceError::ForeignEvidence
                ))
            ),
            "admission rejects a mismatched tree first"
        );
        assert!(
            matches!(inspect(&tree), Err(CatalogError::Cancelled)),
            "a cancelled inspection cannot publish an index"
        );
        Ok(())
    })
}

#[test]
fn inspected_fields_propagate_observer_errors_and_mid_walk_cancellation() -> TestResult {
    test_support::with_input(&walk_fixture::database(), |forge, input| {
        let record = forge.record(0).ok_or("owner")?;
        let tree = record.tree()?;
        let scope = input.record_scope(&record, &tree)?;
        let error = OriginalFlowFields::read_inspected(&scope, None, |_| {
            Err(ExportAccountingError::ConflictingFieldInspection.into())
        });
        assert!(
            matches!(
                error,
                Err(CatalogError::Accounting(
                    ExportAccountingError::ConflictingFieldInspection
                ))
            ),
            "inspection failures stay fatal"
        );
        let cancel = CancelToken::new();
        let interrupted = OriginalFlowFields::read_inspected(&scope, Some(&cancel), |_| {
            cancel.cancel();
            Ok(())
        });
        assert!(
            matches!(interrupted, Err(CatalogError::Cancelled)),
            "a partial index cannot escape cancellation"
        );
        Ok(())
    })
}
