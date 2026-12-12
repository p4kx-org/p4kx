// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;

pub(super) const fn uses_named_definition_table(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::NpcArchetypes
            | Kind::NpcClassPools
            | Kind::AutoSpawns
            | Kind::AutoSpawnSets
            | Kind::PlanetResources
            | Kind::MineableEntities
            | Kind::Creatures
            | Kind::ClimateAssets
            | Kind::GeologyAssets
            | Kind::Ecosystems
            | Kind::GeologySets
            | Kind::GeologyTextureSets
            | Kind::Soils
            | Kind::SoilTextureSets
            | Kind::ShadingClasses
            | Kind::LoadoutAssortments
            | Kind::Crafters
            | Kind::InventoryContainers
            | Kind::CargoManifests
            | Kind::MedicalItemTierConfigs
            | Kind::ParticleLibraries
            | Kind::FlareLibraries
            | Kind::SubsumptionEvents
            | Kind::EncounterIndices
            | Kind::MissionItems
            | Kind::MissionTypes
            | Kind::MissionLocalities
            | Kind::BlueprintPools
            | Kind::DismantleProcesses
            | Kind::ProceduralPlanetAudio
            | Kind::ResourceNetworkGlobals
            | Kind::ContractScopes
            | Kind::LootPoolFilters
            | Kind::LootSecondaryChoiceSingleLayers
            | Kind::LootSecondaryChoiceMultiLayers
            | Kind::LootThemes
            | Kind::HierarchicalContextualDataPresets
            | Kind::LootGenerationGlobalParams
            | Kind::SubHarvestableConfigs
            | Kind::SubHarvestableMultiConfigs
    )
}
