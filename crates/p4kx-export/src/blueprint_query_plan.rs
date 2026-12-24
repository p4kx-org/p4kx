// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{CancelToken, CanonicalReadObserver, DataForge};

use crate::catalog_queries::unlocalized_record_query;
use crate::catalog_queries::unlocalized_record_query::plan::OrderedOwnerPlan;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::selection::{self, BlueprintSelection};
use crate::{CatalogError, Kind};

pub(in crate::build::catalog_queries) use crate::catalog_queries::unlocalized_record_query::plan::LocalizedOwners as Plan;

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
}
