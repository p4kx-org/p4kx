# Coverage of companion-app game data

A companion app reads a fixed selection of game data from DataForge and the Archive. This check
holds that selection as a list of names and tells, for each name, whether the Archive has it, how
much of it, and whether it reads, exports and converts. Gaps show up early and become issues.

The list holds facts only: the names of Record types, of component structs and of a folder, as the
game spells them. It is data, not code, in
[`crates/p4kx-extraction/data/coverage-reference.txt`](../crates/p4kx-extraction/data/coverage-reference.txt),
one `<area> <kind> <name>` per line. The kinds are `record`, `candidate` (a Record type named as a
likely future need), `component`, `entries` and `starmap-type` (the name of a `StarMapObjectType`,
for the `StarMapObject` Records of that type).

```text
p4kx coverage <archive> [--format table|json]
cargo test --release -p p4kx-extraction --test real_archive -- --ignored --nocapture the_companion_app
```

The JSON is defined in [cli-json.md](cli-json.md). The exit code is 1 when a listed type, component
or folder is missing, unreadable or does not convert; candidates do not count. The ignored test
prints the whole table before it asserts, and needs `P4KX_DATA_P4K`.

Typed catalog field retention and same-Build published comparisons use the separate
[development field verification](catalog-field-verification.md). Generic readability alone does
not establish typed field coverage.

## What is checked

- **Record type**: the DataForge defines it; how many Records it has, counting the types that
  derive from it as a Query `from <type>` does; how many Records cannot be built; how many values
  in them are a `Value::Error`; and that the first readable Record writes as Record XML and as
  Record JSON.
- **Component**: the struct, or a struct deriving from it, occurs under `Components` of at least
  one `EntityClassDefinition`, counted as Records (`entities`) and as components (`instances`);
  Records that cannot be built are counted apart; and the Component selector `Components[<name>]`
  resolves in a Query over `EntityClassDefinition`. A component is a struct, so a Query has to
  select a field of it, as the examples below do.
- **StarMapObject type**: how many `StarMapObject` Records, derived types included, have a
  Reference `type` to a `StarMapObjectType` Record with the listed name (its plain `name` field,
  else its Record name), and that the first such Record writes as Record XML and Record JSON.
  Every Record counts, as in the Record type rows; Records whose record path contains `template`
  are counted apart as `templates` and never chosen as the sample. A
  name without Records counts against the exit code like a missing Record type. A name such as
  `SolarSystem` is data of the type Record on LIVE 4.10, not a DataForge struct, so a `record` line
  would report a gap that is none.
- **Entries**: every Entry under the folder is read and, when it is CryXml, converted to XML
  without error. Text XML counts separately.

## The list and a Query per area

The Query is an example to start from; run it with `p4kx dcb query <archive> "<Query>"`.
`p4kx dcb fields <archive> <type> --path "<glob>"` lists the fields a type has.

| Area | Record types | Components | Example Query |
| --- | --- | --- | --- |
| `missions` | `MissionOrganization`, `MissionItem`, `AIWaveCollection`, `ContractGenerator`, `ContractDifficultyProfile`, `MissionBrokerEntry`, `ContractTemplate`; candidate `MissionLocationTemplate` | | `from ContractGenerator` |
| `reputation` | `Faction`, `FactionReputation`, `SReputationRewardAmount`, `SReputationScopeParams`, `SReputationStandingParams` | | `from FactionReputation` |
| `crafting` | `BlueprintPoolRecord`, `CraftingBlueprintRecord`, `BlueprintCategoryRecord`, `CraftingGameplayPropertyDef` | | `from CraftingBlueprintRecord` |
| `mining` | `MineableComposition`, `MineableElement`, `MiningGlobalParams`, `ResourceType`, `ResourceTypeGroup`; candidate `SubHarvestableMultiConfigRecord` | `MineableParams`, `SEntityComponentMiningLaserParams` | `from MineableComposition` |
| `consumables` | `ConsumableSubtype`, `ConsumableType` | `SCItemConsumableParams` | `from ConsumableType` |
| `law` | `InfractionDefinition`, `Jurisdiction` | | `from Jurisdiction` |
| `cargo` | `CargoManifest`, `InventoryContainer` | `ResourceContainer`, `SCItemInventoryContainerComponentParams`, `SItemPortContainerComponentParams` | `from CargoManifest` |
| `starmap` | `StarMapObject`, `StarMapObjectType`, `StarMapAmenityTypeEntry`; StarMapObject type `SolarSystem` | | `from StarMapObject` |
| `vehicles` | `VehicleCareer`, `VehicleRole`, `SLoadoutAssortment` | `VehicleComponentParams`, `SEntityComponentDefaultLoadoutParams`, `SEntityPhysicsControllerParams`, `SCItemVehicleArmorParams`, `SCItemQuantumDriveParams`, `SCItemShieldGeneratorParams` | `from EntityClassDefinition at "libs/foundry/records/entities/spaceships/*" select Components[VehicleComponentParams].vehicleName` |
| `items` | `AmmoParams`, `SCItemManufacturer`, `Tag` | `ItemResourceComponentParams`, `SAmmoContainerComponentParams`, `SAttachableComponentParams`, `SCItemBombParams`, `SCItemMissileParams`, `SCItemWeaponComponentParams`, `SSCSignatureSystemParams`, `EntityComponentAttachableModifierParams` | `from EntityClassDefinition at "*/ships/weapons/*" select Components[SAttachableComponentParams].AttachDef.Size` |

The Entry folder is `Data/Scripts/Entities/Vehicles/Implementations/Xml/`, the vehicle
definitions (`vehicles` area).

## Counts on LIVE

LIVE 4.10. Counts change with every patch; `p4kx coverage <Data.p4k>` gives those of a Build.

**Record types** (Records, including derived types; error values in brackets)

| Area | Type | Records |
| --- | --- | --- |
| `missions` | `MissionOrganization` | 69 |
| | `MissionItem` | 228 (2) |
| | `AIWaveCollection` | 184 (35) |
| | `ContractGenerator` | 110 (2) |
| | `ContractDifficultyProfile` | 7 |
| | `MissionBrokerEntry` | 2584 (13) |
| | `ContractTemplate` | 496 |
| | `MissionLocationTemplate` (candidate) | 2105 (10) |
| `reputation` | `Faction` | 60 (1) |
| | `FactionReputation` | 39 |
| | `SReputationRewardAmount` | 58 |
| | `SReputationScopeParams` | 46 |
| | `SReputationStandingParams` | 380 |
| `crafting` | `BlueprintPoolRecord` | 160 |
| | `CraftingBlueprintRecord` | 1619 (1) |
| | `BlueprintCategoryRecord` | 21 |
| | `CraftingGameplayPropertyDef` | 29 |
| `mining` | `MineableComposition` | 249 |
| | `MineableElement` | 46 |
| | `MiningGlobalParams` | 7 |
| | `ResourceType` | 207 (7) |
| | `ResourceTypeGroup` | 19 |
| | `SubHarvestableMultiConfigRecord` (candidate) | 103 |
| `consumables` | `ConsumableSubtype` | 83 |
| | `ConsumableType` | 6 |
| `law` | `InfractionDefinition` | 43 |
| | `Jurisdiction` | 13 |
| `cargo` | `CargoManifest` | 82 |
| | `InventoryContainer` | 585 |
| `starmap` | `StarMapObject` | 2132 (3) |
| | `StarMapObjectType` | 21 |
| | `StarMapAmenityTypeEntry` | 25 |
| `vehicles` | `VehicleCareer` | 11 |
| | `VehicleRole` | 60 |
| | `SLoadoutAssortment` | 321 (107) |
| `items` | `AmmoParams` | 243 |
| | `SCItemManufacturer` | 1203 (1) |
| | `Tag` | 18891 |

`SolarSystem` is not a DataForge struct on LIVE 4.10; Nyx, Pyro and Stanton are `StarMapObject`
Records whose `StarMapObjectType` is named `SolarSystem`, so the list holds it as `starmap-type`
(#465). Like the Record type rows it counts every Record, so LIVE 4.10 shows 4: the three systems
and `libs/foundry/records/starmap/pu/solarsystem_template`; the table and the JSON give the
template apart (`templates`), and the sample is never a template. No Record failed to build and
every sample exported as Record XML and Record JSON.

**Error values** (#464, LIVE 4.10): every error value of the listed types is a dangling
Reference, a Reference to a GUID that no Record of the DataForge has. The reader resolves the
other References of the same fields, so this is a property of the game data, not a reader bug.
The Record exports with `error: …` at the place of the Reference, and a Query sees the value as
an error.

| Type | Field | Values | Records |
| --- | --- | --- | --- |
| `SLoadoutAssortment` | `GroupedLoadouts[].Loadouts[].loadoutRecord` (105), `….entries[].loadout.entries[].loadout.entries[].entityClassReference` (2) | 107 | 16 |
| `AIWaveCollection` | `waves[].members[].entityClassDefinition` | 35 | 4 |
| `MissionBrokerEntry` | `owner` | 13 | 13 |
| `MissionLocationTemplate` | `locationData.entityClusterMember` | 10 | 10 |
| `ResourceType` | `defaultCargoContainers.<size>SCU`, seven sizes | 7 | 1 |
| `StarMapObject` | `parent` | 3 | 3 |
| `MissionItem` | `entityClass` | 2 | 2 |
| `ContractGenerator` | `generators[].contracts[].template` | 2 | 1 |
| `Faction` | `factionReputationRef` | 1 | 1 |
| `CraftingBlueprintRecord` | `blueprint.processSpecificData.entityClass` | 1 | 1 |
| `SCItemManufacturer` | `DashboardCanvasConfig` | 1 | 1 |

The ceilings in `crates/p4kx-extraction/tests/real_archive/coverage.rs` equal these counts, so
a new dangling Reference or a repaired one fails the test. The survey that produced the table is
the ignored test `error_values_of_the_reference_types_are_surveyed`; `p4kx dcb refs --unresolved`
lists the same References.

**Faction definitions** (#1066). The synthetic Catalog tests cover typed legal flags and
friendly-fire overrides, authored relationship order and repetition, absent versus false,
dangling and filtered GUIDs, legacy literal and localized text domains, and per-value encryption
and original coordinates. The ignored
`faction_definitions_and_incoming_scenario_links_match_the_original_records` test uses one
`MarkersOnly` SDK session. It compares the physical Faction inventory, original reaction and legal
fields, and the original ordered ScenarioProgress faction references. It checks the complete
selected scenario census and requires a resolved incoming reference.

The same test compares each ordered ally, enemy and friendly-fire slot and each reputation
reference with the original DataForge tree. Resolved references must match the physical index,
GUID, path and type. Dangling references keep their GUID. Each override retains its source
type, reaction label and permission flag. The test reports slot counts and resolved and
dangling reputation counts so an empty list is distinguishable from a positive example.
Synthetic mutations exercise reordered slots, omitted enemies, changed override values and
substituted targets. Set `P4KX_DATA_P4K` and `P4KX_NEW_SDK_BUILD` to the installed Archive path
and expected change number.

The [expanded installed checks](#installed-faction-and-tag-source-checks) include outgoing links.
The following earlier receipts cover the physical inventory, reaction and legal fields and incoming
scenario references. They provide no installed measurements for the outgoing relationships,
overrides or reputation references.

The installed Windows AMD64 debug verifier matched 60 Factions on LIVE
`13220821` and 92 on PTU `13320575`. Each Build had two admitted ScenarioProgress
Records and two resolved original Faction slots. The LIVE run took 5.532 s and
peaked at 1,091,932,160 B private commit and 1,022,427,136 B working set.
The PTU run took 5.702 s and peaked at 1,115,410,432 B private commit and
1,032,437,760 B working set. The private receipt SHA-256 values were
`1679f0005ec39124ac13e403a3314d57524ae39c3c0cce6730ae5a7e6029e80c` and
`bd28a18465faccdc6b39fa6edb6cd8bb27fd545c5f0d54ef881b5b685d9ea0ac`.

**Components** (`EntityClassDefinition` Records with the component or a struct deriving from it;
instances equal Records on LIVE 4.10)

| Area | Component | Records |
| --- | --- | --- |
| `mining` | `MineableParams` | 274 |
| | `SEntityComponentMiningLaserParams` | 51 |
| `consumables` | `SCItemConsumableParams` | 308 |
| `cargo` | `ResourceContainer` | 2336 |
| | `SCItemInventoryContainerComponentParams` | 2499 |
| | `SItemPortContainerComponentParams` | 16919 |
| `vehicles` | `VehicleComponentParams` | 1151 |
| | `SEntityComponentDefaultLoadoutParams` | 8463 |
| | `SEntityPhysicsControllerParams` | 21342 |
| | `SCItemVehicleArmorParams` | 220 |
| | `SCItemQuantumDriveParams` | 63 |
| | `SCItemShieldGeneratorParams` | 73 |
| `items` | `ItemResourceComponentParams` | 4360 |
| | `SAmmoContainerComponentParams` | 487 |
| | `SAttachableComponentParams` | 26531 |
| | `SCItemBombParams` | 3 |
| | `SCItemMissileParams` | 69 |
| | `SCItemWeaponComponentParams` | 866 |
| | `SSCSignatureSystemParams` | 7008 |
| | `EntityComponentAttachableModifierParams` | 94 |

All components are reachable by a Component selector Query, and no `EntityClassDefinition` Record
is unreadable (`unreadable_entities` is 0).

**Entries**: 177 under `Data/Scripts/Entities/Vehicles/Implementations/Xml/` (the issue counted 172
at the time of writing); all 177 convert from CryXml.

### Installed Faction and Tag source checks

Four independent Windows AMD64 debug processes used the marker SDK. The verifier
was built from `ceb9de4ca` with the selected vehicle XML binding changes in the
working tree. The Faction and Tag readers and their verification code matched
that revision. The executable SHA-256 was
`109f0dffe11920ce2048944ae2894b87e0ad7935bd390fb2400e266713cbd4bb`.

| Build | Physical Factions | Ally slots | Enemy slots | Friendly-fire slots | Reputation links resolved / dangling |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 60 | 22 | 36 | 27 | 24 / 1 |
| PTU 13340069 | 92 | 163 | 32 | 44 | 41 / 5 |

Both Builds had two admitted ScenarioProgress Records and two resolved authored
tier slots. Each dangling reputation link matched the unresolved GUID in its
original Record. No target was inferred.

| Build | Tag definitions | Databases | Paths | Nonempty sampled Entity arrays | Unresolved source slots |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 18,961 | 1 | 18,961 | 18 of 32 | 0 |
| PTU 13340069 | 19,698 | 1 | 19,698 | 19 of 32 | 0 |

The Tag comparison covers all definitions, databases and paths. Its Entity
array checks are sampled. Times include verification and use a debug build.

| Build and check | Seconds | Peak private bytes | Peak working set bytes | Receipt SHA-256 |
| --- | ---: | ---: | ---: | --- |
| LIVE Factions | 7.382 | 1,091,575,808 | 1,021,964,288 | `c28391b60ea157106f5cdb437b23d6331fe6e5df7dd9c028f7e28d85aef28b14` |
| PTU Factions | 7.565 | 1,115,590,656 | 1,032,392,704 | `689d1e4dcdc86414fdad57dad7920f254ab776d33c5b9ade28025400a40eb99a` |
| LIVE Tags | 81.036 | 1,091,047,424 | 1,021,198,336 | `5e6206c63805537420e253f228c5db12c87343b8f60e89c3208b166bc294a295` |
| PTU Tags | 82.152 | 1,115,435,008 | 1,032,105,984 | `c1d49c774f829d0d0486e632530b923e4edca42169eb2d162d97bec588d5120d` |
