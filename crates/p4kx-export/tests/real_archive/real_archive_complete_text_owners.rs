// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{EquipmentVisitSummary, ItemDefinitionSelection};
use p4kx_export::catalog_queries::law::LawFamily;
use p4kx_export::catalog_queries::mission_definitions::{
    MissionDefinitionFamily, MissionDefinitionSelection,
};
use p4kx_export::catalog_queries::starmap::{StarmapDefinitionFamily, StarmapDefinitionSelection};
use p4kx_export::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ParsedCatalogQueries, ReputationSelection,
};

use super::{TestResult, Texts};

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;

pub(super) fn collect(parsed: &ParsedCatalogQueries<'_>) -> TestResult<Texts> {
    let mut texts = Texts::new();
    world(parsed, &mut texts)?;
    missions(parsed, &mut texts)?;
    equipment(parsed, &mut texts)?;
    resources(parsed, &mut texts)?;
    Ok(texts)
}

fn world(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_law(LawFamily::All, ALL, None, |s| {
        texts.add(&s.public_names, &s.game_texts)
    })??;
    parsed.with_reputation(ReputationSelection::all(), None, |s| {
        texts.add(&s.public_names, &s.game_texts)
    })??;
    parsed.with_faction_identities(ALL, None, |s| texts.game.add(&s.game_texts))??;
    parsed
        .with_location_entity_declarations(ALL, None, None, |s| texts.game.add(&s.game_texts))??;
    for family in [
        StarmapDefinitionFamily::Objects,
        StarmapDefinitionFamily::Types,
        StarmapDefinitionFamily::Presets,
        StarmapDefinitionFamily::Amenities,
    ] {
        parsed.with_starmap_definitions(
            StarmapDefinitionSelection::new(family, ALL),
            None,
            |s| texts.add(&s.public_names, &s.game_texts),
        )??;
    }
    Ok(())
}

fn missions(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_contracts(ALL, None, |s| texts.add(&s.public_names, &s.game_texts))??;
    parsed.with_mission_types(ALL, None, |s| texts.game.add(&s.game_texts))??;
    parsed.with_mission_location_templates(ALL, None, |s| texts.game.add(&s.game_texts))??;
    parsed.with_contract_template_context(ALL, None, |s| texts.game.add(&s.game_texts))??;
    parsed.with_mission_broker_context(ALL, None, |s| texts.game.add(&s.game_texts))??;
    parsed.with_contract_scopes(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    for family in [
        MissionDefinitionFamily::Scenarios,
        MissionDefinitionFamily::Modules,
        MissionDefinitionFamily::Items,
        MissionDefinitionFamily::ContractTemplates,
        MissionDefinitionFamily::MissionBrokerEntries,
    ] {
        parsed.with_mission_definitions(
            MissionDefinitionSelection::new(family, ALL),
            None,
            |s| texts.game.add(&s.game_texts),
        )??;
    }
    Ok(())
}

fn equipment(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    texts
        .public
        .add(&parsed.read_gameplay_properties(ALL, None)?.public_names)?;
    parsed.with_manufacturers(ALL, None, |s| texts.add(&s.public_names, &s.game_texts))??;
    parsed.with_item_recovery(ALL, None, |s| texts.game.add(&s.game_texts))??;
    parsed.with_ship_sources(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed.with_factions(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed.with_ammo_definitions(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    require_owners(&parsed.visit_item_ports(ALL, None, |_, s| texts.public.add(&s.public_names))?)?;
    require_owners(&parsed.visit_item_definitions(
        ItemDefinitionSelection::Records(ALL),
        None,
        |_, s| texts.add(s.public_names(), s.game_texts()),
    )?)?;
    require_owners(
        &parsed
            .visit_declared_equipment(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))?,
    )?;
    require_owners(&parsed.visit_interactions(ALL, None, |_, s| {
        texts.add(s.public_names(), s.game_texts())
    })?)
}

fn require_owners(summary: &EquipmentVisitSummary) -> TestResult {
    if !matches!(summary.availability(), DatasetAvailability::Available)
        || summary.owner_count() == 0
        || !summary.missing_record_indices().is_empty()
    {
        return Err("incomplete equipment owner selection for canonical texts".into());
    }
    Ok(())
}

fn resources(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_commodities(ALL, None, |s| texts.add(&s.public_names, &s.game_texts))??;
    parsed.with_blueprints(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed.with_resource_groups(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed.with_resource_types(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed.with_mineable_elements(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed
        .with_mineable_compositions(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed.with_mineable_entities(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed
        .with_refining_processes(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    parsed
        .with_mining_global_params(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))??;
    Ok(())
}
