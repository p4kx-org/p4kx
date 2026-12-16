// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

/// The contract role of an output boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owner {
    Definition,
    Configuration,
    Declaration,
    Placement,
    PlacementCoverage,
    Projection,
    Text,
    RootDataset,
    Curated,
    DocumentMetadata,
}

/// The serialized shape at an output boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Table,
    Array,
    Object,
    Scalar,
}

#[derive(Debug)]
pub(super) struct Entry {
    pub(super) owner: Owner,
    pub(super) shape: Shape,
}

struct Group {
    owner: Owner,
    prefix: &'static str,
    shape: Shape,
    members: &'static [&'static str],
}

#[path = "dataset_configuration_owners.rs"]
mod configurations;
#[path = "dataset_metadata_owners.rs"]
mod metadata;

const GROUPS: &[Group] = &[
    Group {
        owner: Owner::Definition,
        prefix: "/definitions",
        shape: Shape::Table,
        members: &[
            "actorProceduralRecoilConfigs",
            "actorProceduralRecoilModifiers",
            "ammoDefinitions",
            "arMarkerConfigurations",
            "autoSpawnSets",
            "autoSpawns",
            "blueprintPools",
            "blueprintCategories",
            "cargoManifests",
            "blueprints",
            "climateAssets",
            "commodities",
            "consumableSubtypes",
            "consumableTypes",
            "contractGenerators",
            "crafters",
            "dismantleProcesses",
            "contractScopes",
            "contractTemplates",
            "creatures",
            "damageResistanceMacros",
            "ecosystems",
            "encounterIndices",
            "explosionDefinitions",
            "factionIdentities",
            "factionReputations",
            "factions",
            "gameplayProperties",
            "geologyAssets",
            "geologySets",
            "geologyTextureSets",
            "hierarchicalContextualDataPresets",
            "infractionSets",
            "infractions",
            "inventoryContainers",
            "items",
            "jurisdictions",
            "locationClasses",
            "locationEntityDeclarations",
            "locationFunctions",
            "locationRegistries/classes",
            "locationRegistries/functions",
            "locationRegistries/sizes",
            "locationResourceSlots",
            "locationSizes",
            "loadoutAssortments",
            "lootGenerationGlobalParams",
            "lootArchetypes",
            "lootPoolFilters",
            "lootTables",
            "lootSecondaryChoiceMultiLayers",
            "lootSecondaryChoiceSingleLayers",
            "lootThemes",
            "manufacturers",
            "medicalItemTierConfigs",
            "mineableEntities",
            "miningLaserGlobals",
            "missionBrokerEntries",
            "missionItems",
            "missionLocalities",
            "missionModuleDeclarations",
            "missionScenarios",
            "missionTypes",
            "npcArchetypes",
            "npcClassPools",
            "particleLibraries",
            "flareLibraries",
            "subsumptionEvents",
            "planetResources",
            "proceduralPlanetAudio",
            "refiningProcesses",
            "qualityDistributions",
            "qualityQuantizations",
            "radarSystemSharedParams",
            "reputationContexts",
            "reputationPerks",
            "reputationRewardAmounts",
            "reputationScopes",
            "reputationStandings",
            "reputationTriggerRecords",
            "resourceGroups",
            "resourceNetworkGlobals",
            "resourceTypes",
            "securityNetworkManifests",
            "shadingClasses",
            "shopInventories",
            "soilTextureSets",
            "soils",
            "starmapAmenities",
            "starmapObjects",
            "starmapPresets",
            "starmapTypes",
            "subHarvestableConfigs",
            "subHarvestableMultiConfigs",
            "tags",
            "turretHealthModifiers",
            "weaponActionRecoilDefinitions",
            "weaponProceduralAnimations",
            "weaponProceduralClips",
        ],
    },
    Group {
        owner: Owner::Definition,
        prefix: "/definitions/weaponAnimationSources",
        shape: Shape::Array,
        members: &[
            "actorBindings",
            "branches",
            "controllers",
            "databases",
            "fragmentSelectors",
            "scopes",
            "tagDefinitions",
        ],
    },
    Group {
        owner: Owner::Definition,
        prefix: "/definitions/weaponAnimationSources",
        shape: Shape::Object,
        members: &["player"],
    },
    Group {
        owner: Owner::Declaration,
        prefix: "/declarations",
        shape: Shape::Table,
        members: &[
            "ammoBindings",
            "blueprintRewardSources",
            "blueprintCategoryLists",
            "contractScenarioRequirements",
            "entityTags",
            "itemRoomAssociations",
            "lootEntityContainerDocuments",
            "resourceGroupMembers",
            "resourceNetworkLinks",
            "roomAssociations",
            "shopInventoryResolution",
            "tagRoots",
        ],
    },
    Group {
        owner: Owner::Placement,
        prefix: "/placements",
        shape: Shape::Table,
        members: &[
            "containerInstances",
            "facilityInstances",
            "installedConfigurations",
            "jumpEndpoints",
            "locationInstances",
            "locationInventories",
            "locationPhysicsGrids",
            "resourceNetworkLinkBindings",
            "resourceNetworkNodes",
            "roomAssociationBindings",
            "starmapPlacements",
            "unresolvedContainerLinks",
        ],
    },
    Group {
        owner: Owner::PlacementCoverage,
        prefix: "/placements",
        shape: Shape::Array,
        members: &["facilityInteriorCoverage"],
    },
    Group {
        owner: Owner::Projection,
        prefix: "/projections",
        shape: Shape::Table,
        members: &[
            "blueprintPoolWeights",
            "blueprintPresentation",
            "commodityPresentation",
            "contracts",
            "crafterHosts",
            "jumpConnections",
            "missionTitles",
            "qualityQuantizationResources",
            "resourceGroupParents",
            "shipBaseFacts",
            "tagPaths",
            "weaponCombatBases",
            "weaponMagazineResolutions",
            "weaponPlayerAnimationCandidates",
            "weaponProjectileAmmoSelections",
        ],
    },
    Group {
        owner: Owner::Text,
        prefix: "/texts",
        shape: Shape::Array,
        members: &["gameTexts", "publicNames"],
    },
    Group {
        owner: Owner::DocumentMetadata,
        prefix: "/texts",
        shape: Shape::Object,
        members: &["languagePolicy", "languageSources"],
    },
    Group {
        owner: Owner::RootDataset,
        prefix: "",
        shape: Shape::Array,
        members: &[
            "contractEntitySpawns",
            "contractLocationQueries",
            "contractNpcSpawns",
            "contractScenarios",
            "contractShipSpawns",
            "harvestableLocations",
            "harvestableProviderPresets",
            "items",
            "legacyLootArchetypes",
            "legacyLootTables",
            "loadouts",
            "lootArchetypes",
            "lootContainers",
            "lootTables",
            "mineableCompositions",
            "mineableElements",
            "missionLocationTemplates",
            "missionPropertySets",
            "paints",
            "ships",
            "shops",
            "subHarvestableMultiConfigs",
        ],
    },
    Group {
        owner: Owner::Curated,
        prefix: "",
        shape: Shape::Array,
        members: &["shipStoreSlugs"],
    },
    Group {
        owner: Owner::Curated,
        prefix: "",
        shape: Shape::Object,
        members: &["shipStorePledges"],
    },
];

pub(super) fn entries() -> BTreeMap<String, Entry> {
    let mut registered = BTreeMap::new();
    for group in GROUPS
        .iter()
        .chain(configurations::GROUPS)
        .chain(metadata::GROUPS)
    {
        for member in group.members {
            let path = format!("{}/{member}", group.prefix);
            let previous = registered.insert(
                path.clone(),
                Entry {
                    owner: group.owner,
                    shape: group.shape,
                },
            );
            assert!(
                previous.is_none(),
                "dataset ownership declared twice for {path}"
            );
        }
    }
    registered
}
