# Scoped mission-location values

Catalog schema 3 exposes the authored `MissionPropertyValue_ScopedLocation` filters.
The game chooses the actual location. Derived contract texts use the `[LOCATION]` placeholder.

**Generator overrides.** Follow `projections.contracts.rows[].propertySetGuids` in order to
[`missionPropertySets`](mission-property-sets.md). A scoped `properties[].value` has
`type` equal to `scopedLocation`. The filter keys and reference shapes below describe this
tagged Generator value.

**Templates, broker entries and objectives.** Read the original `contractProperties` on a
template or `properties` on a broker entry or objective in the
[physical mission source](catalog.md#reading-a-mission-source). Join the matching
`configurations.contractTemplates.rows` or `configurations.missionBrokerEntries.rows`
by physical input and Record index. For a scoped property, match its `properties[].value`
reference to `valueMeanings[].source` within that owner. Check `status`. Each
`scopedFilters[]` entry links a concrete filter occurrence to its interpreted `kind`.
Follow `source` into the definition's `source.values` for the payload. Inspect the original
declarations and cell states to distinguish an absent field, a null pointer and an unreadable
value. A diagnostic export can preserve the original filter when interpretation fails.
See [objectives and properties](catalog.md#objectives-and-properties) for the declaration links.

## Compact lookup

`with_contract_summaries` keeps each linked Generator array once in `location_sets`.
Resolve a row's `property_set_guids` with `location_set(guid)`. Each set retains its
layer, slot order, null entries, variable names, tokens and value types. A scoped slot
includes all filters and cross-variable references below. String-hash slots retain
their ordered `string_options` with nullable entries and dependencies. Use
`value_type` to distinguish other slot kinds from missing options. Other payloads remain
available through the detailed query. The separate `location_queries` collection
covers the older Location and Locations types. Check `location_prerequisites` as well.

**Follow an authored reference.** Each compact set keeps `recordGuid` and
`sourceLocation`, the logical owner and original array path. For a resolved
`PropertyReference`, call `set.referenced_slot(row, reference)` on the row's
linked sets from the same snapshot. It checks the physical target Record index
against the selected row, the Record GUID, the exact array path and slot, and the
declared variable. The returned slot can have an empty or repeated name.
A missing match leaves the reference unresolved in this projection.

Identical physical aliases can share a [canonical set](mission-property-sets.md).
The set alone therefore cannot identify a unique physical owner. Conflicting
aliases follow the catalog's quarantine rules.

**Look up a name across layers.**

For one named variable, `location_override(row, name)` searches the sub-contract,
parent and handler in that order. A unique declaration exposes the original slot
and type, even when a nearer layer changes a location to another type. Multiple
declarations in the nearest matching array return all matching slot indices.
A missing linked set stops lookup with its GUID. Empty names never match.

`NotDeclared` means the Generator supplies no named override. Use the row's
`template_guid` to inspect template defaults separately. An unresolved reference,
ambiguous variable or absent template leaves the target open. A matched filter
describes a possible location. The server chooses the actual assignment.

The source is configuration owned by the original Record. Scope/location vocabulary definitions
are separate datasets; preserving a link does not imply that the linked kind was selected or
that a location is currently available.

## Filter families

The Generator value always has all six keys. A missing or null source StrongPointer produces
null. A present filter preserves its concrete variant and payload. An unknown variant fails
the required interpretation. Template and broker `scopedFilters` list only concrete structs,
so join each reference to its original field instead of indexing that list by filter family.

| Catalog key | Source concrete type after LocationCondition_ | Catalog type tag | Payload |
| --- | --- | --- | --- |
| factionFilter | RequiredFactionHostility | requiredFactionHostility | hostility |
| factionFilter | ExcludedFactionHostility | excludedFactionHostility | hostility |
| locationClassFilter | RequiredLocationClass | requiredLocationClass | locationClass |
| locationClassFilter | ExcludedLocationClass | excludedLocationClass | locationClass |
| locationClassFilter | RequiredLocationClasses | requiredLocationClasses | locationClasses |
| locationClassFilter | ExcludedLocationClasses | excludedLocationClasses | locationClasses |
| locationSizeFilter | RequiredLocationSize | requiredLocationSize | locationSize |
| locationSizeFilter | ExcludedLocationSize | excludedLocationSize | locationSize |
| locationSizeFilter | RequiredLocationSizes | requiredLocationSizes | locationSizes |
| locationSizeFilter | ExcludedLocationSizes | excludedLocationSizes | locationSizes |
| locationFunctionFilter | RequiredLocationFunction | requiredLocationFunction | locationFunction |
| locationFunctionFilter | ExcludedLocationFunction | excludedLocationFunction | locationFunction |
| locationFunctionFilter | RequiredLocationFunctions | requiredLocationFunctions | locationFunctions |
| locationFunctionFilter | ExcludedLocationFunctions | excludedLocationFunctions | locationFunctions |
| otherLocationFilter | NotLocation | notLocation | location |
| otherLocationFilter | SameLocation | sameLocation | location |
| otherLocationFilter | NotLocations | notLocations | locations |
| relativeLocationFilter | SameScope | sameScope | scope, location |
| relativeLocationFilter | DifferentScope | differentScope | scope, location |

`hostility` and `scope` retain the raw ReactionType and ContractScope option names. A stored name
not known to the exporter is retained. A value whose enum bytes cannot be read is a source error,
not a null or a guessed known option. Required/excluded and same/different remain distinct tags.

Plural payloads preserve source order, repeated targets and null elements. An empty array is [];
an absent array is null. No sorting, deduplication or inferred inheritance is applied.

## Definition References

Each `locationClass`, `locationSize` and `locationFunction` target is null or an object:

| Field | Meaning |
| --- | --- |
| guid | The declared target Record GUID, including a dangling GUID |
| targetRecordIndex | Actual target position in this Build; null for a dangling or unknown target |
| recordPath | The known source Record path without .xml; null for a missing Record |
| targetType | The known source target struct name; null for a missing Record |
| status | `present` for an identified target, `dangling` for a missing target or `unexpectedTargetType` for a target outside the declared type |

The plural fields contain the same objects. `present` is source availability, not a guarantee that
another catalog kind includes the target. Unsupported/malformed source values remain explicit
Record failures.

## Weak property links

The `location` and `locations` payloads retain weak-pointer identities instead of exporting only
a resolved variable name:

| Field | Meaning |
| --- | --- |
| recordGuid | The target Record GUID when available |
| targetRecordIndex | Actual target position in this Build, including an outside-owner target; null when unknown |
| recordPath | The target Record path when available |
| targetType | The source target struct name when available |
| location | The canonical position inside the target Record when available |
| variable | The original owner's linked missionVariableName; empty source strings stay empty |
| status | The resolution result listed below |
| sourcePointer | An unresolved source pointer's structIndex and instanceIndex, or null |
| sourceError | An available source read error, or null |

Resolution compares the actual physical owner and target Record indices before following the canonical location.
A GUID or path alias cannot authorize crossing to another physical owner. `targetRecordIndex` is
Build-local provenance, not a stable game identifier or replacement domain key.
An external Record is never searched, and its location is never interpreted against a different
Record with a similarly named property.

- `resolved`: a supported MissionProperty inside the original owner supplied its variable.
- `missingTarget`: the target cannot be located, including an invalid stored instance pointer.
- `outsideOwner`: the target is outside the owning Record; available source identity or raw
  coordinates remain intact.
- `unsupportedTargetType`: the local linked instance has an unsupported source struct; its
  identity is retained without guessing a mission variable.
- `unreadableTarget`: the target variable exists but cannot be read as a string; sourceError
  distinguishes that failure from missing or null data.

A null weak pointer stays null. No replacement GUID, synthetic variable or effective runtime
location is invented for unresolved targets.

## Verification and compatibility

The synthetic Archive tests cover all 19 concrete variants, the six independently nullable
families, declared schema alternatives, raw future enum names, singular/plural links, empty and
ordered/repeated/null list members, dangling definition GUIDs, owner-scoped weak links and
unreadable source payloads. Template, broker and objective tests follow physical source
references and check the interpreted filters. Generator tests assert actual filter values at
handler, contract and sub-contract levels, the canonical joins and bounded fanout.

`cargo test -p p4kx-export --test it --locked scoped_location` runs these cases. They compare
the emitted JSON and runtime-generated catalog schema, rather than merely proving that generic
DataForge traversal succeeds.

This tagged property branch is a schema version 3 change. Version 2's released closed PropertyValue
union cannot represent it; consumers must explicitly support version 3. The version/health
contract is recorded separately from this source mapping. Build-specific PTU verification uses
the installed Archive privately; source identities, payloads and exact game values are not test
fixtures or public verification attachments.
