// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::read::{LoadoutCoverage, Query, ResolverInputs};
use super::{LoadoutOwnerSelection, LoadoutVisitSummary, scope, visit};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::equipment::read;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session::checkpoint;
use crate::default_mount_editability::DefaultMountIndex;
use crate::loadout::ledger::MountFlagCapture;
use crate::loadout::{Wanted, resolution};
use crate::texts::{TextSources, Texts};

pub(in crate::build::catalog_queries::equipment) fn survey<'source>(
    items: &read::Query<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
) -> Result<(DefaultMountIndex, LoadoutVisitSummary), CatalogError> {
    let query = Query {
        archive: items.archive,
        entry: items.entry,
        forge: items.forge,
        cancel: items.cancel,
    };
    let mut summary = LoadoutVisitSummary::new(&query);
    let mut mounts = DefaultMountIndex::for_provenance(input.origins().uses.provenance_mode());
    let admission = visit_fleet(
        &query,
        MountFlagCapture::OriginalAndNormalized,
        |inputs, texts, want| {
            // All contributing markers must belong to the same source registry as the Item identity.
            let owner = visit::project_owner(
                &query,
                inputs,
                texts,
                want,
                LoadoutCoverage::Strict(&mut summary.coverage),
                input,
                |_, _, owner| Ok(owner),
            )?;
            summary.record_owner(owner.row.is_some(), &owner.dependencies);
            if let Some(row) = owner.row {
                mounts.observe_selected(&row, |record, guid| match items.selection {
                    CatalogRecordSelection::All => true,
                    CatalogRecordSelection::RecordIndex(index) => record == index,
                    CatalogRecordSelection::Guid(selected) => guid.get() == selected,
                })?;
            }
            Ok::<_, CatalogError>(())
        },
    )?;
    summary.finish_ship_roots(&query, admission);
    Ok((mounts, summary))
}

pub(super) fn visit_ship_roots<E: From<CatalogError>>(
    query: &Query<'_>,
    visit: impl FnMut(&ResolverInputs<'_>, &Texts<'_>, Wanted) -> Result<(), E>,
) -> Result<CatalogRecordCoverage, E> {
    visit_fleet(query, MountFlagCapture::Normalized, visit)
}

fn visit_fleet<E: From<CatalogError>>(
    query: &Query<'_>,
    mount_flags: MountFlagCapture,
    mut visit: impl FnMut(&ResolverInputs<'_>, &Texts<'_>, Wanted) -> Result<(), E>,
) -> Result<CatalogRecordCoverage, E> {
    let scope::VisitScope {
        owners: scope::Scope { wanted, coverage },
        ..
    } = scope::read_visit(
        query.forge,
        LoadoutOwnerSelection::Ships,
        query.cancel,
        drop,
    )?;
    if wanted.is_empty() {
        return Ok(coverage);
    }
    let locale = TextSources::read_languages(query.archive, &[])?;
    let texts = Texts::parse(&locale)?;
    let mut inputs = if wanted.len() == 1 {
        ResolverInputs::new(query.archive, query.forge)
    } else {
        ResolverInputs::for_visit(
            query.archive,
            query.forge,
            ResolverInputs::visit_record_cache(query.forge),
            query.cancel,
        )?
    };
    inputs.mount_flags = mount_flags;
    for (_, want) in resolution::in_catalog_order(wanted.into_iter()) {
        checkpoint(query.cancel)?;
        visit(&inputs, &texts, want)?;
    }
    Ok(coverage)
}
