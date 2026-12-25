// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;
use std::vec::IntoIter;

use p4kx_extraction::{
    CancelToken, CanonicalReadObserver, DataForge, DataForgeError, Language, Record, TreeBuilder,
};

use super::Owner;
use crate::CatalogError;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session::checkpoint;
use crate::guid_text::{CatalogGuid, sort_by_guid};
use crate::selection::KindRule;

pub(in crate::build::catalog_queries) struct OrderedOwnerPlan<'source> {
    records: Vec<Record<'source>>,
    coverage: CatalogRecordCoverage,
}

impl<'source> OrderedOwnerPlan<'source> {
    pub(in crate::build::catalog_queries) fn select(
        forge: &'source DataForge<'source>,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        mut selected: impl FnMut(&Record<'source>, &mut CatalogRecordCoverage) -> bool,
    ) -> Result<Self, CatalogError> {
        let mut records = Vec::new();
        let mut coverage = CatalogRecordCoverage::default();
        selection.for_each(forge, cancel, |record| {
            checkpoint(cancel)?;
            if selected(record, &mut coverage) {
                records.push(*record);
            }
            Ok(())
        })?;
        sort_by_guid(&mut records, |record| CatalogGuid(record.guid()));
        Ok(Self { records, coverage })
    }

    pub(in crate::build::catalog_queries) fn records(&self) -> &[Record<'source>] {
        &self.records
    }

    pub(in crate::build::catalog_queries) fn into_parts(
        self,
    ) -> (Vec<Record<'source>>, CatalogRecordCoverage) {
        (self.records, self.coverage)
    }

    pub(in crate::build::catalog_queries) fn project<Row>(
        self,
        cancel: Option<&CancelToken>,
        mut project: impl FnMut(Owner<'source>, &mut CatalogRecordCoverage) -> Result<Row, CatalogError>,
    ) -> Result<(Vec<Row>, CatalogRecordCoverage), CatalogError> {
        let mut rows = Vec::with_capacity(self.records.len());
        let coverage = self.visit::<CatalogError>(cancel, |owner, coverage| {
            rows.push(project(owner, coverage)?);
            Ok(())
        })?;
        Ok((rows, coverage))
    }

    pub(in crate::build::catalog_queries) fn visit<E: From<CatalogError>>(
        self,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(Owner<'source>, &mut CatalogRecordCoverage) -> Result<(), E>,
    ) -> Result<CatalogRecordCoverage, E> {
        let Self {
            records,
            mut coverage,
        } = self;
        let mut trees = TreeBuilder::new();
        for record in records {
            checkpoint(cancel)?;
            if let Some(owner) = read_owner(&mut trees, &record, &mut coverage)? {
                checkpoint(cancel)?;
                visit(owner, &mut coverage)?;
            }
        }
        // Coverage follows physical Record order, independent of row ordering.
        coverage.unreadable_bodies.sort_unstable();
        Ok(coverage)
    }
}

pub(in crate::build::catalog_queries) fn rule_allows(
    record: &Record<'_>,
    rule: KindRule,
    coverage: &mut CatalogRecordCoverage,
) -> bool {
    let path = record.record_path();
    if path.as_ref().is_ok_and(|path| !rule.matches_path(path)) {
        return false;
    }
    match record.type_name() {
        Ok(source_type) if source_type != rule.type_name => false,
        Ok(_) if path.is_ok() => true,
        _ => {
            coverage.unreadable_headers.push(record.index());
            false
        }
    }
}

pub(in crate::build::catalog_queries) fn read_owner<'source>(
    trees: &mut TreeBuilder<'source>,
    record: &Record<'source>,
    coverage: &mut CatalogRecordCoverage,
) -> Result<Option<Owner<'source>>, CatalogError> {
    match trees.build(record) {
        Ok(tree) => Ok(Some(Owner {
            record: *record,
            tree,
        })),
        Err(DataForgeError::ObservationStopped) => Err(CatalogError::Cancelled),
        Err(_) => {
            coverage.unreadable_bodies.push(record.index());
            Ok(None)
        }
    }
}

/// Only the first readable owner must be ready before opening the selected locales.
pub(in crate::build::catalog_queries) struct LocalizedOwners<'source> {
    records: IntoIter<Record<'source>>,
    first: Option<Owner<'source>>,
    trees: TreeBuilder<'source>,
    coverage: CatalogRecordCoverage,
}

impl<'source> LocalizedOwners<'source> {
    pub(in crate::build::catalog_queries) fn start(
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
        checkpoint(cancel)?;
        Ok(plan)
    }

    fn next_readable(
        &mut self,
        cancel: Option<&CancelToken>,
    ) -> Result<Option<Owner<'source>>, CatalogError> {
        for record in self.records.by_ref() {
            checkpoint(cancel)?;
            if let Some(owner) = read_owner(&mut self.trees, &record, &mut self.coverage)? {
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
        self,
        cancel: Option<&CancelToken>,
        mut project: impl FnMut(Owner<'source>, &mut CatalogRecordCoverage) -> Result<Row, CatalogError>,
    ) -> Result<(Vec<Row>, CatalogRecordCoverage), CatalogError> {
        let mut rows = Vec::with_capacity(self.records.len() + usize::from(self.first.is_some()));
        let coverage = self.visit(cancel, |owner, coverage| {
            rows.push(project(owner, coverage)?);
            Ok(())
        })?;
        Ok((rows, coverage))
    }

    pub(in crate::build::catalog_queries) fn visit(
        mut self,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(Owner<'source>, &mut CatalogRecordCoverage) -> Result<(), CatalogError>,
    ) -> Result<CatalogRecordCoverage, CatalogError> {
        let mut next = self.first.take();
        while let Some(owner) = next {
            checkpoint(cancel)?;
            visit(owner, &mut self.coverage)?;
            next = self.next_readable(cancel)?;
        }
        self.coverage.unreadable_bodies.sort_unstable();
        Ok(self.coverage)
    }
}
