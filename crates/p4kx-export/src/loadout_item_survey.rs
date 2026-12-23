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
    builders: Vec<TreeBuilder<'source>>,
    pending: Vec<Record<'source>>,
    results: Vec<Result<Admission<'source>, DataForgeError>>,
    items: Vec<Wanted>,
    retain: F,
}

impl<'source, F: FnMut(RecordTree<'source>)> ItemSurvey<'source, F> {
    pub(super) fn new(window: NonZeroUsize, retain: F) -> Self {
        let width = if window == NonZeroUsize::MIN {
            1
        } else {
            window
                .get()
                .min(MAX_SURVEY_WORKERS)
                .min(rayon::current_num_threads())
        };
        Self {
            builders: std::iter::repeat_with(TreeBuilder::new)
                .take(width)
                .collect(),
            pending: Vec::with_capacity(width),
            results: Vec::with_capacity(width),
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
        self.pending.push(record);
        if self.pending.len() == self.builders.len() {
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

        match (self.pending.as_slice(), self.builders.as_mut_slice()) {
            ([], _) => return Ok(()),
            ([record], [builder, ..]) => {
                self.results.push(Admission::read(builder, record, cancel));
            }
            (records, builders) => builders
                .par_iter_mut()
                .zip(records.par_iter())
                .map(|(builder, record)| Admission::read(builder, record, cancel))
                .collect_into_vec(&mut self.results),
        }
        let ordered = self.pending.drain(..).zip(self.results.drain(..));
        for (record, result) in ordered {
            catalog_query_session::checkpoint(cancel)?;
            match result {
                Ok(admission) => {
                    if let Some(tree) = admission.tree {
                        self.items.push(Wanted {
                            record_index: record.index(),
                            guid: CatalogGuid(record.guid()),
                            kind: EntityKind::Item,
                        });
                        (self.retain)(tree);
                    }
                    if admission.incomplete {
                        coverage.incomplete_fields.push(record.index());
                    }
                }
                Err(DataForgeError::ObservationStopped) => return Err(CatalogError::Cancelled),
                Err(_) => coverage.unreadable_bodies.push(record.index()),
            }
        }
        Ok(())
    }
}
