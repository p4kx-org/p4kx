// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{CancelToken, CanonicalReadObserver, DataForge};

use super::CraftingGlobalConfiguration;
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::CatalogRecordSelection;
use crate::catalog_queries::unlocalized_record_query::plan::{self, Plan};
use crate::catalog_queries::values_only::Batch;
use crate::catalog_query_session;
use crate::catalog_v3::crafting_global;
use crate::crafting_records::GLOBALS;
use crate::record_observation::RecordObservation;

pub(super) fn project<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<Batch<'source, CraftingGlobalConfiguration<'source>>, CatalogError> {
    project_observed(forge, origins, selection, cancel, None)
}

pub(super) fn project_observed<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    observer: Option<Arc<dyn CanonicalReadObserver>>,
) -> Result<Batch<'source, CraftingGlobalConfiguration<'source>>, CatalogError> {
    let input = OriginalCatalogInput::new(forge, origins);
    let mut rows = Vec::new();
    let coverage = Plan::visit_with::<CatalogError>(
        forge,
        selection,
        cancel,
        observer,
        |record, _, coverage| Ok(plan::rule_allows(record, GLOBALS, coverage)),
        |owner, coverage| {
            catalog_query_session::checkpoint(cancel)?;
            let admission = RecordObservation::project(&input, &owner.record)?;
            let read = crafting_global::read(&owner.tree, &input, &admission, cancel)?;
            if input.collects_evidence()
                && (!read.complete
                    || read
                        .notes
                        .iter()
                        .any(|note| note.description().issue.blocks_projection()))
            {
                coverage.incomplete_fields.push(owner.record.index());
            }
            rows.push(read.prepared);
            Ok(())
        },
    )?;
    Ok(Batch::unlocalized(
        crafting_global::table(forge, rows),
        coverage,
        (),
    ))
}
