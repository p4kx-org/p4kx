# Reduced Basetool Catalog scope

The field-selection workbook marks 76 rows for inclusion and 157 for omission.
Five selected rows are containers for selected child tables. All 60,512 field
rows inherit the dataset choice. The dataset notes narrow the retained fields
below. Omission applies to the delivered payload. Canonical readers still use
the inputs that selected projections require.
The workbook uses Catalog v3 at `6f3cda47`. For the version 1 export, use the
published paths below and the scope recorded in each document. The current scope covers
90 paths and 79 completeness entries.
The remaining paths describe metadata and containers. Version 1 readers can
detect additions by path or field presence. A missing path in an earlier export
does not establish an empty dataset. The schema also accepts the complete 88-path
profile without `bombs` and `jurisdictions` and with 77 entries, the complete
83-path profile with all Loadouts and 72 entries, and the two complete profiles
with `shipAndVehicleRoots` Loadouts, with location inventories
(77 paths and 66 entries) or without them (76 paths and 65 entries). The
tables, scope and coverage must agree. Update pinned strict validators before importing the
extended profile.

## Export and import

```text
p4kx catalog basetool <archive> --out <file.json.zst>
```

In the window, **Export › Basetool catalog…** runs the same producer on the open Archive
([help](user-help.md#creating-the-p4kx-catalog)).

The command writes one Zstandard frame with the decoded content size. The output
is limited to 64,000,000 compressed bytes and 1,000,000,000 decoded bytes,
including the final JSON newline. The previous file remains in place until
preparation and the final archive stamp check succeed.

The outer document contains `format: "p4kx-basetool-catalog"`,
`formatVersion: 1` and a `catalog` object with `schemaVersion: 3`. Consumers
select the wire contract by the outer format and version. Generate the
structural schema with `p4kx catalog schema --profile basetool` or Rust's
`p4kx_export::basetool_catalog_schema()`. It validates the envelope, source
metadata, required selected datasets, coverage entries, text containers and
typed loadout inputs and specified source diagnostics for ships, loadouts, jump tables, shops, blueprint
presentations, mission titles and template-dependent contract fields. The
projection tests exercise the selected field shapes and reference joins below.

The producer identifies the Channel and Build when available. The importer
checks LIVE eligibility and selected completeness before applying the upload.

## Envelope, text and completeness

- Retain `schemaVersion`, `source`, `exportHealth` and `completeness`. The
  `source` block includes the Channel, Build (including change number and public
  patch when known), tool version, export timestamp, key access and unread
  encrypted Entry count. Health assesses the source closure needed for this
  export. A Normal export requires complete selected data, and the importer
  requires a healthy export before applying it.
- `catalog.exportHealth.status` is `complete` for the selected profile.
  `catalog.exportHealth.scope` lists all 90 accepted dataset and container
  paths. `catalog.completeness` lists the 79 staged data leaves in scope order
  with `path`, emitted `rows` and `selection`. The selection is `all` unless
  the table has a narrower scope.
  `contractLocalities` selects referenced mission localities, `fuelTankOwners`
  selects resource containers on fuel tank Records, `miningLaserItems`
  selects lasers with matching physical Item definitions, `missileItems` selects
  the matching subset of `explosives`, `bombItems` selects bomb slots with
  matching physical Item definitions, `starmapObjectJurisdictions` selects the
  Records of the exact type `Jurisdiction` that exported Starmap Objects name,
  and `boundStarmapObjects` selects bound Starmap Placements. The text and pledge
  snapshots, source metadata and section containers use the overall scope.
- The top-level data leaves are arrays. Child datasets in `configurations`,
  `declarations`, `definitions`, `placements` and `projections` have
  `availability` and `rows`. An absent source family has an empty row array.
  A surveyed family can have zero selected rows and remain available.
- Preserve canonical order and stable identities. Keep physical Record indexes
  where an emitted relationship uses them. Compute selected projections with
  their canonical inputs, including inputs whose datasets are omitted.
- Publish only referenced `texts.publicNames` and `texts.gameTexts` in English
  and German. Each Loadout port's `displayNameKey` counts as a game-text
  reference on Ship and Item roots and at every nesting depth. Skip the
  `@LOC_EMPTY` placeholder. Join the key, including its leading `@`, to
  `texts.gameTexts[].key.value`. Read `translations.value.en` and
  `translations.value.de` independently. An unavailable translation can have
  an absent `sourceText` and `displayText`. For example, on LIVE 13220821
  `@port_NameMissileRackSlot01` has an English entry only. A consumer can
  choose the English label or the port's technical name for display when
  the requested language has no entry.
  Preserve protected game-text classification, typed media
  references where selected and `containsEncryptedSource`'s three states.
- Keep canonical sourced `value`, `state` and `containsEncryptedSource` cells.
  Omit the detailed proof inventory, source-use lists and closure flags.
  Preserve the declared numeric value and unit. Omit raw float bits and keep
  non-finite data distinguishable from a real finite value.
- Omit raw `authored` and `additionalFields` trees, `originalError` payloads
  and `sources` / `source.roots` arenas. Keep typed field states and loadout
  resolution issues. Any selected link into an omitted arena needs a typed,
  resolvable reduced reference.

## Interpreting encryption markers

Use each cell's `containsEncryptedSource` independently. Under
[ADR 0357](adr/0357-source-encryption-provenance-is-explicit-per-data-value.md),
`true` means at least one contributor or enclosing Entry is proven encrypted.
`false` requires complete evidence of unencrypted storage for every contributor
and ancestor. `null` means the remaining evidence cannot establish either result.
A present value, a supplied Archive key and complete export health can all
coexist with `null`. When a route requires proof of unencrypted origin, admit
only `false`. Apply game-text and media restrictions independently.

| Field | Inputs that can leave a present value with an unknown marker |
| --- | --- |
| `placements.starmapPlacements` → `position`, `system`, `placedUnderGuid`, `entityName`, `planetRadius` | The terrain radius also reads the selected external descriptor’s exposed entities. Physical Record selection and the container path to the placed object, including embedded XML. A plain outer Entry does not settle a child ZIP member with no supported encryption declaration. Lossy XML can also leave the selection incomplete. |
| `shops` → `kind`, `brand`, `starmapObjectGuid` | The classification uses the Registry ID and matching container observations. The location join uses the selected name and Record evidence. Embedded entries and incomplete selectors can leave the marker unknown even for an unencrypted Registry. |
| `projections.shipBaseFacts` → `cargo.mounts[].position`, `cargo.scu`, `cargo.gridsWithIssue`, `cargo.freight`, `cargo.crafting`, `cargo.mining` | A position depends on the selected Loadout path. Totals also depend on membership and the inputs used for the aggregate. Incomplete selection evidence can leave a marker unknown even when each reported capacity is unencrypted. `scuComplete` concerns the amount. |
| `items` → `defaultMountEditability` | Each counted mount contributes its selection and effective flags. An entry without an observed port definition can contribute to `absentFlags` without establishing the origin of the flag state. |
| `ships` → `vehicleKind` | A path-based classification can survive an unavailable vehicle implementation. Inspect the field's `missingSource` for the failed lookup. |

These are conditional outcomes. Preserve the marker supplied with each new
Build. For an ordinary embedded ZIP, a matched pair of local and central
headers can establish an unencrypted member under
[ADR 0418](adr/0418-paired-zip-flags-in-containers.md). Neither the outer
Entry's marker nor the central flags in isolation establish that result.

On LIVE Build 13220821 all three main system descriptors have matching clear
flags, plain outer Entries and no CIG fields. All three passed keyless
length and CRC-32 verification. Across 1,189 placement rows, all 1,189
positions, systems and entity names and the 1,186 present parent GUIDs have
`containsEncryptedSource: false`. Every placement still depends on its own
route and Record. Keep the markers on `definitions.starmapObjects` separate.

The cargo position includes the ordinal within its parent. Inherited XML
siblings can shift this ordinal even for a mount from a Record. A proven
encrypted XML port name in the effective prefix marks the position as
having an encrypted contributor. Later siblings have no effect. When that
order cannot be attributed, the position retains an unknown marker unless
an input proves encryption. The totals depend on grid membership, storage
selection and capacity inputs. An explicit empty Record target can prove
why a preceding grid was excluded. An unresolved replacement cannot.
Read the marker on each total independently of the position marker and
the `scuComplete` flag.

On LIVE Build 13220821 all 590 present shop kinds, 301 brands and 1,000
location GUIDs have a clear marker. Of 2,120 cargo positions, 2,056 have a
clear marker, 21 have an encrypted contributor and 43 retain an unknown
marker. The two aggregates each gain 429 clear markers. The remaining
unknowns cover 537 present SCU totals and 545 grid issue counts. In the
same Build, 15 editability summaries lack complete port evidence and one
vehicle classification lacks its implementation source. Preserve these
unknowns independently of whether a value is available.

## Top-level data

| Dataset | Retained scope |
| --- | --- |
| `items` | GUID, class name, Record path, item class, playability, variant link and observed default mount editability. |
| `ships` | GUID, class name, Record path, name, description, role, career, crew, `radarProperties` including the cross-section variant, mass, hull health, size, vehicle kind, `itemPortTags`, `requiredItemTags`, playability including ATLS, variant, manufacturer and insurance restore, delay, expedite and ship entity fields. |
| `loadouts` | Ship and vehicle roots plus standalone Items with ports or retained default diagnostics. Resolve installed-part slots recursively. Include names and display keys, accepted types and subtypes, sizes, flags, sourced [`mountFlags` and `visibility`](catalog-loadout-editability.md) even on empty ports, tags and required tags, resolved item GUID and class, source, unresolved state and issues. For a resolved attachment with a physical target, `itemRecordIndex` carries the target Record index as a sourced cell at any depth. Empty and unresolved ports omit it. Standalone rows describe the Item's own defaults independently of vehicle overrides. Omit `sourceConstraints`. |
| `paints` | Item GUID and associated Ship GUIDs. |
| `shipStorePledges` | Snapshot identity, RSI ID, slug, store name, manufacturer code, production status and the other pledge fields. |
| `shipStoreSlugs` | Slug, RSI ID, store name, class name, Ship GUID and retirement state. |
| `shops` | Shop key, entity and starmap identities, system, entity and registry names, location, kind, brand, commodity exchange, inventory and container links. Omit `body` and `defaultValue`. |
| `contractScenarios` | Reputation faction and reward tiers with Blueprint Pool links. |

For a Ship Loadout, match `sourceRecordIndex.value` to `ships[].recordIndex.value`.
The Ship's `itemPortTags` and `requiredItemTags` report the root `Vehicle`
attributes after selecting the vehicle modification. Each sourced cell holds
a list of whitespace-separated tags in source order. A declared empty
attribute yields `present` with `[]`. An omitted attribute yields `absent`.
An unavailable implementation yields `unreadable` with a null value.
Port-local `portTags` and `requiredTags` remain separate. The declarations
alone do not establish whether the game propagates a vehicle tag to ports
on mounted Items. The export leaves that inheritance undecided.

An affected Ship `itemPortTags`, `requiredItemTags`, `vehicleKind`, `mass`,
`massBasis` or `hullHealth` cell may
also carry `missingSource` in format version 1. Its `kind` is
`vehicleImplementation` for the authored implementation and `vehiclePatch`
for an explicitly authored Modification patch. Its nonempty `paths` lists
the original lookup paths in order. An exhausted implementation names its
consulted candidates. A missing patch names the exact authored patch path.

The producer requires a readable original caller and a complete Archive path
survey with a recorded `NotFound` for each reported path. The cell keeps its
canonical `state`, `value` and `containsEncryptedSource`, including a present
value supported by the remaining inputs. Every physical Ship row remains in
scope and unaffected cells omit `missingSource`.

A Ship Loadout whose port inventory has the same verified root vehicle gap
carries `portInventoryMissingSource` with the same shape. Its `ports` list
retains all known ports and default equipment. Treat that list as partial even
when it is empty.

The reduced producer also retains ports with canonical `unresolved` codes
`unknown_class`, `dangling_reference` and `cycle` when it can verify the
original target. Class lookups require readable Entity class headers. A
class-based cycle also requires one matching physical Entity. The Loadout
retains its canonical `issues` and the authored class name or GUID, including
the original encryption marker. A port with `unresolved` has no resolved
attachment. Cargo placements and freight use the canonical unresolved Loadout
state. Unreadable or malformed inputs, ambiguous matches, other incomplete
sources and unresolved required joins prevent publication. The SDK continues
to report its canonical coverage for these Loadouts.

## Configurations

| Dataset | Retained scope |
| --- | --- |
| `ammoContainers` | Each physical Item container with `ownerGuid`, `ownerRecordIndex`, `componentOrdinal` and the sourced `initialAmmoCount`, `maxAmmoCount` and `maxRestockCount` cells. Preserve repeated components, zero counts and absence. |
| `attachableModifiers` | Salvage multipliers and extraction efficiency, including ordered modifiers under item-port traversal, and source types for untyped entries. |
| `blueprintTiers` | Every tier, craft time, required and optional material costs, quantity distinctions, resource and item links, count, quality, options, slot debug name, quantity context, modifier property GUIDs and ranges. Research and unlock data are optional. |
| `bombs` | Every `bomb` slot of the full catalog's `explosives` on an exported Item. Test and template Records outside the Item catalog are excluded. The [row has the shape of an `explosives` row](#bomb-payloads) with the `bomb` variant. |
| `cargoLoadingGlobals` | Base loading and unloading times, box-size times by SCU and cargo-deck loading time per SCU. |
| `clothing` | Minimum and maximum temperature protection and radiation capacity and dissipation. G-force resistance is optional. |
| `craftingGlobal` | Dismantle resource blacklist. Entity-class blacklist and default-known blueprints are optional. |
| `durability` | Item health. |
| `explosives` | Only the matching `missileConfigurations` slots. Availability follows `missileConfigurations` even when other explosive types are declared. Keep `configuration` with the `missile` variant and its `armTime`, `projectileProximity` and `explosionParams` cells. Retain the authored damage variant and explicit channels, `minRadius`, `maxRadius`, `minPhysRadius` and `maxPhysRadius`. |
| `facilities` | CargoGrid kind, SCU capacity, `miningOnly` and `invisible`. Keep the physical configuration keys used by placement links. |
| `itemAttachmentConstraints` | Authored rules used for fitting parts, including restrictions on types, sizes and tags. |
| `itemPorts` | Ship and Item port names, labels, size, types and subtypes, flags, port tags and required tags. Use resolved Loadouts for the default Quantum Drive and installed occupants. |
| `itemRadars` | Aim-assist minimum and maximum assignment distances. |
| `jumpPointConfigurations` | Original largest admitted ship size link and the verified `largestShipSizeCode` when available. |
| `ifcs` | Physical flight control components, speed limits, angular velocity and both afterburner blocks. |
| `miningLasers` | All ship and personal mining laser components on exported Items. Test and template Records outside the Item catalog are excluded. Join `ownerGuid` to `definitions.items` by `guid`. Use `ownerRecordIndex` and `componentOrdinal` to distinguish physical components. Keep `throttleLerpSpeed`, `throttleMinimum`, `usesPowerThrottle`, `miningLaserModifiers` and `filterParams`. |
| `missileConfigurations` | Join to `explosives` by `ownerRecordIndex` and `componentOrdinal` with the same `ownerGuid`. Keep `guidance` (`linearSpeed`, `boostPhaseDuration`, `fuelTankSize`) and `targeting` (`trackingSignalType`, `lockTime`, `lockRangeMin`, `lockRangeMax`, `lockingAngle`). |
| `missionBoards` | Board type and faction links. |
| `quantumDrives` | Fuel requirement, jump range, standard and spline profiles including calibration, heat and boost parameters. |
| `resourceComponents` | Resource state names, deltas, power ranges and `signatureParams`. Each of `EMSignature` and `IRSignature` retains `nominalSignature` and `decayRate` per state. Inspect the enclosing cells for missing declarations. |
| `resourceContainers` | Fuel tank owners only. Match a resolved port's `itemRecordIndex` and `itemGuid` to `ownerRecordIndex` and `ownerGuid` in the same catalog. If the index is missing, use a GUID only when it identifies a single owner. Leave conflicting or ambiguous matches unresolved. Keep the component ordinal. Preserve `capacity` with its unit `kind`, `sourceType` and `centiSCU`, `microSCU` or `standardCargoUnits` amount. Keep ordered `inclusiveResources` and `inclusiveGroups` links. Count each mounted occurrence separately. No derived total. |
| `shieldGenerators` | Maximum health, regeneration, delays, decay, four reserve ratios, stun parameters and ordered absorption and resistance ranges. |
| `shopCommodityGlobals` | Automated loading base and box-size prices by SCU. |
| `suitArmor` | Damage-resistance macro link. |
| `thrusters` | Physical thruster components with `thrusterType`, `thrustCapacity` and `thrustCapacityNew`. |
| `turretHealth` | Only the component identity and `allowVehiclePilot`. A null pointer, an absent field and a present `false` remain distinct. |
| `vehicleArmor` | Authored vehicle armor fields used by the Items and Ships views. |
| `weaponActions` | Mining, gathering, healing and salvage settings, per-mode fire rate, heat, spin, sequence mode and each entry's `delay`, `unit`, `repetitions` and child links, weapon regeneration, beam damage per damage type and hit type, and tractor force, range, full-strength range and volume. |

### Loadout inputs

Join each physical component through `ownerRecordIndex` and `ownerGuid` to the
mounted Record in this Build. Keep `componentOrdinal` to distinguish repeated
components. An installed part contributes once per occurrence. Use the actual
mounted flight controller for `ifcs`. The two speed limits `scmSpeed` and
`maxSpeed` and the two boost limits `boostSpeedForward` and `boostSpeedBackward`
are conventionally displayed in m/s. Keep `maxAngularVelocity` as authored X/Y/Z.
Both `afterburner` and `afterburnerNew` carry `afterburnAngVelocityMultiplier`
(X/Y/Z), `capacitorMax`, `capacitorRegenPerSec`, `capacitorRegenDelayAfterUse`,
`capacitorAfterburnerIdleCost`, `capacitorAfterburnerLinearCost` and
`capacitorAfterburnerAngularCost`. See [flight units and selection](catalog-flight-configurations.md#units-and-selection).
Pool sizes and component signatures are declarations. The export does not
simulate allocation, cooling or a combined signature.

On `ships[].radarProperties.value.crossSectionParams.value`, inspect `type`.
Only `manual` carries a `crossSection` cell with sourced `x`, `y`, `z`. The
`sdf`, `base` and `actor` variants carry no manual vector. The same selection
is available on full Ship rows. A missing contact has its own outer state.

For `actionNodes[].kind.type = sequence`, each populated slot in
`kind.value.sequenceEntries.value[]` retains its timing alongside
`weaponAction` and `actionSourceValueOrdinal`. Read `delay` as a sourced
binary32 quantity, `unit` as the original enum string and `repetitions`
as a signed 32-bit integer cell. All three cells participate in completeness
checks for `configurations.weaponActions` even when the child pointer is null.
Older exports can omit the entire timing group. Some retain only the
local `weaponAction` link without `actionSourceValueOrdinal`. See the
[sequence estimate](catalog-combat-quality.md#fire-sequences-in-formula-version-3).

On a weapon component, `weaponRegenConsumerParams` holds `initialRegenPerSec`,
`maxRegenPerSec`, `requestedRegenPerSec`, `maxAmmoLoad`, `requestedAmmoLoad`,
`regenerationCooldown` and `regenerationCostPerBullet`. The three rates are
per second and the cost is per bullet. No physical unit for the underlying
resource, cooldown or cross-section axes is established by these declarations.
An empty pointer carries no values. The full weapon row has the same block.
Each `actionNodes[].kind.value` of type `single`, `rapid` or `burst` includes
`heatPerShot`. Rapid also includes `fireDuringSpinUp`, `spinUpTime` and
`spinDownTime`. Follow child indices for nested actions. Join ammunition using
[the selected action and physical ammo Record](catalog-combat-quality.md#weapon-projection).

On `projectileParams.value.kind.value`, read `penetrationParams` for
`basePenetrationDistance`, `nearRadius` and `farRadius`. Bullet also carries
`pierceabilityParams.maxPenetrationThickness` and three damage payloads under
`damageDropParams` named `damageDropMinDistance`, `damageDropPerMeter` and
`damageDropMinDamage`. Unwrap each sourced cell before reading the next member.
The same damage variants and per-channel states apply as for direct damage.

LIVE 5.0.205.33738 (change 13468618) has 130 populated regeneration blocks
and 116 null pointers among 246 weapons under `scitem/ships/weapons`.
All seven Singles occur 130 times. The 1,073 Records under `entities/spaceships`
contain 1,024 manual and 49 SDF declarations. These counts describe the source
folders before Catalog eligibility filters.

In a full reduced export of that Build, 129 selected ship weapon components
retain regeneration. The source-only `BEHR_LaserCannon_S7_Idris_M_Dummy`
is outside the selected weapon rows. Two personal fire extinguisher variants
also have regeneration, giving 131 populated cells among 929 weapons. The
1,049 selected Ship rows span more than the spaceship folder and include
995 manual, 45 SDF and 9 actor contacts. Compare counts only within the
same selection.

The default `ORIG_315p` Loadout joins to one `Controller_Flight_ORIG_315p`
at component ordinal 4, with SCM 258 and maximum speed 1,460. It has 15
mounted thrusters. Its first three power pools are WeaponGun (size 4),
Shield (maximum count 2) and FlightController (maximum count −1).
All 484 turret components retain the pilot cell, including 313 null pointers.
See [pilot access](catalog-turret-health.md#pilot-access-and-control-groups).

The rapid action on `TOAG_LaserGatling_S2` joins to
`toag_lasergatling_s2_ammo` with heat 0, spin-up 0.167 and base penetration
0.0375. The 173 Bullet declarations under `ammoparams/vehicle` have null
`damageDropParams` pointers. A null pointer supplies no falloff curve.

### Bomb payloads

Join each `configurations.bombs.rows[]` entry to `definitions.items` through
`ownerRecordIndex` and `ownerGuid`. Keep `componentOrdinal` to distinguish
repeated components. `configuration.value.type` is `bomb`, and its `value` has
the same `armTime`, `projectileProximity` and `explosionParams` cells as a
missile in `explosives`, including the damage variant and the four radii.
States and markers follow the full catalog. The full catalog keeps both
variants in `explosives`. Here `explosives` holds missiles only, so a reader of
missiles needs no change. Drag, drop angle and altitude settings stay in the
full catalog. Older exports can omit the table. `availability` follows the bomb
component alone. A Build that does not declare it reports `absent`, and one
without a bomb on an exported Item reports `available` with no rows.

### Mining laser values

`miningLaserModifiers.value` includes `isOptimalRateGood`, `laserInstability`,
`optimalChargeWindowSizeModifier`, `optimalChargeWindowRateModifier`,
`resistanceModifier`, `shatterdamageModifier`, `clusterFactorModifier`
and `catastrophicChargeWindowRateModifier`. The ore filter uses
`filterParams.value.filterModifier`. Each numeric modifier retains its
`sourceType` and numeric `value` cells. Inspect the outer cell state before
reading them. Absence, a null reference and a present zero are distinct.

## Declarations

| Dataset | Retained scope |
| --- | --- |
| `blueprintRewardSources` | Contract identity and title reference, chance and Blueprint Pool GUID. |
| `resourceGroupMembers` | Ordered member Resource Types and child groups. |
| `resourceNetworkLinks` | Physical port containers with `resourceNetworkPowerPools` only. Keep `maxDefaultDistribution` and `itemPools` in slot order including nulls. Each pool retains its concrete `sourceType`, `itemType`, `poolSize` and `maxItemCount`. Signed counts include zero and negative values. |
| `shopInventoryResolution` | Per-Shop status, including a diagnostic for a fully surveyed Shop without an observed inventory declaration. |

## Definitions

Retain GUID, class name and Record path on each definition that has those fields.
`shopInventories` uses its authored Shop ID. Include the physical Record index
where an emitted reference needs it. The following columns describe the other
selected data.

| Dataset | Retained scope |
| --- | --- |
| `ammoDefinitions` | Direct damage, penetration for Bullet and Tachyon, Bullet pierceability and channel-specific damage falloff. |
| `blueprintCategories` | Identity. |
| `blueprintPools` | Ordered Blueprint Record references and weights, retaining duplicates. |
| `blueprints` | Identity and physical tier join key. |
| `commodities` | Identity. |
| `contractScopes` | Scope labels. |
| `damageResistanceMacros` | Resistance channels including the physical multiplier. |
| `dismantleProcesses` | Efficiency and time in seconds. |
| `factionReputations` | Name, display name, description, background, unique Boolean entityLawful as lawful, NPC status, allies, enemies, alliance and hostility rules, reputation UI context and perk reward links. |
| `factions` | Name, description, type, default reaction, policing and arrest rights, relationships and faction-reputation link. |
| `gameplayProperties` | Property name, unit formatting and display transformation. |
| `items` | Item type, subtype, size, grade, mass, manufacturer, the authored full and short names, description references and fit tags. Cargo attachments also carry `inventoryOccupancyVolume` and `inventoryOccupancyDimensions`. |
| `jurisdictions` | Every Record of the exact type `Jurisdiction` that a `starmapObjects` row names, with its Record index and public `name`. Join the object's `jurisdiction.value` by `targetRecordIndex` and `guid`. A link whose `status` is not `present`, or whose `targetType` is a type derived from `Jurisdiction`, has no row. Its `status`, `targetType` and `recordPath` show the gap. Only linked Records are read. An unreadable linked Record fails the export with its Record index. A jurisdiction that no object names is left out, as are the [law and prison settings](catalog-law.md) of the full catalog. |
| `manufacturers` | Code, names and description. |
| `missionLocalities` | Physical Records referenced by contract `localityGuids`, with GUID, Record index, `recordName` and ordered `availableLocations` links to `starmapObjects`. Preserve repeated slots and nulls. Use the starmap object's name for display. |
| `reputationContexts` | Primary and other scopes and scope sort order. |
| `reputationPerks` | Perks by scope and standing. |
| `reputationScopes` | Names, description, initial reputation, ceiling and ordered standings. |
| `reputationStandings` | Names, description, thresholds, gating, drift value and interval, perk description. |
| `resourceGroups` | Name. |
| `resourceNetworkGlobals` | Record identity, `defaultPowerDistributionParams` (fill switch, cooler minimum, pool proportion and weapon, engine and shield defaults), `powerParams.modifiers` with each `sourceType` and `additiveModifier`, `maxPowerToCoolantRatio` and `powerBaseConversionRate`. |
| `resourceTypes` | Name, density, refined version, groups, default cargo containers, packaging validation, thumbnail paths and entity, and resource properties. |
| `shopInventories` | Shop ID and ordered inventory IDs, buy and sell prices, current and maximum stock. These values describe design data. |
| `starmapAmenities` | Name. |
| `starmapObjects` | Names, description, [navigation icon](#navigation-icon), type, parent, size, visibility, [obstruction, arrival and adoption radii in metres by convention](catalog-starmap-definitions.md#quantum-travel-radius-units), travel block, amenities, jurisdiction and affiliation. |
| `starmapTypes` | Name, classification, quantum destination validity and obstacle policy. |

### Navigation icon

Read `navIcon` on each `definitions.starmapObjects.rows[]` entry as a sourced
cell. It carries the authored `NavPointIconEnum` label with the state and marker
of the full catalog. The labels come from the Archive and form an open set. A
label unknown to the consumer stays `present` in its original spelling. A Build
whose `StarMapObject` declares no `navIcon` yields `absent` with a null value.
Older exports can omit the member. The label is neither a media reference nor a
game text. It does not establish the object's type or its services.

### Cargo container measurements

Read the two sourced measurements on a Cargo attachment under
`definitions.items.rows[].components.value[].value.value`. The volume keeps
`sourceType` and the authored unit. The `kind` selects `standardCargoUnits`
for `standardCargoUnit`, `centiSCU` for `centiCargoUnit` or `microSCU` for
`microCargoUnit`. A `base` or `unknownUnit` carries no inferred quantity.
Dimensions use `x`, `y` and `z` in metres. Compare these axes with the grid's
item size limits and interior dimensions. For example, the 32 SCU processed
goods container measures 2.5 × 10 × 2.5 m. Other attachment types and older
exports can omit the pair.

## Placements and projections

| Dataset | Retained scope |
| --- | --- |
| `placements.facilityInstances` | Ship GUID, CargoGrid configuration kind and physical owner, and resolved Loadout port path. No transforms. |
| `placements.locationInventories` | Physical inventory owner, ordered location slots with starmap links and the visibleToPlayer, lawful and impoundLocation flags, plus explicit locationRedirects. Repeated slots retain separate flags. Registration alone does not establish a working freight elevator or a shared inventory. |
| `placements.jumpEndpoints` | System, starmap Record GUID and type, world position, target path, candidates, local [gate and configuration joins](catalog-jump-points.md#reduced-endpoint-joins) and declared partner. |
| `placements.starmapPlacements` | Object and placed-under GUIDs, entity name, system and position in system-frame metres. Cover container sources supported by the canonical reader. |
| `projections.blueprintPoolWeights` | Total weight by pool. |
| `projections.blueprintPresentation` | Blueprint identity, name, category, product, default availability, dismantle process and tier, first tier, ingredients and the class name used as the v2 Wiki key. Resolve tier and ingredient links without publishing raw arenas. |
| `projections.commodityPresentation` | Commodity GUID, name, description, display type, density, type, subtype and refined-subtype GUIDs. |
| `projections.contracts` | Physical generatorGuid and generatorRecordPath, parent and sub-contract GUIDs, debug name, handler, independent handler and parent release flags, per-prerequisite sharing flags, title/giver/type references, faction and giver faction, standing and reputation data, cooldowns, fixed and Blueprint rewards, layered values, offer locations and pickup points. Keep additional domain pointers as opaque GUIDs only when their target tables are outside the published scope. |
| `projections.jumpConnections` | Empty in format version 1. A completed survey reports `absent`. An incomplete survey can report `unavailable` with the same diagnostic as the endpoints. |
| `projections.missionTitles` | Title and description per contract, with English and German text closure. |
| `projections.resourceGroupParents` | Parent per group. |
| `projections.shipBaseFacts` | Ship GUID, cargo SCU, `scuComplete`, counts of grids with issues, unresolved Loadout state, capacity and purpose per mount, and separate freight, crafting and mining totals. |
| `projections.weaponCombatBases` | Owner and mode, formula version, damage, fire rate, projectiles, nominal flight distance and alpha/fire-rate/nominal-DPS units. |
| `projections.weaponProjectileAmmoSelections` | Record indexes for ammo and magazine, selector role and the originating weapon occurrence. |

Mission boards, scope labels, armor, attachment constraints and designer shop
inventory are lower priority in the workbook. They remain within the selection.
For route planning, read `cargo.freight.scu` only when `cargo.freight.complete`
is true. The installed total includes dedicated crafting and mining grids.
Every mount needs a known role. An identified crafting mount can supply its
own capacity without a separate CargoGrid placement.

Starmap placements describe bound Starmap Object Records in the relevant system's
container frame. Read the supported 4.11 container sources to discover those
bindings. Unbound container instances are outside the selected table.

Unselected fields and datasets can contribute to a retained projection. Close
the Blueprint tiers, physical ammo and port/facility, reputation and text joins
over the available canonical results before checking reduced size.

## Reading the additional fields

Use `placements.locationInventories.rows[].locations.value[]` in original order.
Each slot's `value.location.value.guid.value` addresses a Starmap object.
Keep the slot flags even when another slot uses the same GUID. A redirect
links `location` to `inventoryLocation`. Registration, visibility on the map,
trade terminals and player access are separate facts. Keep conflicting links,
cycles and unobserved shared storage unresolved.

Faction and faction-reputation descriptions distinguish localized references
from literal strings. Resolve a localized `reference` and a reputation scope's
description through `texts.gameTexts` using the selected English and German
forms. Also resolve `entityDescription.value` from the reputation blackboard
in that domain. This is the description source on LIVE 13220821, which omits
the direct `description` and `background` fields. A reputation background or
standing description declared as a String
retains its literal value, even with a leading `@`. Treat these strings as game
text. A unique Boolean `entityLawful` declaration yields the `lawful` cell.
No matching declaration, a different type or multiple matches produce null.

On each contract, `generatorGuid` and `generatorRecordPath` identify the physical
Record behind `source.recordIndex`. A parent and its children can share this
identity. Use the contract IDs and occurrence positions for individual rows.

For attachment modifiers, descend through `itemPortTraversal.value.modifiers`
and keep slot order. Unknown `authored` modifiers carry `value.sourceType`.
An `authored` action retains its sibling `sourceType`. The reduced payload omits
raw fields for both, so a missing value remains unknown. Typed mining,
gathering, healing and salvage actions keep the declared switches, rates and
modes. Resource consumption does not establish a health change.

For each `configurations.weaponActions` component, join the `ownerRecordIndex`,
`ownerGuid` and `componentOrdinal` cells to the selection rows. Each owner has
at least one outcome. An absent `actionSourceValueOrdinal` marks a declaration
without an action binding. In `selection.value.type`, `declaredPrimary` carries
the declared target and `noAmmunition` records confirmed absence. An unresolved
outcome stays distinct from both.

For `otherMagazineRoute`, inspect `selection.value.reason` when available.
Older documents can omit this field. Resolve `magazineRecordIndex` against
`definitions.items` and ammunition indexes against `definitions.ammoDefinitions`.

- With an action occurrence, `agreeingAlternatives` supplies the common
  `ammoRecordIndex`. For `conflictingAlternatives`, retain both
  `directAmmoRecordIndex` and `linkedAmmoRecordIndex`. Slot role alone cannot
  establish precedence, so neither a common index nor a bound alternative is asserted.
- Without an action occurrence, `attachmentMagazine` marks an ignored primary
  (`shouldIgnorePrimaryAmmoContainer.value` is true). Otherwise
  `conditionalMagazine` identifies secondary slots and `competingDeclarations`
  identifies competing declarations. Read the primary `magazineRecordIndex`,
  `directAmmoRecordIndex` and `linkedAmmoRecordIndex` only when available.
  `secondaryMagazines.value[]` preserves order and repeats. Each populated slot
  keeps its resolved magazine index when available and the source `conditionState`.
  The exporter does not evaluate conditions.
- `defaultAttachments[]` lists resolved direct mounts with a unique container
  and a verified target. Each carries its physical `port`, `portName`,
  `attachmentGuid`, `magazineRecordIndex` and `ammoRecordIndex`. These indexes
  describe the default module. They do not prove which action runs.

### Default attachment evidence

Each mount's `declaredContainer.type` compares its magazine **Record index**
with the declarations of this physical weapon component.

| Type | Meaning |
| --- | --- |
| `primary` | Matches `ammoContainerRecord`. On an `attachmentMagazine` row the mount stands in for the ignored primary container. |
| `secondary` | Matches a secondary declaration. `declaredContainer.slotIndex` is the zero-based position in the original array, including empty and conditional slots. |
| `none` | No resolved declaration names this Record. |

The primary match takes precedence. For repeated secondary matches the first
position wins. The full ordered list remains in `secondaryMagazines`. Neither
a similar class name nor shared ammunition establishes a match. On LIVE
change 13220821 the salvage repair tool mounts Record 81934 on
`magazine_attach` (`primary`) and Record 81928 on `canister_attach` (`none`).
The latter's `_filled` variant has a different Record index.

Keep the observed mounts even when `defaultAttachmentsComplete` is false.
In that case `unplacedAttachments[]` contains at least one entry. Each has
the available `portName` cell, the authored `entityClassName` or
`entityClassReference` cell and a nonempty `reasons` array. Unavailable
selectors are JSON null. Empty ports and resolved items without a container
do not by themselves create a gap. Complete coverage has an empty list.

| Reason | Interpretation |
| --- | --- |
| `undeclaredPort` | The source loadout names a port absent from the item's declarations. |
| `unknownEntity` | The authored class or Reference has no matching Entity in this Build. |
| `ambiguousEntity` | The authored selector matches multiple physical Records. |
| `ambiguousContainer` | The target declares multiple container components. |
| `unresolvedAmmo` | The container's primary ammunition link has no resolved target. |
| `outsideScope` | The export does not include the mounted target's component data. |
| `unreadable` | The exporter lacks readable evidence for the entry or its placement. If the owner inventory itself is incomplete and no entry can be identified, all three identity fields are null. |

The first five reasons describe source data. The last two describe export
coverage. Reasons can coexist. For example, on LIVE change 13220821
`grin_multitool_01_default_grapple` names `grapple_attach` and
`grin_multitool_01_grapple`. The same entry carries both `undeclaredPort`
and `unknownEntity`. Its three empty neighbours add no diagnostics.

The full Catalog carries the same evidence in the `value` of each
`weaponMagazineSlots` row of `declarations.ammoBindings`, using sourced
cells. The reduced Catalog uses its compact cells. Older documents can
omit `declaredContainer` and `unplacedAttachments`. Treat a missing field
as unknown.

### Weapon combat bases

`projections.weaponCombatBases` keeps each root mode and the projectable
children under its `modeIndex`. Join the component and the
`actionSourceValueOrdinal` to the corresponding action occurrence. Read
`ammunitionRecordIndex` only when present. For `model.value.type` equal to
`nominalBullet`, `model.value.values.damage.value.perProjectile` contains
the individual channels alongside `alpha` and `nominalDps`. Do not add a
parent and its children together or assume every alternative can be combined.
See [reduced mode values](catalog-combat-quality.md#reduced-catalog-mode-values)
for burst inputs, charge modifiers, conditional branch joins and beam units.

The typed action nodes use `kind.type` and `kind.value`. Mining preserves
`scanningAlwaysActive`. Gathering retains `collectionRate` and `energyDraw`.
Healing retains `healingMode`, `hitType`, `mSCUPerSec` and `batteryDrainPerSec`.
Salvage and repair retain `salvageRepairMode`, `hitType`, `maxHealthRepairRate`,
`maxDamageMapRepairRate` and `materialEfficiency`. These fields describe
the configured action. On LIVE Build 13220821, the declarations of
`SWeaponActionMiningParams` and `SWeaponActionGatheringBeamParams`, including
their parents, supply no `hitType`. `SWeaponActionFireHealingBeamParams`
declares consumption and dosage settings without a direct health gain per second.
Leave these quantities unknown. A zero value would be a different observation.

## Canonical readers and reduced references

- Resolve all Loadout roots in catalog order. Project nested port cells from
  the resolved Loadout so their value states and encryption markers survive.
  Only Ship and Vehicle roots feed the CargoGrid placement join, default mount
  counts and ship base facts. Keep the physical owner, component ordinal and
  port path required to identify each mounted grid.
- On standalone Items, `xml_loadout` in `issues` indicates a verified absent
  default XML file or include. Keep declared ports and the diagnostic, including
  an empty port list if necessary. The default occupants are unknown in this
  case. Unreadable or malformed XML still prevents publication.
- Read the starmap systems once for placements and jump endpoints. Use the
  complete inventory survey for endpoint/partner evidence. Only bound Object
  Records enter the placement table. Preserve endpoint and connection
  availability even when there are zero connections.
- Process each Blueprint using the canonical tier and recipe readers. Translate
  original arena addresses before dropping the owner. Use the physical Blueprint
  Record index, tier position and cost position to link ingredients, nested
  options and dismantle tiers. Preserve authored order, duplicate Blueprint
  GUIDs and gaps where an original slot has no interpreted cost.
  A composition-inclusion Enum keeps its authored token as
  `{"type":"enum","value":"…"}` inside the sourced cell.
  String and Locale inputs keep their classified source-text values.
- The v2 `blueprints[].key` is the class name copied from the same Record that
  supplies `blueprints[].className`. Get the reduced value from the sourced
  `className` in `definitions.blueprints`. Join the presentation's
  `blueprint.recordIndex` to the definition's `recordIndex.value` in the same
  Catalog generation. The producer verifies the original source identities
  before emitting the physical index. This keeps repeated GUIDs distinct.
  Preserve source casing and state. Skip Wiki matching when the class name is
  empty or the join is unavailable.
- Resolve a retained recipe slot's debug name from its actual original value
  and retain protected text classification. Accumulate text selectors for the
  included fields by canonical public-name or game-text domain and key before
  materializing English and German. A key can occur in both domains. Preserve
  absent translations and the marker derived from the selected contributions.
- Treat `shops[].itemGuids` as identifiers from the selected inventory file.
  A resolved Shop inventory establishes the file link. Match each GUID
  separately against the selected target tables and preserve unmatched IDs.
  An absent match in the reduced output leaves the original Record type open.
- Resolve Shop inventory value addresses within each original file before
  discarding its raw value arena. Preserve inventory order, physical candidates,
  cell states and price/stock values. A verified zero-byte inventory retains
  its physical Entry row and the canonical `absent` document state. A Shop
  linked to that file retains its canonical `emptySource` resolution. An
  unreadable selected inventory blocks Normal export. Shop resolution
  coverage and inventory coverage are checked separately.
- In format version 1, the schema requires the `noObservedDeclaration`
  diagnostic exactly when `status.value` is `unscanned`. For that status,
  the Shop key is the only known contributor. The status marker is `true`
  for an encrypted key and `null` otherwise. The incomplete contributor set
  rules out `false`, even when the directory survey is complete. All other
  published statuses omit `diagnostic`, including `emptySource` and
  `noDeclaredFile`. Every status includes the key among its sources. An
  encrypted key therefore requires an encrypted status. A status marked
  `false` requires a key also marked `false`.
  Both `shopKey` and `status` must be present cells. An `unreadable`
  resolution blocks publication.
  For `unscanned`, the producer checks that the complete registry, declaration
  and inventory-directory surveys establish the original Shop key and
  yield no matching component, rejected declaration or physical inventory
  target. The Shop row
  keeps the canonical states and encryption markers for its inventory and
  item GUIDs. Required read, projection, dependency and selection failures
  prevent publication.

## Internal Shop producer slice

The Shop slice uses normalized inventory paths and physical Entry order. It
shares the canonical registry and inventory-resolution readers. It resolves original JSON cells before discarding their
arena and retains the exact JSON number tokens and classification of text cells.
It checks the reduced byte limits through the same zstd framing as the full Catalog.
The complete reduced wire contract requires every selected dataset container.

## Internal entity producer slice

The Item and Ship tables use their canonical unfiltered equipment readers
within one parsed session. Physical Record indices keep variant and
manufacturer links unambiguous when two Records share a GUID. The Ship reader
also supplies the original ATLS availability and the admitted identities for
the Store slug mapping. Pledges retain their reviewed snapshot identity.

The Paint projector shares the canonical matcher across one fleet and tag
survey. `shipRecordIndices[i]`, `shipGuids[i]` and the marker at
`fieldOrigins["/shipGuids/{i}"]` describe the same physical Ship match. The
marker at `fieldOrigins["/itemGuid"]` comes from the Paint Record header.
A missing original Paint selector or compatibility dependency blocks this
slice.

The selected Ship and Manufacturer references contribute to the shared public
and protected text tables. English and German use canonical language paths,
with distinct states for missing values. More than one selected kind may
reference a key. In that case the text values and states must agree, and the
encryption marker incorporates all contributing inputs.

## Internal Ship equipment producer slice

A single visitor writes nested Loadout rows for Ship and Item roots. Only Ship
roots feed the CargoGrid placement join and the default mount index. The
CargoGrid definition survey includes unmounted grids. The placement uses the
host Record index, installed port ordinals and physical configuration owner.
Repeated mounts of one grid definition remain separate occurrences.

Canonical Ship base facts supply the original cargo total and capacities per
mount. `cargo.scuComplete` checks the reached cargo grids, explicitly typed
cargo ports and root resolution. An unrelated Loadout warning can set
`unresolvedLoadout` while the cargo total remains complete. Unresolved
untyped attachments still require attention when checking the entire loadout.
The grid's `dimensions` come from the grid configuration. Its
`interiorDimensions`, `minPermittedItemSize` and `maxPermittedItemSize` come
from the inventory container where known.

Each mount carries a sourced `purpose`. The three totals count each occurrence once.

| Cargo field | Capacity in `scu` | `autoLoadEligible` by role |
| --- | --- | --- |
| `freight` | Ordinary freight | true |
| `crafting` | Workbench and fabricator storage | false |
| `mining` | Mining-only storage | false |

A 12 SCU hold with a 2 SCU bench has 12 SCU of freight, 2 SCU of crafting
storage and 14 SCU installed. A terminal may impose further restrictions.
Each role exposes `observedScu` for display when all reached mounts
could be classified. It can be a lower bound. Only use `scu` when `complete`
is true. A workbench or fabricator can have an identified mount and inventory
without a separate CargoGrid placement. In that case the canonical mount's
crafting purpose and capacity determine its contribution. Freight and mining
still require a matching placement. An ambiguous placement, an unresolved
classification, an unknown mining flag or a mismatched capacity leaves all
three amounts null. A present placement must agree with the mount for every
role.
The original `cargo.scu` and its marker describe all canonical mounts. Facility
placements can also describe typed configurations outside canonical Cargo mount
admission. Consumers should use the canonical mount's port ordinals to join its
placement and configuration for freight.

## Internal cargo loading and contract scope slices

The cargo loading and commodity fee tables use their canonical SDK
readers. The reduced rows keep exact authored times, their SCU size keys,
signed prices, and the numeric state and marker of each selected cell.
Non-finite times remain distinguishable with their numeric type.

Contract scope rows retain each of the seven original label slots. A
null pointer differs from an absent declaration. The label references feed
the shared English and German public-name closure. Icons and additional
source members are outside this selection.

## Internal ResourceGroup producer slice

The three ResourceGroup tables use the canonical SDK's definitions, ordered
memberships and first-parent projection. Name references feed the selected
English and German public-name closure. Membership slots keep their direct
Record references, including repeated and null slots and the source status
of dangling links. A physically resolved wrong-family Record keeps its
original target type and index. A link to the selected target family must
resolve to the same physical Record in that reduced table.

The parent projection checks the group survey it depends on. It retains
separate physical rows for aliases and preserves the source state and
encryption marker of each selected parent choice.

## Internal ResourceType producer slice

The canonical ResourceType reader supplies the selected names, density and
molar mass, refinement targets, direct group memberships, cargo slots and
ordered resource properties. Numeric values retain their source widths and
units, including distinguishable non-finite states. Quality data retains
inline payloads, Record references and empty base declarations. Name
references feed the same English and German closure as the group names.

The refinement links and ordered group memberships validate physical
targets against the staged ResourceType rows. The writer preserves both an
absent declaration and an explicitly null slot. `defaultThumbnailPath`,
`defaultThumbnailPathSVG` and `rttThumbnailEntityClass` identify game media.
`validateDefaultCargoBox` preserves explicit false separately from an absent
flag. Raw float bits and description references remain outside this selection.

## Internal Commodity producer slice

The canonical Commodity query supplies both the physical definition and its
presentation. The definition retains identity. A presentation carries the
matching Commodity GUID and Record index, so physical aliases sharing one
GUID remain distinguishable. Presentation density keeps its canonical
grams-per-cubic-centimetre value. Nullable resource, group and refinement
choices preserve their states and markers. Several Commodities may still
use the same ResourceType link.

Selected names enter the public-name closure. Descriptions and display
types enter the protected game-text closure in English and German.
Original authoring bodies and proof inventories are outside this selection.

## Internal jump producer slice

The jump placement table retains system, physical Starmap Record and
container-instance identities, world positions, target paths, ordered
Archive Entry candidates and the original partner state. Repeated physical
occurrences remain distinct. A declared partner is endpoint data. Version 1
publishes no connection rows. The schema requires an empty connection array
and zero connections in the coverage entry. A complete survey reports
`absent` for connections, even when it finds endpoints.

A complete lookup can establish that referenced container targets are
absent from the Archive. When these proven gaps alone leave the jump
inventory unavailable, both reduced tables retain their canonical
`unavailable` availability and carry `diagnostic.kind = "verifiedMissingContainerTargets"`
with the positive number of affected occurrences in `diagnostic.occurrences`.
Both tables carry the same diagnostic. When all missing child names are safe
relative Archive paths, `diagnostic.missingContainerPaths` lists them in byte order.
Repeated occurrences retain repeated entries. If any name is unsafe, the writer
omits the entire list. An absent list also covers count-only v0.5.1 exports.
The schema checks presence on both tables. Importers must compare the counts
and lists and check that each supplied list has exactly `occurrences` entries.
The endpoint table retains every observed row, sourced state and three-state
encryption marker. The connection table keeps its empty row array and
unavailable status. Proof requires complete directory and Record
classification, no other unresolved traversal or dependency, and complete
selected row fields and joins. Complete export health includes these
explicitly diagnosed gaps. Check each jump table's availability before
using it as a complete source. Other incomplete scopes block publication.

The LIVE `13220821` SDK checks found seven observed endpoints, all with
complete selected evidence. The Starmap placement scan verified three
referenced container targets were missing and reported zero unverified
missing targets or failed required source reads. The highest private
process peak across the three scoped checks was 1,090,772,992 bytes.

The jump configuration table retains the original Entity component ordinal
and the sourced largest-ship-size link. A null link and an undeclared link
keep their states. A resolved LandingPadSize target retains its physical
identity, path and type even though its definition is outside the selection.

## Internal Quantum Drive producer slice

The selected configuration keeps each physical drive component, its fuel
requirement and jump range, and the standard speed, acceleration stages,
engage speed, cooldown, spool and calibration fields. The original
numeric types, signed zero and source states survive the reduction. Speeds,
distances and times keep the units in the [canonical Quantum Drive
contract](catalog-quantum-drives.md). An absent standard profile stays
absent. The independent `spline` profile has the same selected quantities.
`heat` records energy draw by phase. `boost` retains speed, timing, distance
and handover quantities. Effects stay outside this selection.

## Internal Blueprint category and pool producer slice

Category rows retain their physical Record identities. Pool definitions
and total weights come from one canonical query and join by their physical
pool positions. Pool slots retain their order, repetitions, nulls and
dangling references, along with each original relative weight. Every
resolved reference to an included Blueprint must resolve to the matching
physical definition in the reduced table.

## Internal Blueprint definition, presentation and tier producer slice

The canonical Blueprint query supplies the three tables in one pass. The
category and pool readers share the parsed input and verify every resolved
pool reward against the staged physical Blueprint definitions. Presentation
rows refer to physical Blueprint, tier and cost positions within
the generation. Cost paths distinguish mandatory, optional and nested
selection slots. The selected tiers retain authored times and ingredient
quantities in units or SCU, quality limits, and cost modifiers. An unsupported
modifier range prevents a complete publication. Selected text references use
the shared English and German catalogs, with protected debug strings retained
as game text.

A scalar authored `blueprint.processSpecificData.entityClass` reference with
no matching Record in the same DataForge keeps its physical presentation row.
The row has `diagnostic.kind = "verifiedMissingProducedItemTarget"` and a
`diagnostic.targetGuid` cell with the stored GUID and its encryption marker.
`producedItem` retains the canonical `unreadable` state. The dependent
`dismantle` result retains its canonical `absent` state because the product
cannot be resolved. Both values are null. Other incomplete presentation inputs
prevent a complete reduced export. The diagnostic is optional in reduced
format version 1.

## Internal item health and suit armor producer slice

Keep the original Entity Record and component ordinal for each durability and
suit armor row. Item durability retains the health value, including non-finite
values. Keep suit damage-resistance links with their authored state and require
each resolved macro link to match the physical target in the reduced table.
The six resistance channels retain their multipliers, thresholds and damage
caps, with the selected numeric types and encryption markers.

## Internal clothing and item radar producer slice

Clothing keeps the canonical minimum and maximum temperature resistance,
maximum radiation capacity and radiation dissipation rate. Item Radar keeps
the minimum and maximum aim-assist assignment distances. Both preserve
source-value state and the original Record and component occurrence.
Flight resistance, scan-ping fields and the radar buffer are outside the
reduced slice.

## Internal dismantle and crafting globals producer slice

Dismantle definitions keep efficiency and the canonical duration in seconds.
A Blueprint with a dismantle choice carries both the selected process GUID
and the physical index of the staged process. An ambiguous choice remains
absent. Crafting globals preserve the ordered dismantle resource blacklist
and reconcile resolved Resource Type links with the staged physical
definitions. The optional entity blacklist and default Blueprint list are
outside this reduced payload.

## Internal item definition producer slice

Stage one physical Item definition at a time and restore canonical GUID and
Record-index order when writing. Keep attachment type, subtype, fit tags,
size, grade and manufacturer, physical mass and the selected presentation
texts. The selected manufacturer link must resolve in the same generation.
Purchase and attachment text references use the canonical public-name and
protected game-text domains, including when a key occurs in both.

## Contract field markers

Regenerate pre-release reduced files before importing them. The version 1
schema requires contract field markers that earlier previews can lack.

Each reduced contract keeps `fieldOrigins` for the plain identity, release
and standing fields selected from the complete row. Each key is a JSON
Pointer relative to that reduced contract. Read `containsEncryptedSource`
as `true`, `false` or `null` for encrypted, clear or unknown inputs.

For example, read the contract flag at `/notForRelease` and the handler
flag at `/handlerNotForRelease`. The `/standingRequirements` marker covers
list membership. The original order is preserved, so the first sharing
flag uses `/standingRequirements/0/includePrerequisiteWhenSharing`.
Physical source coordinates stay separate. The reduced map omits detailed
source references and fields outside the selected contract.

## Mission title diagnostics

The producer verifies a missing template by checking the authored scalar
`template` reference against the same DataForge. It retains the contract
and title rows under `projections.contracts` and `projections.missionTitles`.
Each diagnostic has `kind = "verifiedMissingTemplateTarget"` and a
`targetGuid` cell with the authored GUID and its encryption marker.

When the contract supplies a readable title, both rows keep the selected
title key and omit `titleDiagnostic`. The mission title keeps its translations
and protected text references. The missing template can be the sole failed
selector for `canBeShared`, `illegal`, or both. Each affected choice carries
its own `diagnostic`. A choice with a usable override keeps its selected
value and layer and has no diagnostic. The contract's `templateGuid` is null.

When the missing template is the sole failed title selector and no usable
title was selected, both rows carry the same `titleDiagnostic`. The title
keeps its canonical `unreadable` state and null value, with no translations
or protected text references. If that same template is the only failed
default selector for `canBeShared` or `illegal`, each affected choice
carries a `diagnostic` equal to its row's `titleDiagnostic`.

Each diagnosed choice keeps its `value` and `layer` cells in the
`unreadable` state with null values and independent encryption markers.
The structural schema validates each diagnostic and its associated cells.
The producer verifies that all diagnostics for a contract refer to the
same authored target.
Other incomplete fields prevent publication. The reduced format stays at
version 1 with catalog schema version 3. Regenerate the structural schema
to validate a choice diagnostic independently of a title diagnostic.

## Internal reputation and mission-board producer slice

Read faction reputation, ranks, scopes, contexts and perks in one SDK
snapshot. Keep physical links among the staged tables. Preserve standing
order, exact thresholds, drift hours, and the selected protected texts.
Retain the source class and typed details of each authored perk. Keep a
career board's guild affiliation and faction slots in order, with exact
resolved links to the staged faction reputation rows. Preserve the source type
for other board variants.

## Acceptance

The reduced producer must stay within 40,000,000,000 bytes of peak memory,
including helper processes. Record the producer, Build, elapsed time, memory
and temporary storage. Verify the LIVE `.json.zst` against the 64,000,000
compressed and 1,000,000,000 decoded byte limits. Compare ordered values,
reference closure, source states and encryption markers against same-Build
evidence. The consumer verifies LIVE eligibility and completeness before
import. The current import profile requires `placements.locationInventories`
in both the payload and scope.

### Paired LIVE readback at 1f7afe765

The [Windows AMD64 producer](https://github.com/p4kx-org/p4kx/actions/runs/47481736793)
matched all 67 selected collections against Full on LIVE 13220821. The reduced
document used 5,919,819 compressed bytes and 548,976,674 decoded bytes. Generation
took 236.382 s and stayed below 1.59 GB of private commit including helpers.
All 352 schema batches passed. A negative control failed as expected.

A second validation used the retained frame and the stricter reduced schema
(SHA-256 `54e79cc361b948e77813cda99505404520a6224c9bde005df5dfae2db2022485`).
All 352 batches still passed. Nine altered examples passed the original schema
and failed the stricter one. Three broke jump diagnostics or counts. Two added
or removed a Shop diagnostic incorrectly. Four contradicted the encryption
evidence, including a lost encrypted key and an invented encrypted contributor.
All 45 unscanned Shops among 1,184 retained an unknown status marker. The
timings above refer to the original export.

Three checks clarify how to import references.

- Preserve repeated blueprint pool references in order. Across 5,188 contract
  rows, 3,445 success summaries contained no pool. The remaining summaries
  matched 1,053 direct and 1,254 inherited occurrences. All 1,056 declarations
  had the expected physical targets. Three applied only to the second outcome
  and correctly contributed no success reward. This comparison covers the
  retained declarations in both directions. Actual payouts depend on the game.
- Match Paints by physical Record index and preserve the order of compatible
  Ships. All 1,098 Paint owners and 10,740 ordered Ship links resolved to the
  expected GUID. Keep indices local to the catalog generation.
- Preserve inventory identifiers even when a Shop resolves its document.
  Of 14,838 Shop references, 14,807 matched exactly one physical Record across
  Items, Ships and Commodities. Repeated references account for the difference
  between those 14,807 matches and 1,277 distinct matched GUIDs. The remaining
  31 GUIDs each occurred once and had no target in these tables.
  None of the 118 outstanding inventory identifiers, including those 31,
  matched any of the 118,499 DataForge Record headers. The same scan confirmed
  26,742 known pairs of physical index and GUID. A missing local Record leaves
  server identity and availability unknown.

The [SDK comparisons](catalog-sdk-comparisons.md) have their own coverage.
Matching the two exported documents alone cannot verify every SDK join.

### Paired LIVE readback at 48d26ceaf

The [Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/47320090029/artifacts/15838790278)
from merge `4784012e0b619f33031ec3d139a626dc418f193d` produced both the reduced
v1 document and the [complete catalog](catalog-partitioning.md#field-coverage-and-profile-parity-on-ptu-13350365)
for **LIVE 13220821**. Generation took 223.182 seconds. The reduced frame uses
5,919,819 compressed bytes and 548,976,674 decoded bytes. Both are within the
upload limits. Schema validation passed 352 batches and rejected the negative control.

| SHA-256 | Digest |
| --- | --- |
| Compressed frame | `0844615ba8712b7989509a356ead0bb2d794a40d5f2782f67b02698d7c9e22fa` |
| Decoded document | `84af9ba47e9afcbf788b4d72497e78a3bc0e01dee78611e17b4aa416204c8c99` |

| Process | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: |
| P4KX | 1,589,460,992 | 1,571,864,576 |
| Console host | 1,703,936 | 10,022,912 |

Peak job commit was 1,590,935,552 bytes. Subtracting this from 64 GiB leaves
about 62.52 GiB for the OS and other applications. One-second samples recorded
at most 31,963,123 temporary bytes, at least 58,158,395,392 available RAM bytes
and at least 82,242,797,568 bytes of commit headroom.

All 67 selected collections matched the corresponding Full projections.
The comparison checked 65 table counts and exact text reference closure.
Ship identity and order matched for all 1,033 Ships, their Loadouts and their
base facts. The 2,120 physical cargo mounts on 531 Ships had no matching typed
CargoGrid configuration. The reduced freight value is complete and zero on
461 Ships and incomplete with a null capacity on 572. Preserve that distinction
when displaying capacity. Separate SDK and consumer checks cover different inputs.

### LIVE archive coverage

On LIVE 13220821, a reduced producer built from `bb267306d34bf961c8c1eb87b332da04bd3d97e2`
stopped at `IncompleteScope("ships")` before opening the output destination. The
Windows AMD64 producer ran for 30.496 s. Peak process and job private commit were
1,789,984,768 bytes, peak working set was 1,775,845,376 bytes, sampled scratch
peaked at 72,384 bytes and available host memory stayed at or above 55,512,784,896
bytes. These measurements cover the refusal. Generation, compressed size,
decoded size and import require a completed artifact.

An independent keyed scan found four incomplete selected Ship rows among
1,033 physical Records with readable headers and bodies. For three Starfarer
wreck Records, the authored vehicle modification is absent from the Archive.
Their base measurements remain available, while the missing modification leaves
`vehicleKind` evidence incomplete. The `VNCL_Hunter_AI_VAN` Record names a
vehicle implementation that is absent from the Archive. Its selected `mass`,
`massBasis` and `hullHealth` are unreadable, and its fallback `vehicleKind`
remains present with incomplete source evidence. These four rows exercise the
field-scoped exception. The installed acceptance requires a completed artifact
with those rows and diagnostics.

A separate Loadout scan of the same LIVE Build at `c22fdc770` resolved all
1,033 physical owners in 245.300 s with 1,091,829,760 bytes of peak private
commit. It found 67 rows with original issues and complete resolver and
alignment coverage. Three Starfarer rows qualified for the verified file
marker in that revision. The other 64 rows had unresolved attachments via
unknown classes, dangling references or cycles. The Hunter was in this group
and also had a verified missing vehicle implementation. These findings cover
the selected Loadout scan. Artifact production and import have separate
acceptance gates.

### Completed LIVE generation

The native Windows AMD64 producer from release rehearsal merge
149878f54861f93cb0fcae85b8e31771249d8adc exported LIVE Build 13220821 in
346.613 seconds. One process generated a format v1 archive of 5,686,906 bytes
compressed and 522,194,804 bytes decoded. The artifact SHA-256 is
3132072c9b92909e547b71af20c3f8bbdd195fd382e3ab0b94aa5cb0a0b95015.
[Native producer](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/job/141886098755)

The process and job reached 3,315,937,280 bytes of private commit. Peak
working set was 3,249,565,696 bytes and sampled temporary storage peaked at
30,179,407 bytes. Host available physical memory stayed at or above
46,509,547,520 bytes and commit headroom stayed at or above 58,313,400,320
bytes. Subtracting the measured job peak from 64 GiB leaves about 60.91 GiB
before accounting for the system and other applications.

These measurements cover generation and the two size limits. The ordered
content, source states, encryption markers and reference closure require
the independent same-Build readback.

The independent Cargo readback of these exact LIVE frames matched 1,033
Loadouts and 1,033 Ship cargo fact rows in 82.647 seconds. Both frames
have complete coverage and zero selected CargoGrid configurations and
dependent placements. No physical mount had a matching typed grid to reconcile.
The contract readback matched all 5,188 contract and 5,188 mission-title rows.
It checked the two missing-template title diagnostics and four dependent
`illegal` and `canBeShared` diagnostics. Each dependent value and layer
is unreadable with a null value, and each diagnostic carries the original
missing template GUID and its encryption marker.

The general readback matched 59 of the 67 expected collections and left Cargo
and equipment to the focused witnesses. The independent Store readback fully
decoded and hash-checked the same two frames. All 227 ordered
`shipStoreSlugs` rows match the canonical frame and the signed curated mapping
reconstructed against 1,033 physical Ship Records. The offline check took
57.837 seconds and peaked at 296,443,904 bytes of private process-tree commit.

The old equipment witness reached the paint comparison after checking the
physical Item and Ship rows and manufacturer links. One canonical paint
lists nine compatible Ships and the corresponding reduced row lists zero.
A targeted recheck on LIVE 13220821 used the signed test revision
`a1b8a0b4f`. The SDK query and the actual reduced Item and Paint stage
matched the same ordered nine physical Ship identities from the retained
complete Catalog. Separate processes ran with the unoptimized Rust test
profile. The SDK took 69.077 seconds and peaked at 1,091,829,760 bytes of
private commit. The reduced stage took 533.600 seconds and its two-process
job peaked at 3,313,569,792 bytes of commit. The observer initially
required one process in that stage. Its captured test result and job peak
verified the scoped comparison after reviewing the recorded process count.

The scoped Store and Paint results cover the earlier retained inputs. The
following LIVE measurement and independent comparisons cover the updated
reduced export.

### Subsequent LIVE producer measurement

Native Windows AMD64 producer merge
`ca28aff154f2cbd09bed480fe38cc98fa8999f87` generated format v1 from LIVE
`13220821` in 267.962 seconds. The artifact has 5,689,108 compressed bytes
and 522,789,421 decoded bytes. Its SHA-256 is
`44df34a819b7fbf8198f5572237d7a9d8308a5bdb43493f6acded9f4e4ed9064`.
The original Archive stamp matched before and after generation.
[Native producer](https://github.com/p4kx-org/p4kx/actions/runs/46734375699/job/142954547380)

The P4KX process reached 3,353,354,240 bytes of lifetime private commit and
3,287,973,888 bytes of lifetime working set. Its only helper, `conhost`,
reached 1,703,936 and 9,105,408 bytes respectively. The two-process job
peaked at 3,354,828,800 bytes of commit. The sum of both lifetime peaks
bounds the combined working set at 3,297,079,296 bytes.

One-second samples recorded up to 29,910,061 bytes of temporary storage.
The host had 100,573,523,968 bytes of physical RAM. It showed at least
58,886,144,000 bytes available and 89,286,811,648 bytes of commit headroom
in those samples. Subtracting the measured job commit from 64 GiB leaves
60.88 GiB for the OS and other applications. Generation met the 40 GB
process budget, 64,000,000-byte compressed limit and 1,000,000,000-byte
decoded limit.

The independent replay verified a single Zstd frame, exact decoded length,
76 scope entries and the row counts and availability of all 65 selected
leaf tables. The decoded SHA-256 is
`6845b00f9e420e4510b4df892d9b898b7ab59dfb9b0c8a8c2198d825e147ab88`.
All 231,497 selected text references resolved to 8,960 public names and
10,327 protected texts, with zero missing or unused IDs. The replay checked
the English and German form shapes and their encryption markers.

The same-file checks reconciled the selected Ship, Loadout, Contract,
Mission Title, Blueprint, Shop and Jump diagnostics. For Shops, the
reduced status omits the physical Entry pointer. The replay verified
the empty-source status and the physical Entry diagnostic independently.
#### Paint SDK readback

The signed Windows AMD64 SDK verifier at `9479329d69a4` read LIVE
`13220821` with `MarkersOnly` and the all-record Paint visitor. The independent
readback decoded the exact reduced frame above and matched 1,098 Paint rows
and 10,740 Ship links in order. It included physical Record positions and
each addressed encryption marker. The combined owner and link markers were
10,536 encrypted and 1,302 unencrypted. Both sides produced digest
`c0f56b4d5eca734e31fe2a630a7a7665dc525a10388ca991e876aa2e74c106f3`.

The fresh SDK process took 14.461 seconds and reached lifetime peaks of
1,091,833,856 private bytes and 1,038,336,000 working-set bytes. A separate
read-only Catalog replay ran on the host. The private SDK receipt SHA-256
was `3902054e5a9bd8a5e1b4616e85d91fcd8036d3d0bde63bd73da7afb3f0a7f9b1`.

#### Paint readback against the retained Full Catalog

The retained Full Catalog from merge `8e2ab5df97cf7c08bd6378606ed232930875586e`
matched the reduced frame on all 1,098 ordered Paint owner GUIDs and 10,740
ordered Ship GUID links. Both inputs produced the same 491,338 normalized bytes
and SHA-256
`286d0b98d47ca488bfdfee9630627b5eb70417cf87b9d10e8d36dc8afbadb71c`.
The Full Paint rows carry owner and Ship GUIDs. The SDK readback above proves
physical Record positions and encryption markers for the reduced frame.

The offline Full read checked the compressed and decoded hashes and took
260.242 seconds at 263,286,784 bytes of peak job commit. The captured status
lane required a 16 MiB read limit. The comparison reused the verified capture.

#### Reputation readback against the retained Full Catalog

The offline comparison streamed the retained native Full Catalog from
merge `8e2ab5df97cf7c08bd6378606ed232930875586e` and the reduced frame above.
The source Archive stamp and both decoded and compressed checksums matched
their receipts. Six ordered tables matched in values, source states and
encryption markers. The 554 rows comprise 39 faction reputations, 60
factions, 27 reputation contexts, two perks, 46 scopes and 380 standings.
The comparison closed 743 in-scope links and recorded five external links
and one unresolved link.

The replay took 273.383 seconds and its process job peaked at 272,637,952
bytes of commit. The private comparison receipt SHA-256 was
`cfe1c928c69d2dc5112605b359f8b38efa6d7c0a404bbd3b5cbb2363660ca3cd`.

#### Jump readback against the retained Full Catalog

The offline comparison streamed the same retained Full Catalog and reduced
LIVE `13220821` frame and verified both compressed and decoded checksums.
The selected projections matched for seven ordered jump endpoints, seven
physical Starmap identity joins, one jump configuration and zero connections.
The comparison used 2,094 Full Starmap rows as identity support.

Both Catalogs report jump endpoints and connections as unavailable and the
configuration as available. The reduced Catalog exposes the same three
independently verified missing Container occurrences on each unavailable
table through `verifiedMissingContainerTargets`. The seven observed endpoint
rows remain available to consume under that diagnosis.

The offline comparison took 267.167 seconds while local tests compiled.
The process job peaked at 276,500,480 bytes of commit and the sampled host
available physical memory stayed at or above 56,188,813,312 bytes.
The private comparison receipt SHA-256 was
`bd9fda68ca062831e65f670351d25cd2bc55883126cdf659bf904ad847c48b6f`.

#### Shop SDK readback

The signed Windows AMD64 SDK verifier at `df8a78346` read the same LIVE
`13220821` Archive in two cold processes. An independent replay decoded the
retained reduced frame and matched all 1,184 ordered Shop rows and all 1,184
ordered inventory resolution rows. The comparison covered the selected Shop
cells, nested container and item cells, resolution statuses and their
immediate encryption markers. Both row sets used the same ordered shop keys.

| SDK query | Time (s) | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: |
| `visit_shops` | 12.414 | 1,119,887,360 | 1,066,299,392 |
| `read_shop_inventory_resolutions` | 3.885 | 953,257,984 | 955,052,032 |

The 45 reduced `noObservedDeclaration` diagnostics match the public SDK's
`unscanned` rows by key. The SDK proved a complete declaration and inventory
survey, a complete registry key and empty candidate and physical target
lists for each row. The resolver creates a candidate for every file
selection and rejected prefab path. An unresolved container observation
retains its original anchor as an `unscanned` candidate. Conflicts and a
sole explicit no-file declaration have their own statuses. Those source
invariants and the measured empty candidate lists establish the absence of
container observations and prefab rejections for the 45 ordered keys.
The independently replayed inventory scope matched all 119 ordered document
rows and their immediate encryption markers between the same reduced frame
and the native SDK on LIVE `13220821`. It retained 118 present payloads and
one absent payload. The comparison covered 4,562,077 normalized bytes at
SHA-256 `9a15ed8fdf9da1cfda36329478b7f43ed084d72ccacd1f6b1e57a3b11a5b66f7`.

The signed Windows AMD64 release-profile verifier at `3919dd871` measured
1.106 s, 953,405,440 B peak private commit and 955,809,792 B peak working
set. The verifier receipt SHA-256 was
`2b8a67a37644b7ddba7912817707ffdaa25c01f1f802275a53abee872b6d1f9e`.

The ordered Shop digest was
`75d5a4589a98f905bf67eb00e0c2ff7ae271d2e6c64b93b27ec9af93143606d0`
and the resolution digest was
`aa6ac8ed54bb576a34f6796b0d6a7c720b3d1f88a993fefa27f66635f5fcd849`.
The private Shop and resolution SDK receipts had SHA-256 values
`58290866e21d148aae299e12c33a691d89e9f203dae8a476adec129bba54411a` and
`fbc5a4aa010ee27cc7f137ecaf809a89fa7c3f67938987e3a0bcb9d106da2668`.
The reduced replay receipt SHA-256 was
`eb20fc6897e342f994c140b395f89a783bfb9e561612c2769b289c49bba9e04b`.

The separate Full Shop SDK visitor at signed revision `3919dd871` emitted
all 1,184 rows on each installed Build. Each query ran in its own
release-profile Windows AMD64 process with one worker.

| Installed Build | Time (s) | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 8.671 | 1,164,173,312 | 1,092,304,896 |
| PTU `13329268` | 9.463 | 1,191,456,768 | 1,106,026,496 |

Both runs cleared the 2 GB SDK limit. The producer-parity check compares
the ordered Shop array and the complete inventory table in one retained
Normal Full frame. The inventory SDK has a separate cold check.
The LIVE and PTU Shop measurement receipts have SHA-256 values
`fa6ad220dd022c7535ab021d58ab24587db691d609003eee07c77a0330abe540` and
`19216f89433b40926233f0e2740592d43ec4784127bd0041ffec4179afe60660`.

#### Selected readback across the two retained producers

An independent replay streamed the retained LIVE `13220821` Normal Marker
Catalog from merge `149878f54861f93cb0fcae85b8e31771249d8adc` and the
reduced frame above. Both inputs kept their original compressed hashes and
each decoded as one checksummed frame. The canonical decoded SHA-256 was
`521a1a816d244b4d47d10531d1678676e5a2ae07671747f806edc8d3e0457d0f`.

All 65 reduced table censuses agreed with the output manifest. The comparison
matched 59 of 67 selected table or text collections. The Shop witness matched
all 1,184 Shop rows, 1,184 resolution rows, 119 inventory documents and 809
physical target joins. The text witness matched all 8,960 public names and
10,327 protected texts, with exact reference closure.

The grouped equipment comparison used the older Paint row shape and rejected
its required `fieldOrigins` member. The separate Paint readbacks above cover
the physical identities, compatibility links and current encryption markers.
Item definitions matched in their independent witness.

The readback took 67.710 s, with 1,304,227,840 B peak Job commit and a minimum
58,844,741,632 B of host physical memory available. It used 2,481,253,471 B
of temporary selected data and removed the spools after verifying the result.
The private receipt SHA-256 was
`6e78d70ad1590f9e8ed78fddbc970a66da1085780e89022c95cf957b2ec1b7a7`.

A separate equipment comparison streamed the same sealed frames and verified
both decoded checksums again. It matched 23,685 Item rows, 1,033 Ship rows and
227 Store Slug rows. It verified the seven missing vehicle-source cells on
four Ship Records and reconciled those four owners against the Loadout
source-absence evidence. The readback took 44.654 s and peaked at 371,716,096 B
of Job commit. The private receipt SHA-256 was
`1e0b91766cc7012bb3e0361f538b5cb6911a7f56705659a7e41523b6bb33b2f2`.

An earlier reduced frame with compressed SHA-256
`3132072c9b92909e547b71af20c3f8bbdd195fd382e3ab0b94aa5cb0a0b95015`
had matched the same canonical frame on the selected Loadout and Cargo
scope. A separate replay transferred that witness by matching the old and
current reduced files on every ordered published row and table availability
in the four selected collections. Both contain 1,033 Loadouts and 1,033
Ship Base Fact rows. The facility configuration and placement collections
are both `available` and verified empty. The private receipt SHA-256 was
`57f29dd04964a402539f02359e2b1caf08edfec521a74ff8ea39b5a38d01d3b9`.
The replay took 9.198 s and peaked at 293,212,160 B of Job commit.

Together the broad, equipment, Cargo and Paint witnesses cover the 67 selected
table and text collections in the retained LIVE reduced frame. The Catalog
and reduced output were generated by the recorded producer revisions. The
independent SDK routes and downstream importer have their own acceptance
checks.

| Retained LIVE 13220821 output | Compressed bytes | Decoded bytes |
| --- | ---: | ---: |
| Normal Catalog v3, `MarkersOnly` | 82,039,812 | 9,915,308,124 |
| Reduced Basetool format v1 | 5,689,108 | 522,789,421 |

The reduced selection uses 93.07% fewer compressed bytes and 94.73% fewer
decoded bytes for these same-Build inputs.

#### Comparison after adding short names and mount editability

The next reduced export at `7188e6605` used the installed LIVE Build
`13220821` and produced 5,903,873 compressed bytes. A streaming comparison
against the previous sealed frame covered 73 paths outside the Item
projection. Seventy matched exactly, including all Loadouts, Cargo and
Shop data, export health and per-table completeness. The remaining
differences were the Archive modification timestamp, the Item definition
short-name cells and their public-name dependencies.

All 23,685 Item definition rows retained their prior cells and order. The
new `shortName` localization cell appears on 22,137 physical attachments
and is populated on 3,084. The 8,960 existing public names retained their
values and order. The added short-name references included 751 new names
in the projected language tables. The separate comparison of all 23,685
Item projection rows found `defaultMountEditability` on every row and
the same values in all previous cells.
[Item field contract and installed comparison](catalog-item-definitions.md#default-mount-editability)

The Windows AMD64 package from [release rehearsal 47030832766](https://github.com/p4kx-org/p4kx/actions/runs/47030832766)
repeated the export on installed LIVE `13220821`. Its source was PR merge
`f85e76603440df27b51c8ad4b3176df775fae625`, with the same tree as
`216baa1449db01a96c802a9ae9560c0dd77c4492`. Both files were read in full.
Their 5,903,873 compressed bytes and 545,323,609 decoded bytes matched
the earlier `7188e6605` output exactly. The readback verified all 65 reported
table counts, 135,000 data rows, 9,711 public names and 10,327 protected texts.
All value states, encryption markers and diagnostics matched.

The package took 419.320 s and peaked at 1,791,614,976 B private commit
and 1,791,488,000 B working set. The meter used no process or job memory
quota. Its minimum available system memory was 52,552,822,784 B.
The measurement receipt SHA-256 is
`2f2f0e85a9bd376e9996eba970e81d84e8ff536b4fd6fb100873b9091564e4a1`.

#### Version 0.5.0 package measurement

The native AMD64 package at PR merge
`b485647384281cb9ccd7237f5a085741e07bf8b3` built the reduced catalog on
LIVE `13220821` in 433.207 s. The measured Job contained `p4kx.exe` and
the Windows console host. Its peak commit was 1,584,017,408 B. Summing
the two lifetime working-set peaks bounds their simultaneous resident
memory by 1,594,183,680 B. There was no imposed Job memory ceiling. The
host retained at least 47,025,016,832 B of available physical memory.

The repeated runs produced the same 5,903,871 compressed bytes and
545,323,609 decoded bytes. The exact package schema passed independent
Draft 2020-12 validation. The decoded output matches the `7188e6605`
reference byte for byte after restoring the old `toolVersion` stamp.
The exact repeat receipt SHA-256 is
`0c0235bc5a9ddbde7a5893c5a4fca48946aea4ec642cdca74cb0ea21b15729f6`.
[Earlier native package run](https://github.com/p4kx-org/p4kx/actions/runs/47052466579)

#### Reduced and Full comparison on LIVE 13220821

The [same Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/47222990481)
produced both documents. All 67 selected collections matched the
[complete export](catalog-partitioning.md#same-package-full-exports-on-live-and-ptu).
The comparison checked 65 reduced row counts, text row equality and the exact set of
referenced texts. All 352 schema batches passed and the negative control was rejected.
This comparison covers the selected projection. SDK parity is a separate check.
The consumer owns the importer migration after the P4KX release.

| LIVE measurement | Reduced v1 | Normal Full |
| --- | ---: | ---: |
| Compressed bytes | 5,903,871 | 1,590,566,611 |
| Decoded bytes | 545,323,609 | 101,656,554,697 |
| Producer seconds | 265.967 | 1,826.112 |

The reduced producer and console host peaked at 1,601,835,008 B of combined commit.
Their summed lifetime working-set peaks bound simultaneous residency at 1,598,414,848 B.
That leaves an estimated 62.51 GiB on a 64 GiB host for Windows and other processes.
Minimum available physical RAM was 53,751,128,064 B. Sampled temporary storage peaked
at 32,066,820 B and logical process writes totaled 32,093,769 B. The independent
comparison took 303.087 s with 1,374,760,960 B peak job commit.

| SHA-256 | Digest |
| --- | --- |
| Reduced frame | `7e0118ee2d4e1eae87c65caef60a2843e9c6efd63da34e3f1b30f9ddd7e69283` |
| Producer receipt | `2c31f58fa15e11b9580fedc1535bc564db6d35cd3f0804614ad447be01525d1f` |
| Comparison receipt | `fa2a13decda5227c42079a71ab467f9a4848dca82cd003a7c2052e6a59961796` |

#### Launcher patch in the catalog header

Verify `catalog.source.build.publicPatch` with empty launcher input and with a snapshot
whose change number matches the Archive. Compare each export with the corresponding SDK
Build lookup. Normalize the header field before comparing the decoded reduced documents.
[Launcher input and SDK lookup](catalog-sdk.md#archive-source-metadata)
