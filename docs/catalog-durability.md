# Item durability, degradation and distortion

Catalog schema 3 exports the Health, Degradation and Distortion components of selected Items in
`configurations.durability`, `configurations.degradation` and `configurations.distortion`. Each table has
an availability state and ordered rows. A row uses `ownerGuid`, `ownerRecordIndex` and `componentOrdinal`.
These values identify the physical Record in the source Build and the original slot in `Components`.
Items with Health alone are included. Repeated components retain their original positions.

| Table | Source component | Exported fields |
| --- | --- | --- |
| durability | `SHealthComponentParams` | Health, damage cap, repair and salvage flags, salvage modifier, propagation, detachment, destruction and explosion delays, and damage-map, geometry and bone identifiers |
| degradation | `SDegradationParams` | `stopDegradingIfDestroyed` and the ordered accumulators, including inherited controls, wear, dirt and wetness variants |
| distortion | `SDistortionParams` | Decay delay and rate, maximum, warning and recovery ratios, and power change at maximum distortion |

The Health source spells its repair and salvage fields `IsRepairable`, `IsSalvagable`,
`SalvageDamageModifier` and `MirrorSalvageHit`. The catalog exposes them as `repairable`, `salvageable`,
`salvageDamageModifier` and `mirrorSalvageHit`. `DamageResistances` distinguishes the fieldless base
from the populated resistance set. The set carries `IgnoreMeleeDamage` and the physical, energy,
distortion, thermal, biochemical and stun entries with their authored `Multiplier`, `Threshold`,
`DamageCap` and `DamageCapLimit`.

## Health source fields

| Source group | Fields | Catalog representation |
| --- | --- | --- |
| Scalars and identifiers | `Health`, `DamageCap`, `SerializedDamageMapPath`, `DestroyedGeometryTag`, `ExplodedGeometryTag`, `DebrisGeometryTag`, `ExplosionBone`, `ExplosionDelayTime`, `ExplosionRandomDelayRange` | Exact stored numbers and original strings |
| Repair and salvage | `IsRepairable`, `IsSalvagable`, `SalvageDamageModifier`, `MirrorSalvageHit` | Independent flags and modifier |
| Destruction and propagation | `ClientOnly`, `UnlockInteractionsOnDeath`, `PushDamageUpPartsHeirarchyWhenDead`, `DetachFromItemPortOnDeath`, `DetachFromEntityOnDeath`, `DestroySelfOnDeath`, `DestroyChildrenOnDeath`, `PropagateExplosionDamageToChildren`, `UseDirtShaderForDamage`, `UpdateObservableStatus`, `DisableMaterialDamage`, `alwaysPropagateHitToParent`, `duplicateHitToParent`, `sendOnDestructionEventToMasterRootContainer`, `applyExplosionFalloffFromOrigin` | Independent stored flags, including authored false |
| Resistance | `DamageResistances` | Fieldless base, inline six-channel resistance, or a link to a resistance macro |
| Initialization | `InitialDamage` | Signed seed and hit counts, damage/radius/variation scales, bounding-box coordinates and damage-map channels, with base, fixed and fraction damage alternatives |
| Hit handling | `hitManipulationParams` | Separate `ai` and `player` values with their own `damageMultiplier` |
| Health thresholds | `HealthLevelStates` | Ordered geometry tags with separate `effectTrigger` and `effectTag` Record references |
| Destruction explosion | `DeathExplosionParams` | Fieldless base, inline explosion parameters, or a Record reference |
| Gas | `DeathGasComposition` | Ordered `Gas` Record references and exact `Mass` values |
| Interaction locks | `InteractionLocks` | Ordered weak `Interaction` pointers and authored minimum and maximum health ratios |
| Sequencer | `sequencerTasks` | Ordered base or apply-damage-map tasks with original `damageMapPath` |
| Maelstrom | `maelstromEvents` | Ordered base, destroy or interaction-state-machine events with original event and group tags and the state variant's weak pointer |

The base classes `SBaseHealthComponentParams` and `DataForgeComponentParams` declare no additional
fields in the surveyed source. Initial damage keeps `RandomSeed`, `MinHitCount` and `MaxHitCount`
as signed Int32 and retains each Single's original bits. A fixed damage value preserves the six
authored damage channels or the authored macro and total. A fraction preserves the damage macro
link and the original `HealthFraction`.

A Record reference preserves its stored GUID and, when resolvable, the physical target Record
index, path and type. A weak pointer preserves the exact Record owner and the original instance
location for an instance target. Unresolved Record references keep their stored GUID and a typed
status. A readable target with an incompatible declared type carries the actual target header
and the status `unexpectedTargetType`. The link's source uses include the caller declaration and
the target types consulted. Empty arrays, explicit null slots, repeated targets and original
array order survive.
Unsupported variants retain their type evidence in diagnostic output. The durability rows carry
the links to separately owned gas, tag, interaction and other definitions.

## Explosion definitions

The `deathExplosionParams` value identifies the original `ExplosionBaseParams`,
`ExplosionParams` or `ExplosionByRecordParams` alternative. The inline payload retains the
authored radii, angles, orientation and offsets, pressure and terrain fields, audiovisual
controls, and optional flashbang, shockwave and fragment settings. Damage retains its
authored channel breakdown or macro and total. Single values preserve source bits and units.
The catalog does not calculate effectiveness or convert units from their names.

`definitions.explosionDefinitions` independently selects physical `ExplosionRecord` Records by
type under the ordinary Record Filter. Rows are ordered by nominal GUID and physical Record
index and retain the canonical Record header and the original `explosionParams` Class.
The same typed parameter reader supplies these definitions and inline Health values.
A Health Record reference can resolve even when its definition was filtered out. A readable
target whose type disagrees with the authored declaration retains its physical identity and
`unexpectedTargetType` status. A dangling reference retains its stored GUID.

## Degradation and Distortion source fields

`SDegradationParams` retains `StopDegradingIfDestroyed` and `accumulators`. Each accumulator
carries `InitialAccumulationRatio`, `AccumulateWhenUnstreamed`, `AccumulateOnlyAfterTractorBeam`,
`AccumulateOnlyWhenAttached`, `StopAccumulationWhenAttached`, `AccumulationEventThreshold`,
`PortTags` and `RequiredPortTags`. The dirt variant also carries `InitialDirtRatio`. The base
and wetness variants have the shared fields.

The wear variant adds `MaxLifetimeHours`, `UseAsTimer`, `InitialAgeRatio`, `InitialUsageRatio`,
`AtmosphereMultiplier`, `HeatMultipliers`, `FunctionalityMultiplier`, `DamageConversionRate`,
`EffectCurve`, `degradeFromParentParams` and `DegradationPercentageRTPC`. Each curve preserves
the LUT flag and original point order and coordinates. Parent degradation keeps the stored
resource and delta kinds, one-at-a-time flag and conversion rate. RTPC retains its authored
identifier.

`SDistortionParams` retains `DecayDelay`, `DecayRate`, `Maximum`, `WarningRatio`, `RecoveryRatio`,
`PowerRatioAtMaxDistortion` and `PowerChangeOnlyAtMaxDistortion`.

## Source states and physical Health occurrences

Every source-backed value includes its own provenance. Single fields preserve their IEEE-754 `rawBits`.
Finite fields also expose the finite decimal value. NaN and infinity remain present with a null
decimal value. False and zero remain present. An undeclared field is absent. A failed read is
unreadable and retains its attempted evidence in provenance without contributing a value.

The durability table follows all observed Health components. Variant identity uses the first
original Health component as its private comparison input. Vehicle hull and armour data have
their own source families.

## Verification

The opt-in test `source_selected_health_only_shield_and_armour_match_original_durability`
selects one original Item per category directly from its components. It compares the Health slots,
scalar values and field origins in a path-scoped diagnostic catalog and reports aggregate counts.
Set `P4KX_DATA_P4K` and configure the Archive key through the testkit. The sibling opt-in test
`item_durability_matches_original_health_only_shield_and_armour_fields` surveys the broader catalog.

```powershell
cargo test -p p4kx-export --test real_archive source_selected_health_only_shield_and_armour_match_original_durability -- --ignored --nocapture
```

## Installed degradation and distortion source check

On LIVE 13220821 the
[scoped condition test](../crates/p4kx-export/tests/real_archive/real_archive_degradation_distortion.rs)
matched three original components on three physical owners, including one Wear accumulator.
It verified 48 present source cells and one null source cell. The selected source rows
contain no curve points. The synthetic mutation test exercises variant fields, curve point
ordering, marker states and physical component identity. The LIVE receipt SHA-256 is
`f28c55b840de1e30a360bd06e7d92f03bfb94e003d94f697e8fe693bfc9673a1`.
