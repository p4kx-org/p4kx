// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;
use std::vec::IntoIter;

use p4kx_extraction::{CancelToken, CanonicalReadObserver, DataForge, Record, TreeBuilder};

use super::rows::Family;
use crate::build::catalog_queries::unlocalized_record_query::{self, plan};
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session::checkpoint;
use crate::guid_text::CatalogGuid;
use crate::{CatalogError, Kind};

use plan::{BatchedOwners, OrderedOwnerPlan, Owner, Plan};

pub(super) const OWNER_GROUP_SIZE: usize = 32;

pub(super) struct OwnerGroups<'source> {
    pending: PendingOwners<'source>,
    trees: TreeBuilder<'source>,
    pub(super) coverage: CatalogRecordCoverage,
}

enum PendingOwners<'source> {
    Prepared(Vec<Owner<'source>>),
    Records(IntoIter<Record<'source>>),
}

impl<'source> OwnerGroups<'source> {
    pub(super) fn all(
        forge: &'source DataForge<'source>,
        kind: Kind,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        Self::ordered(forge, kind, CatalogRecordSelection::All, cancel, None)
    }

    pub(super) fn ordered(
        forge: &'source DataForge<'source>,
        kind: Kind,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        observer: Option<Arc<dyn CanonicalReadObserver>>,
    ) -> Result<Self, CatalogError> {
        if observer.is_some() {
            return Plan::read(forge, kind, selection, cancel, observer).map(Self::prepared);
        }
        let (records, coverage) =
            OrderedOwnerPlan::select(forge, selection, cancel, |record, coverage| {
                unlocalized_record_query::selected(record, kind, coverage)
            })?
            .into_parts();
        Ok(Self::batched(BatchedOwners {
            records,
            trees: TreeBuilder::new(),
            coverage,
        }))
    }

    pub(super) fn batched(plan: BatchedOwners<'source>) -> Self {
        Self {
            pending: PendingOwners::Records(plan.records.into_iter()),
            trees: plan.trees,
            coverage: plan.coverage,
        }
    }

    pub(super) fn prepared(mut plan: Plan<'source>) -> Self {
        plan.owners.sort_by_cached_key(|owner| {
            (
                CatalogGuid(owner.record.guid()).text(),
                owner.record.index(),
            )
        });
        Self::in_order(plan)
    }

    pub(super) fn by_index(mut plan: Plan<'source>) -> Self {
        plan.owners
            .sort_unstable_by_key(|owner| owner.record.index());
        Self::in_order(plan)
    }

    fn in_order(plan: Plan<'source>) -> Self {
        Self {
            pending: PendingOwners::Prepared(plan.owners),
            trees: TreeBuilder::new(),
            coverage: plan.coverage,
        }
    }

    pub(super) fn needs_languages(
        &mut self,
        forge: &'source DataForge<'source>,
        family: Family,
        cancel: Option<&CancelToken>,
    ) -> Result<bool, CatalogError> {
        if !matches!(family, Family::Facilities) {
            return Ok(true);
        }
        // A Medical Bed may first occur after several groups of unrelated facilities.
        let types = crate::catalog_v3::catalog_facility::LOCALIZED_TYPES;
        let (records, owners): (&[_], &[_]) = match &self.pending {
            PendingOwners::Records(records) => (records.as_slice(), &[]),
            PendingOwners::Prepared(owners) => (&[], owners.as_slice()),
        };
        let mut candidate = plan::component_candidate(forge, types, cancel)?;
        for record in records
            .iter()
            .chain(owners.iter().map(|owner| &owner.record))
        {
            checkpoint(cancel)?;
            if candidate(record, &mut self.trees) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) const fn is_batched(&self) -> bool {
        matches!(&self.pending, PendingOwners::Records(_))
    }

    pub(super) fn fill(
        &mut self,
        owners: &mut Vec<Owner<'source>>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        match &mut self.pending {
            PendingOwners::Prepared(prepared) => std::mem::swap(owners, prepared),
            PendingOwners::Records(records) => {
                while owners.is_empty() && !records.as_slice().is_empty() {
                    for record in records.by_ref().take(OWNER_GROUP_SIZE) {
                        checkpoint(cancel)?;
                        if let Some(owner) =
                            plan::read_owner(&mut self.trees, &record, &mut self.coverage)?
                        {
                            owners.push(owner);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> CatalogRecordCoverage {
        self.coverage.unreadable_bodies.sort_unstable();
        self.coverage
    }
}
