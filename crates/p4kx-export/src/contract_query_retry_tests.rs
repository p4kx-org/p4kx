// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::Cell;
use std::collections::BTreeSet;

use p4kx_extraction::{CancelToken, DataForge, Language};
use p4kx_testkit::{TestRecord, TestStruct, TestType, TestValue};

use super::{
    CatalogProjection, CatalogTextRegistry, ContractQueryCoverage, DependencyKey, ExportSourceRole,
    GeneratorFacets, GeneratorProjection, Interpreter, Projected, RecordObservation, Retention,
    TestResult, finish, fixture, test_support,
};
use crate::CatalogError;
use crate::missions::record_read::{self, ObservedPiece};

const OWNER: u32 = 0;
const DISCARDED: u32 = 4;
const RETAINED: u32 = 5;

fn database() -> Vec<u8> {
    let place = |id, name: &str, key: &str| {
        TestRecord::new(
            id,
            "StarMapObject",
            format!("StarMapObject.{name}"),
            format!("libs/foundry/records/starmap/pu/{name}.xml"),
        )
        .value("name", TestValue::text(key))
    };
    fixture::builder()
        .structure(TestStruct::new("StarMapObject").field("name", TestType::Locale))
        .record(place(1, "Discarded", "@discarded"))
        .record(place(2, "Retained", "@retained"))
        .build()
}

fn places(forge: &DataForge<'_>) -> TestResult<[DependencyKey; 2]> {
    let discarded = forge.record(DISCARDED).ok_or("discarded location")?;
    let retained = forge.record(RETAINED).ok_or("retained location")?;
    Ok([
        DependencyKey::Place(discarded.guid()),
        DependencyKey::Place(retained.guid()),
    ])
}

#[test]
fn summary_retries_publish_only_places_from_the_successful_attempt() -> TestResult {
    let english =
        b"shared=Shared\r\nlater_name=Later\r\nretained=Retained\r\ndiscarded=Discarded\r\n";
    test_support::with_localized_projection(
        &database(),
        &[(Language::English, english)],
        |forge, projection| {
            let mut interpreter =
                Interpreter::new(forge, projection, None, GeneratorFacets::Summaries)?;
            let mut coverage = ContractQueryCoverage::default();
            let mut registry = CatalogTextRegistry::default();
            let observed = project(&mut interpreter, &mut coverage, &mut registry)?;
            assert_eq!(
                coverage.dependencies.forward_records,
                [DISCARDED, RETAINED, 1, 2],
                "both locations, template and broker were physically read"
            );
            let mut transaction = super::transaction(projection, Retention::Summaries);
            let mut output = Projected::default();
            let staged = projection.with_text_registry(&registry);
            interpreter.complete(
                observed,
                &staged,
                true,
                &mut transaction,
                &mut output,
                &mut coverage,
            )?;
            finish::finish(
                projection,
                &BTreeSet::from([OWNER]),
                None,
                transaction,
                &mut output,
                &mut coverage,
                None,
            )?;
            assert!(
                coverage.projection_failures.is_empty(),
                "the generator is complete"
            );
            verify_publication(projection, &output)
        },
    )
}

fn project<'source>(
    interpreter: &mut Interpreter<'_, 'source>,
    coverage: &mut ContractQueryCoverage<'source>,
    registry: &mut CatalogTextRegistry<'source>,
) -> TestResult<ObservedPiece<'source>> {
    let input = interpreter.projection.original();
    let record = interpreter.forge.record(OWNER).ok_or("generator")?;
    let admission = RecordObservation::capture(input, &record)?;
    let tags = interpreter.tags.tree_owner();
    let options = GeneratorProjection {
        role: ExportSourceRole::Selected,
        cancel: None,
        facets: interpreter.facets,
        tags: tags.tree(),
    };
    let [discarded, retained] = places(interpreter.forge)?;
    let prepared = interpreter.dependencies.prepared.clone();
    let provisional = Cell::new(true);
    let partial = Cell::new(0);
    let observed =
        record_read::project_observed(input, &admission, &record.tree()?, options, |attempt| {
            interpreter.resolve(
                &|context, cursor| {
                    if provisional.get() {
                        prepared.require(discarded)?;
                        provisional.set(false);
                    }
                    prepared.require(retained)?;
                    if cursor.is_partial() {
                        partial.set(partial.get() + 1);
                    }
                    let draft = attempt(context, cursor)?;
                    assert_eq!(
                        draft.contracts.len(),
                        if cursor.is_partial() { 1 } else { 3 }
                    );
                    prepared.require(retained)?;
                    Ok(draft)
                },
                registry,
                coverage,
            )
        })?;
    assert_eq!(partial.get(), 2, "resume twice at the third contract");
    Ok(observed)
}

fn verify_publication(
    projection: &CatalogProjection<'_, '_>,
    output: &Projected<'_>,
) -> TestResult {
    assert_eq!(output.summaries.len(), 3, "all generator summaries survive");
    for row in &output.summaries {
        assert_eq!(row.source_record_index, OWNER, "physical generator source");
        assert_eq!(row.handler_index, 0, "source handler");
        assert!(row.guid.value().is_some(), "original contract identity");
        assert!(
            row.guid.origin().source_set_complete(),
            "complete identity evidence"
        );
    }
    let texts = projection.finish_rows()?;
    let mut keys = texts
        .game_texts
        .iter()
        .map(|text| text.key().value().copied())
        .collect::<Vec<_>>();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [Some("@later_name"), Some("@retained"), Some("@shared")],
        "only the final place and distinct titles are public"
    );
    Ok(())
}

#[test]
fn summary_retries_stop_at_the_first_error_or_cancellation() -> TestResult {
    for cancel in [false, true] {
        test_support::with_projection(&database(), |forge, projection| {
            let token = CancelToken::new();
            let mut interpreter =
                Interpreter::new(forge, projection, Some(&token), GeneratorFacets::Summaries)?;
            let prepared = interpreter.dependencies.prepared.clone();
            let [discarded, retained] = places(forge)?;
            let mut coverage = ContractQueryCoverage::default();
            let result = interpreter.resolve(
                &|_, _| {
                    prepared.require(discarded)?;
                    if cancel {
                        token.cancel();
                        prepared.require(retained)?;
                    }
                    Err("first projection error".into())
                },
                &mut CatalogTextRegistry::default(),
                &mut coverage,
            );
            let Err(error) = result else {
                return Err("expected failure after retry".into());
            };
            if cancel {
                assert!(
                    matches!(
                        error.downcast_ref::<CatalogError>(),
                        Some(CatalogError::Cancelled)
                    ),
                    "cancellation during the next preparation"
                );
            } else {
                assert_eq!(
                    error.to_string(),
                    "first projection error",
                    "original failure"
                );
            }
            assert_eq!(
                coverage.dependencies.forward_records,
                [DISCARDED],
                "no subsequent source read"
            );
            assert!(
                projection.finish_rows()?.game_texts.is_empty(),
                "no provisional names"
            );
            Ok(())
        })?;
    }
    Ok(())
}
