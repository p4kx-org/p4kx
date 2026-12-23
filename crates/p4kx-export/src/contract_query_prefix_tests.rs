// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::BTreeSet;

use p4kx_extraction::CancelToken;

use super::{
    CatalogTextRegistry, ContractQueryCoverage, ExportSourceRole, GeneratorFacets,
    GeneratorProjection, Interpreter, Projected, RecordObservation, Retention, TestResult, finish,
    fixture, project_observed, test_support,
};
use crate::CatalogError;
use crate::missions::record_read::{CandidateCursor, ObservedPiece, Piece};

const SIBLINGS: u32 = 24;
const PREFIX: usize = SIBLINGS as usize + 2;

#[derive(Clone, Copy)]
enum Strategy {
    Restart,
    Resume,
    Cancel,
    Deny,
}

#[test]
fn interrupted_resume_stops_before_the_second_dependency() -> TestResult {
    let bytes = fixture::with_siblings(SIBLINGS).build();
    for strategy in [Strategy::Cancel, Strategy::Deny] {
        test_support::with_projection(&bytes, |forge, projection| {
            let token = CancelToken::new();
            let mut interpreter =
                Interpreter::new(forge, projection, Some(&token), GeneratorFacets::Summaries)?;
            let mut coverage = ContractQueryCoverage::default();
            let result = observe(
                &mut interpreter,
                &mut CatalogTextRegistry::default(),
                &mut coverage,
                strategy,
            );
            if matches!(strategy, Strategy::Cancel) {
                let Err(error) = result else {
                    return Err("expected cancellation on resume".into());
                };
                assert!(matches!(
                    error.downcast_ref::<CatalogError>(),
                    Some(CatalogError::Cancelled)
                ));
            } else {
                let Piece::Failed(failure) = result?.piece else {
                    return Err("expected access failure on resume".into());
                };
                let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
                assert_eq!(failure.reason(), denied.to_string());
            }
            assert_eq!(coverage.dependencies.forward_records, [1]);
            assert!(
                projection.finish_rows()?.game_texts.is_empty(),
                "no provisional names"
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn late_dependencies_preserve_winners_subcontracts_and_coverage() -> TestResult {
    let bytes = fixture::with_siblings(SIBLINGS).build();
    for retention in [Retention::Summaries, Retention::Details] {
        let baseline = projection(&bytes, retention, Strategy::Restart)?;
        let resumed = projection(&bytes, retention, Strategy::Resume)?;
        assert_eq!(baseline, resumed);
    }
    Ok(())
}

fn projection(bytes: &[u8], retention: Retention, strategy: Strategy) -> TestResult<String> {
    let mut snapshot = String::new();
    test_support::with_projection(bytes, |forge, projection| {
        let facets = match retention {
            Retention::Summaries => GeneratorFacets::Summaries,
            Retention::Details => GeneratorFacets::Contracts,
        };
        let mut interpreter = Interpreter::new(forge, projection, None, facets)?;
        let mut coverage = ContractQueryCoverage::default();
        let mut registry = CatalogTextRegistry::default();
        let observed = observe(&mut interpreter, &mut registry, &mut coverage, strategy)?;
        let mut transaction = super::transaction(projection, retention);
        let mut output = Projected::default();
        interpreter.complete(
            observed,
            &projection.with_text_registry(&registry),
            true,
            &mut transaction,
            &mut output,
            &mut coverage,
        )?;
        finish::finish(
            projection,
            &BTreeSet::from([0]),
            None,
            transaction,
            &mut output,
            &mut coverage,
            None,
        )?;
        assert_eq!(
            coverage.projection_failures,
            [] as [crate::CatalogReadFailure<'_>; 0]
        );
        assert_eq!(output.rows.len() + output.summaries.len(), PREFIX + 1);
        snapshot = format!(
            "{:?} {:?} {:?} {:?} {:?} {:?} {coverage:?} {:?}",
            output.rows,
            output.summaries,
            output.location_sets,
            output.item_rewards,
            output.titles,
            output.property_sets,
            projection.finish_rows()?.game_texts,
        );
        Ok(())
    })?;
    Ok(snapshot)
}

fn observe<'source>(
    interpreter: &mut Interpreter<'_, 'source>,
    registry: &mut CatalogTextRegistry<'source>,
    coverage: &mut ContractQueryCoverage<'source>,
    strategy: Strategy,
) -> TestResult<ObservedPiece<'source>> {
    let record = interpreter.forge.record(0).ok_or("generator")?;
    let original = interpreter.projection.original();
    let admission = RecordObservation::capture(original, &record)?;
    let tags = interpreter.tags.tree_owner();
    let options = GeneratorProjection {
        role: ExportSourceRole::Selected,
        cancel: interpreter.cancel,
        facets: interpreter.facets,
        tags: tags.tree(),
    };
    let work = RefCell::new(Vec::new());
    let observed = project_observed(original, &admission, &record.tree()?, options, |attempt| {
        interpreter.resolve(
            &|context, cursor| {
                match strategy {
                    Strategy::Restart => *cursor = CandidateCursor::default(),
                    Strategy::Cancel if cursor.is_partial() => {
                        context.cancel.ok_or("missing cancellation token")?.cancel();
                    }
                    Strategy::Deny if cursor.is_partial() => {
                        return Err(
                            std::io::Error::from(std::io::ErrorKind::PermissionDenied).into()
                        );
                    }
                    _ => {}
                }
                let result = attempt(context, cursor);
                work.borrow_mut().push(cursor.resolved());
                result
            },
            registry,
            coverage,
        )
    })?;
    match strategy {
        Strategy::Restart => assert_eq!(*work.borrow(), [PREFIX, PREFIX, PREFIX + 1]),
        Strategy::Resume => assert_eq!(*work.borrow(), [PREFIX, 0, 1, PREFIX + 1]),
        Strategy::Deny => {
            assert_eq!(*work.borrow(), [PREFIX]);
            return Ok(observed);
        }
        Strategy::Cancel => return Err("cancellation was ignored".into()),
    }
    assert_eq!(coverage.dependencies.forward_records, [1, 2]);
    Ok(observed)
}
