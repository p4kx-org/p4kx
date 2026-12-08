# Released catalog field migration

The frozen [v0.4.2 schema](../crates/p4kx-export/tests/fixtures/catalog-v0.4.2.schema.json)
matches `schemas/basetool-catalog.schema.json` at the `v0.4.2` release tag. Use that schema to
inventory the released fields. A synthetic v2 instance may leave entire lists empty.

The inventory tracks every declaration under the 53 released root fields. Each occurrence
has a wire path and a traversal path through the schema, including the keyword and index of
each tagged or nullable branch. A recursive reference is recorded at the point where it returns
to an active schema node. This finite inventory works for every root even when definitions are
shared. A schema keyword outside the supported vocabulary fails the inventory.

The [migration tests](../crates/p4kx-export/tests/catalog_schema/legacy_v2_migration.rs)
account for all 53 released roots through field paths and documented migration rules.
These rules include intentional removals such as the
[crafting station issue codes](#crafting-station-issue-codes). The
[retained path tests](../crates/p4kx-export/tests/catalog_schema/legacy_v2_metadata.rs)
also compare the unchanged branches in both v3 document formats.

A path check establishes where to read a field. Same-Build comparisons are needed to
verify values, joins and selection rules. For templates and brokers the tests check
coverage of the released branches and the existence of their documented entry points.
The [mission field guide](catalog-v2-mission-migration.md) explains how to follow
those entries to the original declarations and contextual values.

P4KX 0.5.0 writes catalog schema v3. Re-export the original inputs to obtain v3 physical identities.
In the default `p4kx-catalog-markers` document, read the datasets under `catalog`. In a Full
provenance document, read the datasets from the root. Both formats carry the same `state`, `value`
and `containsEncryptedSource` for a sourced field. Full provenance also provides `sourceUsesRefs`
and `sourceSetComplete`. See the [catalog formats](catalog.md).

## Document metadata

Read these fields relative to the catalog object in the chosen format.

- `schemaVersion` changes from 2 to 3. The outer marker `formatVersion` versions the envelope.
- `source` keeps all released paths, including the nullable Build and its nested fields.
  Read `archiveKey` and `encryptedEntriesUnread` for the added encryption information.
- `completeness` keeps each released kind's key, including keys whose data moved into
  separate tables. Read `status` and, for a partial selection, `filter`. Check
  [export health](catalog-export-health.md) separately for problems reading the selection.

## Blueprint categories, pools, gameplay properties, manufacturers and commodities

| Released field | Catalog v3 |
| --- | --- |
| `blueprintCategories[].guid`, `className`, `recordPath` | Corresponding sourced field's `value` under `definitions.blueprintCategories.rows[]`. |
| `blueprintCategories[].name` and its `key`, `en`, `de` | The released writer always used an empty placeholder. The original category Records have no name field. Use the sourced class name when an application needs a category label. |
| `blueprintPools[].guid`, `className`, `recordPath` | Corresponding sourced field's `value` in `definitions.blueprintPools.rows[]`. Use the DataForge input and `recordIndex.value` to distinguish physical pools with the same GUID. |
| `blueprintPools[].entries` | `definitions.blueprintPools.rows[].blueprintRewards.value[]` retains the original slot order and each slot's source state. |
| `blueprintPools[].entries[].blueprintGuid`, `weight` | For a present slot, read `value.blueprintRecord.value.guid.value` and `value.weight.value`. The Reference also carries resolution status and physical target identity. The weight retains its original numeric representation. |
| `blueprintPools[].totalWeight` | `projections.blueprintPoolWeights.rows[].totalWeight.value` carries exact Single bits and a nullable finite value. Match `pool.inputRef` and `pool.recordIndex.value` to the same physical pool definition. |
| `blueprintPools[].rewardSources` | Read `declarations.blueprintRewardSources.rows[]` for the original pool-reference occurrences. When resolved, join `pool.value.targetRecordIndex.value` to the physical pool definition within the same input. Keep unresolved References and their original storage in `poolStorage`. |
| `blueprintPools[].rewardSources[].recordGuid`, `recordPath`, `contractId`, `contractName`, `chance` | Read `guid.value`, `recordPath.value`, `contractId.value`, `contractName.value` and `chance.value` on each joined occurrence. The referencing Record index and `sourceOrdinal.value` distinguish repeated occurrences. |
| `gameplayProperties[].guid`, `className`, `recordPath` | Corresponding sourced field's `value` under `definitions.gameplayProperties.rows[]`. |
| `gameplayProperties[].name` | Join `definitions.gameplayProperties.rows[].propertyName.value` to `texts.publicNames[].id.value`. |
| `gameplayProperties[].name.key` | `key.value` of that public-name entry. |
| `gameplayProperties[].name.en`, `name.de` | `translations.value.en.displayText.value` or `translations.value.de.displayText.value` on that entry, when the language and value are available. |
| `manufacturers[].guid`, `className`, `recordPath`, `code` | Corresponding sourced field's `value` under `definitions.manufacturers.rows[]`. |
| `manufacturers[].name` | Join `localization.value.name.value` on the manufacturer row to `texts.publicNames[].id.value`. |
| `manufacturers[].description` | Join `localization.value.description.value` on the manufacturer row to `texts.gameTexts[].id.value`. |
| `manufacturers[].name.key`, `description.key` | `key.value` of the corresponding public-name or game-text entry. |
| `manufacturers[].name.en`, `name.de`, `description.en`, `description.de` | The corresponding entry's `translations.value.en.displayText.value` or `translations.value.de.displayText.value` when available. |
| `commodities[].guid`, `className`, `recordPath` | Corresponding sourced field's `value` under `definitions.commodities.rows[]`. |
| `ships[].cargoScu`, `cargoGridsWithIssue` | Read `projections.shipBaseFacts.rows[].cargo.scu.value` and `cargo.gridsWithIssue.value`. Select the Ship by its physical `shipRecordIndex.value` in the same Build. The nominal `shipGuid.value` can identify multiple physical Ship rows. |
| `commodities[].subtypeGuid`, `refinedSubtypeGuid`, `typeGuid`, `densityGramsPerCubicCentimetre` | Corresponding nullable `value` under `projections.commodityPresentation.rows[]`. Join the old Commodity GUID to `commodityGuid.value`. |
| `commodities[].name`, `description`, `displayType` | Read the nullable text reference from the same presentation row. `name` joins `texts.publicNames[].id.value`. Both protected fields join `texts.gameTexts[].id.value`. |
| Commodity `name`, `description`, `displayType` subfields `key`, `en`, `de` | Use the joined text entry's `key.value` and `translations.value.en.displayText.value` or `translations.value.de.displayText.value` when available. |

The released English and German fields used null for missing languages, missing keys,
placeholders and empty display values. Read the sourced cell's state to preserve those
distinctions when importing v3 data.
The text registry carries the decoded source text separately from its display form. For
the full field origins and policies see the [Gameplay Property contract](catalog-gameplay-properties.md)
and the [shared Record header](catalog-record-headers.md).

For the Commodity GUID join, resource fallbacks and exact presentation rules, see the
[Commodity contract](catalog-commodity-types.md).

## Refining processes and mining globals

The [mining migration tests](../crates/p4kx-export/tests/catalog_schema/legacy_v2_mining.rs)
check the individual paths. See [Mining globals and refining processes](catalog-mining-refining.md)
for original number formats and units.

- `refiningProcesses[]` moves to `definitions.refiningProcesses.rows[]`. Read the header,
  speed and quality from the corresponding sourced values. Resolve `processName.value`
  in `texts.gameTexts` for the original key and each language's display text.
- `miningGlobalParams[]` moves to `configurations.miningGlobal.rows[]`. Read each
  corresponding sourced value. Use `cSCUPerVolume` for `cScuPerVolume` and
  `wasteResourceType.value.guid.value` for `wasteResourceTypeGuid`.
- The nested blocks `hitConsistency`, `instability` and `explosion` become
  `hitConsistencyParams`, `mineableInstabilityParams` and `mineableExplosionParams`.
  Read their children inside each block's `value`. The instability fields `curveFactor`,
  `wavePeriod` and `waveVariance` become `instabilityCurveFactor`, `instabilityWavePeriod`
  and `instabilityWaveVariance`. Other released child names stay the same.

## Reputation

The [reputation migration test](../crates/p4kx-export/tests/catalog_schema/legacy_v2_reputation.rs)
checks the released paths in the four tables under `definitions`. Read each table's
`rows`, keep cell states and slot positions, and check Reference resolution alongside
`value.guid.value`. Resolve display names through `texts.gameTexts`.

- In `factionReputations`, read `isNpc`, the UI context in `reputationContextPropertiesUi`,
  and the `allies` and `enemies` lists. Read scope and standing References within
  `alliedParams.value` and `hostilityParams.value`. For the released `lawful` field,
  find `entityLawful` by `name.value` in `propertiesBb.value[].value`. When
  `dynamicProperty.value.kind` is `boolean`, read `dynamicProperty.value.value.value`.
  Keep a missing or unreadable property unknown.
- In `reputationContexts`, follow the scope in `primaryScopeContext.value` and in
  each `scopeContextList.value[].value` slot.
- In `reputationScopes`, read `scopeName` and the initial reputation, ceiling and ordered
  standing links under `standingMap.value`. Each scope can link a subset of the ranks.
- In `reputationStandings`, read `minReputation` and `driftReputation` as tagged
  numbers like the scope bounds. Keep `gated.value`. Use `driftTimeHours.value.finite`
  for display and `rawBits` for the original floating-point representation.

See [SDK reputation queries](catalog-sdk.md#reputation) for contract bounds.

## Blueprints

Join `definitions.blueprints.rows` to `configurations.blueprintTiers.rows` and
`projections.blueprintPresentation.rows` by matching `inputRef` and `recordIndex.value`
to `blueprint.inputRef` and `blueprint.recordIndex`. The released `key` duplicated
`className.value`. Resolve `name` in `texts.gameTexts`. Read `category`, `producedItem`,
`defaultAvailable` and `dismantle` on the presentation. Keep `dismantle.value.processGuid`.
Match `dismantle.value.tier` to the tier source for `tierIndex.value`. Match `firstTier`
to the tier source for `craftTimeSeconds.value`.

Within that owner, resolve `mandatory`, `optional[]` and recursive `select.options[]`
against `costs[].source`. Preserve order and gaps via `position.value`. Branch on
`meaning.type` for a selection count and options, a resource and SCU, or an item and
units. Keep minimum quality for both ingredient types. Parse signed decimal text exactly.

Follow presentation `ingredients[].cost` to the cost and `slot` to the nearest named
selection. Its `meaning.debugName` references original text in `source.values`.
Resolve `meaning.displayName` in `texts.gameTexts` for `slotKey`. Check placeholders
and absent states. Read `context.quantityMultiplier`, the original option at
`context.compositionInclusion` and ordered `context.modifiers[].ranges` including
kind, qualities and endpoints. See the [Blueprint contract](catalog-blueprints.md).

## Loot

`lootTables` and `lootArchetypes` retain their projected fields. Within one input,
join `recordIndex` to the corresponding definition's `recordIndex.value` for authored
values. `legacyLootTables` and `legacyLootArchetypes` keep their names with sourced
fields and array slots. Read exact numbers by storage type. In `lootContainers` read
`entityCount` and the `tagGuid` and `entities` of each `tagCounts.value[]` entry.
A present zero differs from absent and unreadable.

In `definitions.lootPoolFilters.rows` follow the `filter` field's decimal `valueIndex`
into that row's `values`. The struct's `sourceType` supplies the old `nodeType`.
Walk `filters` in order, retaining each `name`, `mode` and nested `filter`.
Read `filterRecord` for the linked GUID and `tagFilter.positiveTags` or
`tagFilter.negativeTags` for tag references. Preserve repeated fields and null
slots. See [Loot source](catalog-loot-source.md).

## Resources, deposits and quality

`mineableCompositions` and `mineableElements` retain their root paths. Resolve
`depositName` in `texts.gameTexts`. Follow `parts.value[].value.mineableElement`
and each element's `resourceType`. Preserve tagged quantities and raw Single bits.

In `definitions.mineableEntities.rows`, read `composition` and `globalParams` on the
mining components. Radar components carry `properties.value.contactType` and
`baseSignatureParams.value` with `signatures` and `scanSignature`. Unwrap each
sourced slot. The released projection selected the first matching component in source
order and substituted zero for invalid signature slots. Keep `sourcePosition`, state
and bits to distinguish those slots from real zeros.

Join `definitions.resourceGroups` to `projections.resourceGroupParents` and
`definitions.qualityQuantizations` to `projections.qualityQuantizationResources`
by GUID and physical Record index in the same input. Follow the selected `parent`.
Resolve group names in `texts.publicNames`. Read `eligibility` with `resourceTypeGuids`.

For [quality](catalog-quality.md), follow the sourced `qualityDistribution`,
`locationOverride` and `qualityQuantization` links. Read `sourceType.value` for
the distribution kind. Branch on `payload.value.type` before extracting inline
curve parameters, `locationOverrideList` or `bands`. Keep override positions,
`entry` payloads, References and empty bases distinct.

## Harvesting and dismantling

`harvestableLocations` and `subHarvestableMultiConfigs` retain their released paths.
The latter projects slot presets. Read `definitions.subHarvestableMultiConfigs.rows`
for the physical configurations.

In `harvestableProviderPresets`, unwrap sourced arrays and slots in order, preserving
gaps. Follow `areaType.value.objectPresetPaths`, geometry tags, `harvestableSetup` and
`clustering`. Keep the preset `harvestable` separate from `spawn.presetClassName` and
the selected `spawn.entity`. Inspect `harvestableEntityClass`, `spawn.entitySelection`
and any consulted `spawn.presetEntityClass` for unresolved links. Read `composition`
and `globalParams` under `spawn.entity.value.miningParams.value`. A modifier identifies
group and element indices only for an exact instance within this provider. Check the
pointer type and slot state at `harvestableElement.value.reference.providerSlot`.

To rebuild the two `craftingGlobal` exclusion lists, collect readable original Record
GUIDs across `configurations.craftingGlobal.rows`, deduplicating each list separately.
`dismantleBlacklistEntityClasses` supplies `dismantleExcludedItemGuids` and
`dismantleBlacklistResources` supplies `dismantleExcludedResourceGuids`. Physical rows
retain slot states, duplicates and unresolved links. Read
`definitions.dismantleProcesses.rows[].blueprint.value.processSpecificData.value`
for tagged `efficiency` and derived `timeSeconds` as signed decimal text.
`dismantleTime` retains days, hours, minutes and seconds.

## Store identities, paints and map objects

`paints` and `shipStoreSlugs` retain their released paths. Consult `shipStorePledges`
separately for store identities without assuming that every pledge has a Ship Record.

Start at `definitions.starmapObjects.rows`. Join `guid.value` and `recordIndex.value`
to `objectGuid.value` and `objectRecordIndex.value` on `placements.starmapPlacements.rows`
in the same input. Read the system, entity name, placement parent `placedUnderGuid`
and three position coordinates in metres there. Keep the authored `parent.value.guid.value`
on the definition even when placement is unavailable. Resolve the object's name in
`texts.gameTexts`. Join the type Reference's GUID and target Record index to
`definitions.starmapTypes.rows`. For the released type label read `name.value` with
`className.value` as fallback.

## Shop registry fields

The `shops[]` registry fields `key`, `entityGuid`, `system`, `entityName`,
`registryName`, `defaultValue`, `containers`, `body`, `location` and
`commodityExchange` carry their values in `.value`. Each name in
`containers.value[]` has its own sourced value, as does each `itemGuids.value[]` slot.
Check `state` and `containsEncryptedSource` before importing. Full mode also records
source references. The first valid normalized registry
key determines the original source occurrence.

Read shop classification from `shops[].kind.value` and `shops[].brand.value`.
An audited absence is `absent`, disagreeing classifications are `invalid`, and
undetermined classifications after incomplete reads are `unreadable`. These
cells expose the exact registry ID, matching container paths and nested GUID selectors
through their Full provenance. Module availability and selection still apply in marker mode.

Read the Shop's linked Starmap GUID from `shops[].starmapObjectGuid.value`.
A missing registry location is `absent`. Distinct candidate GUIDs are `invalid`.
A supplied name with no observed match is `unreadable` when the source set
cannot prove a negative search. The matching original class or placed Child
name, original Record GUID and registry location retain their source references.
Read the selected inventory stem from `shops[].inventory.value`. The `shops[].itemGuids.value`
array contains sourced GUID cells. Inspect each cell's `value`, source references and encryption
marker before importing it. The dedicated inventory resolution table still reports ambiguity.

## Loadout identities

Read the original owner GUID and category from `loadouts[].entityGuid.value` and
`loadouts[].entityKind.value`. The first value joins to the owner and the second
identifies its family. Use `sourceRecordIndex.value` to distinguish physical rows
with equal GUIDs in one Build. Port names are under `ports[].name.value`.
Each sourced value carries its encryption marker. Full mode adds original source references.
Recurse through `ports[]` in order. Within a physical owner the sequence of zero-based
ordinals identifies a port occurrence. Read `issues[]`, `source`, nullable `unresolved`
and `dockedVehicle` directly. Check the docking marker in `fieldOrigins["/dockedVehicle"]`.
Within `types.value[]` read `type.value` and `subTypes.value[].value`. Follow the two
nullable links inside `sourceConstraints` when present.
Read the minimum and maximum accepted sizes from `ports[].minSize.value` and
`ports[].maxSize.value`. Their separate state and origin distinguish missing, null, unreadable
and invalid source values.
Read normalized flag and tag words from `flags.value`, `portTags.value` and
`requiredTags.value` on each resolved port. An explicitly empty source has an empty array.
For non-present states, use an empty list when applying port compatibility rules.
Read the original port localisation key from `ports[].displayNameKey.value`. The cell retains
authored empty and placeholder keys, which can be ignored when displaying a port name.

## External container links

Schema v3 includes `placements.unresolvedContainerLinks` as additive source evidence for a
reached external Child whose target lookup has zero or multiple winning candidates or whose
unique target body is unreadable or unparsed. Join the occurrence's `parentInstanceId.value`
to `placements.containerInstances.rows[].instanceId.value` within the same Catalog. Match the root
Entry index, Child ordinal sequence and `externalChildStepIndices` together. Resolve source-use
IDs in that Catalog. Use `exportHealth` alongside selection completeness for decisions
about previously imported rows.

Schema v3 also adds `declarations.lootEntityContainerDocuments` for original container-link
attributes in the EntXML documents actually reached by the Loot walk. Document identity is the
containing/nested physical Entry, with document-local node and attribute ordinals. Normalized
nodes and configuration-reference sites are stored once per document; each link keeps its exact
selector, sourced lookup status and physical candidate set. This exposes configless and repeated
original occurrences without inventing Loot placements or changing normal-publication Health.
See [the original Loot document contract](catalog-loot-source.md#original-container-link-documents-reached-by-the-loot-walk).


## Cargo manifests and recovery

In [cargo manifests](catalog.md#cargo-manifests), start at `definitions.cargoManifests.rows`.
Read `cargoFillCapacity.value.sourceType.value`. The released `even`, `random` and `custom`
labels correspond to `CargoFillCapacityValue_Even`, `CargoFillCapacityValue_Random`
and `CargoFillCapacityValue_Custom`. Read `resource` and `probability` directly on fill
slots or under `resources.value` for allocations. Keep the enclosing percentage bounds.
For each `cargoSpawnRules` slot inspect `sourceType`, its ordered References and
`quantityAlgorithmType` with the concrete quantity or proportion. Preserve unknown types.

For [item recovery](catalog.md#item-recovery-rules), select the policy source in
`configurations.itemRecoveryEconomy.rows`. No qualifying policy yields no row.
Read direct rates under `economyParams.value.legacy`. Keep cooldown, delivery, repair
and escalating groups separate. Join `source.recordIndex` and `source.guid` by value to
the owner in `configurations.itemRecoveryOverrides`. Preserve the order of overrides
and class References, including null and unresolved slots.

## Contracts and projected text

Read `projections.contracts.rows`. Join `source.inputRef` and `source.recordIndex` to
`definitions.contractGenerators.rows` for the released `recordGuid` and `recordPath`.
Join the **entire** `source` occurrence to `projections.missionTitles.rows[].contract`,
including handler, contract and sub-contract. A generator can contribute many rows.

For title and description, resolve `key.value` in `texts.gameTexts` for the original key.
Read `translations[language].value` on the projection for the rendered text with mission
substitutions. For contractor, mission type, faction display names and place names, follow
the corresponding game-text cell to the registry. A missing target can leave the entire
cell null. Preserve that distinction from a present cell with an unavailable value.

Inspect both `layer` and `value` cells on layered fields. Unwrap sourced cooldowns,
`guid` and `subContractGuid`. For `fixedRewards`, `reputationGains` and `requiredIntros`
read the outer `value` array and each member's cells. Parse amounts and maximum rewards
as signed decimal integers. Each `introContracts` slot has its own sourced GUID.
In `haulingOrders`, `minScu`, `maxScu` and `maxContainerSize` accept fractional SCU
as nullable JSON numbers. Piece counts retain their nullable integer contract.
See [Contract generators](catalog-contract-generators.md).

## Mission selection and templates

`contractEntitySpawns` and `contractShipSpawns` retain their released paths.
In `contractNpcSpawns` follow `groups[].options[].embeddedName` when present.
Resolve each of `givenName`, `givenLastName` and `givenNickName` through its sourced
reference to `texts.gameTexts` for the key and translated display values.

Read `definitions.missionLocalities.rows[].availableLocations.value[].value` in slot
order. Check `status` before joining by GUID. Resolve `definitions.missionTypes.rows[].typeName.value`
in `texts.gameTexts`. For mission location tags and positive or negative producer and
consumer terms, keep `path.value` separate from `danglingGuid.value`.

`contractLocationQueries` retains its root array. Resolve content IDs within the same
export. Both distance exclusions allow fractional `rangeKm`. Keep required nullable
condition members, including the nullable `factionIdentity` Reference. The deprecated
`other` branch remains in the schema. Unknown source conditions fail interpretation.

Join `definitions.contractTemplates.rows` by input and physical Record index to
`configurations.contractTemplates.rows[].template`. A definition can survive a failed
interpretation. Follow each input declaration into the owner's source arena. Read
`displayInfo` for display flags, title and mission type, `contractClass` for class
settings, `localizations` for text and `objectiveTokens` for objectives. For properties
and flows keep the owner and declaration index, including `ownerObjective` for properties.
See [template sources](catalog-template-source.md) and the
[template and broker field guide](catalog-v2-mission-migration.md) for the nested routes.
In broker reputation results, derive the released index from zero-based row order and
parse the amount as signed decimal text. Preserve unrecognized original condition types.

## Mission Location source cells

The schema-3 missionLocationTemplates dataset remains at the same address and preserves original
Record selection, GUID sorting and physical ties. Its source-backed header and location facts use
one typed representation; regenerate older exports from the original input instead of assigning
source states or encryption markers from their serialized values.

| Previous field | Current schema 3 |
| --- | --- |
| guid, className, recordPath | The corresponding immediately sourced Header field; read its state, value and origin. |
| Record metadata | recordName, recordIndex, sourceType, fileName and metadataTag complete the same shared eight-field Header. |
| disabled, isSecurityNetworkHost | Sourced Bool values; present false remains false, independently of missing/null/invalid source states. |
| entityClusterMemberGuid | entityClusterMember carries the original Reference. Read value.guid.value for an available authored GUID and value.status for target resolution. Dangling GUIDs are retained rather than collapsed to null. |
| names[] | names.value[] contains sourced original slots; inspect each slot's state before reading its value. |
| names[].tag / names[].displayName | A present names.value[i].value retains tag and displayName. The protected displayName.value joins texts.gameTexts[].id.value. |

A present empty names.value array differs from absent or null. Repeated and nullable authored
positions are not compacted. The fixed released v2 fixture is a historical input, not another
writer mode. See the [Mission Location contract](catalog-location-configuration.md#source-identity-flags-cluster-link-and-names).

## Item identity, source selection and classifications

Schema v3 keeps `items` as a selected projection while source facts have one canonical family
location. This is the only writer form; released-v2 fixtures remain frozen historical inputs.
Re-export original inputs to obtain physical indices and immediate origins.

| Earlier Item field | Current schema 3 |
| --- | --- |
| `guid`, `className`, `recordPath` | Corresponding sourced header cell; read its `value`, state and origin. The complete shared header also carries recordName, recordIndex, sourceType, fileName and metadataTag. |
| `type`, `subType`, `size`, `grade` | Join Item `recordIndex.value` to `definitions.items.rows[].recordIndex.value`, then follow the sourced `selection.attachmentComponentOrdinal.value`. Read itemType, itemSubtype, size and grade in that component's `value.value`. Numbers retain original kinds and bits. |
| `manufacturerGuid` | The selected Attachment's original `manufacturer` retains Reference GUID/target state or authored storage. Do not replace an authored pointer or unresolved Reference with an invented GUID. |
| `tags` | The selected Attachment's sourced raw `tags` preserves whitespace, repeats and case; consumers may split whitespace. Original requiredTags is available independently. |
| `mass` | Follow `selection.physicsComponentOrdinal.value` to the physics component's exact `value.value.mass`. |
| Name, short name, description and purchase display type | Follow the selected attachment or purchase field. Resolve the name in `texts.publicNames`, description and purchase display type in `texts.gameTexts`. The attachment supplies a separate `localization.value.shortName` reference to `texts.publicNames`. Source text and display text remain separate. |
| `itemClass` | Sourced English ClassLine result; the original Description selector and actual English lookup/display evidence contribute even when requested output locales differ. |
| `playability` | Sourced result from actual key-only rule inputs and Record path; unrelated localized text does not contribute. |
| `variantOf` | Check the decision state. For a present base use `value.guid.value` and `value.targetRecordIndex.value` to distinguish physical owners. |

Keep the selected component ordinal even for a null or unreadable first component.
Item definitions retain foreign AttachDef data even when the constraints family excludes it.
In Full mode inspect source-set completeness on selections and derived cells.

The released `stats` object spans several configuration tables. Match the physical owner
and component ordinal. The [Item migration checks](../crates/p4kx-export/tests/catalog_schema/legacy_v2_items.rs)
account for each released Item path exactly once. The checks include direct cells, typed
alternatives, joins and original field arenas. Nullable flattened summaries can lose distinctions
between alternatives. Keep the v3 state, discriminator and array position when importing.

For `stats.shield`, read the five same-named sourced numbers in
[`configurations.shieldGenerators`](catalog-shield-generators.md). For `stats.armor`, read
`integrityMilestoneToBreak` from [`configurations.suitArmor`](catalog-worn-gear.md).
Follow a resolved `damageResistance.value.targetRecordIndex.value` to
`definitions.damageResistanceMacros.rows[].source.recordIndex.value`. The macro's
`damageResistance.value` holds the boolean and the six channel objects. Read each channel's
four same-named numeric cells through its `value`. Preserve absent and unresolved states.

For cooler and power values follow ordered generation sides in the
[resource rules](catalog-resource-components.md). Where several numeric members compete,
marker mode can lack the original order required to reconstruct the released scalar.
Within each resource state, read `signatureParams.value` and preserve the uppercase
`EMSignature` and `IRSignature` member names. The old `nominal` maps to
`nominalSignature`. The `decayRate` name is unchanged.

The [nested mappings](../crates/p4kx-export/tests/catalog_schema/legacy_v2_items_nested.rs)
spell out renamed fields, discriminators and payload paths. The four flat radar fields split
between `itemRadars.aimAssist` and `pingProperties`. The two configuration rows described in
[the split configuration contract](catalog-missiles.md) share the physical owner and ordinal.
In `attachableModifiers`, keep the ordered slots and their tags. The old
`miningModifier.fireActionModifiers` array selected a subset of those slots.
The two optional groups under `weaponModifier` came from nested modifier statistics.
A single released summary could collapse several occurrences.

The [graph mappings](../crates/p4kx-export/tests/catalog_schema/legacy_v2_items_actions.rs)
check the indexed nodes, tagged payloads and separate definition tables in the
[action and reference contract](catalog-ammo-definitions.md). Preserve the original root
order. The released flat list expanded sequence and parallel children in order and
could combine an outer declaration with a nested one. Read `kind` from the original
`sourceType`. For `name`, inspect the original `authored` arena, including the nested
declaration when the outer name is absent. A schema test can check the arena shape only.
Preserve missing names. The old `tractorBeam` summary also came from a nested node.
Retain integer cells as integers even where the old summary widened them. A six-channel
object requires the corresponding concrete union branch. Other branches can carry
different data and do not imply six zero values.


## Ship DCB/static source fields

Re-export original inputs to obtain canonical `ships` rows in schema v3.

| Earlier Ship field | Current schema 3 |
| --- | --- |
| `guid`, `className`, `recordPath` | Corresponding sourced Header cells. recordName, recordIndex, sourceType, fileName and metadataTag complete the shared original Header. Join physical owners by recordIndex.value. |
| `crewSize`, `size` | Sourced exact ResourceNumber. Read the original numeric type and value or IEEE bits. |
| `vehicleDefinition` | Sourced original String/Enum, including empty strings and whitespace. The XML reader normalizes the path for lookup. |
| `insurance` | Sourced first static declaration. Read value.staticElementOrdinal, value.restoreOnClaim and the independent value.shipInsuranceParams state. |
| Insurance class name, wait times and expedite fee | Sourced fields under `insurance.value.shipInsuranceParams.value`. Empty class names stay present and numbers retain their original widths and bits. `expediteFee` reads `baseExpeditingFee` in aUEC. |
| Crew-manifest input | `playabilityInputs.crewManifestComponentOrdinal` and `crewManifest` retain physical selection, the original reference and target header state. |

Read the released `manufacturerGuid` from `vehicleManufacturer.manufacturer.value.guid.value`
for a Record Reference. Preserve other storage in `authored`. The attachment manufacturer
is independent. Resolve `name`, `career` and `role` through `texts.publicNames` and
`description` through `texts.gameTexts`. A present `variantOf` identifies the base via
`value.guid.value` and `value.targetRecordIndex.value`. For cargo, use the physical
join above. The grid count is an unsigned 64-bit integer.

Each typed insurance leaf retains the parent choice uncertainty. A known absent declaration,
a null parameter pointer, an unreadable earlier static slot and a present zero/false/empty value
remain distinct.

Ship `mass`, `massBasis` and `hullHealth` are immediate sourced cells in v3. Read each cell's
`state` and `value`. Their numbers and basis use the same ShipReader rules as the standalone
ShipBase export. Each metric includes the physical Record, the relevant XML selection and fields,
and the original Physics operand when it supplies fallback mass. Coordinate loss affects
`sourceSetComplete` independently of the value state.

## Crafting stations

The [station migration test](../crates/p4kx-export/tests/catalog_schema/legacy_v2_crafter.rs)
checks both Full and Markers. Every released station field must have a route except
the retired `issues` list. Neither schema declares that list on station rows.
Read `definitions.crafters.rows[]` for the sourced header, `component.value` for station
settings and `attachment.value.attachDef.value` for `itemType`, `itemSubtype` and `size`
(formerly `type`, `subType` and `size`). For `hostGuids`, join the station's physical
`recordIndex.value` to `projections.crafterHosts.rows[].crafter.targetRecordIndex.value`
within the same input. Keep `shipRecordIndex.value` and `mountPositions` for each match.
The projection orders hosts by physical Record index. Several ships can share a GUID.

For the [v2 host list](../crates/p4kx-export/tests/catalog_schema/sdk_crafter_host_route.rs),
collect the matched `shipGuid.value` strings per physical station, sort by canonical GUID
text and remove duplicates. Check coverage before treating an empty list as complete.
If stations share a GUID, keep their lists separate. The v2 join used the station GUID
alone, so the physical lists can differ from the released output in that case.

Read `queues` and `modifiers` as sourced arrays with a sourced cell per slot. Queue limits,
names and process flags retain their field names. Read the modifier's `modifierType.value`
for its `kind`, concrete `sourceType.value` and, for `time`, `timeMultiplier`. Both
queue category availability and modifier conditions carry `kind` and `sourceType.value`
on present rule objects. The latter replaces `structName`. Resolve the former
`blueprintCategoryGuids` through `categories.value[].value.guid.value` when available.
Check the enclosing cell state before interpreting a missing object or slot.

### Crafting station issue codes

Catalog v3 retires `crafters[].issues` in both profiles. The v2 reader derived a
sorted list of distinct warnings from 13 possible codes. The Archive stores the
underlying fields. Read their states and retained values to diagnose individual
problems. A missing list does not mean the station has no warnings. If an importer
needs the exact historical codes, keep the v2 result with its build identity.
The table gives inspection paths. It cannot reproduce every code from state alone.

| Released codes | Where to inspect the v3 station |
| --- | --- |
| `unreadable_attach_def` | Inspect the attachment, its `attachDef` and each type and size cell. |
| `unreadable_base_crafting_time` | Check the state and numeric representation of `component.value.baseCraftingTime`. |
| `unreadable_queues`, `unreadable_queue` | Check the array and individual slots separately. |
| `unreadable_modifiers`, `unreadable_modifier` | The plural code covers a stored, non-null field outside the array shape. The singular code covers a non-struct slot (including null) or a stored, non-null `modifierType` outside the struct shape. |
| `unreadable_process_types` | Inspect the queue's `processTypeAvailability` and each Boolean slot. Keep the original positions. |
| `missing_modifier_type`, `unknown_modifier_type` | Check `modifierType.state`. For a present type, inspect `kind`, `sourceType` and `additionalFields`. |
| `unreadable_time_multiplier` | For `kind = time`, inspect the multiplier state and numeric representation. A stored nonfinite value can retain its original bits. |
| `unknown_modifier_condition`, `unknown_category_availability` | Inspect the rule state. A readable unclassified rule has `kind = original`, its concrete type and additional fields. |
| `unreadable_category` | Inspect the category array, each original slot and its Reference. A readable GUID can point to a missing Record. |

When `component.value.modifiers.state` is `invalid`, find the first `modifiers` root in
`component.value.additionalFields.roots`. Follow its `value.valueIndex` into the same
object's `values` and inspect the node's `value.value`. For an array, resolve each
`elements[].valueIndex` there too. The [modifier fixtures](../crates/p4kx-export/tests/it/catalog_crafters_types.rs)
use integer arrays in both catalog modes. Both declarations are invalid. The empty
array yields no v2 code, while `[1, 2]` yields `unreadable_modifier` once.

The [station fixtures](../crates/p4kx-export/tests/it/catalog_crafters.rs) cover
unclassified structures, null modifier types, nonfinite numbers and dangling category
References. These cases require different handling even when a consumer displays one warning.

## Contract scenario progressions

`contractScenarios` retains its root array. The former flat record fields are now sourced
header cells with a physical `recordIndex`. The faction, progression, reward and blueprint pool
arrays are sourced with one sourced cell per original slot. Read the value of each present slot.

`factionGuid`, `factionReputationGuid`, `periodScenarioGuid` and `blueprintPoolGuids` are represented
by `faction`, `factionReputation`, `periodMissionScenario` and `blueprintPools` References.
Read their sourced GUID and resolution status. Numeric fields retain their original storage.
The authored `None` badge label denotes no badge. Completion structure and references can be
read from the progression's `authoredFields` arena.
