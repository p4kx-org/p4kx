// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;
use std::ops::ControlFlow;

use p4kx_extraction::{CancelToken, DataForgeError, Record, RecordTree, TreeBuilder};

use crate::CatalogError;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_query_session;
use crate::contract_loadout::EntityKind;
use crate::guid_text::CatalogGuid;
use crate::loadout::{PortAdmission, Wanted};

// Each builder holds layout scratch and at most one complete tree until ordered admission.
const MAX_SURVEY_WORKERS: usize = 8;

pub(super) const FLAGS_ONLY: Option<fn(RecordTree<'_>) -> ControlFlow<()>> = None;

struct Admission<'source> {
    tree: Option<RecordTree<'source>>,
    ports: PortAdmission,
}

impl<'source> Admission<'source> {
    fn read(
        trees: &mut TreeBuilder<'source>,
        record: &Record<'source>,
        retain_tree: bool,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, DataForgeError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(DataForgeError::ObservationStopped);
        }
        let tree = trees.build(record)?;
        let ports = PortAdmission::read(&tree);
        Ok(Self {
            tree: (retain_tree && ports.wanted).then_some(tree),
            ports,
        })
    }
}

/// Surveys at most one original Item per worker before committing in physical order.
pub(super) struct ItemSurvey<'source, F> {
    width: usize,
    first: TreeBuilder<'source>,
    builders: Vec<TreeBuilder<'source>>,
    pending: Vec<Record<'source>>,
    results: Vec<Result<Admission<'source>, DataForgeError>>,
    items: Vec<Wanted>,
    retain: Option<F>,
}

impl<'source, F: FnMut(RecordTree<'source>) -> ControlFlow<()>> ItemSurvey<'source, F> {
    pub(super) fn new(window: NonZeroUsize, retain: Option<F>) -> Self {
        Self {
            width: survey_width(window),
            first: TreeBuilder::new(),
            builders: Vec::new(),
            pending: Vec::new(),
            results: Vec::new(),
            items: Vec::new(),
            retain,
        }
    }

    pub(super) fn push(
        &mut self,
        record: Record<'source>,
        coverage: &mut CatalogRecordCoverage,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        if self.width == 1 {
            let result = Admission::read(&mut self.first, &record, self.retain.is_some(), cancel);
            catalog_query_session::checkpoint(cancel)?;
            return admit(record, result, &mut self.items, &mut self.retain, coverage);
        }
        self.pending.push(record);
        if self.pending.len() == self.width {
            self.flush(coverage, cancel)?;
        }
        Ok(())
    }

    pub(super) fn finish(
        mut self,
        coverage: &mut CatalogRecordCoverage,
        cancel: Option<&CancelToken>,
    ) -> Result<Vec<Wanted>, CatalogError> {
        self.flush(coverage, cancel)?;
        Ok(self.items)
    }

    fn flush(
        &mut self,
        coverage: &mut CatalogRecordCoverage,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        use rayon::prelude::*;

        let retain_tree = self.retain.is_some();
        match self.pending.as_slice() {
            [] => return Ok(()),
            [record] => self.results.push(Admission::read(
                &mut self.first,
                record,
                retain_tree,
                cancel,
            )),
            records => {
                self.builders
                    .resize_with(records.len() - 1, TreeBuilder::new);
                rayon::iter::once(&mut self.first)
                    .chain(self.builders.par_iter_mut())
                    .zip(records.par_iter())
                    .map(|(builder, record)| Admission::read(builder, record, retain_tree, cancel))
                    .collect_into_vec(&mut self.results);
            }
        }
        let ordered = self.pending.drain(..).zip(self.results.drain(..));
        for (record, result) in ordered {
            catalog_query_session::checkpoint(cancel)?;
            admit(record, result, &mut self.items, &mut self.retain, coverage)?;
        }
        Ok(())
    }
}

fn admit<'source>(
    record: Record<'source>,
    result: Result<Admission<'source>, DataForgeError>,
    items: &mut Vec<Wanted>,
    retain: &mut Option<impl FnMut(RecordTree<'source>) -> ControlFlow<()>>,
    coverage: &mut CatalogRecordCoverage,
) -> Result<(), CatalogError> {
    match result {
        Ok(admission) => {
            if admission.ports.wanted {
                items.push(Wanted {
                    record_index: record.index(),
                    guid: CatalogGuid(record.guid()),
                    kind: EntityKind::Item,
                });
            }
            if let Some(tree) = admission.tree
                && let Some(offer) = retain
                && offer(tree).is_break()
            {
                *retain = None;
            }
            if admission.ports.incomplete {
                coverage.incomplete_fields.push(record.index());
            }
        }
        Err(DataForgeError::ObservationStopped) => return Err(CatalogError::Cancelled),
        Err(_) => coverage.unreadable_bodies.push(record.index()),
    }
    Ok(())
}

fn survey_width(window: NonZeroUsize) -> usize {
    if window == NonZeroUsize::MIN {
        1
    } else {
        window
            .get()
            .min(MAX_SURVEY_WORKERS)
            .min(rayon::current_num_threads())
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::ops::ControlFlow;

    use p4kx_extraction::{DataForge, RecordTree, TreeBuilder};
    use p4kx_testkit::{
        DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue,
    };
    use rayon::ThreadPoolBuilder;

    use super::{Admission, FLAGS_ONLY, ItemSurvey, MAX_SURVEY_WORKERS, survey_width};
    use crate::catalog_queries::CatalogRecordCoverage;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn incomplete_items() -> Vec<u8> {
        const CONTAINER: &str = "SItemPortContainerComponentParams";
        let mut database = DataForgeBuilder::new()
            .structure(
                TestStruct::new("Item")
                    .array("Components", TestType::StrongPointer(CONTAINER.to_owned())),
            )
            .structure(TestStruct::new(CONTAINER).array("Ports", TestType::Bool));
        for id in 1..=5 {
            let item = TestRecord::new(
                id,
                "Item",
                format!("Item.Test{id}"),
                format!("fixture/{id}.xml"),
            );
            let container = TestInstance::new(CONTAINER)
                .value("Ports", TestValue::Array(vec![TestValue::Bool(true)]));
            database = database.record(item.value(
                "Components",
                TestValue::Array(vec![TestValue::Struct(container)]),
            ));
        }
        database.build()
    }

    #[test]
    fn flags_only_returns_both_port_flags_without_a_tree() -> TestResult {
        let bytes = incomplete_items();
        let forge = DataForge::open(&bytes)?;
        let item = forge.record(0).ok_or("first Item")?;
        let retain_tree = false;
        let result = Admission::read(&mut TreeBuilder::new(), &item, retain_tree, None)?;
        assert!(result.tree.is_none(), "the worker releases the tree");
        assert!(result.ports.wanted, "a port slot admits the Item");
        assert!(result.ports.incomplete, "the port slot has the wrong type");
        Ok(())
    }

    #[test]
    fn stopping_seeds_keeps_order_and_coverage_across_windows() -> TestResult {
        let bytes = incomplete_items();
        let forge = DataForge::open(&bytes)?;
        let pool = ThreadPoolBuilder::new().num_threads(2).build()?;
        for window in [NonZeroUsize::MIN, NonZeroUsize::MAX] {
            let mut offered = Vec::new();
            let mut coverage = CatalogRecordCoverage::default();
            let items = pool.install(|| {
                let mut survey = ItemSurvey::new(
                    window,
                    Some(|tree: RecordTree<'_>| {
                        offered.push(tree.record_index());
                        ControlFlow::Break(())
                    }),
                );
                for record in forge.records() {
                    survey.push(record, &mut coverage, None)?;
                }
                survey.finish(&mut coverage, None)
            })?;
            assert_eq!(
                offered,
                [0],
                "even the rest of the same window skips offers"
            );
            let indices: Vec<_> = items.iter().map(|item| item.record_index).collect();
            assert_eq!(
                indices,
                [0, 1, 2, 3, 4],
                "all physical owners remain ordered"
            );
            assert_eq!(
                coverage.incomplete_fields, indices,
                "every malformed port is reported"
            );
        }
        Ok(())
    }

    #[test]
    fn serial_and_empty_surveys_allocate_no_worker_buffers() {
        for window in [NonZeroUsize::MIN, NonZeroUsize::MAX] {
            let survey = ItemSurvey::new(window, FLAGS_ONLY);
            assert_eq!(survey.builders.capacity(), 0);
            assert_eq!(survey.pending.capacity(), 0);
            assert_eq!(survey.results.capacity(), 0);
        }
    }

    #[test]
    fn survey_respects_the_request_and_available_workers() -> TestResult {
        let two = NonZeroUsize::new(2).ok_or("two workers")?;
        for size in [1, 2, MAX_SURVEY_WORKERS + 1] {
            let pool = ThreadPoolBuilder::new().num_threads(size).build()?;
            pool.install(|| {
                assert_eq!(survey_width(NonZeroUsize::MIN), 1);
                assert_eq!(survey_width(two), size.min(2));
                assert_eq!(
                    survey_width(NonZeroUsize::MAX),
                    size.min(MAX_SURVEY_WORKERS)
                );
            });
        }
        Ok(())
    }
}
