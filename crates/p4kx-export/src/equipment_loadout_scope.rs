// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;
use std::ops::ControlFlow;

use p4kx_assembly::LoadoutRecordCache;
use p4kx_extraction::{CancelToken, DataForge, Record, RecordTree};

use super::item_survey::{FLAGS_ONLY, ItemSurvey};
use crate::catalog_queries::record_selection::RecordVisit;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session::checkpoint;
use crate::contract_loadout::EntityKind;
use crate::entity_selection::{self, Selected};
use crate::guid_text::CatalogGuid;
use crate::loadout::Wanted;
use crate::{CatalogError, Kind};

/// Selects the physical roots of a resolved Loadout visit.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum LoadoutOwnerSelection<'records> {
    /// Selects Ship and Item roots by the ordinary Catalog Record policy.
    Records(CatalogRecordSelection),
    /// Selects all admitted Ship roots and their reached dependencies.
    Ships,
    /// Selects each supplied physical Record index once.
    RecordIndices(&'records [u32]),
}

pub(super) struct Scope {
    pub(super) wanted: Vec<Wanted>,
    pub(super) coverage: CatalogRecordCoverage,
}

pub(super) struct VisitScope {
    pub(super) owners: Scope,
    pub(super) missing_record_indices: Vec<u32>,
}

#[derive(Clone, Copy)]
enum RootKinds {
    ShipsAndItems,
    Ships,
}

impl RootKinds {
    const fn entity_kind(self, kind: Kind) -> Option<EntityKind> {
        match kind {
            Kind::Ships => Some(EntityKind::Ship),
            Kind::Items if matches!(self, Self::ShipsAndItems) => Some(EntityKind::Item),
            _ => None,
        }
    }
}

pub(super) fn read(
    forge: &DataForge<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<Scope, CatalogError> {
    Ok(read_visit(forge, LoadoutOwnerSelection::Records(selection), cancel)?.owners)
}

pub(super) fn read_visit(
    forge: &DataForge<'_>,
    selection: LoadoutOwnerSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<VisitScope, CatalogError> {
    read_windowed(forge, selection, cancel, NonZeroUsize::MIN, FLAGS_ONLY)
}

pub(super) struct Admission {
    pub(super) selected: VisitScope,
    pub(super) has_seeds: bool,
}

pub(super) fn admit<'source>(
    forge: &'source DataForge<'source>,
    selection: LoadoutOwnerSelection<'_>,
    cancel: Option<&CancelToken>,
    window: NonZeroUsize,
    records: Option<&mut LoadoutRecordCache<'source>>,
) -> Result<Admission, CatalogError> {
    let mut has_seeds = false;
    let seeded = &mut has_seeds;
    let retain = records.and_then(|cache| {
        cache.has_seed_capacity().then_some(move |tree| {
            *seeded |= cache.try_seed(tree);
            if cache.has_seed_capacity() {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        })
    });
    let selected = read_windowed(forge, selection, cancel, window, retain)?;
    Ok(Admission {
        selected,
        has_seeds,
    })
}

fn read_windowed<'source>(
    forge: &'source DataForge<'source>,
    selection: LoadoutOwnerSelection<'_>,
    cancel: Option<&CancelToken>,
    window: NonZeroUsize,
    retain_item_tree: Option<impl FnMut(RecordTree<'source>) -> ControlFlow<()>>,
) -> Result<VisitScope, CatalogError> {
    let kinds = match selection {
        LoadoutOwnerSelection::Ships => RootKinds::Ships,
        _ => RootKinds::ShipsAndItems,
    };
    let mut coverage = CatalogRecordCoverage::default();
    let mut ships = Vec::new();
    let mut items = ItemSurvey::new(window, retain_item_tree);
    let missing_record_indices = visit_records(forge, selection, cancel, |record| {
        checkpoint(cancel)?;
        let Some(kind) = classify(record, kinds, &mut coverage) else {
            return Ok(());
        };
        match kind {
            EntityKind::Ship => ships.push(Wanted {
                record_index: record.index(),
                guid: CatalogGuid(record.guid()),
                kind,
            }),
            EntityKind::Item => items.push(*record, &mut coverage, cancel)?,
        }
        Ok(())
    })?;
    ships.extend(items.finish(&mut coverage, cancel)?);
    Ok(VisitScope {
        owners: Scope {
            wanted: ships,
            coverage,
        },
        missing_record_indices,
    })
}

fn visit_records<'source>(
    forge: &'source DataForge<'_>,
    selection: LoadoutOwnerSelection<'_>,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&Record<'source>) -> Result<(), CatalogError>,
) -> Result<Vec<u32>, CatalogError> {
    let mut missing = Vec::new();
    let records = match selection {
        LoadoutOwnerSelection::Records(selection) => selection.into(),
        LoadoutOwnerSelection::Ships => CatalogRecordSelection::All.into(),
        LoadoutOwnerSelection::RecordIndices(indices) => RecordVisit::Indices {
            indices: indices.into(),
            missing: &mut missing,
        },
    };
    records.try_for_each(forge, cancel, visit)?;
    Ok(missing)
}

pub(super) fn finish_coverage(coverage: &mut CatalogRecordCoverage) {
    coverage.incomplete_fields.sort_unstable();
    coverage.incomplete_fields.dedup();
}

pub(super) fn read_ship(
    forge: &DataForge<'_>,
    index: u32,
    cancel: Option<&CancelToken>,
) -> Result<Scope, CatalogError> {
    checkpoint(cancel)?;
    let mut coverage = CatalogRecordCoverage::default();
    let wanted = forge
        .record(index)
        .and_then(|record| {
            (classify(&record, RootKinds::ShipsAndItems, &mut coverage) == Some(EntityKind::Ship))
                .then(|| Wanted {
                    record_index: record.index(),
                    guid: CatalogGuid(record.guid()),
                    kind: EntityKind::Ship,
                })
        })
        .into_iter()
        .collect();
    Ok(Scope { wanted, coverage })
}

fn classify(
    record: &Record<'_>,
    kinds: RootKinds,
    coverage: &mut CatalogRecordCoverage,
) -> Option<EntityKind> {
    let selection = match kinds {
        RootKinds::Ships => {
            entity_selection::select_family_observed(record, Kind::Ships, |_, _| {})
        }
        RootKinds::ShipsAndItems => record.type_name().and_then(|kind| {
            if kind == p4kx_assembly::ENTITY_TYPE {
                entity_selection::select(record, None)
            } else {
                Ok(None)
            }
        }),
    };
    match selection {
        Ok(Some(Selected::Entity(kind))) => kinds.entity_kind(kind),
        Ok(Some(Selected::Leftover(kind))) if kinds.entity_kind(kind).is_some() => {
            coverage.skipped_leftovers += 1;
            None
        }
        Err(_) => {
            coverage.unreadable_headers.push(record.index());
            None
        }
        Ok(_) => None,
    }
}

#[cfg(test)]
#[path = "equipment_loadout_scope_tests.rs"]
mod tests;
