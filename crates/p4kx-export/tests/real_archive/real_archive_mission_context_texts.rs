// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::catalog_queries::contract_template_context::TemplateLocalization;
use p4kx_export::catalog_queries::{
    ClueDetails, GameTextRef, Investigation, MissionPropertySet, MissionPropertyText, NpcSpawnName,
    OptionMetadata, PropertyValue,
};

use super::TestResult;

pub(super) fn localizations<'snapshot>(
    localizations: impl Iterator<Item = &'snapshot TemplateLocalization>,
) -> HashSet<&'snapshot str> {
    localizations
        .filter_map(|localization| localization.text().value())
        .map(GameTextRef::as_str)
        .collect()
}

pub(super) fn property_sets<'snapshot>(
    sets: &'snapshot [MissionPropertySet<'_>],
) -> TestResult<HashSet<&'snapshot str>> {
    let mut wanted = HashSet::new();
    for set in sets {
        for property in set.properties.iter().flatten() {
            if let Some(value) = &property.value {
                property_value(value, &mut wanted)?;
            }
        }
    }
    Ok(wanted)
}

fn property_value<'snapshot>(
    value: &'snapshot PropertyValue<'_>,
    wanted: &mut HashSet<&'snapshot str>,
) -> TestResult {
    match value {
        PropertyValue::StringHash { options } => {
            option_names(options.as_deref(), |option| &option.metadata, wanted)
        }
        PropertyValue::Integer { options } => {
            option_names(options.as_deref(), |option| &option.metadata, wanted)
        }
        PropertyValue::Float { options } => {
            option_names(options.as_deref(), |option| &option.metadata, wanted)
        }
        PropertyValue::Tags { options, .. } => {
            option_names(options.as_deref(), |option| &option.metadata, wanted)
        }
        PropertyValue::AiName(name) => npc_name(name, wanted),
        PropertyValue::Investigation(investigation) => investigation_names(investigation, wanted),
        PropertyValue::ScopedLocation(_)
        | PropertyValue::AutoSpawns(_)
        | PropertyValue::Object
        | PropertyValue::DeliveryOrder
        | PropertyValue::Boolean { .. }
        | PropertyValue::ShipSpawnDescriptions { .. }
        | PropertyValue::Location { .. }
        | PropertyValue::NpcSpawnDescriptions { .. }
        | PropertyValue::EntitySpawnDescriptions { .. }
        | PropertyValue::Organization { .. }
        | PropertyValue::MissionItem { .. }
        | PropertyValue::CombinedDataSetEntries { .. }
        | PropertyValue::HaulingOrders { .. }
        | PropertyValue::Reward { .. }
        | PropertyValue::TimeTrialRace { .. }
        | PropertyValue::StarMapLocation => Ok(()),
        _ => Err("mission property text scope is unknown for this value type".into()),
    }
}

fn option_names<'snapshot, 'source: 'snapshot, OptionRow>(
    options: Option<&'snapshot [Option<OptionRow>]>,
    metadata: impl Fn(&'snapshot OptionRow) -> &'snapshot OptionMetadata<'source>,
    wanted: &mut HashSet<&'snapshot str>,
) -> TestResult {
    for option in options.into_iter().flatten().flatten() {
        let display_name = metadata(option)
            .display_name
            .as_ref()
            .ok_or("an authored mission option has no published display-name cell")?;
        if let Some(text) = display_name.value() {
            wanted.insert(text.as_str());
        }
    }
    Ok(())
}

fn investigation_names<'snapshot>(
    investigation: &'snapshot Investigation<'_>,
    wanted: &mut HashSet<&'snapshot str>,
) -> TestResult {
    for suspect in investigation.suspects.iter().flatten().flatten() {
        if let Some(name) = &suspect.name {
            npc_name(&name.name, wanted)?;
        }
    }
    for location in investigation.locations.iter().flatten().flatten() {
        for item in location.clue_items.iter().flatten().flatten() {
            for clue in item.clues.iter().flatten().flatten() {
                published(&clue.objective_long_description, wanted)?;
                published(&clue.objective_short_description, wanted)?;
                match &clue.details {
                    ClueDetails::CorpseScanInfo {
                        name,
                        cause_of_death,
                    } => {
                        if let Some(name) = name {
                            npc_name(&name.name, wanted)?;
                        }
                        published(cause_of_death, wanted)?;
                    }
                    ClueDetails::Base | ClueDetails::JournalEntry { .. } => {}
                    _ => return Err("mission property text scope is unknown for this clue".into()),
                }
            }
        }
    }
    Ok(())
}

fn npc_name<'snapshot>(
    name: &'snapshot NpcSpawnName<MissionPropertyText<'_>>,
    wanted: &mut HashSet<&'snapshot str>,
) -> TestResult {
    published(&name.given_name, wanted)?;
    published(&name.given_last_name, wanted)?;
    published(&name.given_nick_name, wanted)
}

fn published<'snapshot>(
    text: &'snapshot MissionPropertyText<'_>,
    wanted: &mut HashSet<&'snapshot str>,
) -> TestResult {
    let sourced = text
        .published()
        .ok_or("an authored mission text has no published cell")?;
    if let Some(reference) = sourced.value() {
        wanted.insert(reference.as_str());
    }
    Ok(())
}

#[test]
fn raw_mission_property_literals_do_not_require_protected_text_definitions() -> TestResult {
    let value = PropertyValue::CombinedDataSetEntries {
        entry_properties: vec!["text:1:x".to_owned()],
    };
    let mut wanted = HashSet::new();
    property_value(&value, &mut wanted)?;
    assert!(
        wanted.is_empty(),
        "the authored variable is a raw string even when shaped like a protected text ID",
    );
    Ok(())
}
