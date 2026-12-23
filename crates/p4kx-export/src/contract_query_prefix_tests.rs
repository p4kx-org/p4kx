// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::BTreeSet;

use super::{
    CatalogTextRegistry, ContractQueryCoverage, ExportSourceRole, GeneratorFacets,
    GeneratorProjection, Interpreter, Projected, RecordObservation, Retention, TestResult, finish,
    fixture, project_observed, test_support,
};
use crate::missions::record_read::{CandidateCursor, ObservedPiece};

const SIBLINGS: u32 = 24;
const PREFIX: usize = SIBLINGS as usize + 2;

#[derive(Clone, Copy)]
enum Strategy {
    Restart,
    Resume,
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
            "{:?} {:?} {:?} {:?} {coverage:?} {:?}",
            output.rows,
            output.summaries,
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
        cancel: None,
        facets: interpreter.facets,
        tags: tags.tree(),
    };
    let work = RefCell::new(Vec::new());
    let observed = project_observed(original, &admission, &record.tree()?, options, |attempt| {
        interpreter.resolve(
            &|context, cursor| {
                if matches!(strategy, Strategy::Restart) {
                    *cursor = CandidateCursor::default();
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
    }
    assert_eq!(coverage.dependencies.forward_records, [1, 2]);
    Ok(observed)
}
