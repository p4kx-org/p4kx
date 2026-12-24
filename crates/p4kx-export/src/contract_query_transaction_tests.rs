// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::BTreeSet;

use p4kx_extraction::{Guid, Language};

use super::super::finish;
use super::super::read::Retention;
use super::{
    CatalogProjection, CatalogTextRegistry, ContractQueryCoverage, ExportSourceRole,
    GeneratorFacets, GeneratorProjection, Interpreter, Projected, ProjectedContracts,
    RecordObservation, Transaction, project_observed,
};
use crate::build::original_input::test_support::{self, TestResult};
use crate::export_ledger::ExportLedger;
use crate::mission_index::demand::DependencyKey;
use crate::mission_intros::Grants;
use crate::mission_property_set::MissionPropertySets;
use crate::spawn_pools::SpawnPools;

#[path = "../tests/it/catalog_contract_query_probe_fixture.rs"]
mod fixture;

#[path = "contract_query_prefix_tests.rs"]
mod prefix;

#[path = "contract_query_retry_tests.rs"]
mod retry;

#[path = "contract_ship_encounter_tests.rs"]
mod ship_encounters;

const FAILED: u32 = 0;
const RETAINED: u32 = 4;

#[test]
fn summary_retries_transfer_distinct_consulted_places_once() -> TestResult {
    test_support::with_projection(&fixture::database(None), |forge, projection| {
        let mut interpreter =
            Interpreter::new(forge, projection, None, GeneratorFacets::Summaries)?;
        let prepared = interpreter.dependencies.prepared.clone();
        let discarded = DependencyKey::Place(Guid::from_stored([1; 16]));
        let item = DependencyKey::MissionItem {
            guid: Guid::from_stored([2; 16]),
            record_index: u32::MAX,
        };
        let retained = Guid::from_stored([3; 16]);
        let place = DependencyKey::Place(retained);
        let counts = RefCell::new(Vec::new());
        interpreter
            .resolve(
                &|_, _| {
                    let mut attempts = counts.borrow_mut();
                    let first = attempts.len() < 2;
                    let count = attempts.push_mut(0);
                    let prefix = first.then_some(discarded);
                    let demands = prefix.into_iter().chain([item, place, place]);
                    for key in demands {
                        *count += 1;
                        prepared.require(key)?;
                    }
                    Ok(ProjectedContracts {
                        contracts: Vec::new(),
                        skipped: 0,
                        grants: Grants::new(projection.origins()),
                        pools: SpawnPools::default(),
                    })
                },
                &mut CatalogTextRegistry::default(),
                &mut ContractQueryCoverage::default(),
            )
            .map_err(|error| -> Box<dyn std::error::Error> { error })?;
        assert_eq!(*counts.borrow(), [1, 2, 2, 3], "keys reached per attempt");
        assert_eq!(
            prepared.take_consulted_places()?,
            BTreeSet::from([retained]),
            "the successful attempt contributes each place once"
        );
        assert!(
            prepared.take_consulted_places()?.is_empty(),
            "name publication consumes the set"
        );
        Ok(())
    })
}

#[test]
fn failed_generator_discards_rows_texts_sets_and_intro_grants_after_dependency_reads() -> TestResult
{
    let bytes = fixture::database(Some("@retained"));
    let english = b"shared=Shared\r\nlater_name=Later\r\nretained=Retained\r\n";
    test_support::with_localized_projection(
        &bytes,
        &[(Language::English, english)],
        |forge, projection| {
            let mut interpreter =
                Interpreter::new(forge, projection, None, GeneratorFacets::Contracts)?;
            let mut coverage = ContractQueryCoverage::default();
            let mut output = Projected::default();
            let mut transaction = transaction(projection, Retention::Details);
            fail_after_resolution(
                &mut interpreter,
                &mut transaction,
                &mut output,
                &mut coverage,
            )?;
            let tree = forge.record(RETAINED).ok_or("second owner")?.tree()?;
            interpreter.generator(&tree, true, &mut transaction, &mut output, &mut coverage)?;
            let roots = BTreeSet::from([FAILED, RETAINED]);
            finish::finish(
                projection,
                &roots,
                None,
                transaction,
                &mut output,
                &mut coverage,
                None,
            )?;
            verify_publication(projection, &output)
        },
    )
}

fn transaction<'source>(
    projection: &CatalogProjection<'_, 'source>,
    retention: Retention,
) -> Transaction<'source> {
    Transaction {
        retention,
        pending: Vec::new(),
        grants: Grants::new(projection.origins()),
        sets: MissionPropertySets::default(),
        pools: SpawnPools::default(),
        ledger: ExportLedger::default(),
    }
}

fn fail_after_resolution<'source>(
    interpreter: &mut Interpreter<'_, 'source>,
    transaction: &mut Transaction<'source>,
    output: &mut Projected<'source>,
    coverage: &mut ContractQueryCoverage<'source>,
) -> TestResult {
    let projection = interpreter.projection;
    let record = interpreter.forge.record(FAILED).ok_or("first owner")?;
    let tree = record.tree()?;
    let admission = RecordObservation::capture(projection.original(), &record)?;
    let mut registry = CatalogTextRegistry::default();
    let tags = interpreter.tags.tree_owner();
    let options = GeneratorProjection {
        role: ExportSourceRole::Selected,
        cancel: None,
        facets: interpreter.facets,
        tags: tags.tree(),
    };
    let observed = project_observed(
        projection.original(),
        &admission,
        &tree,
        options,
        |attempt| {
            let draft = interpreter.resolve(attempt, &mut registry, coverage)?;
            assert_eq!(
                draft.contracts.len(),
                3,
                "all provisional rows were projected"
            );
            assert_eq!(
                draft.grants.tag_guids().count(),
                1,
                "the draft grants the required tag"
            );
            Err("synthetic projection failure after dependency resolution".into())
        },
    )?;
    assert_eq!(
        coverage.dependencies.forward_records,
        [1, 2],
        "both dependencies were prepared"
    );
    assert!(
        coverage.dependencies.forward_failures.is_empty(),
        "both dependencies were readable"
    );
    let staged = projection.with_text_registry(&registry);
    interpreter.complete(observed, &staged, true, transaction, output, coverage)?;
    assert_eq!(
        staged.finish_rows()?.game_texts.len(),
        2,
        "both provisional titles stayed private"
    );
    let [failure] = coverage.projection_failures.as_slice() else {
        return Err("one failed owner".into());
    };
    assert_eq!(
        failure.record().index(),
        FAILED,
        "the rejected owner remains diagnosed"
    );
    Ok(())
}

fn verify_publication(
    projection: &CatalogProjection<'_, '_>,
    output: &Projected<'_>,
) -> TestResult {
    let [row] = output.rows.as_slice() else {
        return Err("only the surviving contract".into());
    };
    let [set] = output.property_sets.as_slice() else {
        return Err("only the surviving property set".into());
    };
    assert_eq!(
        row.base.source.record_index(),
        RETAINED,
        "the second owner publishes"
    );
    assert_eq!(
        row.base.property_set_guids,
        [set.guid],
        "only the surviving set is linked"
    );
    let [requirement] = row
        .required_intros
        .value()
        .ok_or("completion tags")?
        .as_slice()
    else {
        return Err("one retained intro requirement".into());
    };
    let grants = &requirement.intro_contracts;
    assert!(
        grants.value().is_some_and(Vec::is_empty),
        "the rejected grant is absent"
    );
    assert!(
        !grants.origin().source_set_complete(),
        "a failed owner leaves a coverage gap"
    );
    let texts = projection.finish_rows()?;
    let [title] = texts.game_texts.as_slice() else {
        return Err("only the surviving title".into());
    };
    assert_eq!(
        title.key().value().copied(),
        Some("@retained"),
        "the second title is public"
    );
    Ok(())
}
