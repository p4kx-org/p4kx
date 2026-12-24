// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;

use p4kx_extraction::{CancelToken, DataForgeError, Record, RecordTree, TreeBuilder};

use crate::CatalogError;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_query_session;
use crate::contract_loadout::EntityKind;
use crate::guid_text::CatalogGuid;
use crate::loadout::{PortAdmission, Wanted};

// Each builder holds layout scratch and at most one complete tree until ordered admission.
const MAX_SURVEY_WORKERS: usize = 8;

struct Admission<'source> {
    tree: Option<RecordTree<'source>>,
    incomplete: bool,
}

impl<'source> Admission<'source> {
    fn read(
        trees: &mut TreeBuilder<'source>,
        record: &Record<'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, DataForgeError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(DataForgeError::ObservationStopped);
        }
        let tree = trees.build(record)?;
        let admission = PortAdmission::read(&tree);
        Ok(Self {
            tree: admission.wanted.then_some(tree),
            incomplete: admission.incomplete,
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
    retain: F,
}

impl<'source, F: FnMut(RecordTree<'source>)> ItemSurvey<'source, F> {
    pub(super) fn new(window: NonZeroUsize, retain: F) -> Self {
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
            let result = Admission::read(&mut self.first, &record, cancel);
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

        match self.pending.as_slice() {
            [] => return Ok(()),
            [record] => self
                .results
                .push(Admission::read(&mut self.first, record, cancel)),
            records => {
                self.builders
                    .resize_with(records.len() - 1, TreeBuilder::new);
                rayon::iter::once(&mut self.first)
                    .chain(self.builders.par_iter_mut())
                    .zip(records.par_iter())
                    .map(|(builder, record)| Admission::read(builder, record, cancel))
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
    retain: &mut impl FnMut(RecordTree<'source>),
    coverage: &mut CatalogRecordCoverage,
) -> Result<(), CatalogError> {
    match result {
        Ok(admission) => {
            if let Some(tree) = admission.tree {
                items.push(Wanted {
                    record_index: record.index(),
                    guid: CatalogGuid(record.guid()),
                    kind: EntityKind::Item,
                });
                retain(tree);
            }
            if admission.incomplete {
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

    use rayon::ThreadPoolBuilder;

    use super::{ItemSurvey, MAX_SURVEY_WORKERS, survey_width};

    #[test]
    fn serial_and_empty_surveys_allocate_no_worker_buffers() {
        for window in [NonZeroUsize::MIN, NonZeroUsize::MAX] {
            let survey = ItemSurvey::new(window, drop);
            assert_eq!(survey.builders.capacity(), 0);
            assert_eq!(survey.pending.capacity(), 0);
            assert_eq!(survey.results.capacity(), 0);
        }
    }

    #[test]
    fn survey_respects_the_request_and_available_workers() -> Result<(), Box<dyn std::error::Error>>
    {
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
