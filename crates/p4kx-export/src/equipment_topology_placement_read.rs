// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForge, DataForgeError, EvidenceStatus};

use super::super::super::loadout_query::read::Query as LoadoutQuery;
use super::{
    Loadout, ResourceNetworkPlacementTables, ResourceTopologyDependency,
    ResourceTopologyPlacementSnapshot, ResourceTopologyPlacementValues, ResourceTopologyRootState,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_v3::resource_topology_projection;
use crate::contract_loadout::EntityKind;
use crate::entity_selection::{self, Selected};
use crate::guid_text::CatalogGuid;
use crate::loadout::Wanted;
use crate::loadout::alignment::direct::DirectAlignment;
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, Kind};

#[path = "equipment_topology_placement_sources.rs"]
mod sources;

pub(super) fn run(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    ship_record_index: u32,
    cancel: Option<&CancelToken>,
) -> Result<ResourceTopologyPlacementSnapshot, CatalogError> {
    let origins = entry.records(archive)?;
    let query = LoadoutQuery {
        archive,
        entry,
        forge,
        cancel,
    };
    let batch = project(
        &query,
        &origins,
        ship_record_index,
        |wanted, input, coverage, alignment| {
            let (mut rows, dependencies) =
                query.resolve_rows(input, wanted.into_iter().collect(), coverage, alignment)?;
            Ok((rows.pop(), dependencies))
        },
        |dependencies, alignment| {
            dependencies.alignment = alignment.dependencies().collect();
        },
    )?;
    let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
    Ok(ResourceTopologyPlacementSnapshot {
        build: archive.build().cloned(),
        root_state: batch.root_state,
        loadout: batch.loadout,
        placements: batch.placements,
        coverage: batch.coverage,
        loadout_dependencies: batch.report,
        declaration_dependencies: batch.declarations,
        source_inventory,
    })
}

pub(super) fn values(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    ship_record_index: u32,
    cancel: Option<&CancelToken>,
) -> Result<ResourceTopologyPlacementValues, CatalogError> {
    let origins = entry.record_values(archive)?;
    let query = LoadoutQuery {
        archive,
        entry,
        forge,
        cancel,
    };
    let batch = project(
        &query,
        &origins,
        ship_record_index,
        |wanted, input, coverage, alignment| {
            let Some(want) = wanted else {
                return Ok((None, None));
            };
            let owner = query.resolve_value_owner(want, input, alignment)?;
            if owner.resolution_error.is_some() || !owner.issues().is_empty() {
                coverage.incomplete_fields.push(owner.record_index);
            }
            Ok((owner.row, owner.resolution_error))
        },
        |_, _| {},
    )?;
    Ok(ResourceTopologyPlacementValues {
        build: archive.build().cloned(),
        ship_record_index,
        root_state: batch.root_state,
        loadout: batch.loadout,
        resolution_error: batch.report,
        placements: batch.placements,
        selection: batch.coverage,
        declaration_failures: batch.declarations,
        evidence: EvidenceStatus::Unassessed,
    })
}

struct PlacementBatch<Report> {
    root_state: ResourceTopologyRootState,
    loadout: Option<Loadout>,
    report: Report,
    placements: ResourceNetworkPlacementTables,
    coverage: CatalogRecordCoverage,
    declarations: Vec<ResourceTopologyDependency>,
}

fn project<Report>(
    query: &LoadoutQuery<'_>,
    origins: &CatalogOrigins,
    ship_record_index: u32,
    resolve: impl FnOnce(
        Option<Wanted>,
        &OriginalCatalogInput<'_, '_>,
        &mut CatalogRecordCoverage,
        &mut DirectAlignment<'_>,
    ) -> Result<(Option<Loadout>, Report), CatalogError>,
    finish: impl FnOnce(&mut Report, &DirectAlignment<'_>),
) -> Result<PlacementBatch<Report>, CatalogError> {
    let forge = query.forge;
    let cancel = query.cancel;
    let input = OriginalCatalogInput::new(forge, origins).with_field_diagnostics();
    let locale = TextSources::read_languages(query.archive, &[])?;
    let texts = Texts::parse(&locale)?;
    let registry = CatalogTextRegistry::default();
    let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::Loadouts);
    let mut alignment = DirectAlignment::new(&projection, cancel);
    let mut coverage = CatalogRecordCoverage::default();
    let (wanted, root_state) = select(forge, ship_record_index, &mut coverage)?;
    let (loadout, mut report) = resolve(wanted, &input, &mut coverage, &mut alignment)?;
    let (originals, root_state) = match &loadout {
        Some(root) => (
            sources::read(root, &mut alignment, cancel)?,
            ResourceTopologyRootState::Resolved,
        ),
        None => (sources::Originals::default(), root_state),
    };
    finish(&mut report, &alignment);
    let placements = resource_topology_projection::project_scoped(
        forge,
        loadout.as_ref(),
        &originals.declarations,
        &originals.resources,
        &alignment.into_topology(),
        &origins.uses,
        cancel,
    )?;
    coverage.incomplete_fields.sort_unstable();
    coverage.incomplete_fields.dedup();
    Ok(PlacementBatch {
        root_state,
        loadout,
        placements,
        coverage,
        report,
        declarations: originals.dependencies,
    })
}

fn select(
    forge: &DataForge<'_>,
    index: u32,
    coverage: &mut CatalogRecordCoverage,
) -> Result<(Option<Wanted>, ResourceTopologyRootState), CatalogError> {
    let Some(record) = forge.record(index) else {
        return Ok((None, ResourceTopologyRootState::MissingRecord));
    };
    match entity_selection::select(&record, None) {
        Ok(Some(Selected::Entity(Kind::Ships))) => Ok((
            Some(Wanted {
                record_index: index,
                guid: CatalogGuid(record.guid()),
                kind: EntityKind::Ship,
            }),
            ResourceTopologyRootState::ResolutionUnavailable,
        )),
        Ok(Some(Selected::Leftover(Kind::Ships))) => {
            coverage.skipped_leftovers += 1;
            Ok((None, ResourceTopologyRootState::NotAdmitted))
        }
        Ok(_) => Ok((None, ResourceTopologyRootState::NotAdmitted)),
        Err(DataForgeError::ObservationStopped) => Err(CatalogError::Cancelled),
        Err(_) => {
            coverage.unreadable_headers.push(index);
            Ok((None, ResourceTopologyRootState::UnreadableHeader))
        }
    }
}
