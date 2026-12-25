// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selects loadout roots and prepares resolver inputs in catalog order.

use std::num::NonZeroUsize;

use p4kx_assembly::LoadoutRecordCache;

use super::read::{Query, ResolverInputs};
use super::{LoadoutOwnerSelection, LoadoutVisitSummary, scope};
use crate::CatalogError;
use crate::catalog_queries::CatalogRecordSelection;
use crate::loadout::{Wanted, resolution};
use crate::texts::{TextSources, Texts};

pub(super) const fn seed_trees(selection: LoadoutOwnerSelection<'_>) -> bool {
    matches!(
        selection,
        LoadoutOwnerSelection::Records(CatalogRecordSelection::All)
            | LoadoutOwnerSelection::RecordIndices(_)
    )
}

pub(super) fn value_scope<'source>(
    query: &Query<'source>,
    selection: LoadoutOwnerSelection<'_>,
    survey: NonZeroUsize,
) -> Result<(scope::VisitScope, LoadoutRecordCache<'source>), CatalogError> {
    let mut records = ResolverInputs::visit_record_cache(query.forge);
    let mut scope = scope::admit(
        query.forge,
        selection,
        query.cancel,
        survey,
        seed_trees(selection).then_some(&mut records),
    )?
    .selected;
    scope::finish_coverage(&mut scope.owners.coverage);
    Ok((scope, records))
}

pub(super) fn with_ordered_roots<E: From<CatalogError>>(
    query: &Query<'_>,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    deliver: impl FnOnce(
        &ResolverInputs<'_>,
        &Texts<'_>,
        &mut dyn Iterator<Item = Wanted>,
        &mut LoadoutVisitSummary,
    ) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    with_profiled_roots(
        query,
        selection,
        window,
        #[cfg(feature = "verification")]
        None,
        deliver,
    )
}

pub(super) fn with_profiled_roots<E: From<CatalogError>>(
    query: &Query<'_>,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    #[cfg(feature = "verification")] mode: Option<super::profile::SeedMode>,
    deliver: impl FnOnce(
        &ResolverInputs<'_>,
        &Texts<'_>,
        &mut dyn Iterator<Item = Wanted>,
        &mut LoadoutVisitSummary,
    ) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    let mut records = ResolverInputs::visit_record_cache(query.forge);
    #[cfg(feature = "verification")]
    if mode.is_some() {
        let _initial = records.take_read_counts();
    }
    let seed_item_trees = seed_trees(selection);
    #[cfg(feature = "verification")]
    let seed_item_trees = seed_item_trees && mode != Some(super::profile::SeedMode::Disabled);
    let scope::Admission {
        selected,
        has_seeds,
    } = scope::admit(
        query.forge,
        selection,
        query.cancel,
        window,
        seed_item_trees.then_some(&mut records),
    )?;
    let scope::VisitScope {
        owners: scope::Scope { wanted, coverage },
        missing_record_indices,
    } = selected;
    let mut summary = LoadoutVisitSummary {
        coverage,
        missing_record_indices,
        ..LoadoutVisitSummary::new(query)
    };
    if !wanted.is_empty() {
        let locale = TextSources::read_languages(query.archive, &[])?;
        let texts = Texts::parse(&locale)?;
        let inputs = match wanted.len() {
            1 if has_seeds => {
                ResolverInputs::new(query.archive, query.forge).with_record_cache(records)
            }
            1 => ResolverInputs::new(query.archive, query.forge),
            _ => ResolverInputs::for_visit(query.archive, query.forge, records, query.cancel)?
                .with_marker_reuse(query.entry.provenance_mode(), selection),
        };
        let mut ordered = resolution::in_catalog_order(wanted.into_iter()).map(|(_, want)| want);
        deliver(&inputs, &texts, &mut ordered, &mut summary)?;
    }
    summary.availability = query.availability(summary.row_count);
    scope::finish_coverage(&mut summary.coverage);
    Ok(summary)
}
