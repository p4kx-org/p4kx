# Catalog v3 data-family map

Each **Catalog paths** entry is a JSON Pointer relative to the v3 catalog object.
Choose the [publication profile](catalog.md) before resolving it.

- The default marker document wraps that object in `catalog`. Prefix each data
  path with `/catalog`. For example, read the Shop array at `/catalog/shops` and
  the inventory table at `/catalog/definitions/shopInventories`. Generate this
  schema with `p4kx catalog schema`. The detailed `/provenance` inventory is absent.
- In the [standalone Full document](../schemas/p4kx-catalog.schema.json), use the
  paths as written. The same array and table are at `/shops` and
  `/definitions/shopInventories`. Generate this schema with
  `p4kx catalog schema --provenance full`.

A location can appear in several rows when multiple features share it.

The map covers root members and the immediate members of `definitions`,
`configurations`, `declarations`, `placements`, `projections` and `texts`.
The [schema check](../crates/p4kx-export/tests/catalog_schema/family_map.rs)
compares that set with the Catalog paths columns. Source names, planning terms
and examples in the other columns describe the data. For individual fields and
legacy names, consult the linked contracts and the [v2 migration](catalog-v2-migration.md).

[ADR-0356](adr/0356-catalog-v3-uses-canonical-source-typed-tables.md) records
the design. Many Record families share an [eight-field header](catalog-record-headers.md).
[ADR-0357](adr/0357-source-encryption-provenance-is-explicit-per-data-value.md)
covers encryption markers. See [source coverage by family](catalog-field-verification.md#source-coverage-by-family)
for the declaration survey in #1050 and the domain checks in #1048. A schema
match alone cannot establish that a populated source field survives projection.

## Catalog work by issue

| Issue | Catalog paths | Data and scope |
| --- | --- | --- |
| #1150 | `/definitions/particleLibraries` | [Particle library sources](catalog-particle-libraries.md) with scoped RainOcclusion, field origins and original light tokens. |
| #844 | `/placements/containerInstances`, `/placements/starmapPlacements` | XML/Child/entxml/HCD declared traversal; reusable tile instances; local/world transforms, source chain and limits; existing LIVE placement convention |
| #845 | `/placements/locationInstances` | Sector, cluster and location hierarchy, authored metadata, transforms, HCD presets and same-container EntXML Harvestable Multi Configuration bindings |
| #847 | `/definitions/lootThemes`, `/definitions/lootSecondaryChoiceSingleLayers`, `/definitions/lootSecondaryChoiceMultiLayers`, `/definitions/hierarchicalContextualDataPresets`, `/definitions/lootGenerationGlobalParams`, `/definitions/subHarvestableConfigs`, `/definitions/subHarvestableMultiConfigs`, `/configurations/lootGeneration` | Theme links in subconfigs and physical Entity constraints, ordered secondary choices, HCD hierarchy and overrides, and category order. |
| #848 | `/definitions/planetResources` | Entry GUID/name/bMinable/tintPalette and source Entry, exact missing/null/zero/invalid states, shared JSON/GUID/path reader ([contract](catalog-planet-resources.md)) |
| #849 | `/definitions/climateAssets`, `/definitions/geologyAssets`, `/definitions/creatures` | [Climate and geology](catalog-planet-assets.md), [fauna](catalog-planet-creatures.md) and the checked body-assignment boundary (ADR-0389) |
| #1041 | `/texts/publicNames`, `/texts/gameTexts`, `/texts/languageSources` | key-by-key oracle and independent resolver regression; missing language/key/placeholder separate; no lowered global threshold |
| #1044 | `/definitions/commodities`, `/definitions/resourceTypes`, `/projections/commodityPresentation` | Commodity GUID identity; shared nullable ResourceType link; resource-only fallback; first selected-group/refined/name facts; physical target provenance; Build-bound observed counts |
| #1047 | `/configurations/missionProperties`, `/missionPropertySets` | Scoped location properties preserve typed filters, raw enums and owner-local weak links. Selection happens in the game. |
| #1048 | `/configurations/suitArmor`, `/configurations/clothing`, `/configurations/itemRadars`, `/definitions/damageResistanceMacros`, `/configurations/miningLasers`, `/configurations/attachableModifiers`, `/definitions/miningLaserGlobals` | Worn armor, clothing, item radar and shared resistance macros have [canonical source tables](catalog-worn-gear.md). [Mining and attachable modifiers](catalog-mining-configurations.md) have independent physical owners and global laser definitions. |
| #1049 | `/exportHealth`, `/completeness`, `/provenance` | Read completion and measured health alongside the payload. Full mode adds detailed provenance. The [health contract](catalog-export-health.md) describes publication and cancellation. |
| #1051 | `/definitions/ammoDefinitions`, `/definitions/explosionDefinitions`, `/configurations/ammoContainers`, `/declarations/ammoBindings`, `/projections/weaponMagazineResolutions` | Physical definitions, typed projectile/physics/falloff/penetration/explosion/conversion fields and the existing primary weapon view. Container settings and both authored ammo slots retain physical identity. Weapon magazine slots preserve authored order, conditions and the raw ignore flag. Launcher interpretation belongs to #1052. [Ammunition definitions](catalog-ammo-definitions.md) |
| #1052 | `/configurations/weaponActions`, `/projections/weaponProjectileAmmoSelections` | Authored action tree and original entry metadata, including timing, modifiers, beam damage, launcher selectors and separate heat inputs. The projectile projection joins eligible direct actions to a proven original primary or secondary ammo slot. [Weapon actions and ammunition](catalog-ammo-definitions.md#authored-weapon-actions-and-launchers) |
| #1053 | `/configurations/weaponActions`, `/definitions/weaponActionRecoilDefinitions`, `/definitions/weaponProceduralAnimations`, `/definitions/actorProceduralRecoilConfigs`, `/definitions/weaponProceduralClips`, `/definitions/actorProceduralRecoilModifiers`, `/definitions/weaponAnimationSources`, `/projections/weaponPlayerAnimationCandidates` | Physical action and component links, ordered stance and aim filters, recoil and animation records and original modifier/curve fields. Player controller, database and fragment declarations retain physical paths and exact source timing fields. Candidate relations keep playback and duration unverified. [Weapon configurations](catalog-ammo-definitions.md#authored-weapon-actions-and-launchers) |
| #1144 | `/configurations/blueprintTiers`, `/projections/weaponCombatBases` | Sourced physical tier and cost positions, original mode and selected ammo identity, versioned factory alpha/DPS/flight distance, explicit unavailable action states and shared client fixtures. [Crafting quality formula](catalog-combat-quality.md) |
| #1054 | `/configurations/shieldGenerators` | Source settings include reserve ratios, resistance, absorption, stun and state metadata. Ordered slots retain their source positions. |
| #1055 | `/configurations/quantumDrives` | distinct standard/spline parameter sets and full calibration/state/effect/VFX, heat/thermal-energy and boost fields; legacy flat values map only to standard |
| #1152 | `/configurations/cargoLoadingGlobals`, `/configurations/shopCommodityGlobals`, `/configurations/quantumDrives` | Physical cargo and shop defaults, exact sourced timing and fee values keyed by SCU, and the consumer convention for quantum acceleration. [Cargo loading](catalog-cargo-loading.md), [quantum drives](catalog-quantum-drives.md) |
| #1056 | `/configurations/missileConfigurations`, `/configurations/explosives` | Authored launch/lifetime/safety, targeting/signal/emissions/proximity, boost/intercept/terminal GCS phases/PID/vectors, shake and additional original References. [Missile configurations](catalog-missiles.md) |
| #1057 | `/definitions/inventoryContainers`, `/configurations/inventoryConfigurations`, `/configurations/itemBounds`, `/configurations/interactions` | [Authored inventory storage and item bounds](catalog-inventory-storage.md) and [interaction declarations](catalog-inventory-interactions.md), including item/vehicle References, stored UI fields and original interaction links |
| #1058 | `/configurations/durability`, `/configurations/degradation`, `/configurations/distortion` | health-only available independently, full health/caps/resistance/repair/salvage/destruction/propagation/degradation/distortion; owning SHealth reader shared |
| #1059 | `/configurations/resourceComponents`, `/configurations/resourceConnections`, `/configurations/resourceNetworkParameters`, `/definitions/resourceNetworkGlobals` | flags/priority/repair, states/signatures, paired consumption-generation deltas, named unit members, power ranges/constraints/self-repair and actual power/heat connection fields; separately owned global shipPassDestroyedPartDamageToComponent, shipPassDestroyedPartDamageToChild, shipDestructionBufferMultiplier and shipDestructionHealthThreshold. [Resource components](catalog-resource-components.md) |
| #1146 | `/definitions/locationResourceSlots` | Original slot counts, authored tags and independent links from physical mission module declarations. [Resource slot definitions](catalog-location-configuration.md#resource-slot-definitions) |
| #1171 | `/definitions/locationEntityDeclarations` | Physical declarations with ordered tags, resource-slot links, delivery descriptions and hauling-target bindings. [Location entity declarations](catalog-location-configuration.md#location-entity-declarations) |
| #1172 | `/definitions/flareLibraries` | Physical lens flare libraries with ordered authored elements, typed parameters, and source-bound texture links. [Lens flare libraries](catalog-flare-libraries.md) |
| #1173 | `/configurations/radarAudio` | Original radar audio zooms, categories and sound event slots with typed syntax and exact origins. [Radar audio](catalog-radar-audio.md) |
| #1147 | `/configurations/radarOptions` | Original GameMode radar flags, including `allowFPSPingWave`, with individual origins and explicit absent/invalid states. [Authored GameMode radar options](catalog-resource-components.md#authored-gamemode-radar-options) |
| #1149 | `/definitions/proceduralPlanetAudio` | Physical DataForge audio controls, sourced RTPC identifiers and original ordered audio collections. [Procedural planet audio](catalog-procedural-planet-audio.md) |
| #1060 | `/configurations/flightControllers`, `/configurations/ifcs`, `/configurations/thrusters`, `/placements/installedConfigurations` | [Original controller, IFCS and thruster components](catalog-flight-configurations.md) and resolved Loadout links. Separate motion, afterburner, curves, fuel and efficiency fields. Invisible ports and independent docked-vehicle roots remain addressable. |
| #1061 | `/configurations/fuelTanks`, `/configurations/fuelIntakes`, `/configurations/resourceContainers` | Physical flow, interaction and audio configuration, concrete capacity units, restrictions, composition and quality. Commodity and Loadout references join the canonical rows. [Contract](catalog-fuel-capacity.md) |
| #1062 | `/configurations/vehicleArmor` | exact signature, damage, penetration and deflection inputs and the original inline health curve. [Vehicle armour](catalog-vehicle-armor.md) |
| #1063 | `/configurations/facilities`, `/configurations/itemPorts`, `/definitions/medicalItemTierConfigs`, `/declarations/itemRoomAssociations`, `/placements/facilityInstances`, `/placements/facilityInteriorCoverage` | [Authored facilities with Loadout and nested SOC room placements](catalog-ship-facilities.md). Join inventory, personal-weapon holder ports and facilities by physical owner. Keep repeated original positions and explicit scope findings |
| #1153 | `/configurations/facilities` | [Cargo Grid capacities](catalog-ship-facilities.md#cargo-grid-facilities) with physical inventory selectors, exact operands and independent mining-only and visibility flags |
| #1064 | `/declarations/resourceNetworkLinks`, `/declarations/roomAssociations`, `/placements/resourceNetworkNodes`, `/placements/resourceNetworkLinkBindings`, `/placements/roomAssociationBindings` | original InternalHardpointLinks and InternalResourceLinks; repeats/cycles/non-relay links; exact context endpoints, ambiguity; isRelay evidence, declared fuse restrictions, room/bone associations. [Topology declarations](catalog-resource-topology.md) |
| #1065 | `/definitions/tags`, `/declarations/tagRoots`, `/declarations/entityTags`, `/projections/tagPaths` | original root/child edges/multiparents/repeats/unlisted/legacy IDs; physical duplicate GUIDs; actual selected-occurrence path provenance; Entity GUID tags distinct from AttachDef words/Record tags; complete taxonomy scope ([contract](catalog-tags.md)) |
| #1066 | `/definitions/factions` | sourced reaction, friendly-fire, relationship and legal configuration, direct names and descriptions, reputation links and remaining owned fields. [Faction definitions](catalog.md#faction-definitions) |
| #1067 | `/definitions/starmapObjects`, `/definitions/starmapTypes`, `/definitions/starmapPresets`, `/definitions/starmapAmenities`, `/definitions/arMarkerConfigurations` | Visibility, travel, loading, scanning, body recovery, radar, assets and authored marker grouping. Original jurisdiction, affiliation and amenity links, full preset owned blocks and separate placement. [Starmap definitions](catalog-starmap-definitions.md) |
| #1068 | `/configurations/jumpPointConfigurations`, `/configurations/globalJumpPointConfigurations`, `/placements/jumpEndpoints`, `/projections/jumpConnections` | Stored operating and global parameters, physical endpoint occurrences, and original partner evidence and direction. Scoped absence and ambiguity remain explicit. [Jump points](catalog-jump-points.md) |
| #1069 | `/definitions/resourceTypes`, `/configurations/resourceContainers` | named cargo packaging slots/media/validation/volatility/properties/quality and actual links; no second ResourceType model; MineableElement multiplicity unchanged |
| #1070 | `/definitions/shopInventories`, `/declarations/shopInventoryResolution` | both source JSON shapes, unlinked/placeholder files, ShopID evidence, ordered duplicate lines/all GUID alternatives, price/stock/rental raw units; per-shop resolved/placeholder/ambiguous/missing/unreadable/unscanned/noDeclaredFile |
| #1071 | `/configurations/consumables`, `/definitions/consumableTypes`, `/definitions/consumableSubtypes` | Physical components and reusable subtype links, ordered ratios, authored cargo units and flags, five typed effect families and original field arenas. [Consumables](catalog-consumables.md) |
| #1072 | `/definitions/jurisdictions`, `/definitions/infractions`, `/definitions/infractionSets` | One canonical jurisdiction reader, authored defaults and ordered overrides with their owners, fines, thresholds, timers, prison, exemptions and original links. [Law definitions](catalog-law.md) |
| #1073 | `/definitions/factionReputations`, `/definitions/reputationStandings`, `/definitions/reputationScopes`, `/definitions/reputationContexts`, `/definitions/reputationPerks`, `/definitions/reputationTriggerRecords`, `/definitions/reputationRewardAmounts`, `/configurations/reputationTriggers` | complete perks/unlocks/rewards/conditions/display/headquarters/founding/leadership/focus/assets; exact String vs Locale; no fabricated reward |
| #1074 | `/missionLocationTemplates`, `/definitions/securityNetworkManifests`, `/definitions/missionModuleDeclarations` | Each template carries its [location configuration](catalog-location-configuration.md), including modules, limits, auto-spawn settings and a [security manifest](catalog-security-network-manifests.md) link. |
| #1075 | `/definitions/missionItems`, `/projections/contracts`, `/projections/missionTitles` | Static MissionItem definitions and candidates support title expansion. Ambiguous tokens retain the original input and the reason they remain unresolved. |
| #1076 | `/configurations/blueprintTiers` | The research block on a blueprint tier distinguishes absent, empty, recognized, unsupported and unreadable input. A declared base type alone cannot establish a populated variant. |
| #1077 | `/configurations/emp`, `/configurations/quantumInterdiction`, `/configurations/jumpDrives`, `/configurations/jumpDriveFlightTuning`, `/configurations/jumpTunnelForces` | all device modes/timing/state/trigger/resource fields, jammer/pulse distinct, jump-drive tuning/tunnel forces; separate quantum-drive/world endpoint owners |
| #1078 | `/configurations/countermeasureEmitters`, `/configurations/explosives`, `/configurations/hackingChips`, `/configurations/hackableDevices`, `/configurations/interactions` | Original launcher routes, signature profiles, capacity and restock, arming, fuses, sensors and triggers. Ammo owns shared damage and physics. Chip values, tags and modifiers retain order. Target devices own error checks, timing and audio. Interaction state machines own hacking outcome links. [Countermeasure emitters](catalog-countermeasure-emitters.md), [Explosive components](catalog-explosives.md), [Hacking chips and devices](catalog-hacking-chips.md) |
| #1079 | `/texts/publicNames`, `/texts/gameTexts`, `/texts/languagePolicy`, `/texts/languageSources` | all available supported languages once, exact keys, resolution policy/per-kind/per-key/per-language states and counters, separate public/protected reference domains with x-gameText closure; canonical maps replace duplicate old wire fields |
| #1080 | `/configurations/itemRecoveryEconomy`, `/configurations/itemRecoveryOverrides`, `/configurations/itemRecoveryPolicy` | independent direct and nested economy fields, authored overrides and condition arrays, protected notification text |
| #1081 | `/configurations/missionFlows`, `/definitions/contractTemplates`, `/definitions/missionBrokerEntries` | typed MultipleActions and PickRandomAction, ordered entries, exact Single bits, owner-local weak links, iterative traversal, explicit cancellation and required unknown failures |
| #1082 | `/definitions/contractTemplates`, `/definitions/missionBrokerEntries`, `/configurations/contractTemplates`, `/configurations/missionBrokerEntries`, `/configurations/missionProperties`, `/missionPropertySets` | [AutoSpawns properties](mission-property-values.md#automatic-spawns) preserve targets, search options and ordered positive and negative Tag slots. Configuration rows link recognized meanings to the original values. |
| #1083 | `/definitions/geologySets`, `/definitions/geologyTextureSets`, `/definitions/soils`, `/definitions/soilTextureSets`, `/definitions/shadingClasses`, `/definitions/ecosystems` | all listed layer/scalar/texture/audio blocks and declared graph, Entry identity/path; empty RTPC/switch arrays only establish presence/count, populated unknown diagnosed. [Planet terrain definitions](catalog-terrain-definitions.md) |
| #1048 | `/definitions/loadoutAssortments` | Physical original assortments with ordered groups, every alternative, requirements and complete nested original values. [Loadout assortments](catalog-loadout-assortments.md) |
| #1084 | `/definitions/autoSpawns`, `/definitions/autoSpawnSets`, `/definitions/encounterIndices`, `/definitions/npcArchetypes`, `/definitions/npcClassPools` | direct/archetype/pool classes, manual/reference sets, ordered identity branches/weights/delays/assignments/inventory/tags, all declared targets. [NPC spawn definitions](catalog-npc-spawn-definitions.md) |
| #1085 | `/definitions/factionIdentities` | name/description/factionTag/Faction/security links, ordered encounter weights and theme tags, multiple identities per Faction; separate identity namespace |
| #1086 | `/definitions/contractScopes`, `/definitions/missionScenarios`, `/definitions/locationClasses`, `/definitions/locationFunctions`, `/definitions/locationSizes`, `/definitions/locationRegistries`, `/configurations/missionBoards`, `/configurations/localContractGenerators`, `/declarations/contractScenarioRequirements` | all seven scope members/text/icon, zero-field dictionaries, registry order, source scope/positive-negative DNF/identity list; board variants, inherited required scenarios |
| #1087 | `/configurations/itemPorts`, `/configurations/itemAttachmentConstraints`, `/loadouts` | Physical port and item alignment declarations, original enum labels and option status, stored center-of-mass check and exact owner links. [Contract](catalog-item-port-alignment.md) |

## Family lookup

The first column includes source families and legacy terms that readers may
encounter in older exports. For instance, specialist values grouped under
`ItemStats` span several component tables in v3. An issue number records
the scope of the work and does not indicate whether the issue is open.

| Family | Catalog paths | Data and scope |
| --- | --- | --- |
| Document identity | `/schemaVersion`, `/source` | Format version, Build, producer and Archive metadata. |
| Store pledges | `/shipStorePledges` | Curated pledge identities and store metadata. |
| Client profiles | `/configurations/clientProfileSettings` | General and VR settings documents. |
| Electrical behavior | `/configurations/electricalBehaviors` | Component declarations by physical owner. |
| Water interactions | `/configurations/waterWakes`, `/configurations/thrusterWaterEffects` | Physical slots in the owner's ordered static data. |
| Actor wind response | `/configurations/actorForceReactions`, `/configurations/actorMovementModifiers` | Sustained forces, impulses and movement thresholds. |
| Actor status effects | `/configurations/actorStatusEffects` | Ordered stats, statuses, triggers and damage values. |
| Shared interaction presets | `/configurations/interactionConditionPresets` | Ordered conditions and hiding predicates, display data and subtype fields. |
| Cockpit displays | `/configurations/seatDashboards`, `/configurations/displayViewLists`, `/configurations/displayViews` | Dashboard references, grouped slots and localized views. |
| UI configuration | `/configurations/uiOwners`, `/configurations/canvasBindings` | Component load distances, scene and library widgets and ordered operations. |
| Registered inventories | `/placements/locationInventories` | Authored location flags and explicit redirects. |
| Canvas styles | `/configurations/canvasStyles` | Ordered brand, default, embedded and widget rules, selector trees, modifiers, transitions and style tags. |
| Shared UI styles | `/configurations/uiStyles` | One definition per physical style with entries, color styles and text modifiers. |
| External UI colors | `/configurations/uiExternalColors` | Concrete color values by physical Record identity. |
| Animation controllers | `/configurations/entityAnimationControllers` | Controller declarations on their source entities. |
| Component health | `/configurations/turretHealth`, `/definitions/turretHealthModifiers` | Component settings and shared modifiers. |
| Shared radar settings | `/definitions/radarSystemSharedParams` | Shared definitions with their original physical identities. |
| Subsumption events | `/definitions/subsumptionEvents` | [Event documents](catalog-subsumption-events.md) and their original identifiers. |
| manufacturers | `/definitions/manufacturers` | Sourced raw header/code and owned Localization states; canonical public Name/protected Description; physical target-row joins |
| items | `/items`, `/definitions/items`, `/configurations/itemAttachmentConstraints` | Shared original header and physical component positions; source grade, manufacturer, mass and texts. Join authored classification and tags by owner and slot. [Item definitions](catalog-item-definitions.md) |
| ships | `/ships`, `/projections/shipBaseFacts` | Entity identity, playability, role, career, mass, hull, size and crew remain on the Ship row. Sourced cargo totals and physical mounts use the [base facts projection](catalog.md#projected-cargo). For the [two manufacturer references](catalog-manufacturer-types.md#inbound-links-and-verification) (#1167), read the earlier `manufacturerGuid` from `vehicleManufacturer.manufacturer.value.guid.value`. `attachmentManufacturer` carries the separate AttachDef declaration. The [ATLS admission rule](catalog.md#ship-base-data) (#1182) preserves each qualifying physical owner. |
| commodities | `/definitions/commodities`, `/projections/commodityPresentation` | Entity vs resource fallback, GUID identity, existing first Resource/group/name/density meaning |
| resourceTypes | `/definitions/resourceTypes` | complete resource source fact owner |
| resourceGroups | `/definitions/resourceGroups`, `/declarations/resourceGroupMembers`, `/projections/resourceGroupParents` | all direct ordered memberships, repeats/nulls/cycles; first-selected parent retains actual physical/slot provenance ([contract](catalog-resource-groups.md)) |
| blueprints | `/definitions/blueprints`, `/configurations/blueprintTiers`, `/projections/blueprintPresentation` | Physical definitions, typed tiers, costs, research and projected first-tier ingredients. |
| blueprintCategories | `/definitions/blueprintCategories` | implemented fieldless physical category definitions with the shared eight sourced header fields; no fabricated name, rule or hierarchy |
| blueprintCategoryLists | `/declarations/blueprintCategoryLists` | implemented type-wide physical category database declarations, independently filtered; shared eight-field header and ordered stateful references without a category catalog join ([contract](catalog-blueprint-category-lists.md)) |
| gameplayProperties | `/definitions/gameplayProperties` | all four authored fields, owner-local flat transformation occurrences, ordered overrides, exact numbers and public inert TextForms; no guessed stat link ([contract](catalog-gameplay-properties.md)) |
| qualityDistributions | `/definitions/qualityDistributions` | complete physical declarations, exact numeric tokens and ordered nullable overrides; shared eight-field header and inline/recordRef/emptyBase forms ([contract](catalog-quality.md)) |
| qualityQuantizations | `/definitions/qualityQuantizations`, `/projections/qualityQuantizationResources` | all ordered raw bands and physical alternatives; genuine first-eligible nominal-GUID inverse, explicit eligibility and independent per-value sources ([contract](catalog-quality.md)) |
| blueprintPools | `/definitions/blueprintPools`, `/projections/blueprintPoolWeights`, `/declarations/blueprintRewardSources` | Physical pool owners, original ordered reward slots, exact weights and authored references, physical-owner weight sums and observed original pool references |
| dismantleProcesses | `/definitions/dismantleProcesses` | physical process header, exact efficiency and duration components with derived whole seconds |
| craftingGlobal | `/configurations/craftingGlobal` | true global parameters, explicit presence/owner |
| paints | `/paints`, `/ships` | A paint identifies its item and lists compatible Ships in `shipGuids`. |
| loadouts | `/loadouts`, `/configurations/itemPorts` | nested resolved default attachments use root and port occurrence paths, with immediate source facts. Authored DataForge port restrictions have a separate configuration owner. |
| starmapObjects | `/definitions/starmapObjects`, `/placements/starmapPlacements` | identity/navigation definition vs physical placement/world projection |
| object-container XML | `/placements/containerInstances` | resolved physical SOCpak occurrences with system-local instance keys, exact declaring paths and local/world transforms |
| location physics grid XML | `/placements/locationPhysicsGrids` | typed descriptor ownership, ordered original controls and voxel references joined by the exact physical container |
| unresolved external Child links | `/placements/unresolvedContainerLinks` | authored occurrences with exact descriptor/Child identity, raw sourced attributes, poses, directory resolution and target read status |
| typed location Children | `/placements/locationInstances` | authored hierarchy and component declarations along the same physical container routes, with independent source-backed local and system transforms |
| contracts | `/definitions/contractGenerators`, `/projections/contracts`, `/projections/missionTitles`, `/missionPropertySets` | complete physical Generator arena, actual contract/subcontract occurrences, derived title and description with immediate per-language origin, and standing/reward/fact precedence ([contract](catalog-contract-generators.md)) |
| mineableElements | `/mineableElements` | Each element retains its own instability and resistance. Several can share a resource type. |
| refiningProcesses | `/definitions/refiningProcesses` | stored refining relationships/parameters |
| mineableCompositions | `/mineableCompositions` | Ordered elements, ranges and source links. |
| miningGlobalParams | `/configurations/miningGlobal` | all current/v5 values, including completed #846 compositionMassMultiplier |
| harvestableProviderPresets | `/harvestableProviderPresets` | Provider groups, areas, elements and loot references. |
| subHarvestableMultiConfigs | `/subHarvestableMultiConfigs`, `/definitions/subHarvestableMultiConfigs` | Ordered slots and links to configurations and themes describe authored possibilities. |
| harvestableLocations | `/harvestableLocations` | Preset, container, system and object identity for each occurrence. |
| lootContainers | `/lootContainers` | Configuration, container, system and object identity for each occurrence. |
| reached Loot EntXML container-link documents | `/declarations/lootEntityContainerDocuments` | intrinsic containing/nested physical Entry identity; normalized original XML nodes and per-attribute link/config sites; exact sourced directory candidates, no global GUID ownership or invented placement; limited to documents reached by the existing Loot walk ([contract](catalog-loot-source.md#original-container-link-documents-reached-by-the-loot-walk)) |
| shops | `/shops`, `/definitions/shopInventories`, `/declarations/shopInventoryResolution` | Registry records link to inventory resolution. The resolution distinguishes a missing declaration, unreadable inputs and a successful match. |
| factionReputations | `/definitions/factionReputations`, `/configurations/reputationTriggers` | physical reputation owners, distinct from Faction/FactionIdentity, with authored presentation, blackboard, relation markers and perk-list links |
| factionIdentities | `/definitions/factionIdentities` | [physical FactionIdentity owners](catalog-faction-identities.md) with protected Locale, security and Tag links, exact ordered encounter weights and original NPC joins |
| reputationScopes | `/definitions/reputationScopes` | physical scopes, protected names and descriptions, icon paths, exact standing-map limits and ordered standing links |
| reputationStandings | `/definitions/reputationStandings` | authored rank names, descriptions, perk text, icon paths, gating and exact progression values |
| reputationPerks | `/definitions/reputationPerks` | physical perk lists, ordered scope/standing bindings, typed item/category rewards, original words and unclassified authored variants |
| reputationTriggerRecords | `/definitions/reputationTriggerRecords` | reusable physical sandbox definitions with original ordered manual trigger slots |
| reputationRewardAmounts | `/definitions/reputationRewardAmounts` | physical reward amount Records with their exact signed amounts |
| reputationContexts | `/definitions/reputationContexts` | physical contexts, authored sort order, ordered scope occurrences, protected and original dynamic display properties |
| missionTypes | `/definitions/missionTypes` | canonical physical Record headers, per-field provenance and protected source text |
| missionLocalities | `/definitions/missionLocalities` | sourced physical Record headers and ordered available-location slots with original target resolution |
| missionScenarios | `/definitions/missionScenarios` | physical MissionScenario identity, authored variables, cycles, schedule and flags |
| contractScenarios | `/contractScenarios` | Faction rewards, progression and authored flags. Runtime activity is outside the catalog. |
| lootTables | `/lootTables`, `/definitions/lootTables` | weighted archetype links/order |
| lootArchetypes | `/lootArchetypes`, `/definitions/lootArchetypes` | weighted typed selectors/constraints/order |
| lootPoolFilters | `/definitions/lootPoolFilters` | complete ordered original fields/values in an owner-local flat graph; exact declarations, every slot/error parameter, per-datum origins |
| legacyLootTables | `/legacyLootTables` | actual distinct source generation, not compatibility duplicate of LootV3 |
| legacyLootArchetypes | `/legacyLootArchetypes` | source generation/secondary/spawn-with relationships |
| mineableEntities | `/definitions/mineableEntities` | physical entity identity, ordered mining and radar declarations, and a sourced derived scan signature |
| crafters | `/definitions/crafters`, `/projections/crafterHosts` | Physical stations with authored limits, queues and modifiers. Proven ship mounts use physical Record joins and original port routes. |
| cargoManifests | `/definitions/cargoManifests` | physical CargoManifest definitions with ordered fill and spawn rules, exact numbers, references and authored remainder |
| missionLocationTemplates | `/missionLocationTemplates` | Each template (#816) carries its own [location configuration](catalog-location-configuration.md). Physical placements have separate identities. |
| missionBoards | `/configurations/missionBoards` | physical Entity component owners and authored career, notice and other board variants with original faction References ([contract](catalog-location-vocabulary.md#mission-board-providers)) |
| locationClasses, locationFunctions, locationSizes, location registries | `/definitions/locationClasses`, `/definitions/locationFunctions`, `/definitions/locationSizes`, `/definitions/locationRegistries` | physical definitions and registries, including zero-field identities and ordered scope and Reference arrays ([contract](catalog-location-vocabulary.md)) |
| contractShipSpawns | `/contractShipSpawns`, `/projections/contracts` | Contract occurrences link to shared descriptions by `poolGuid`. |
| contractLocationQueries | `/contractLocationQueries`, `/projections/contracts` | Contract occurrences link to the authored condition tree (#1011) by `queryGuid`. The game chooses the actual location. |
| contractTemplates | `/definitions/contractTemplates`, `/configurations/contractTemplates`, `/configurations/missionProperties`, `/configurations/missionFlows` | one physical owner source arena, original cut-root parent/field positions, typed links and meanings; permanent contextual outputs without duplicate raw values |
| missionBrokerEntries | `/definitions/missionBrokerEntries`, `/configurations/missionBrokerEntries`, `/configurations/missionProperties`, `/configurations/missionFlows` | one physical Broker header and full original source arena; typed owner links, shared meanings, and separately bound reputation requirement and reward context |
| contractNpcSpawns | `/contractNpcSpawns`, `/projections/contracts` | Contract occurrences link to shared descriptions by `poolGuid`. NPC definitions have separate physical identities. |
| contractEntitySpawns | `/contractEntitySpawns`, `/projections/contracts` | Contract occurrences link to shared descriptions by `poolGuid`. These describe authored possibilities. |
| missionPropertySets | `/missionPropertySets`, `/projections/contracts` | Contract rows link the ordered declarations through `propertySetGuids`. Sets retain owner and location identity. |
| shipStoreSlugs | `/shipStoreSlugs` | Curated store mapping, including retired entries. |
| itemRecovery | `/configurations/itemRecoveryEconomy`, `/configurations/itemRecoveryOverrides`, `/configurations/itemRecoveryPolicy` | original economy generations, override groups, policy conditions and notification fields |
| LocalisedText nested everywhere | `/texts/publicNames`, `/texts/gameTexts` | Localized fields refer to public names or protected game texts by key. Language policy and source availability apply across both tables. |
| ItemStats shared Health/ResourceStates | `/configurations/durability`, `/configurations/resourceComponents` | Health and resource declarations can occur independently of any specialist component. |

## Scope

This map covers the common CLI and GUI catalog writer. Other export formats
have their own contracts. See the [catalog guide](catalog.md) for publication,
selection and source profiles.
