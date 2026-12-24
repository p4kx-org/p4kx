# Values by Crafting quality

For consumer calculations, `formulaVersion: 3` adds a fire sequence estimate
to version 2. Both versions use Catalog
`schemaVersion: 3`. P4KX supplies authored inputs, Blueprint positions and derived factory
weapon values. Consumers select equipment, modes, branches and qualities, apply the formula
and aggregate their selected loadouts. The versioned fixtures describe synthetic builds.
Version 2 inherits every version 1 calculation, result state and rounding rule.
The additional installed sums and control preset apply after the consumer resolves
a scenario. Catalog version 3 and reduced format version 1 retain their wire versions.
[ADR-0388](adr/0388-versioned-crafting-quality-and-weapon-base-values.md)

## Quality key and the active recipe

For one crafted placement, use an array of quality entries. Each entry has this shape:

```json
{
  "blueprintGuid": "00000000-0000-4000-8000-000000000101",
  "tierIndex": 2,
  "slotPath": [
    {"type": "optional", "index": 0},
    {"type": "option", "index": 2}
  ],
  "quality": 750
}
```

Join the selected Blueprint via `definitions.blueprints.rows[]`; the tier's
`blueprint.inputRef` and `blueprint.recordIndex` identify the physical owner. If the external
Blueprint GUID has multiple eligible physical targets, require an explicit resolution against
the current Catalog. Treat Build, selected Blueprint, tier and path as the identity.
`tierIndex` and every path `index` are zero-based unsigned 32-bit integers from the
original source arrays. The indices survive a skipped sibling in diagnostic output. A first
step is `{"type":"mandatory"}` or `{"type":"optional","index":N}`. Each further step is
`{"type":"option","index":N}`. Read the original tier index from `tierIndex.value`. Catalog cost rows publish a sourced
`position` cell with `value.type`, optional or option `value.index`, and for options a
`value.parent` reference. Find that parent by
matching its `source.valueIndex` within the same tier and Blueprint. Walk to the root and
reverse to obtain the exchange path. Arena `valueIndex` strings are Catalog-local references.
Quality paths are independent of language and duplicate or missing debug names.
Reload and resolve the path against the new Blueprint when the Build changes.

Use the declared mandatory cost and the active optional and option branches. Validate the
branch against the authored selection constraints. Every active position with a modifier
context owns its input quality, including a parent with its own context and a chosen alternative
with a distinct context. Omitted quality means 500 per active position. A supplied quality is
an integer from 0 through 1000. Invalid values return `invalidQuality`, duplicate entries return `duplicateSlot`, and
unknown, malformed or inactive positions return `unknownSlot`. Preserve repeated occurrences of properties and
slots. Use `selectionRequired` for an unresolved branch that can affect the requested result.
Factory equipment uses the unmodified base inputs and evaluates without a recipe.

## Modifier inputs and deterministic arithmetic

Resolve each active `costs[].context.modifiers[]` through its original
`gameplayPropertyRecord` Reference. Join the physical `targetRecordIndex.value` from its source
arena to `definitions.gameplayProperties.rows[].recordIndex.value`. Use the reviewed
[property mapping](catalog.md#from-a-gameplay-property-to-a-stat-field) and its item applicability. In particular,
shield max health maps to the selected shield generator, projectile damage follows selected
direct-hit `DamageInfo` channels, and the reviewed weapon fire-rate map currently demonstrates
personal weapon applicability. A consumer needs evidence to extend that map to other equipment.
`betterWhen` controls presentation. Each original cost and modifier contributes once.

Read all original `valueRanges` occurrences in order. The typed ranges use `kind`, two
signed decimal quality bounds and binary32 endpoint projections. Recover finite authored
Single endpoints before promoting them to binary64. For an integer endpoint, read its
exact original word in the Blueprint arena and convert it to binary64 only when the
conversion is exact. This preserves additive endpoints such as 16,777,217 when the typed
binary32 projection rounds them. Map recognized linear ranges to ordered linear segments.
A stepped consumer segment has explicit step shape. An unfamiliar source shape or an
incomplete enumeration of the modifier or its ranges yields an unavailable result.
A modifier that cannot be bound to an applicable scalar retains its unresolved state.
Use the segment or band parameters only after resolving the original modifier's operation.

For a modifier with segments, examine them in their provided order. Skip a segment with either
quality bound missing. Choose the first segment whose upper bound is at least q, or the final
entry if reached with readable bounds. At a shared endpoint the earlier segment wins. For a
step take the first available value, preferring start over end. For a linear segment both
endpoints are required. Compute `t = clamp((q - a) / (b - a), 0, 1)`, with t = 0 when
a equals b, then calculate `start + (end - start) * t`. A gap selects the next eligible segment
and clamps its interpolation. When there are no segments, apply the same linear rule to the
explicit band and require both bounds and both endpoints. A selected segment missing a required
value, an exhausted list, or an incomplete band produces `unsupportedRange`.

Group eligible modifiers by bound physical Property. Visit active costs in their original
depth-first order and modifiers in authored order. Use ordinary binary64 operations without
fused multiply-add or display rounding.

- For `MULTIPLIER` start at 1. For each contribution v add `(v - 1)` to the running
  factor and apply `base * factor` once. Two factors of 1.10 produce 1.20.
- For `ADDITIVE` round each v to the nearest integer with ties to even, then sum with exact
  integer arithmetic. Convert the final sum to binary64 only if exactly representable and
  add it to the base once. For example, two contributions of 0.5 sum to 0, two of 1.5
  sum to 4, and two of -1.5 sum to -4. Keep explicit zero values.
- Mixed kinds on the same Property and different Properties targeting the same scalar have
  explicit unsupported results. An unresolved branch, binding or unknown modifier keeps
  its affected target unavailable. An unaffected scalar keeps its original value. Reject
  nonfinite inputs and arithmetic and results outside the metric's domain.

For every adjusted result retain its actual source uses for the base input, eligible recipe
positions, original modifiers and ranges. Use the per-value provenance rules in
[ADR-0357](adr/0357-source-encryption-provenance-is-explicit-per-data-value.md). A caller's
quality and the contract constants are calculation parameters. A default quality of 500
still evaluates the modifier. Factory and crafted profiles can give different values at Q500.

### Ship weapon fire rate

On LIVE 5.0.205.33738 (change 13468618), `GPP_Weapon_FireRate` names RPM
as its display unit. Ship single, rapid and burst fire actions have a compatible
`fireRate` field. Unit agreement does not prove that the game applies a crafting
modifier to these actions. Among 1,721 creation Blueprints, 168 reference the
fire-rate property, all under `fpsgear`. Matching creation `entityClass` GUIDs
to physical weapon components under `scitem/ships` identified 128 Blueprints.
None references the property. One cooler Blueprint has an unreadable output
reference and no fire-rate reference. Leave the crafting mapping for ship
weapons unverified. Use each action's authored RPM for its own nominal DPS.
For an enclosing sequence, use the [step delays](#fire-sequences-in-formula-version-3).

## Weapon projection

`projections.weaponCombatBases.rows[]` has one row per top-level
`configurations.weaponActions.rows[].fireActions.value[]` slot. Join by `ownerRecordIndex`
and `componentOrdinal`, then original `modeIndex.value`. `actionSourceValueOrdinal`
and `actionSourceType` identify the readable original action node.
`ammunitionRecordIndex.value` identifies a proved physical selection. Read its body from
`definitions.ammoDefinitions.rows[].recordIndex.value`. The ammo selection and its reason
are in `projections.weaponProjectileAmmoSelections` joined by component and action ordinal.
A proved route admits its exact readable Ammo definition as a dependency when
the Catalog filter excludes it. An unreadable body keeps its attempted read
coverage. See the [ammunition selection contract](catalog-ammo-definitions.md#projectile-ammunition-selection).

Each row specifies `formulaVersion` and `units`. The model is a sourced tagged outcome.
`nominalBullet` covers direct single and rapid projectile actions with unambiguous selected
Bullet ammunition. The model's `values` retains fire rate in discharges per minute,
projectiles per discharge, and the launcher multiplier. `nominalFlightDistance` in metres
is original ammo `speed` in metres per second times `lifetime` in seconds. Inspect these
two original fields on the selected Ammo definition. This metric represents the nominal
constant-speed flight distance. Its calculation is independent of the damage payload and RPM.

With a readable explicit `DamageInfo` payload, `model.value.values.damage.value` contains sourced
per-channel `alpha` and `nominalDps`. The raw direct channel inputs are under
`projectileParams.value.kind.value.damage.value.value` on the linked Ammo definition, where
`kind.type` is `bullet` and the damage type is `info`. Apply quality to the mapped original
inputs first for the crafted calculation. Per channel, with direct-hit damage d, projectile
count n, launcher multiplier m and rate r in discharges per minute, use:

```text
alpha = (d * n) * m
nominalDps = (alpha * r) / 60
nominalFlightDistance = speed * lifetime
```

Each channel and m requires a finite nonnegative value. The projectile count is a positive
integer and RPM is positive. Speed and lifetime are finite and nonnegative. An RPM error
leaves supported alpha and distance available. Keep absent, null, unreadable, unsupported and
invalid states, and explicit zero, distinct. A complete total requires the declared channels
to be available. `DamageBase` and macro-backed `DamageParams` leave the direct channel
result unsupported. Ammo cost is a separate input from the owned launcher.
Nominal firing DPS excludes reload and transient timing such as spin-up, cooldown and charge.

The projection records Burst, Charge, Beam, Conditional and other unsupported actions and
unavailable action or ammo selection states. Join a readable Beam mode back to its authored
`kind.value.damagePerSecond`, `kind.value.fullDamageRange` and `kind.value.zeroDamageRange`. These fields remain
independently usable. Projectile `damageDropParams` likewise remains on the Ammo definition.
These authored values stay distinct from modeled nominal flight distance. A mode with
conditional ammunition or without a unique selection yields no assumed alpha or DPS.
Its result carries the source evidence for the diagnostic outcome. A present array retains
slots with unavailable actions. An unavailable whole action array has no addressable modes.

## Reduced catalog mode values

The reduced Basetool catalog keeps `formatVersion` 1 and Catalog `schemaVersion` 3.
Read `formulaVersion` on each projected row (2 for current action values).
Its `projections.weaponCombatBases.rows[]` includes the original
slots and projectable descendants. Join the owner and component to
`configurations.weaponActions.rows[]`. The zero-based `modeIndex.value` identifies the root
slot throughout its subtree. Match the decimal string in `actionSourceValueOrdinal.value`
to `actionNodes[].sourceValueOrdinal.value` within that component. A child can have
different ammunition from its parent. Read each occurrence's own `ammunitionRecordIndex`.
The SDK and full Catalog retain their top-level outcomes.

The extra fields under `model.value.values` depend on `model.value.type`. They are additive.
Older documents may have only the model tag. Read each cell's state and retain authored
zero and false values. Missing operands supply no numeric default.

- `burst` preserves `shotCount`, `cooldownTime` and `fireRateRpm`. When the projectile
  qualifies for the nominal model, the remaining fields use the same units and calculation
  as `nominalBullet`. Alpha covers one discharge and nominal DPS uses the authored rate
  without cooldown. A burst total and sustained cycle rate are outside formula version 1.
  Otherwise `projectileOutcome.type` identifies the reason, and `projectilesPerDischarge`
  and `launcherDamageMultiplier` retain the available inputs.
- `charge` preserves `chargeTime`, `cooldownTime`, `interpolateChargeBonus`,
  `fireOnlyOnFullCharge` and the authored `maxChargeModifier.value.damageMultiplier`.
  Follow `weaponAction.value` to the component's local action node. Match
  `actionSourceValueOrdinal.value` to its projected child under the same root mode when
  present. The child retains its own rate, multiplier and nominal values. The maximum
  modifier alone does not establish a charge curve, release time or sustained cycle.
- `conditional` preserves the ordered `conditionalWeaponActions.value[]` slots, including
  nulls. Each populated slot's `value` uses the child links above. The separate fallback uses
  `defaultWeaponAction` and `defaultActionSourceValueOrdinal`. Apply the same joins to nested
  conditions. A child without a projected model still points to its action node. Conditions
  are unevaluated, and alternatives must not be summed.
- For `beam`, read `kind.value.damagePerSecond` and `kind.value.damagePerSecondUnit`
  on the matched action node. A `channels` payload contains individual channel cells.
  A `parameters` payload retains `damageTotal`. Other payloads supply no typed amount.
  The same `kind.value` carries `fullDamageRange` and `zeroDamageRange` as independent
  sourced quantities. `fullDamageRangeUnit` and `zeroDamageRangeUnit` are both `metres`.
  Each cell keeps its source state and encryption indicator. A present zero is distinct
  from an absent field. An unreadable field fails the completeness check for the reduced
  dataset. Consumers can encounter earlier catalogs without these four properties.

## Fire sequences in formula version 3

For one selected `sequence` node, read `kind.value.mode.value` and walk
`kind.value.sequenceEntries.value[]` in order. Each populated slot's `value`
links to its own child via `weaponAction.value` and, in the reduced export,
`actionSourceValueOrdinal.value` under the same component and root mode.
Resolve one single or rapid projectile discharge per step. Use each child's
direct alpha per channel after applicable quality adjustments. Count repeated
occurrences even when their child is the same.

Report `sequenceNominalDps` in damage points per second as **estimated**.
Assume the steps take turns. Each repetition fires once and advances after
its own delay, including the last delay before a restart. Assume no extra
trigger, restart, spin, charge, reload, heat or resource wait. These timing
assumptions have no in-game confirmation. They apply equally to one step
and to several. The child's `fireRate` still determines its own `nominalDps`.
It neither caps nor replaces the sequence delay. A rate modifier alone
does not change that delay.

| Authored mode | Assumption for the nominal cycle |
| --- | --- |
| `Individually` | Supply every required trigger at the first possible instant. |
| `Automatically` | Let the sequence advance and restart it immediately when ready. |
| `Looping` | Hold the trigger through the wrap to the first step. |

Mode specifies the assumed input pattern. It adds no numeric factor.
Interpret `repetitions` as the total number of discharges at that step,
including the first. For each channel, start both sums at zero and use
binary64 arithmetic in entry order. Recover the binary32 delay before promotion.

```text
seconds_i = 60 / delay_i  for RPM
seconds_i = delay_i       for Seconds
damage += repetitions_i * alpha_i
time   += repetitions_i * seconds_i
sequenceNominalDps = damage / time
```

For example, one step with alpha 12, delay 750 RPM and fire rate 500 RPM
gives 150 estimated damage points per second for the sequence and 100
nominal damage points per second for the child. Two identical steps give
24 points over 0.16 seconds, still 150 per second. Count the sequence only
once when aggregating a loadout. Any total using this prediction remains estimated.

Require a known mode, a nonempty sequence, resolved steps, positive finite
delays in the listed units and positive integer counts. Each channel needs
finite nonnegative alpha at every step. Zero damage is valid. Return
`unavailable` for the affected result if an input is missing or invalid,
a child has unsupported firing semantics, or a calculation is nonfinite.
Keep the source reason. Never skip a step or substitute a child rate for
missing timing in an older export. The consumer computes this metric.
Existing per-action projections retain their own formula version and values.

On LIVE 5.0.205.33738 (change 13468618), the 153 top-level ship weapon sequences
under `entities/scitem/ships/weapons/` included 99 single-step and 54
multi-step sequences. All steps had one repetition. Nine rocket pod
sequences had a delay of zero seconds. Preserve those zeros and report
the cycle rate as unavailable. The observed fields establish neither
the cadence in play nor the behavior of counts greater than one.

## Ship scenario

Each equipment comparison has a factory and a crafted loadout. Use the resolved
`loadouts[].ports` tree and the authored port path for the factory loadout. Use the physical
attachment target at `sourceConstraints.attachedItem.targetRecordIndex.value` when available. Each occupied
physical port contributes independently, including identical items installed in two ports.
Specify one selected action per weapon placement and an explicit control group, either
`pilot` or an identified turret. Sum pilot attack values under simultaneous trigger and
continuous nominal fire. Sum each turret separately by its own identifier. Group assignments
are scenario inputs. Sum compatible modeled alpha and DPS per damage channel and as
complete totals when declared channel coverage permits it. Accumulate contributions in
the scenario placement order and sum each complete channel vector in channel-name order. Ship shield capacity is the sum
of `maxHealth` for installed shield generator placements. Treat each placement independently
and use its own qualities. Range is a per-mode metric. Separate factory and crafted
configurations can select different parts. Expose missing contributions as partial or
unavailable; a known subtotal can still be displayed with its state.

## Installed sums in version 2

Start from one resolved scenario and walk mounted occurrences in placement
order. Recompute the affected subtree after a swap. Do not retain a removed
part or add the ship's stored aggregate to its components. A repeated part
counts once at each occupied port. Empty ports contribute nothing. A missing
required contribution leaves a known subtotal `partial`. With no known
contribution return `unavailable` and a null value. A known zero counts.
Retain the source state and identity of each missing contribution. A missing
channel only invalidates that channel and dependent totals. Use the same
binary64 arithmetic, checks and channel order as version 1.

| Result | Rule and unit |
| --- | --- |
| Installed missile damage | Sum the direct damage vector of each mounted missile once per channel in damage points. Count each occupied rack position, never multiply by the rack capacity. No trigger, hit or detonation prediction. |
| Installed cargo | Sum the capacity in SCU of each mounted cargo grid with `miningOnly = false`. Exclude mining-only grids. An unknown restriction or capacity is a missing contribution. A module replacement removes all its old grids. |
| Damage per burst | Multiply each channel of the selected mode's one-discharge alpha by its positive integer `shotCount`. Return damage points per burst. An unavailable count or alpha leaves the product unavailable. The nominal DPS calculation stays independent of burst timing. |
| Installed power and cooling | Select one resource state per mounted component. Sum generation and draw separately by resource and exact unit kind, preserving power segments, standard, centi and micro units as separate totals. For conversions use each side once under its own resource and unit. Only sum rates explicitly present for that state. Storage capacity, pool counts and alternative states are outside these sums. Never subtract draw from generation. |

An unresolved unit or resource leaves the affected summary incomplete.
Keep the unresolved contribution outside the known unit buckets. Do not
guess a conversion or treat an unassigned unit as a new physical unit.

### Control group preset

An explicit user assignment wins. Otherwise classify each topmost slot
once, carry its group through the entire subtree and stop at the first
matching rule. A separate group uses the unique top-level port path.

1. A point-defence cannon (PDC) gets a separate group.
2. With `crewSize = 1`, assign the remaining slots to the pilot.
3. For a present `allowVehiclePilot`, assign true to the pilot and false
   to a separate group. A missing or null flag falls through.
4. A crewed `TurretBase` or a turret holding weapon mounts gets a separate group.
5. Assign all remaining slots to the pilot.

This preset is a scenario convention. Only the flag and other source operands
are observed. Even a present flag cannot establish actual firing authority.
See [pilot access and control groups](catalog-turret-health.md#pilot-access-and-control-groups).
A consumer claiming to predict seat behavior must label that inference estimated.

### Evidence and measurements

`evidenced` identifies an authored value or a calculation named strictly for
the operands it combines. `estimated` identifies a prediction of game behavior.
Keep this label independent of completeness and input provenance.

| Version | Evidenced results and limits |
| --- | --- |
| 1 and 2 | Stored rates, damage, beam ranges and shield values. Quality interpolation, multiplier and additive application report the specified recipe arithmetic. The contract does not certify an observed crafting outcome. |
| 1 and 2 | Direct alpha, nominal continuous DPS, nominal constant-speed flight distance, per-group sums and installed maximum shield health. Each result describes the stated arithmetic under the selected scenario. |
| 2 | Installed missile damage, cargo, separate generated and drawn resource totals and one burst's damage. No sustained fire, actual delivery, usable hold or resource balance is inferred. |

An estimate must include its assumption, units and formula version.
Keep observations in `measuredCases` in the fixture for that formula version.
Leave it empty until a measurement is available. Each entry must carry a unique `id`, a `build`
object with `branch`, `version`, `changeNumber` and `buildId`, the
`formulaVersion`, `metric`, `unit`, `assumption`, the resolved `loadout`
(port paths, physical part identities, modes, qualities and states), test
`conditions`, `predicted` value, repeated `observed` numeric samples and
`tolerance` with absolute and relative bounds. Record the measurement method
and retain failures. Keep measurements separate from synthetic vectors.

## Fixtures and importer changes

[Version 3 vectors](examples/catalog-combat-quality-v3.json) inherit version 2.
Each step supplies one channel's resolved alpha, the child rate in RPM for
comparison, and the original timing inputs. The examples include mixed
units, repeated steps, unequal rates and unavailable results.

[Version 2 vectors](examples/catalog-combat-quality-v2.json) inherit the entire
version 1 file via `inherits`. The reference test replays those cases unchanged.
The additional normalized inputs cover a cargo module replacement, a mining grid,
missing contributions, repeated missiles, one burst, separated flow buckets
and every control rule including an explicit override.

[Catalog combat quality v1 fixtures](examples/catalog-combat-quality-v1.json) have independent
`fixtureVersion`, `formulaVersion` and `catalogSchemaVersion`. Each case carries Build identity
(`branch`, `version`, `changeNumber`, `buildId`), synthetic part and Blueprint GUIDs, tier
and slot positions, qualities and expected factory/crafted values. The fixtures use
normalized input objects after the Catalog joins. A crafted placement's explicit `qualities`
array replaces that part's fixture-level array. Comparisons require equal statuses and exact
integers. Numeric comparisons use the fixture's absolute or relative tolerance, whichever
limit is larger. The P4KX reference parity test reads the published fixture unchanged.

For a v2 importer, replace nested Blueprint recipe data with the physical
`definitions.blueprints` and `configurations.blueprintTiers` joins. Read costs and modifiers
from the tier and source arena. Derive saved quality keys from original positions.
The new weapon factory projection is an additional v3 dataset. Join its physical owner and
mode to the typed action and ammo rows for authored inputs and definitive source uses.
v3 uses per-value encryption and completeness markers so each result can be filtered
independently. See the [v3 catalog layout](catalog.md), [Blueprint contract](catalog-blueprints.md)
and [formula and projection ADR](adr/0388-versioned-crafting-quality-and-weapon-base-values.md).
