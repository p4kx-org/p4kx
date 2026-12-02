# Catalog v3 data-family map

This maps the selected target contract in [ADR-0356](adr/0356-catalog-v3-uses-canonical-source-typed-tables.md).
It is a coverage inventory, not a claim that the current serializer implements every target field.
D=definitions, C=configurations, A=declarations, P=placements, V=projections, T=texts. Tables are
specific typed datasets with explicit source scope, availability, identity, selection and measured
health. Seed field lists never exclude further useful declared source facts found by a ticket's survey.
[ADR-0357](adr/0357-source-encryption-provenance-is-explicit-per-data-value.md) requires the origin
marker directly on every source-backed data value, including nested values and language variants.

The inventory contains all 50 existing Kinds and all 51 catalog-lane tickets at the decision baseline,
including the completed #816/#846/#1011. Independent media, package and platform tasks keep their
own formats and acceptance gates. Declined #269/#284 stay closed and do not create output dialects.
The implemented canonical Record families share the [eight-field source header](catalog-record-headers.md):
raw name, exact filename and layout-aware metadataTag remain distinct from convenience className/
recordPath and Tag taxonomy fields. Header coordinates use the original DCB physical index in
dataforgeRecordHeader; genuine body paths, identity, selection and counts retain their meaning.

## Every open catalog issue

[Particle library sources](catalog-particle-libraries.md) added in #1150 are exported in `definitions.particleLibraries` with scoped `RainOcclusion`, exact field provenance and original light tokens.

| Issue | Owning contract location | Facts/cardinality/scope kept |
|---|---|---|
| #844 | P.containerInstances, P.starmapPlacements | XML/Child/entxml/HCD declared traversal; reusable tile instances; local/world transforms, source chain and limits; existing LIVE placement convention |
| #845 | P.locationInstances | Sector, cluster and location hierarchy, authored metadata, transforms, HCD presets and same-container EntXML Harvestable Multi Configuration bindings |
| #847 | D.lootThemes, D.lootSecondaryChoiceSingleLayers, D.lootSecondaryChoiceMultiLayers, D.hierarchicalContextualDataPresets, D.lootGenerationGlobalParams, D.subHarvestableConfigs, D.subHarvestableMultiConfigs, C.lootGeneration | Theme links in subconfigs and physical Entity constraints, ordered secondary choices, HCD hierarchy and overrides, and category order. |
| #848 | D.planetResources | Entry GUID/name/bMinable/tintPalette and source Entry, exact missing/null/zero/invalid states, shared JSON/GUID/path reader ([contract](catalog-planet-resources.md)) |
| #849 | D.climateAssets, D.geologyAssets, D.creatures | [Climate and geology](catalog-planet-assets.md), [fauna](catalog-planet-creatures.md) and the checked body-assignment boundary (ADR-0389) |
| #1041 | T.publicNames, T.gameTexts + language source diagnostics | key-by-key oracle and independent resolver regression; missing language/key/placeholder separate; no lowered global threshold |
| #1044 | D.commodities, D.resourceTypes; V.commodityPresentation | Commodity GUID identity; shared nullable ResourceType link; resource-only fallback; first selected-group/refined/name facts; physical target provenance; Build-bound observed counts |
| #1047 | C.missionProperties[].value.scopedLocation | faction/class/size/function/other/relative filter families, positive/negative singular/plural typed variants, raw enum and owner-local weak links; no chosen location |
| #1048 | All matrix locations + integrated inventory | Full source inventory, serialization and final lane coverage. Worn armor, clothing, item radar and shared resistance macros have [canonical source tables](catalog-worn-gear.md). [Mining and attachable modifiers](catalog-mining-configurations.md) have independent physical owners and global laser definitions. |
| #1049 | exportHealth, completeness, sources, SourceValue, Link | measured source-vs-row counters, exact failed identities, source/Entry operations, strict accounting, normal gate before create, diagnostic mode/cancellation/write safety |
| #1050 | Development-only source map/reference tests | declared/present/populated/exported/unhandled; exact Build offline comparison, primitive arrays, silent omission/unknown union/empty target; no runtime export mode |
| #1051 | D.ammoDefinitions, D.explosionDefinitions, C.ammoContainers, A.ammoBindings, V.weaponMagazineResolutions | Physical definitions, typed projectile/physics/falloff/penetration/explosion/conversion fields and the existing primary weapon view. Container settings and both authored ammo slots retain physical identity. Weapon magazine slots preserve authored order, conditions and the raw ignore flag. Launcher interpretation belongs to #1052. [Ammunition definitions](catalog-ammo-definitions.md) |
| #1052 | C.weaponActions, V.weaponProjectileAmmoSelections | Authored action tree and original entry metadata, including timing, modifiers, beam damage, launcher selectors and separate heat inputs. The projectile projection joins eligible direct actions to a proven original primary or secondary ammo slot. [Weapon actions and ammunition](catalog-ammo-definitions.md#authored-weapon-actions-and-launchers) |
| #1053 | C.weaponActions; D.weaponActionRecoilDefinitions, D.weaponProceduralAnimations, D.actorProceduralRecoilConfigs, D.weaponProceduralClips, D.actorProceduralRecoilModifiers, D.weaponAnimationSources, V.weaponPlayerAnimationCandidates | Physical action and component links, ordered stance and aim filters, recoil and animation records and original modifier/curve fields. Player controller, database and fragment declarations retain physical paths and exact source timing fields. Candidate relations keep playback and duration unverified. [Weapon configurations](catalog-ammo-definitions.md#authored-weapon-actions-and-launchers) |
| #1144 | C.blueprintTiers, V.weaponCombatBases | Sourced physical tier and cost positions, original mode and selected ammo identity, versioned factory alpha/DPS/flight distance, explicit unavailable action states and shared client fixtures. [Crafting quality formula](catalog-combat-quality.md) |
| #1054 | C.shieldConfigurations | original five fields, four reserve ratios, electrical resistance, stun, all ordered indexed resistance/absorption slots, state/effect metadata; no guessed slot semantics |
| #1055 | C.quantumDrives | distinct standard/spline parameter sets and full calibration/state/effect/VFX, heat/thermal-energy and boost fields; legacy flat values map only to standard |
| #1152 | C.cargoLoadingGlobals, C.shopCommodityGlobals; C.quantumDrives | Physical cargo and shop defaults, exact sourced timing and fee values keyed by SCU, and the consumer convention for quantum acceleration. [Cargo loading](catalog-cargo-loading.md), [quantum drives](catalog-quantum-drives.md) |
| #1056 | C.missileConfigurations, C.explosives | Authored launch/lifetime/safety, targeting/signal/emissions/proximity, boost/intercept/terminal GCS phases/PID/vectors, shake and additional original References. [Missile configurations](catalog-missiles.md) |
| #1057 | D.inventoryContainers, C.inventoryConfigurations, C.itemBounds, C.interactions | [Authored inventory storage and item bounds](catalog-inventory-storage.md) and [interaction declarations](catalog-inventory-interactions.md), including item/vehicle References, stored UI fields and original interaction links |
| #1058 | C.durability, C.degradation, C.distortion | health-only available independently, full health/caps/resistance/repair/salvage/destruction/propagation/degradation/distortion; owning SHealth reader shared |
| #1059 | C.resourceComponents, C.resourceConnections, C.resourceNetworkParameters | flags/priority/repair, states/signatures, paired consumption-generation deltas, named unit members, power ranges/constraints/self-repair and actual power/heat connection fields; separately owned global shipPassDestroyedPartDamageToComponent, shipPassDestroyedPartDamageToChild, shipDestructionBufferMultiplier and shipDestructionHealthThreshold. [Resource components](catalog-resource-components.md) |
| #1146 | D.locationResourceSlots | Original slot counts, authored tags and independent links from physical mission module declarations. [Resource slot definitions](catalog-location-configuration.md#resource-slot-definitions) |
| #1171 | D.locationEntityDeclarations | Physical declarations with ordered tags, resource-slot links, delivery descriptions and hauling-target bindings. [Location entity declarations](catalog-location-configuration.md#location-entity-declarations) |
| #1172 | D.flareLibraries | Physical lens flare libraries with ordered authored elements, typed parameters, and source-bound texture links. [Lens flare libraries](catalog-flare-libraries.md) |
| #1173 | C.radarAudio | Original radar audio zooms, categories and sound event slots with typed syntax and exact origins. [Radar audio](catalog-radar-audio.md) |
| #1147 | C.radarOptions | Original GameMode radar flags, including `allowFPSPingWave`, with individual origins and explicit absent/invalid states. [Authored GameMode radar options](catalog-resource-components.md#authored-gamemode-radar-options) |
| #1149 | D.proceduralPlanetAudio | Physical DataForge audio controls, sourced RTPC identifiers and original ordered audio collections. [Procedural planet audio](catalog-procedural-planet-audio.md) |
| #1060 | C.flightControllers, C.ifcs, C.thrusters; P.installedConfigurations | [Original controller, IFCS and thruster components](catalog-flight-configurations.md) and resolved Loadout links. Separate motion, afterburner, curves, fuel and efficiency fields. Invisible ports and independent docked-vehicle roots remain addressable. |
| #1061 | C.fuelTanks, C.fuelIntakes, C.resourceContainers | Physical flow, interaction and audio configuration, concrete capacity units, restrictions, composition and quality. Commodity and Loadout references join the canonical rows. [Contract](catalog-fuel-capacity.md) |
| #1062 | C.vehicleArmor | exact signature, damage, penetration and deflection inputs and the original inline health curve. [Vehicle armour](catalog-vehicle-armor.md) |
| #1063 | C.facilities; C.itemPorts; D.medicalItemTierConfigs; A.itemRoomAssociations; P.facilityInstances; P.facilityInteriorCoverage | [Authored facilities with Loadout and nested SOC room placements](catalog-ship-facilities.md). Join inventory, personal-weapon holder ports and facilities by physical owner. Keep repeated original positions and explicit scope findings |
| #1153 | C.facilities | [Cargo Grid capacities](catalog-ship-facilities.md#cargo-grid-facilities) with physical inventory selectors, exact operands and independent mining-only and visibility flags |
| #1064 | A.resourceNetworkLinks; A.roomAssociations; P.resourceNetworkNodes; P.resourceNetworkLinkBindings; P.roomAssociationBindings | original InternalHardpointLinks and InternalResourceLinks; repeats/cycles/non-relay links; exact context endpoints, ambiguity; isRelay evidence, declared fuse restrictions, room/bone associations. [Topology declarations](catalog-resource-topology.md) |
| #1065 | D.tags with authored child arrays; A.tagRoots, A.entityTags; V.tagPaths | original root/child edges/multiparents/repeats/unlisted/legacy IDs; physical duplicate GUIDs; actual selected-occurrence path provenance; Entity GUID tags distinct from AttachDef words/Record tags; complete taxonomy scope ([contract](catalog-tags.md)) |
| #1066 | D.factions | sourced reaction, friendly-fire, relationship and legal configuration, direct names and descriptions, reputation links and remaining owned fields. [Faction definitions](catalog.md#faction-definitions) |
| #1067 | D.starmapObjects, D.starmapTypes, D.starmapPresets, D.starmapAmenities | Visibility, travel, loading, scanning, body recovery, radar and assets. Original jurisdiction, affiliation and amenity links, full preset owned blocks and separate placement. [Type, preset and amenity definitions](catalog-starmap-definitions.md) |
| #1068 | C.jumpPointConfigurations, C.globalJumpPointConfigurations; P.jumpEndpoints; A.jumpConnections | Stored operating and global parameters, physical endpoint occurrences, and original partner evidence and direction. Scoped absence and ambiguity remain explicit. [Jump points](catalog-jump-points.md) |
| #1069 | D.resourceTypes; C.resourceContainers | named cargo packaging slots/media/validation/volatility/properties/quality and actual links; no second ResourceType model; MineableElement multiplicity unchanged |
| #1070 | D.shopInventories; A.shopInventoryResolution | both source JSON shapes, unlinked/placeholder files, ShopID evidence, ordered duplicate lines/all GUID alternatives, price/stock/rental raw units; per-shop resolved/placeholder/ambiguous/missing/unreadable/unscanned/noDeclaredFile |
| #1071 | C.consumables; D.consumableTypes, D.consumableSubtypes | Physical components and reusable subtype links, ordered ratios, authored cargo units and flags, five typed effect families and original field arenas. [Consumables](catalog-consumables.md) |
| #1072 | D.jurisdictions, D.infractions, D.infractionSets | One canonical jurisdiction reader, authored defaults and ordered overrides with their owners, fines, thresholds, timers, prison, exemptions and original links. [Law definitions](catalog-law.md) |
| #1073 | D.factionReputations, D.reputationStandings/scopes/contexts; D.reputationPerks, D.reputationTriggerRecords, D.reputationRewardAmounts, C.reputationTriggers | complete perks/unlocks/rewards/conditions/display/headquarters/founding/leadership/focus/assets; exact String vs Locale; no fabricated reward |
| #1074 | C.locationData, C.missionModules, C.missionLimits; D.securityNetworkManifests, D.missionModuleDeclarations | exact modules/limits/autoSpawnSettings, location-qualified declarations, moduleDeclaration.spawnedEntities, [security graph](catalog-security-network-manifests.md) and faction inheritance; independent of current enabled/matched state |
| #1075 | D.missionItems; A.missionTokenInputs; V.missionTitles | all static definition/candidate/tag/link/config data; debug selections separate; only unambiguous non-debug static expansion, original key/token/unresolved reason retained |
| #1076 | C.blueprintTiers[].research | absent block/present-empty/present-known/unsupported/unreadable; known CraftingRecipeCosts_Base/CraftingResearchUnlock_Base bases, no invented concrete production payloads |
| #1077 | C.emp, C.quantumInterdiction, C.jumpDrives, C.jumpDriveFlightTuning, C.jumpTunnelForces | all device modes/timing/state/trigger/resource fields, jammer/pulse distinct, jump-drive tuning/tunnel forces; separate quantum-drive/world endpoint owners |
| #1078 | C.countermeasureEmitters, C.explosives, C.hackingChips, C.hackableDevices; C.interactions | Original launcher routes, signature profiles, capacity and restock, arming, fuses, sensors and triggers. Ammo owns shared damage and physics. Chip values, tags and modifiers retain order. Target devices own error checks, timing and audio. Interaction state machines own hacking outcome links. [Countermeasure emitters](catalog-countermeasure-emitters.md), [Explosive components](catalog-explosives.md), [Hacking chips and devices](catalog-hacking-chips.md) |
| #1079 | T.publicNames, T.gameTexts, T.languagePolicy, T.languageSources | all available supported languages once, exact keys, resolution policy/per-kind/per-key/per-language states and counters, separate public/protected reference domains with x-gameText closure; canonical maps replace duplicate old wire fields |
| #1080 | C.itemRecoveryEconomy, C.itemRecoveryOverrides, C.itemRecoveryPolicy | independent direct and nested economy fields, authored overrides and condition arrays, protected notification text |
| #1081 | C.missionFlows; D.contractTemplates and D.missionBrokerEntries source.values[].action | typed MultipleActions and PickRandomAction, ordered entries, exact Single bits, owner-local weak links, iterative traversal, explicit cancellation and required unknown failures |
| #1082 | D.contractTemplates and D.missionBrokerEntries source.values; C owner valueMeanings; missionPropertySets[].properties[].value | AutoSpawns target, concrete closet options and ordered positive/negative Tag slots; C links the actual recognized source value. [Mission property values](mission-property-values.md#automatic-spawns) |
| #1083 | D.geologySets, D.geologyTextureSets, D.soils, D.soilTextureSets, D.shadingClasses, D.ecosystems | all listed layer/scalar/texture/audio blocks and declared graph, Entry identity/path; empty RTPC/switch arrays only establish presence/count, populated unknown diagnosed. [Planet terrain definitions](catalog-terrain-definitions.md) |
| #1048 | D.loadoutAssortments | Physical original assortments with ordered groups, every alternative, requirements and complete nested original values. [Loadout assortments](catalog-loadout-assortments.md) |
| #1084 | D.autoSpawns, D.autoSpawnSets, D.encounterIndices, D.npcArchetypes, D.npcClassPools | direct/archetype/pool classes, manual/reference sets, ordered identity branches/weights/delays/assignments/inventory/tags, all declared targets. [NPC spawn definitions](catalog-npc-spawn-definitions.md) |
| #1085 | D.factionIdentities | name/description/factionTag/Faction/security links, ordered encounter weights and theme tags, multiple identities per Faction; separate identity namespace |
| #1086 | D.contractScopes, D.missionScenarios, D.locationClasses/functions/sizes, D.locationRegistries; C.missionBoards, C.localContractGenerators; A.contractScenarioRequirements | all seven scope members/text/icon, zero-field dictionaries, registry order, source scope/positive-negative DNF/identity list; board variants, inherited required scenarios |
| #1087 | C.itemPorts, C.itemAttachmentConstraints; loadout source constraints | Physical port and item alignment declarations, original enum labels and option status, stored center-of-mass check and exact owner links. [Contract](catalog-item-port-alignment.md) |

C.weaponActions owns the physical weapon component and its action nodes. Reusable recoil, animation and clip Records have their own definition rows with source headers.

## Every existing catalog data family

Source inventory is current contract.rs:69-181 and generated schema's top required list. No existing family disappears merely because its issue is closed. Mappings below describe its canonical owner, not blanket copying of old aggregates.

| Existing root field(s) | Proposed owning contract | Preserved distinction |
|---|---|---|
| manufacturers | D.manufacturers | Sourced raw header/code and owned Localization states; canonical public Name/protected Description; physical target-row joins |
| items | D.items; C.itemAttachmentConstraints | Shared original header and physical component positions; source grade, manufacturer, mass and texts. Join authored classification and tags by owner and slot. [Item definitions](catalog-item-definitions.md) |
| ships | `ships`; `projections.shipBaseFacts` | Entity identity, playability, role, career, mass, hull, size and crew remain on the Ship row. Sourced cargo totals and physical mounts use the [base facts projection](catalog.md#projected-cargo). The earlier vehicle `manufacturerGuid` comes from `vehicleManufacturer.manufacturer.value.guid.value`. `attachmentManufacturer` carries the separate AttachDef declaration. |
| commodities | D.commodities; V.commodityPresentation | Entity vs resource fallback, GUID identity, existing first Resource/group/name/density meaning |
| resourceTypes | D.resourceTypes | complete resource source fact owner |
| resourceGroups | D.resourceGroups; A.resourceGroupMembers; V.resourceGroupParents | all direct ordered memberships, repeats/nulls/cycles; first-selected parent retains actual physical/slot provenance ([contract](catalog-resource-groups.md)) |
| blueprints | D.blueprints; C.blueprintTiers; P.blueprintPresentation | complete physical source arena, flat typed tiers/costs and Research, first-tier ingredients and sourced convenience choices |
| blueprintCategories | D.blueprintCategories | implemented fieldless physical category definitions with the shared eight sourced header fields; no fabricated name, rule or hierarchy |
| blueprintCategoryLists | A.blueprintCategoryLists | implemented type-wide physical category database declarations, independently filtered; shared eight-field header and ordered stateful references without a category catalog join ([contract](catalog-blueprint-category-lists.md)) |
| gameplayProperties | D.gameplayProperties | all four authored fields, owner-local flat transformation occurrences, ordered overrides, exact numbers and public inert TextForms; no guessed stat link ([contract](catalog-gameplay-properties.md)) |
| qualityDistributions | D.qualityDistributions | complete physical declarations, exact numeric tokens and ordered nullable overrides; shared eight-field header and inline/recordRef/emptyBase forms ([contract](catalog-quality.md)) |
| qualityQuantizations | D.qualityQuantizations; V.qualityQuantizationResources | all ordered raw bands and physical alternatives; genuine first-eligible nominal-GUID inverse, explicit eligibility and independent per-value sources ([contract](catalog-quality.md)) |
| blueprintPools | D.blueprintPools; V.blueprintPoolWeights; A.blueprintRewardSources | Physical pool owners, original ordered reward slots, exact weights and authored references, physical-owner weight sums and observed original pool references |
| dismantleProcesses | D.dismantleProcesses | physical process header, exact efficiency and duration components with derived whole seconds |
| craftingGlobal | C.craftingGlobal | true global parameters, explicit presence/owner |
| paints | D.paints; A.paintShipCompatibility | item identity plus fit relationship |
| loadouts | loadouts; C.itemPorts | nested resolved default attachments use root and port occurrence paths, with immediate source facts. Authored DataForge port restrictions have a separate configuration owner. |
| starmapObjects | D.starmapObjects; P.starmapPlacements | identity/navigation definition vs physical placement/world projection |
| object-container XML | P.containerInstances | resolved physical SOCpak occurrences with system-local instance keys, exact declaring paths and local/world transforms |
| location physics grid XML | P.locationPhysicsGrids | typed descriptor ownership, ordered original controls and voxel references joined by the exact physical container |
| unresolved external Child links | P.unresolvedContainerLinks | authored occurrences with exact descriptor/Child identity, raw sourced attributes, poses, directory resolution and target read status |
| typed location Children | P.locationInstances | authored hierarchy and component declarations along the same physical container routes, with independent source-backed local and system transforms |
| contracts | D.contractGenerators; V.contracts; V.missionTitles; A.contractPropertySetLinks | complete physical Generator arena, actual contract/subcontract occurrences, derived title and description with immediate per-language origin, and standing/reward/fact precedence ([contract](catalog-contract-generators.md)) |
| mineableElements | D.mineableElements | element-local instability/resistance; many per ResourceType |
| refiningProcesses | D.refiningProcesses | stored refining relationships/parameters |
| mineableCompositions | D.mineableCompositions | ordered elements/ranges and source links |
| miningGlobalParams | C.miningGlobal | all current/v5 values, including completed #846 compositionMassMultiplier |
| harvestableProviderPresets | D.harvestableProviderPresets | provider groups/areas/elements/loot references |
| subHarvestableMultiConfigs | D.subHarvestableMultiConfigs | ordered slots/configs/themes; not current server contents |
| harvestableLocations | P.harvestableLocations | original preset/container/system/object relation, contextual identity |
| lootContainers | P.lootContainers | original config/container/system/object relation, contextual identity |
| reached Loot EntXML container-link documents | A.lootEntityContainerDocuments | intrinsic containing/nested physical Entry identity; normalized original XML nodes and per-attribute link/config sites; exact sourced directory candidates, no global GUID ownership or invented placement; limited to documents reached by the existing Loot walk ([contract](catalog-loot-source.md#original-container-link-documents-reached-by-the-loot-walk)) |
| shops | D.shops; A.shopInventoryResolution | registry identity/type/brand/place, conservative all-sources-agree resolution |
| factionReputations | D.factionReputations; C.reputationTriggers | physical reputation owners, distinct from Faction/FactionIdentity, with authored presentation, blackboard, relation markers and perk-list links |
| factionIdentities | D.factionIdentities | [physical FactionIdentity owners](catalog-faction-identities.md) with protected Locale, security and Tag links, exact ordered encounter weights and original NPC joins |
| reputationScopes | D.reputationScopes | physical scopes, protected names and descriptions, icon paths, exact standing-map limits and ordered standing links |
| reputationStandings | D.reputationStandings | authored rank names, descriptions, perk text, icon paths, gating and exact progression values |
| reputationPerks | D.reputationPerks | physical perk lists, ordered scope/standing bindings, typed item/category rewards, original words and unclassified authored variants |
| reputationTriggerRecords | D.reputationTriggerRecords | reusable physical sandbox definitions with original ordered manual trigger slots |
| reputationRewardAmounts | D.reputationRewardAmounts | physical reward amount Records with their exact signed amounts |
| reputationContexts | D.reputationContexts | physical contexts, authored sort order, ordered scope occurrences, protected and original dynamic display properties |
| missionTypes | D.missionTypes | canonical physical Record headers, per-field provenance and protected source text |
| missionLocalities | D.missionLocalities | sourced physical Record headers and ordered available-location slots with original target resolution |
| missionScenarios | D.missionScenarios | physical MissionScenario identity, authored variables, cycles, schedule and flags |
| contractScenarios | D.contractScenarios | faction reward tiers/progression, source flags, no active state |
| lootTables | D.lootTables | weighted archetype links/order |
| lootArchetypes | D.lootArchetypes | weighted typed selectors/constraints/order |
| lootPoolFilters | D.lootPoolFilters | complete ordered original fields/values in an owner-local flat graph; exact declarations, every slot/error parameter, per-datum origins |
| legacyLootTables | legacyLootTables | actual distinct source generation, not compatibility duplicate of LootV3 |
| legacyLootArchetypes | legacyLootArchetypes | source generation/secondary/spawn-with relationships |
| mineableEntities | D.mineableEntities | physical entity identity, ordered mining and radar declarations, and a sourced derived scan signature |
| crafters | D.crafters; V.crafterHosts | Physical stations with authored limits, queues and modifiers. Proven ship mounts use physical Record joins and original port routes. |
| cargoManifests | D.cargoManifests | physical CargoManifest definitions with ordered fill and spawn rules, exact numbers, references and authored remainder |
| missionLocationTemplates | D.missionLocationTemplates; C.locationData | completed #816 remains; actual configuration distinct from placed location |
| missionBoards | C.missionBoards | physical Entity component owners and authored career, notice and other board variants with original faction References ([contract](catalog-location-vocabulary.md#mission-board-providers)) |
| locationClasses, locationFunctions, locationSizes, location registries | D.locationClasses/functions/sizes; D.locationRegistries | physical definitions and registries, including zero-field identities and ordered scope and Reference arrays ([contract](catalog-location-vocabulary.md)) |
| contractShipSpawns | V.shipSpawnPools; A.spawnOccurrences | existing content identity/projection and authored occurrences separated |
| contractLocationQueries | V.locationQueries; A.locationQueryOccurrences | strict typed source condition tree (completed #1011), content identity, no query execution |
| contractTemplates | D.contractTemplates; C.contractTemplates/missionProperties/missionFlows | one physical owner source arena, original cut-root parent/field positions, typed links and meanings; permanent contextual outputs without duplicate raw values |
| missionBrokerEntries | D.missionBrokerEntries; C.missionBrokerEntries/missionProperties/missionFlows | one physical Broker header and full original source arena; typed owner links, shared meanings, and separately bound reputation requirement and reward context |
| contractNpcSpawns | V.npcSpawnPools; A.spawnOccurrences | legacy content description remains distinct from new independent NPC graph |
| contractEntitySpawns | V.entitySpawnPools; A.spawnOccurrences | source/content identities, no active spawned Entity claim |
| missionPropertySets | A.missionPropertySets; A.contractPropertySetLinks | exact owner/location hash, all source declarations and selected Generator scope |
| shipStoreSlugs | V.shipStoreSlugs | explicitly curated source, slugs/retired mapping, not Archive-authored |
| itemRecovery | C.itemRecoveryEconomy, C.itemRecoveryOverrides, C.itemRecoveryPolicy | original economy generations, override groups, policy conditions and notification fields |
| LocalisedText nested everywhere | source Locale/String at owner + T.publicNames/T.gameTexts | all languages and existing normalization rules without permanent duplicates |
| ItemStats specialist blocks | family C tables | Weapon/Shield/Quantum/PowerPlant/Cooler/Missile/SuitArmor/Clothing/Radar/Tractor/WeaponModifier/MiningLaser/MiningModifier; exact old values move, no loss |
| ItemStats shared Health/ResourceStates | C.durability/C.resourceComponents | independently available, old gate not transferred |

## Noncatalog inventory boundaries

Catalog does not absorb the remaining media/audio/archive/platform/render/screen packaging tasks merely because it shares sources. #1088-1114, #827/#1019/#1022-1024/#1030/#1037/#1038/#1040, #627/#668/#775/#979/#972/#993-995/#1006/#1090/#1091 and #1103-1108 remain their actual lane. Archive metadata may feed sources/health only through the owning source Interface; native/runtime work belongs to Root. #1115/#1116 coordinate integration/release, not new catalog payloads. Completed #1118/#1121/#1123 Archive-key disclosure is retained where applicable; no key material enters catalog. Declined #269/#284 create no compatibility format requirement.
