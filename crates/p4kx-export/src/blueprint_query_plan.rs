// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;
use std::vec::IntoIter;

use p4kx_extraction::{
    CancelToken, CanonicalReadObserver, DataForge, Language, Record, TreeBuilder,
};

use crate::catalog_queries::unlocalized_record_query;
use crate::catalog_queries::unlocalized_record_query::plan::{self, OrderedOwnerPlan, Owner};
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session;
use crate::selection::{self, BlueprintSelection};
use crate::{CatalogError, Kind};

/// Only the first readable owner must be ready before opening the selected locales.
pub(in crate::build::catalog_queries) struct Plan<'source> {
    records: IntoIter<Record<'source>>,
    first: Option<Owner<'source>>,
    trees: TreeBuilder<'source>,
    coverage: CatalogRecordCoverage,
}

impl<'source> Plan<'source> {
    pub(super) fn read(
        forge: &'source DataForge<'source>,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Self, CatalogError> {
        let (records, coverage) =
            OrderedOwnerPlan::select(forge, selection, cancel, |record, coverage| {
                match selection::selects_blueprint(record, None) {
                    Ok(BlueprintSelection::Kept) => return true,
                    Ok(BlueprintSelection::Outside) => {}
                    Ok(BlueprintSelection::Leftover) => coverage.skipped_leftovers += 1,
                    Err(_) => coverage.unreadable_headers.push(record.index()),
                }
                false
            })?
            .into_parts();
        Self::start(records, coverage, cancel, observer)
    }

    pub(in crate::build::catalog_queries) fn pools(
        forge: &'source DataForge<'source>,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Self, CatalogError> {
        let mut records = Vec::new();
        let mut coverage = CatalogRecordCoverage::default();
        selection.for_each(forge, cancel, |record| {
            if unlocalized_record_query::selected(record, Kind::BlueprintPools, &mut coverage) {
                records.push(*record);
            }
            Ok(())
        })?;
        Self::start(records, coverage, cancel, observer)
    }

    fn start(
        records: Vec<Record<'source>>,
        coverage: CatalogRecordCoverage,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Self, CatalogError> {
        let mut trees = TreeBuilder::new();
        trees.set_read_observer(observer);
        let mut plan = Self {
            records: records.into_iter(),
            first: None,
            trees,
            coverage,
        };
        plan.first = plan.next_readable(cancel)?;
        catalog_query_session::checkpoint(cancel)?;
        Ok(plan)
    }

    fn next_readable(
        &mut self,
        cancel: Option<&CancelToken>,
    ) -> Result<Option<Owner<'source>>, CatalogError> {
        for record in self.records.by_ref() {
            catalog_query_session::checkpoint(cancel)?;
            if let Some(owner) = plan::read_owner(&mut self.trees, &record, &mut self.coverage)? {
                return Ok(Some(owner));
            }
        }
        Ok(None)
    }

    pub(in crate::build::catalog_queries) const fn languages<'query>(
        &self,
        requested: &'query [Language],
    ) -> &'query [Language] {
        if self.first.is_some() { requested } else { &[] }
    }

    pub(in crate::build::catalog_queries) fn project<Row>(
        mut self,
        cancel: Option<&CancelToken>,
        mut project: impl FnMut(Owner<'source>, &mut CatalogRecordCoverage) -> Result<Row, CatalogError>,
    ) -> Result<(Vec<Row>, CatalogRecordCoverage), CatalogError> {
        let mut rows = Vec::with_capacity(self.records.len() + usize::from(self.first.is_some()));
        let mut next = self.first.take();
        while let Some(owner) = next {
            catalog_query_session::checkpoint(cancel)?;
            rows.push(project(owner, &mut self.coverage)?);
            next = self.next_readable(cancel)?;
        }
        self.coverage.unreadable_bodies.sort_unstable();
        Ok((rows, self.coverage))
    }
}
