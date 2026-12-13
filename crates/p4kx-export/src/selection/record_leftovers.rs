// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::Kind;
use crate::catalog_v3::loot_definition_catalog::LootDefinitionKind;

/// The tokens that mark a development leftover: a Record whose record path or name holds one of
/// them as a whole word, ignoring ASCII case, is left out and counted as skipped.
///
/// Words are the runs of ASCII letters and digits, so `paint_test_01` holds `test` while
/// `contestant` does not.
pub const EXCLUDED_TOKENS: [&str; 6] = ["test", "template", "dummy", "debug", "deprecated", "dev"];

/// The leftover tokens of a contract template: [`EXCLUDED_TOKENS`] without `template`, which
/// live templates such as `handyman_template` carry.
const CONTRACT_TEMPLATE_EXCLUDED_TOKENS: [&str; 5] =
    ["test", "dummy", "debug", "deprecated", "dev"];

/// The extra tokens of a leftover ship.
///
/// A Record of the ships kind whose record path or name holds one of them as a whole word, ignoring
/// ASCII case, is left out and counted as skipped, as for [`EXCLUDED_TOKENS`]. The other kinds keep
/// their `display` and `temp` Records.
pub const SHIP_EXCLUDED_TOKENS: [&str; 3] = ["temp", "display", "hijacked"];

fn has_word(record_path: &str, name: &str, tokens: &[&str]) -> bool {
    [record_path, name].into_iter().any(|text| {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| tokens.iter().any(|token| word.eq_ignore_ascii_case(token)))
    })
}

/// Returns whether a Record with `record_path` and `name` is a development leftover.
pub(crate) fn is_leftover(record_path: &str, name: &str) -> bool {
    has_word(record_path, name, &EXCLUDED_TOKENS)
}

/// Returns whether a source Record is excluded by the kind's development-leftover policy.
///
/// Contract templates permit `template`; ships also exclude [`SHIP_EXCLUDED_TOKENS`].
/// Authored definition kinds retain every matching physical Record.
#[must_use]
pub fn is_kind_leftover(kind: Kind, record_path: &str, name: &str) -> bool {
    if LootDefinitionKind::of(kind).is_some_and(LootDefinitionKind::is_type_wide) {
        return false;
    }
    match kind {
        Kind::Tags
        | Kind::Factions
        | Kind::FactionIdentities
        | Kind::ReputationPerks
        | Kind::ReputationTriggerRecords
        | Kind::ReputationRewardAmounts
        | Kind::Infractions
        | Kind::InfractionSets
        | Kind::Jurisdictions
        | Kind::SecurityNetworkManifests
        | Kind::LocationClasses
        | Kind::LocationFunctions
        | Kind::LocationSizes
        | Kind::LocationResourceSlots
        | Kind::LocationEntityDeclarations
        | Kind::LocationClassRegistries
        | Kind::LocationFunctionRegistries
        | Kind::LocationSizeRegistries
        | Kind::ContractScopes
        | Kind::NpcArchetypes
        | Kind::NpcClassPools
        | Kind::AutoSpawns
        | Kind::AutoSpawnSets
        | Kind::EncounterIndices
        | Kind::LoadoutAssortments
        | Kind::MissionScenarios
        | Kind::MissionModuleDeclarations
        | Kind::MissionItems
        | Kind::InventoryContainers
        | Kind::MedicalItemTierConfigs
        | Kind::ProceduralPlanetAudio
        | Kind::ResourceNetworkGlobals
        | Kind::CargoLoadingGlobals
        | Kind::ShopCommodityGlobals
        | Kind::StarmapTypes
        | Kind::StarmapPresets
        | Kind::StarmapAmenities
        | Kind::ArMarkerConfigurations => false,
        Kind::ContractTemplates => has_word(record_path, name, &CONTRACT_TEMPLATE_EXCLUDED_TOKENS),
        Kind::Ships => {
            is_leftover(record_path, name) || has_word(record_path, name, &SHIP_EXCLUDED_TOKENS)
        }
        _ => is_leftover(record_path, name),
    }
}
