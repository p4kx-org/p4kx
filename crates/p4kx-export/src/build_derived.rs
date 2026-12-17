// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::sync::Arc;

use p4kx_assembly::{ArchiveFiles, Entities};
use p4kx_extraction::{CancelToken, DataForge, Guid};

use crate::broker_entry_read::BrokerEntries;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::industry_modules::crafter_host_projection::{self, CrafterHost};
use crate::catalog_v3::tag_catalog::{CapturedTags, TagConsumers, TagDependencies};
use crate::collected::Collected;
use crate::contract_loadout::EntityKind;
use crate::contract_template_read::ContractTemplates;
use crate::crafting_warning::CraftingWarning;
use crate::loadout::{Wanted, loadouts};
use crate::missions;
use crate::options::{CatalogRun, CatalogStage};
use crate::paint::{is_paint, paints};
use crate::{CatalogError, CatalogOptions, Kind, LoadoutSummary, PaintSummary};

/// The captured tag inputs used by the mission projection.
pub(crate) struct MissionTags<'context, 'source> {
    context: CapturedTags<'context, 'source>,
    dependencies: Option<TagDependencies<'source>>,
}

/// Reads original tags and applies their rows and diagnostics to the catalog.
pub(crate) fn add_tags<'context, 'source>(
    forge: &'source DataForge<'source>,
    input: &'context OriginalCatalogInput<'context, 'source>,
    options: &CatalogOptions<'_>,
    collected: &mut Collected<'source>,
) -> Result<
    (
        MissionTags<'context, 'source>,
        Option<TagDependencies<'source>>,
    ),
    CatalogError,
> {
    let consumers = TagConsumers {
        contracts: crate::mission_index::MissionIndex::needs_index(
            forge,
            options.filter,
            options.cancel,
        )?,
        paints: collected.items.iter().any(is_paint),
    };
    let tags = crate::catalog_v3::tag_catalog::read(forge, input, options.cancel, consumers)?;
    collected.tags = tags.rows;
    collected.ledger.merge(tags.ledger);
    collected.add_failures(tags.failures);
    Ok((
        MissionTags {
            context: tags.context,
            dependencies: tags.dependencies,
        },
        tags.paint_dependencies,
    ))
}

/// Reads the contracts and sub contracts into `collected`.
pub(crate) fn add_contracts<'f>(
    forge: &'f DataForge<'f>,
    projection: &CatalogProjection<'_, 'f>,
    tags: MissionTags<'_, 'f>,
    run: CatalogRun<'_, '_>,
    collected: &mut Collected<'f>,
) -> Result<(), CatalogError> {
    let missions = missions::read(
        forge,
        projection,
        (&tags.context, tags.dependencies),
        &collected.starmap_objects,
        run,
    )?;
    collected.ledger.merge(missions.ledger);
    collected.add_contracts(missions.contracts, missions.skipped, missions.failures);
    collected.contract_generators = missions.generators;
    collected.local_contract_generators =
        crate::catalog_v3::mission_sources::local_contract_generator_configuration::table(
            forge,
            missions.local_generators,
        );
    collected.contract_scenario_requirements = missions.scenario_requirements;
    collected.mission_property_sets = missions.property_sets.publish(
        &projection.for_kind(Kind::MissionPropertySets),
        run.options.cancel,
    )?;
    let ContractTemplates {
        read,
        definitions,
        pools: template_pools,
        mut configurations,
        unknowns,
    } = missions.siblings.contract_templates;
    let BrokerEntries {
        read: broker_read,
        pools: broker_pools,
        definitions: broker_definitions,
        flows: broker_flows,
        properties: broker_properties,
    } = missions.siblings.broker_entries;
    let mut pools = missions.pools;
    pools.merge(template_pools);
    pools.merge(broker_pools);
    collected.add_spawns(
        missions.siblings.location_templates,
        pools,
        projection,
        run.options.cancel,
    )?;
    collected.add_broker_entries(broker_read, broker_definitions);
    configurations.flows.extend(broker_flows);
    configurations.properties.extend(broker_properties);
    collected.add_contract_templates(read, definitions, configurations, unknowns)
}

/// Derives the paints of `collected`, warns about unreadable vehicle files and returns the counts.
///
/// # Errors
///
/// Returns [`CatalogError::Cancelled`] once `cancel` is cancelled.
pub(crate) fn add_paints<'f>(
    context: &MissionTags<'_, 'f>,
    tags: Option<TagDependencies<'f>>,
    collected: &mut Collected<'f>,
    cancel: Option<&CancelToken>,
) -> Result<PaintSummary, CatalogError> {
    let derived = paints(
        &context.context,
        tags,
        &collected.items,
        &collected.vehicles,
        &collected.ledger,
        cancel,
    )?;
    collected.ledger.merge(derived.ledger);
    collected.add_failures(derived.failures);
    collected.paints = derived.list;
    let count = derived.summary.unreadable_vehicles;
    if count > 0 {
        let details = derived.unreadable_files;
        let warning = CraftingWarning::UnreadableVehicleFiles { count, details };
        collected.warnings.push(warning);
    }
    Ok(derived.summary)
}

/// Resolves the Default Loadout of every ship and of every item that may have ports, stores the
/// loadouts in `collected` and returns the counts.
pub(crate) fn add_loadouts<'f>(
    files: &ArchiveFiles<'_>,
    entities: &Arc<Entities<'f>>,
    collected: &mut Collected<'f>,
    input: &OriginalCatalogInput<'_, 'f>,
    run: CatalogRun<'_, '_>,
) -> Result<(LoadoutSummary, CatalogTable<CrafterHost>), CatalogError> {
    let cancel = run.options.cancel;
    let port_items = std::mem::take(&mut collected.port_items);
    let wanted = collected
        .ships
        .iter()
        .map(|ship| Wanted {
            record_index: ship.source_record_index,
            guid: ship.identity.guid,
            kind: EntityKind::Ship,
        })
        .chain(port_items);
    let known: HashSet<Guid> = collected
        .items
        .iter()
        .map(|item| item.identity.guid.0)
        .chain(collected.ships.iter().map(|ship| ship.identity.guid.0))
        .collect();
    let mut built = loadouts(
        files,
        entities,
        wanted,
        &known,
        &mut crate::loadout::SelectedSources {
            ledger: &collected.ledger,
            alignment: &collected.entity_configurations.alignment,
            has_selected_items: !collected.items.is_empty(),
            ammo_bindings: &mut collected.item_components.ammo_bindings,
        },
        input,
        cancel,
    )?;
    run.begin(CatalogStage::ProjectCrafterHosts);
    let crafter_hosts = crafter_host_projection::table(
        input.forge(),
        &collected.crafters,
        &built.entries,
        input.origins(),
        cancel,
    )?;
    run.begin(CatalogStage::ProjectDefaultMounts);
    if !collected.items.is_empty()
        && crate::item::mount_scope_observed(input.forge(), built.mounts.coverage(), cancel)?
    {
        crate::item::attach_default_mounts(
            &mut collected.items,
            &mut built.mounts,
            &input.origins().uses,
            cancel,
        )?;
    }
    collected.ledger.merge(built.ledger);
    collected.loadouts = built.entries;
    collected.add_failures(built.failures);
    Ok((built.summary, crafter_hosts))
}

#[path = "particle_library.rs"]
pub(crate) mod particle_library;
