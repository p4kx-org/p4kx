// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;

use p4kx_assembly::LoadoutRecordCache;
use p4kx_extraction::{EvidenceStatus, SourceValueState};

use super::super::read::{Query, ResolverInputs};
use super::super::{LoadoutOwnerSelection, LoadoutValueOwner, loadout_value_visit, roots, scope};
use super::read_scope::{self, ReadRooms};
use super::{
    FacilityInteriorCoverageValues, FacilityPlacementScope, FacilityPlacementValues,
    FacilityValueSummary,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{CatalogRecordCoverage, DatasetAvailability, ValueSelection};
use crate::catalog_query_session;
use crate::catalog_v3::{catalog_entity_configurations, facility_loadout_placements};
use crate::loadout::alignment::direct::DirectAlignment;
use crate::loadout::resolution::{self, Wanted};
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, ExportAccountingError, Kind};

pub(super) fn selected(
    query: &Query<'_>,
    scope: FacilityPlacementScope,
    ship_record_index: u32,
) -> Result<FacilityPlacementValues, CatalogError> {
    let scope::Scope { wanted, coverage } =
        scope::read_ship(query.forge, ship_record_index, query.cancel)?;
    let traversal = Traversal::new(query, scope);
    let mut selected = None;
    let mut rooms = ReadRooms::default();
    if !wanted.is_empty() {
        traversal.visit(
            query,
            wanted,
            ResolverInputs::visit_record_cache(query.forge),
            |ship, read| {
                if selected.replace(ship).is_some() {
                    return Err(ExportAccountingError::ConflictingSourceDatum.into());
                }
                rooms = read;
                Ok::<(), CatalogError>(())
            },
        )?;
    }
    Ok(traversal.snapshot(query, ship_record_index, selected, coverage, rooms))
}

pub(super) fn visit_all<E: From<CatalogError>>(
    query: &Query<'_>,
    scope: FacilityPlacementScope,
    mut visit: impl FnMut(&FacilityPlacementValues) -> Result<(), E>,
) -> Result<FacilityValueSummary, E> {
    let (selected, records) =
        roots::value_scope(query, LoadoutOwnerSelection::Ships, NonZeroUsize::MIN)?;
    let traversal = Traversal::new(query, scope);
    let mut summary = FacilityValueSummary {
        build: query.archive.build().cloned(),
        scope,
        availability: traversal.declared,
        owner_count: selected.owners.wanted.len(),
        placement_count: 0,
        coverage_count: 0,
        ship_selection: ValueSelection::physical(selected.owners.coverage),
        failed_roots: Vec::new(),
        owners_with_issues: 0,
        evidence: EvidenceStatus::Unassessed,
    };
    if summary.owner_count > 0 {
        traversal.visit(query, selected.owners.wanted, records, |ship, rooms| {
            if ship.resolution_error.is_some() {
                summary.failed_roots.push(ship.record_index);
            }
            summary.owners_with_issues += usize::from(!ship.issues().is_empty());
            let snapshot = traversal.snapshot(
                query,
                ship.record_index,
                Some(ship),
                CatalogRecordCoverage::default(),
                rooms,
            );
            visit(&snapshot)?;
            summary.placement_count += snapshot.rows().len();
            summary.coverage_count += snapshot.coverage.rows().len();
            Ok::<(), E>(())
        })?;
    }
    summary.availability = traversal.availability(summary.placement_count);
    Ok(summary)
}

struct Traversal {
    scope: FacilityPlacementScope,
    declared: DatasetAvailability,
}

impl Traversal {
    fn new(query: &Query<'_>, scope: FacilityPlacementScope) -> Self {
        let declared = DatasetAvailability::from_source_declarations(
            query.forge,
            if scope == FacilityPlacementScope::Loadout {
                catalog_entity_configurations::loadout_facility_owner_source_type
            } else {
                facility_loadout_placements::facility_placement_source_type
            },
        );
        Self { scope, declared }
    }

    const fn availability(&self, count: usize) -> DatasetAvailability {
        if count == 0 || matches!(self.scope, FacilityPlacementScope::Loadout) {
            self.declared
        } else {
            DatasetAvailability::Available
        }
    }

    fn visit<'source, E: From<CatalogError>>(
        &self,
        query: &Query<'source>,
        wanted: Vec<Wanted>,
        records: LoadoutRecordCache<'source>,
        mut visit: impl FnMut(LoadoutValueOwner, ReadRooms) -> Result<(), E>,
    ) -> Result<(), E> {
        let locales = TextSources::read_languages(query.archive, &[])?;
        let texts = Texts::parse(&locales)?;
        let inputs = ResolverInputs::for_visit(query.archive, query.forge, records, query.cancel)?;
        let mut path_keys = None;
        for (_, root) in resolution::in_catalog_order(wanted.into_iter()) {
            catalog_query_session::checkpoint(query.cancel)?;
            let origins = query.entry.record_values(query.archive)?;
            let input = OriginalCatalogInput::new(query.forge, &origins).with_field_diagnostics();
            let registry = CatalogTextRegistry::default();
            let projection =
                CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::Loadouts);
            let mut alignment =
                inputs.configure_alignment(DirectAlignment::new(&projection, query.cancel));
            let ship =
                loadout_value_visit::resolve_aligned(query, &inputs, root, &input, &mut alignment)?;
            let rooms = read_scope::read_room_scope(
                query,
                &input,
                Some(root),
                ship.row.as_ref(),
                &mut alignment,
                self.scope,
                &mut path_keys,
            )?;
            catalog_query_session::checkpoint(query.cancel)?;
            visit(ship, rooms)?;
        }
        catalog_query_session::checkpoint(query.cancel)?;
        Ok(())
    }

    fn snapshot(
        &self,
        query: &Query<'_>,
        ship_record_index: u32,
        owner: Option<LoadoutValueOwner>,
        selection: CatalogRecordCoverage,
        rooms: ReadRooms,
    ) -> FacilityPlacementValues {
        let root_state = if owner.is_some() {
            SourceValueState::Present
        } else if selection.unreadable_headers.is_empty() {
            SourceValueState::Absent
        } else {
            SourceValueState::Unreadable
        };
        let loadout_state = if root_state == SourceValueState::Absent
            && self.scope != FacilityPlacementScope::Loadout
            && crate::export_archive_health::inventory(query.archive).is_some()
        {
            SourceValueState::Unreadable
        } else {
            root_state
        };
        let mut coverage = FacilityInteriorCoverageValues {
            build: query.archive.build().cloned(),
            ship_record_index,
            scope: self.scope,
            root_state,
            loadout_state,
            loadout_selection: ValueSelection::physical(selection),
            resolution_error: None,
            loadout_issues: Vec::new(),
            room_read_failures: rooms.dependencies,
            rows: rooms.coverage,
            evidence: EvidenceStatus::Unassessed,
        };
        if let Some(ship) = owner {
            coverage.resolution_error = ship.resolution_error;
            if let Some(row) = ship.row {
                coverage.loadout_issues = row.issues;
            } else {
                coverage.loadout_state = SourceValueState::Unreadable;
            }
        }
        FacilityPlacementValues {
            availability: self.availability(rooms.placements.rows.len()),
            rows: rooms.placements.rows,
            configuration_read_failures: rooms.placements.dependencies,
            coverage,
            evidence: EvidenceStatus::Unassessed,
        }
    }
}
