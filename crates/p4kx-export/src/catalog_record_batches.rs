// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{CancelToken, CanonicalReadObserver, DataForge, Record, TreeBuilder};

use super::{component_candidate, entity_candidates, item_selection};
use crate::CatalogError;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session::checkpoint;

pub(in crate::build::catalog_queries) struct BatchedOwners<'source> {
    pub(in crate::build::catalog_queries) records: Vec<Record<'source>>,
    pub(in crate::build::catalog_queries) trees: TreeBuilder<'source>,
    pub(in crate::build::catalog_queries) coverage: CatalogRecordCoverage,
}

impl<'source> BatchedOwners<'source> {
    pub(super) fn select(
        forge: &'source DataForge<'source>,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
        mut admits: impl FnMut(
            &Record<'source>,
            &mut TreeBuilder<'source>,
            &mut CatalogRecordCoverage,
        ) -> Result<bool, CatalogError>,
    ) -> Result<Self, CatalogError> {
        let mut trees = TreeBuilder::new();
        trees.set_read_observer(observer);
        let mut records = Vec::new();
        let mut coverage = CatalogRecordCoverage::default();
        selection.for_each(forge, cancel, |record| {
            checkpoint(cancel)?;
            if admits(record, &mut trees, &mut coverage)? {
                records.push(*record);
            }
            Ok(())
        })?;
        records.sort_unstable_by_key(Record::index);
        Ok(Self {
            records,
            trees,
            coverage,
        })
    }
    pub(in crate::build::catalog_queries) fn read_entities(
        forge: &'source DataForge<'source>,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Self, CatalogError> {
        Self::read_entities_matching(forge, selection, cancel, observer, |_, _| true)
    }

    pub(in crate::build::catalog_queries) fn read_entity_components(
        forge: &'source DataForge<'source>,
        component_types: &[&str],
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Self, CatalogError> {
        let may_match = component_candidate(forge, component_types, cancel)?;
        Self::read_entities_matching(forge, selection, cancel, observer, may_match)
    }

    pub(in crate::build::catalog_queries) fn read_item_components(
        forge: &'source DataForge<'source>,
        component_types: &[&str],
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Self, CatalogError> {
        let selected = item_selection(forge, Some(component_types), cancel)?;
        Self::select(forge, selection, cancel, observer, selected)
    }

    fn read_entities_matching(
        forge: &'source DataForge<'source>,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
        may_match: impl FnMut(&Record<'source>, &mut TreeBuilder<'source>) -> bool,
    ) -> Result<Self, CatalogError> {
        Self::select(
            forge,
            selection,
            cancel,
            observer,
            entity_candidates(forge, None, may_match),
        )
    }
}
