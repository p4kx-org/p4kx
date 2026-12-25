// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::Entities;
use p4kx_extraction::{
    Archive, CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus, SourceEvidenceError,
    SourceUses, SourceValueState,
};
use serde_json::json;

use super::JumpInventoryValues;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::ArchiveValuesOnly;
use crate::catalog_queries::equipment::markers;
use crate::catalog_queries::sdk_scope;
use crate::catalog_read::original::{EntryCapture, OriginalValueFact};
use crate::export_diagnostic::{ExportDiagnosticCode, ExportDiagnosticStage};
use crate::export_entry_ledger::EntryOperation;
use crate::starmap_containers::jump_endpoint::fixture::{self, Fixture};
use crate::{CatalogError, StarmapTraversalBudget};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn parity(archive: &Archive, budget: StarmapTraversalBudget) -> TestResult<JumpInventoryValues> {
    let values = ArchiveValuesOnly::new(archive).read_jump_inventory(budget, None)?;
    let checked = super::read_jump_inventory(archive, budget, None)?;
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "preview"
    );
    assert_eq!(values.systems, checked.coverage.systems, "canonical roots");
    assert_eq!(
        values.record_classification_failed, !checked.coverage.record_classifications_complete,
        "physical classification failures"
    );
    markers::check(&checked.endpoints, &values.endpoints)?;
    Ok(values)
}

fn check_operator_and_partner(values: &JumpInventoryValues) -> TestResult {
    let [first, _, _] = values.endpoints.as_slice() else {
        return Err("two repeated alpha endpoints and one beta endpoint".into());
    };
    let partner = first.declared_partner();
    assert_eq!(
        partner.state(),
        SourceValueState::Absent,
        "inspected declaration"
    );
    assert_eq!(
        partner.origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed"
    );
    assert!(
        !partner.origin().source_set_complete(),
        "no relationship proof"
    );
    assert_eq!(
        partner.origin().contains_encrypted_source(),
        None,
        "no encryption assertion"
    );
    let row = serde_json::to_value(first)?;
    let operator = row.pointer("/gate/value/entities/0").ok_or("gate entity")?;
    let owner = operator
        .pointer("/operatingEntity/value/ownerRecordIndex")
        .ok_or("owner")?;
    assert_eq!(
        operator.pointer("/operatingConfigurations/value"),
        Some(&json!([{"ownerRecordIndex":owner, "componentOrdinal":0}])),
        "join to the selected physical component"
    );
    Ok(())
}

#[test]
fn jump_values_skip_optional_observations_and_retain_operating_links() -> TestResult {
    let (_folder, archive) = fixture::open_fixture(Fixture::Complete)?;
    let budget = StarmapTraversalBudget::new().with_source_children(3);
    let records = OriginalValueFact::observation_count();
    let entries = EntryCapture::optional_observation_count();
    let view = ArchiveValuesOnly::new(&archive);
    let (values, reads) = sdk_scope::observe(|| view.read_jump_inventory(budget, None))?;
    assert_eq!(
        OriginalValueFact::observation_count(),
        records,
        "DataForge selectors skipped"
    );
    assert_eq!(
        EntryCapture::optional_observation_count(),
        entries,
        "XML selectors skipped"
    );
    assert!(values.failed_entries.is_empty(), "all gate inputs readable");
    check_operator_and_partner(&values)?;
    let (checked, control) =
        sdk_scope::observe(|| super::read_jump_inventory(&archive, budget, None))?;
    assert!(
        !reads.is_empty(),
        "positive budget traces both roots on the calling thread"
    );
    assert_eq!(reads, control, "same descriptor and gate reads");
    assert!(
        OriginalValueFact::observation_count() > records,
        "checked selectors"
    );
    assert!(
        EntryCapture::optional_observation_count() > entries,
        "checked XML"
    );
    markers::check(&checked.endpoints, &values.endpoints)
}

#[test]
fn jump_values_keep_partial_routes_and_partner_states() -> TestResult {
    for layout in [
        Fixture::Complete,
        Fixture::UnreadableBeta,
        Fixture::UnreadableRecordType,
        Fixture::ExternalNameMissing,
        Fixture::ExternalNameEmpty,
        Fixture::LocalEndpoint,
        Fixture::MissingMetadata,
        Fixture::NoRoots,
        Fixture::NoEndpoints,
    ] {
        let (_folder, archive) = fixture::open_fixture(layout)?;
        let values = parity(&archive, StarmapTraversalBudget::new())?;
        if matches!(layout, Fixture::UnreadableBeta) {
            assert!(!values.failed_entries.is_empty(), "descriptor failure");
            assert_eq!(values.unreadable_containers, 1, "damaged root");
        }
    }
    let (_folder, archive) = fixture::open_recovered()?;
    let recovered = parity(&archive, StarmapTraversalBudget::new())?;
    assert!(
        recovered.endpoints.is_empty(),
        "recovered directory has no observed root"
    );
    Ok(())
}

#[test]
fn repeated_jump_routes_report_each_ambiguous_entry_once() -> TestResult {
    let (_folder, archive) = fixture::open_fixture(Fixture::DuplicateTarget)?;
    let values = parity(&archive, StarmapTraversalBudget::new())?;
    let [first, _, _] = values.endpoints.as_slice() else {
        return Err("three routes to the same ambiguous target".into());
    };
    let candidates = first.target_candidates().value().ok_or("gate candidates")?;
    let [left, right] = values.failed_entries.as_slice() else {
        return Err("one failure per physical target Entry".into());
    };
    assert_ne!(
        left.entry_index, right.entry_index,
        "distinct physical Entries"
    );
    assert_eq!(
        candidates.len(),
        values.failed_entries.len(),
        "both gate candidates"
    );
    for (failure, candidate) in values.failed_entries.iter().zip(candidates) {
        let index = usize::try_from(candidate.value().ok_or("physical target")?.entry_index())?;
        let entry = archive.entries().get(index).ok_or("target Entry")?;
        assert_eq!(failure.entry_index, Some(index), "target ordinal");
        assert_eq!(failure.container_entry_index, None, "outer Entry");
        assert_eq!(failure.path.as_str(), entry.path(), "physical path");
        assert_eq!(failure.operation, EntryOperation::Enumeration, "lookup");
        assert_eq!(failure.stage, ExportDiagnosticStage::Selection, "stage");
        assert_eq!(
            failure.code,
            ExportDiagnosticCode::AmbiguousIdentity,
            "cause"
        );
    }
    Ok(())
}

#[test]
fn unreadable_jump_operator_retains_the_selected_owner() -> TestResult {
    let (_folder, archive) = fixture::open_fixture(Fixture::UnreadableOperator)?;
    let values = parity(&archive, StarmapTraversalBudget::new())?;
    assert_eq!(values.endpoints.len(), 3, "all operator occurrences");
    for endpoint in &values.endpoints {
        let gate = endpoint.gate().value().ok_or("gate")?;
        let [entity] = gate.entities() else {
            return Err("one operating entity per gate".into());
        };
        assert!(
            entity.operating_entity.value().is_some(),
            "identified owner"
        );
        assert_eq!(
            entity.operating_configurations.state(),
            SourceValueState::Unreadable,
            "an invalid owner instance leaves the configurations unreadable"
        );
    }
    Ok(())
}

#[test]
fn unreadable_jump_operator_rejects_an_identical_foreign_header() -> TestResult {
    let (_folder, archive) = fixture::open_fixture(Fixture::UnreadableOperator)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let foreign = entry.open()?;
    let entities = Entities::new(&foreign);
    for mode in [EvidenceMode::ValuesOnly, EvidenceMode::Checked] {
        let origins = CatalogOrigins::for_archive_records_with_uses(
            &archive,
            &entry,
            SourceUses::for_field_projection(mode),
        )?;
        let input = OriginalCatalogInput::new(&forge, &origins);
        let (mut placements, _) = super::read_placements(
            &archive,
            &forge,
            &origins,
            StarmapTraversalBudget::new(),
            None,
            None,
        )?;
        assert!(
            matches!(
                placements.join_jump_operators(&entities, &input, None),
                Err(CatalogError::SourceEvidence(
                    SourceEvidenceError::ForeignEvidence
                ))
            ),
            "an unreadable operator must belong to the same opened DataForge"
        );
    }
    Ok(())
}

#[test]
fn jump_values_honor_shared_source_and_independent_placement_budgets() -> TestResult {
    let (_folder, archive) = fixture::open_fixture(Fixture::Complete)?;
    let unlimited = StarmapTraversalBudget::new();
    let one_source = parity(&archive, unlimited.with_source_children(1))?;
    let [winner] = one_source.endpoints.as_slice() else {
        return Err("the shared source budget permits one Child across both roots".into());
    };
    assert_eq!(
        winner.system().value().map(String::as_str),
        Some("beta"),
        "first physical root"
    );
    assert!(
        one_source.malformed_children > 0,
        "source budget stopped the other root"
    );
    let per_system = parity(&archive, unlimited.with_placed_children_per_system(1))?;
    let [alpha, beta] = per_system.endpoints.as_slice() else {
        return Err("one Child per root".into());
    };
    assert_eq!(
        alpha.system().value().map(String::as_str),
        Some("alpha"),
        "canonical first root"
    );
    assert_eq!(
        beta.system().value(),
        winner.system().value(),
        "second root retains its own budget"
    );
    assert!(
        per_system.malformed_children > 0,
        "placement budget stopped the repeated Child"
    );
    for budget in [
        unlimited.with_source_children(0),
        unlimited.with_placed_children_per_system(0),
    ] {
        let empty = parity(&archive, budget)?;
        assert!(empty.endpoints.is_empty(), "zero allowance");
        assert!(empty.malformed_children > 0, "stopped roots");
    }
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            ArchiveValuesOnly::new(&archive).read_jump_inventory(unlimited, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "pre-cancelled jump reads fail"
    );
    Ok(())
}
