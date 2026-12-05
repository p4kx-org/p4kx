# Reading released mission fields in catalog v3

Start under `catalog` in a marker document or at the root in a full provenance document.
The [released schema](../crates/p4kx-export/tests/fixtures/catalog-v0.4.2.schema.json)
names two flat arrays, `contractTemplates` and `missionBrokerEntries`. Each has a physical
definition and a separate interpretation in v3. A failed interpretation can leave a definition
without a configuration row. Check dataset availability, source state and export health.

## Follow one title

1. Select a row in `definitions.contractTemplates.rows`. Join its `inputRef` and
   `recordIndex.value` to `configurations.contractTemplates.rows[].template.inputRef`
   and `template.recordIndex` within this export.
2. Read the configuration's `title.valueIndex`. Match that index to
   `localizations[].source.valueIndex` **within this owner**. Check the interpretation
   and read the present `text.value` as a reference to `texts.gameTexts[].id.value`.
3. For the original text, use the decimal index in the definition's `source.values`.
   Inspect the node's sourced `value` and its typed payload. Preserve placeholders,
   explicit nulls and unreadable values separately.
4. For brokers, join the corresponding tables through `configurations.missionBrokerEntries.rows[].broker` with
   `type = missionBrokerEntry`, the same physical keys and `recordGuid`.
   The text lookup follows the same rule.

## Reading the tables

A row names a released schema definition and, after a dot, one particular tagged alternative.
Follow a nested field into its own row. A shared definition applies at every occurrence.
The entry column gives a schema path. Replace `[]` with the relevant occurrence.

- `D` starts at either physical definition. `D/source/roots` contains ordered original
  fields. `V` starts at one node in that definition's `source.values`.
- `C` starts at either configuration. `T` and `B` select only templates or brokers.
- `F` starts at `configurations.missionFlows.rows[]` and `P` at
  `configurations.missionProperties.rows[]`. Follow the definition's declaration links by
  tagged owner and `declarationIndex`. For properties also match `ownerObjective`.
  Respect `selection`, including shadowed declarations.
- `G` starts at a joined `texts.gameTexts[]` row.

**Original members.** After selecting a root or nested field by its sourced `name.value`,
follow `value.valueIndex` into the same definition. Read a present node's `value.value`
by its `type`. Structs expose `sourceType.value` and ordered `fields`. Arrays expose
ordered `elements` with their own indices. Keep repeated names and positions. A field
binding selects a root index or a parent occurrence and member index. Flow field indices
are relative to their containing struct. See the [source layout](catalog-template-source.md).

**Values.** Unless a row names a different original member, read the same spelling on
the selected struct. Follow the source link on a contextual result to find that struct.
For a stored Record reference read `guid.value` and check `status`. A weak target binding
uses its selected field and interpretation. Strings and locales carry `sourceText` and
a domain. Preserve game-text and encryption markers. Read numbers by their stored type.
For recognized state, category, timing, reason, reaction, license, month and repeat labels,
use the corresponding `C/vocabularies` meaning keyed by source occurrence. For tags use `C/tagPaths`, including the interpretation. A missing meaning
does not imply an empty string, zero, or false.

These routes describe how to read the available data. The
[migration checks](../crates/p4kx-export/tests/catalog_schema/legacy_v2_broker.rs)
cover the released field names, alternatives and schema entry paths. An original
member name is data inside the source graph. Its presence, order and selected value
depend on the Record. Comparing results on the same Build remains a separate check. The
[template property fixtures](../crates/p4kx-export/tests/it/catalog_contract_template_properties.rs)
and [broker reputation fixtures](../crates/p4kx-export/tests/it/catalog_broker_entries_reputation.rs)
show concrete joins.

## Physical records

| Released shape | Released fields | v3 entry | Reading rule |
| --- | --- | --- | --- |
| `ContractTemplate` | `guid`, `className`, `recordPath` | `D` | Read the corresponding sourced header cells. Keep the physical Record index. |
| `BrokerEntry` | `guid`, `className`, `recordPath` | `D` | Read the corresponding sourced header cells. Keep the physical Record index. |
| `ContractTemplate` | `notForRelease`, `workInProgress` | `T/inputs` | Follow the matching declaration. |
| `ContractTemplate` | `illegal`, `missionTypeGuid`, `preShowObjectives`, `showLifeTimeInMobiGlas`, `title` | `T/inputs/displayInfo` | Read `contractDisplayInfo`. The mission type is `type`. The title uses the first `displayString` entry or its `value` member when structured. |
| `ContractTemplate` | `classType`, `settings`, `autoFinish` | `T/inputs/contractClass` | Use the type of `contractClass`, its `additionalParams` and `autoFinishSettings`. |
| `ContractTemplate` | `startComms`, `endComms` | `T/inputs` | Read `contractStartCommsNotification` and ordered `contractEndCommsNotifications`. |
| `ContractTemplate` | `contractProperties` | `P/properties` | Follow the root `contractProperties` declaration with no owning objective. |
| `BrokerEntry` | `missionProperties` | `P/properties` | Follow the root `properties` declaration with no owning objective. |
| `ContractTemplate` | `missionFlow` | `F/triggers` | Read the selected `missionFlow.triggers` links in order. |
| `BrokerEntry` | `missionFlow` | `F/triggers` | Read the selected `missionFlow.triggers` links in order. |
| `ContractTemplate` | `objectives` | `C/objectives` | Start with `objectiveTokens`. Follow `childMissionPhases` in preorder. Preserve the physical parent. |
| `BrokerEntry` | `objectives` | `C/objectives` | Start with `objectiveTokens`. Follow `childMissionPhases` in preorder. Preserve the physical parent. |
| `ContractTemplate` | `owner` | `C/owner` | Use the `owner` reference and the selected header. |
| `BrokerEntry` | `owner` | `C/owner` | Use the `owner` reference and the selected header. |
| `ContractTemplate` | `partialPayout` | `D/source/roots` | Read `partialRewardPayout`. |
| `BrokerEntry` | `partialPayout` | `D/source/roots` | Read `partialRewardPayout`. |
| `ContractTemplate` | `modifiers` | `C/modifiers` | Follow each modifier occurrence. |
| `BrokerEntry` | `modifiers` | `C/modifiers` | Follow each modifier occurrence. |
| `ContractTemplate` | `haulingOrders` | `C/haulingOrders` | Templates retain property orders. Both families group eligible objective orders. |
| `BrokerEntry` | `haulingOrders` | `C/haulingOrders` | Templates retain property orders. Both families group eligible objective orders. |
| `ContractTemplate` | `entitySpawns`, `npcSpawns`, `shipSpawns`, `locationQueries` | `C/poolBindings` | Join each binding's registration to `spawnPools[].source` inside the owner. |
| `BrokerEntry` | `entitySpawns`, `npcSpawns`, `shipSpawns`, `locationQueries` | `C/poolBindings` | Join each binding's registration to `spawnPools[].source` inside the owner. |
## Broker fields

| Released shape | Released fields | v3 entry | Reading rule |
| --- | --- | --- | --- |
| `BrokerEntry` | `title`, `description`, `missionGiver`, `hudTitle`, `commsChannelName` | `B/localizations` | Use the root fields. The HUD title uses `titleHUD`. |
| `BrokerEntry` | `debugName`, `giverFragmentTags`, `difficulty`, `buyInAmount` | `D/source/roots` | Read `playerFacingDebugName`, `missionGiverFragmentTags`, `missionDifficulty` and `missionBuyInAmount` respectively. |
| `BrokerEntry` | `module`, `modulePerPlayer`, `moduleHandlesOwnShutdown` | `D/source/roots` | Read `missionModule`, `missionModulePerPlayer` and `moduleHandlesOwnShutdown`. |
| `BrokerEntry` | `notForRelease`, `preShowObjectives`, `showLifeTimeInMobiGlas`, `refundBuyInOnWithdraw` | `D/source/roots` | Read the corresponding flags. |
| `BrokerEntry` | `missionTypeGuid`, `locationGuid`, `localityGuid`, `giverGuid` | `D/source/roots` | Read references `type`, `locationMissionAvailable`, `localityAvailable` and `missionGiverRecord`. |
| `BrokerEntry` | `invitationMissionGuid`, `linkedMissionGuid`, `associatedMissionGuids`, `requiredMissionGuids`, `unlessAvailableMissionGuids` | `D/source/roots` | Read `invitationMission`, `linkedMission`, `associatedMissions`, `requiredMissions` and `onlyAvailableIfAllMissionsNotAvailable`. |
| `BrokerEntry` | `journalEntriesOnComplete`, `journalEntriesOnRemove` | `D/source/roots` | Read `journalEntriesToAddOnComplete` and `journalEntriesToRemoveOnComplete`. |
| `BrokerEntry` | `missionTags`, `completionTags`, `requiredAreaTags`, `excludedAreaTags`, `requiredCompletedTags` | `B/tagPaths` | Read `missionTags` directly. The next three groups wrap a `tags` list. Use the ordered terms in `requiredCompletedMissionTags` for the last group. |
| `BrokerEntry` | `settings`, `availability`, `cooldowns`, `instances`, `finish` | `D/source/roots` | These released groups combine root members. See their rows below. |
| `BrokerEntry` | `schedule`, `reward` | `D/source/roots` | Read `availableDateSchedule` and `missionReward`. |
| `BrokerEntry` | `standingRequirements` | `B/standingRequirements` | Read `reputationRequirements.expression` in order. Preserve parentheses. |
| `BrokerEntry` | `reputationResults` | `B/reputationResults` | Read `missionResultReputationRewards` in order. |
| `Availability` | `applyCompletionTagsOnAbandoned`, `applyCompletionTagsOnFailed`, `availableInPrison`, `canReacceptAfterAbandoning`, `canReacceptAfterFailing`, `initiallyActive`, `lawfulMission`, `notifyOnAvailable`, `onceOnly`, `requestOnly`, `showAsOffer`, `tutorial`, `wantedLevelMax`, `wantedLevelMin` | `D/source/roots` | Read flags on the broker. Wanted bounds are `reputationPrerequisites.wantedLevel.minValue` and `.maxValue`. |
| `Cooldowns` | `abandonedCooldownTime`, `abandonedCooldownTimeVariation`, `hasPersonalCooldown`, `personalCooldownTime`, `personalCooldownTimeVariation`, `respawnTime`, `respawnTimeVariation` | `D/source/roots` | Read the matching root members. |
| `InstanceLimits` | `hasLifeTime`, `lifeTime`, `lifeTimeVariation`, `maxInstances`, `maxInstancesPerPlayer`, `maxPlayersPerInstance` | `D/source/roots` | The lifetime members are `instanceHasLifeTime`, `instanceLifeTime` and `instanceLifeTimeVariation`. |
| `Finish` | `autoEnd`, `completionTime`, `endReason`, `failIfBecameCriminal`, `failIfLeavePrison`, `failIfSentToPrison`, `remainingTimeToShowTimer`, `resultAfterTimerEnd` | `D/source/roots` | Read failure flags at the root. In `missionDeadline` read `missionAutoEnd`, `missionCompletionTime`, localized `missionEndReason`, `missionResultAfterTimerEnd` and `remainingTimeToShowTimer`. |
| `ScheduleWindow` | `end`, `repeatEnd`, `repeatType`, `start` | `D/source/roots` | Follow each schedule window. Use the repeat-type meaning. |
| `ScheduleMoment` | `day`, `hour`, `minute`, `month`, `second`, `year` | `B/vocabularies` | Start and end split `date` and `time`. Read the month meaning. `repeatEnd` stores the date directly and its three released time values were always null. |
| `StandingTerm.requirement` | `comparison`, `factionReputationGuid`, `scopeGuid`, `standingGuid`, `type` | `B/standingRequirements/[]` | Read `operator.value` and `comparison.value`. The source has `factionReputation`, `reputationScope` and `standing`. |
| `StandingTerm.and` | `type` | `B/standingRequirements/[]/operator/value` | Keep this operator at its original position. |
| `StandingTerm.leftParenthesis` | `type` | `B/standingRequirements/[]/operator/value` | Keep this operator at its original position. |
| `StandingTerm.rightParenthesis` | `type` | `B/standingRequirements/[]/operator/value` | Keep this operator at its original position. |
| `ReputationResult` | `amounts`, `index` | `B/reputationResults/[]` | Reconstruct the old index from the zero-based order of the interpreted result structs. Read `amounts` for the source's `reputationAmounts`. |
| `ReputationAmount` | `amount`, `factionReputationGuid`, `rewardGuid`, `scopeGuid` | `B/reputationResults/[]/amounts/[]` | Read `factionReputation`, `reputationScope` and `reward` on the linked source. A present derived `amount.value` is signed decimal text. Parse it as an exact 64-bit integer. |

## Objectives, text and rewards

| Released shape | Released fields | v3 entry | Reading rule |
| --- | --- | --- | --- |
| `LocalisedText` | `de`, `en`, `key` | `G` | Read `key.value`, `translations.value.en.displayText.value` and `translations.value.de.displayText.value` when available. Preserve the original key when lookup fails. |
| `ActiveSettings` | `canBeShared`, `displayAlliedMarkers`, `handlesAbandonRequest`, `hasCompleteButton`, `onlyOwnerCanComplete` | `D/source/roots` | Read flags from template `contractClass.additionalParams` or directly on the broker. |
| `AutoFinish` | `autoEnd`, `completionTime`, `failIfBecameCriminal`, `failIfLeavePrison`, `failIfSentToPrison`, `remainingTimeToShowTimer`, `resultAfterTimerEnd` | `T/inputs/contractClass` | Read failure flags on `autoFinishSettings`. Follow `contractDeadline` for `missionAutoEnd`, `missionCompletionTime`, `missionResultAfterTimerEnd` and `remainingTimeToShowTimer`. |
| `TemplateOwner` | `className`, `guid` | `C/owner` | Read the GUID from the linked reference and `className.value` from the selected header. A failed header lookup can leave the GUID readable. |
| `PartialPayout` | `thresholds` | `V/value` | Read `percentageThresholds` in order. |
| `PayoutRange` | `currencyRewardMultiplier`, `maxPercentage`, `minPercentage`, `reputationMultipliers` | `V/value` | Follow each `reputationMultipliers` slot. |
| `PayoutReputation` | `reputationRewardMultiplier`, `scopeGuid` | `V/value` | Use `reputationScope` for the scope reference. |
| `MissionReward` | `currency`, `max`, `plusBonuses`, `reputationBonusGuid`, `reward` | `V/value` | Read `currencyType` and the `reputationBonus` reference alongside the authored quantities and flag. |
| `StartComms` | `communicationTag`, `delay` | `V/value` | Read `communicationTags` through tag paths and keep the delay. End reasons, objective triggers and `commsTiming` use vocabulary meanings when selected. |
| `EndComms` | `communicationTag`, `delay`, `reason` | `V/value` | Read `communicationTags` through tag paths and keep the delay. End reasons, objective triggers and `commsTiming` use vocabulary meanings when selected. |
| `ObjectiveComms` | `communicationTag`, `delay`, `timing`, `trigger` | `V/value` | Read `communicationTags` through tag paths and keep the delay. End reasons, objective triggers and `commsTiming` use vocabulary meanings when selected. |
| `TemplateObjective` | `id`, `parentId` | `C/objectives/[]` | Follow `id` to its field. For a parent ID join `parent` to the parent occurrence and follow its ID. The released traversal required a non-nil ID on the objective and its ancestors. |
| `TemplateObjective` | `debugName`, `variableName`, `startsActive`, `weight`, `phaseTag` | `C/objectives/[]/source` | Read the token. Resolve `missionPhaseIdentifierTag` through tag paths. |
| `TemplateObjective` | `display`, `overrideDisplay`, `rewardContribution`, `handler`, `comms` | `C/objectives/[]/source` | Read `displayInfo`, `overrideMissionDetailsDisplayInfo`, `rewardContribution`, `objectiveHandler` and `commsNotifications` when authored. |
| `TemplateObjective` | `objectiveProperties` | `P/properties` | Select the matching objective occurrence. The source member is `properties`. |
| `ObjectiveDisplay` | `category`, `hideOnHud`, `longDescription`, `markerLabel`, `shortDescription` | `V/value` | Use the category meaning. Read `hideOnHUD` and localize `objectiveMarkerLabel`, `shortDescription` and `longDescription`. |
| `OverrideDisplay` | `descriptionOverride`, `titleOverride` | `C/localizations` | Join by each override's source occurrence. |
| `RewardContribution` | `doPartialRewardPayout`, `percentContribution`, `structName` | `V/value` | Use the concrete source type for the struct name. |
| `ObjectiveHandler` | `structName`, `module`, `moduleHierarchyGuid`, `disableTravelObjectives`, `disableReturnObjectives`, `travelRadiusKm`, `allPlayersLeftGracePeriod`, `minDistance`, `maxDistance`, `hideMarkers`, `securityManifestGuid` | `V/value` | Use the concrete type and the original members, including `moduleHierarchy`, `travelRadiusKM` and `securityManifestToOverride`. |
| `ObjectiveHandler` | `locationProperty`, `organizationProperty`, `haulingLimitProperty`, `targetProperty` | `C/propertyBindings` | Follow selected property targets for `location`, `organization`, `haulingLimitProperty` and `targetObject`. |
| `ObjectiveHandler` | `navPoint`, `travelObjective`, `returnObjective`, `hauling`, `instance` | `V/value` | Read `navPointSpawnInfo`, `travelObjectiveInfo`, `returnObjectiveInfo` and `objectiveSettings`. Instance fields live on the handler when it declares `instanceTagIdentifier`. |
| `NavPoint` | `displayName`, `entityClassGuid`, `extendedTextTokens` | `V/value` | Read `entityClassDefinition` and localize `name`. The released token list kept only nonempty strings. |
| `InstanceEntry` | `completePhaseOnPlayerEnter`, `enterTravelRadiusKm`, `hudObjectiveText`, `objectiveMarker`, `searchTags`, `tagIdentifier` | `V/value` | Read `completePhaseOnPlayerEnterInstance`, `instanceEnterTravelRadiusKM`, `instanceHUDObjectiveText`, `instanceTagIdentifier`, `ocTagsToSearchInstanceEnter` and `transitToInstanceObjectiveMarker`. Resolve text and tags by occurrence. |
| `HaulingSettings` | `itemToken`, `pickupLocationToken`, `amountToken`, `totalToken`, `dropOffLocationToken` | `V/value` | Replace the final `Token` with `ExtendedTextToken` on each original member. |
| `HaulingSettings` | `andObjective`, `orObjective`, `collectObjective`, `collectAndDeliverObjective`, `resourceDeliverObjective`, `itemDeliverObjective`, `listItemObjective` | `V/value` | Each present member uses the objective display rules. |
## Properties, pools and hauling

| Released shape | Released fields | v3 entry | Reading rule |
| --- | --- | --- | --- |
| `TemplateProperty` | `token`, `value`, `valueType`, `variable` | `C/properties/[]` | Follow `naming` and the declarations for `missionVariableName` and `extendedTextToken`. For the released type label strip the `MissionPropertyValue_` prefix from the selected value's concrete type. Use the value meaning for the operation. |
| `ObjectiveProperty` | `contractProperty`, `kind`, `linkedOutput`, `token`, `value`, `variable` | `C/properties/[]` | Read the recognized kind and the same naming fields. An embedded `property` supplies names and its `value`. Follow `contractProperty` through property bindings and `linkedOutput` through output bindings. |
| `LinkedOutput` | `objectiveId`, `variable` | `C/linkedOutputs/[]` | Match the caller occurrence. Inspect `selected` and both interpretations before reading the objective ID and variable from the bound target fields. |
| `SpawnPoolLink` | `level`, `poolGuid`, `token`, `variable` | `C/poolBindings/[]` | Read `level` and follow `variable` and `token`. The first declaration per variable contributes a binding when its registration is nonempty. Use the joined result's `pool.value` or `query.value` in this export. |
| `LocationQueryLink` | `level`, `queryGuid`, `token`, `variable` | `C/poolBindings/[]` | Read `level` and follow `variable` and `token`. The first declaration per variable contributes a binding when its registration is nonempty. Use the joined result's `pool.value` or `query.value` in this export. |
| `PropertyValue.object` | `type` | `C/valueMeanings/[]/kind` | The released branch contains only the operation. Check `status` before using the meaning. The original struct remains available. |
| `PropertyValue.deliveryOrder` | `type` | `C/valueMeanings/[]/kind` | The released branch contains only the operation. Check `status` before using the meaning. The original struct remains available. |
| `PropertyValue.timeTrialRace` | `type` | `C/valueMeanings/[]/kind` | The released branch contains only the operation. Check `status` before using the meaning. The original struct remains available. |
| `PropertyValue.starMapLocation` | `type` | `C/valueMeanings/[]/kind` | The released branch contains only the operation. Check `status` before using the meaning. The original struct remains available. |
| `PropertyValue.boolean` | `type`, `value` | `V/value` | Read the original Boolean member of the property value. |
| `PropertyValue.stringHash` | `options`, `type` | `V/value` | Follow ordered `options` and use the corresponding option row. |
| `PropertyValue.integer` | `options`, `type` | `V/value` | Follow ordered `options` and use the corresponding option row. |
| `PropertyValue.float` | `options`, `type` | `V/value` | Follow ordered `options` and use the corresponding option row. |
| `StringOption` | `dependentProperties`, `displayName`, `value`, `weighting` | `V/value` | Read each option's stored value, weighting and any variation. Localize `textId` for the display name. Follow property bindings on `dependentProperties` for variable names. |
| `NumberOption` | `dependentProperties`, `displayName`, `value`, `variation`, `weighting` | `V/value` | Read each option's stored value, weighting and any variation. Localize `textId` for the display name. Follow property bindings on `dependentProperties` for variable names. |
| `PropertyValue.tags` | `negativeTags`, `tags`, `type` | `C/tagPaths` | Resolve each reference inside the positive and negative groups' `tags` lists. |
| `PropertyValue.shipSpawnDescriptions` | `poolGuid`, `type` | `C/spawnPools/[]/result` | Match the source occurrence. Read the corresponding pool ID. Preserve the empty-result flag and distinguish unavailable registration. |
| `PropertyValue.npcSpawnDescriptions` | `poolGuid`, `type` | `C/spawnPools/[]/result` | Match the source occurrence. Read the corresponding pool ID. Preserve the empty-result flag and distinguish unavailable registration. |
| `PropertyValue.entitySpawnDescriptions` | `poolGuid`, `type` | `C/spawnPools/[]/result` | Match the source occurrence. Read the corresponding pool ID. Preserve the empty-result flag and distinguish unavailable registration. |
| `PropertyValue.location` | `queryGuid`, `type` | `C/spawnPools/[]/result` | Read the location query ID. Multiple-location declarations can have a separate recognized kind in v3. |
| `PropertyValue.organization` | `conditions`, `forcedOrganizationGuid`, `type` | `C/valueMeanings/[]/conditions` | Follow each original `matchConditions` slot and read `debugForceChosenOrganization` on the property. |
| `PropertyValue.missionItem` | `conditions`, `forcedItemGuid`, `maxItemsToFind`, `minItemsToFind`, `type` | `C/valueMeanings/[]/missionItem` | Follow the declarations for `debugForceChosenItem`, both item counts and `matchConditions`. Read condition meanings on the enclosing row. |
| `PropertyValue.aiName` | `type` | `C/valueMeanings/[]/kind` | Read the fields of the referenced `AiName` schema on this same original value. |
| `AiName` | `chanceOfNickName`, `givenLastName`, `givenName`, `givenNickName`, `nameDataGuid`, `randomLastName`, `randomName`, `randomNickName` | `V/value` | Read the randomization flags and chance. Localize `characterGivenName`, `characterGivenLastName` and `characterGivenNickName`. Resolve `characterNameData`. |
| `PropertyValue.combinedDataSetEntries` | `entryProperties`, `type` | `C/propertyBindings` | Resolve each `dataSetEntryProperties` reference to its selected variable. |
| `PropertyValue.haulingOrders` | `requirements`, `type` | `V/value` | Read `haulingOrderContent` directly for embedded properties, including broker properties. The grouped order list covers a narrower selection. |
| `PropertyValue.reward` | `reward`, `type` | `V/value` | Follow `rewardDef` to the original reward struct. |
| `HaulingOrder` | `requirements`, `source`, `variableName` | `C/haulingOrders/[]` | Keep source and order. Templates expose each original property, even with repeated names. Follow `variable` for its name. Both families group eligible objective handler orders separately. Brokers expose only this group here. |
| `HaulingRequirement` | `options` | `C/haulingOrders/[]/requirements/[]` | Keep both array levels. An OR groups `options[].orders`. One direct order yields one singleton alternative. |
| `HaulingItem` | `entityClassGuid`, `entityClassesGuid`, `kind`, `maxAmount`, `maxContainerSize`, `maxScu`, `minAmount`, `minScu`, `resourceGuid` | `C/haulingOrders/[]/requirements/[]/options/[]/[]` | Use the recognized kind and follow `source` for `entityClass`, `haulingEntityClasses`, `resource`, `minSCU`, `maxSCU` and limits. The released amount bounds applied only to pieces. Resource orders with unlimited drop-off also projected as resource. For an ungrouped property read its original order directly. |

## Dataset conditions and modifiers

| Released shape | Released fields | v3 entry | Reading rule |
| --- | --- | --- | --- |
| `TagTerm` | `negativeTags`, `positiveTags` | `C/tagPaths` | Resolve the original `positiveTags` and `negativeTags` references in order. |
| `LocationCondition.tagSearch` | `condition`, `tagType`, `terms` | `C/valueMeanings/[]/conditions` | Read the meaning and follow its source for `tagType` and the terms in `tagSearch`. |
| `LocationCondition.excludeNearbyLocations` | `condition`, `locationProperty`, `rangeKm` | `C/valueMeanings/[]/conditions` | Read `exclusionRangeKm` as authored, including fractional values. Resolve the selected `locationProperty` variable. |
| `LocationCondition.excludeDistantLocations` | `condition`, `locationProperty`, `rangeKm` | `C/valueMeanings/[]/conditions` | Read `exclusionRangeKm` as authored, including fractional values. Resolve the selected `locationProperty` variable. |
| `LocationCondition.excludeProperty` | `condition`, `excludedProperty` | `C/valueMeanings/[]/conditions` | Resolve the variable for `excludedProperty`. |
| `LocationCondition.propertyTags` | `condition`, `propertyTagType`, `searchForAnyTag`, `searchProperty`, `tagFilters`, `targetTagType` | `C/valueMeanings/[]/conditions` | Read both tag types and the match flag on the source. Resolve the search property and tag filters. |
| `LocationCondition.specificOrganizations` | `condition`, `organizationGuids` | `C/valueMeanings/[]/conditions` | Read references in `organizations`. |
| `LocationCondition.specificItems` | `condition`, `itemGuids` | `C/valueMeanings/[]/conditions` | Read `items` and inspect `specificItems` for the selected candidates. |
| `LocationCondition.other` | `condition`, `structName` | `V/value` | No contextual catch-all. The released nested property reader already rejected unknown conditions despite this schema alternative. Inspect the raw struct type where available. v3 recognizes faction identity separately. |

All modifiers use `C/modifiers[].kind` and the linked source. Read `modifierName` and
`enabled` there. Resolve `locationProperty` through property bindings. The last column
below describes each branch's additional members.
## Modifier alternatives

| Released shape | Released fields | v3 entry | Reading rule |
| --- | --- | --- | --- |
| `TemplateModifier.securityClearance` | `clearanceTokenGuid`, `enabled`, `locationProperty`, `modifier`, `modifierName` | `C/modifiers` | Read `clearanceToken`. |
| `TemplateModifier.requestRentShip` | `clearRentalOnFail`, `durationSeconds`, `enabled`, `itemGuid`, `locationProperty`, `modifier`, `modifierName` | `C/modifiers` | Read `itemRecordGUID`, duration and the rental flag. |
| `TemplateModifier.shipKioskFilter` | `enabled`, `locationProperty`, `modifier`, `modifierName`, `terms` | `C/modifiers/[]/kioskTerms` | Read ordered terms of `kioskFilterType`. |
| `TemplateModifier.factionHostility` | `enabled`, `factionGuid`, `ignoreCriminalHostility`, `locationProperty`, `modifier`, `modifierName`, `myReaction`, `theirReaction` | `C/modifiers` | Read `faction`, the hostility flag and the two reaction meanings. |
| `TemplateModifier.hostileMission` | `brokerEntryGuid`, `enabled`, `legalToAttack`, `locationProperty`, `modifier`, `modifierName` | `C/modifiers` | Read `missionBrokerEntry` and the legal flag where declared. |
| `TemplateModifier.ignoreMissionPlayerCriminality` | `brokerEntryGuid`, `enabled`, `locationProperty`, `modifier`, `modifierName` | `C/modifiers` | Read `missionBrokerEntry` and the legal flag where declared. |
| `TemplateModifier.lawLicense` | `enabled`, `licenseType`, `locationProperty`, `modifier`, `modifierName` | `C/modifiers` | Use the license-type meaning. |
## Mission flow

| Released shape | Released fields | v3 entry | Reading rule |
| --- | --- | --- | --- |
| `FlowTrigger` | `action`, `condition`, `note` | `V/trigger` | Start with each `F/triggers` index. Follow condition and action links. Read the original `description` through `descriptionField` and inspect the note interpretation. |
| `FlowCondition.tokenState` | `objectiveId`, `tokenState`, `type` | `V/condition` | Read the known state and follow the objective binding from `objectiveToken` to its ID. |
| `FlowCondition.allTokensState` | `tokenState`, `type` | `V/condition` | Read the known token state and preserve its original field. |
| `FlowCondition.anyTokensState` | `tokenState`, `type` | `V/condition` | Read the known token state and preserve its original field. |
| `FlowCondition.onMissionStart` | `type` | `V/condition` | Only the discriminator was exposed. |
| `FlowCondition.and` | `conditions`, `type` | `V/condition` | Walk ordered `children` recursively inside this owner. |
| `FlowCondition.or` | `conditions`, `type` | `V/condition` | Walk ordered `children` recursively inside this owner. |
| `FlowCondition.not` | `condition`, `type` | `V/condition` | Follow the optional `child` inside this owner. |
| `FlowCondition.propertyIsSet` | `propertyVariable`, `type` | `V/condition` | Follow the selected property binding to its variable. |
| `FlowAction.stateChange` | `toState`, `type` | `V/action` | Read the known destination state. |
| `FlowAction.tokenStateChange` | `objectiveId`, `toState`, `type` | `V/action` | Read the known destination state and the bound objective ID. |
| `FlowAction.pickRandomMissionPhase` | `phases`, `toState`, `type` | `V/action` | Read the known destination state and follow `phases` in order. |
| `RandomPhase` | `objectiveId`, `probability` | `V/randomPhase` | Follow the selected objective ID and original probability field. Preserve its interpretation. |

Use `type` on action and condition meanings to select a branch. Handle unsupported
interpretations and additional v3 branches explicitly. Known objective states include
`notStarted`. For deep or repeated input, traverse indices with an explicit stack and
retain occurrence identity. Never carry a source index into another owner.
