# Authored starmap definitions

The catalog retains each physical `StarMapObjectType`, `StarMapPreset` and
`StarMapAmenityTypeEntry` and `Marker_Configuration` in `definitions.starmapTypes`,
`definitions.starmapPresets`, `definitions.starmapAmenities` and
`definitions.arMarkerConfigurations`, respectively. Selection uses the exact Record type at any
path and the ordinary filter. Rows are ordered by GUID and physical Record index. Table
availability follows the original declaration, independently of the filtered row count.

| Definition | Authored content |
| --- | --- |
| `StarMapObjectType` | String name, Locale classification, `WorldDisplayObjectFacingMode` option, display size and rotation settings, selectable and other routing/display flags, marker and sub-nav-point References, owned geometry and material paths. |
| `StarMapPreset` | One type Reference, owned visibility, display, location and radar classes, and the separately stateful `quantumTravelData` StrongPointer. |
| `StarMapAmenityTypeEntry` | String name and icon path, short Locale display name, and one `LocationEntityDeclaration` Reference. |
| `Marker_Configuration` | Original AR marker configuration with sourced `allowScreenSpaceGrouping` and the remaining authored declarations. |

`allowScreenSpaceGrouping` preserves an explicit `false` separately from an
undeclared field. It records the permission to group markers in screen space.
The game's current groups and distance checks are runtime behavior.

A preset's `visibilitySettings` retains `hideInStarmap`, `hideInWorld`,
`hideWhenInAdoptionRadius`, `blockTravel` and `onlyShowWhenParentSelected`. The type's own
`validQuantumTravelDestination`, `spawnNavPoints` and `showInMapSelectList` are independent
Bool facts. Consumers can interpret them together with an object's authored settings.

`displaySettings` carries the original localized description, `NavPointIconEnum` label,
Double `size`, Single `minimumDisplaySize`, holo-material flag, geometry, material, shape and
medical image paths, and the original asset-manager preview paths. `locationParams` retains
`setEntityLocationOnEnter`, `exposeForPlayerCreatedMissions` and `excludeFromLevelLoad`.
`quantumTravelData` distinguishes the original obstruction, arrival and adoption radii,
the arrival-point detection offset and the sub-point radius multiplier. Their IEEE bits and
original widths are retained. Values keep the source's scale and units.

`radarSettings` preserves `isScannable` and the separate `radarProperties` pointer. The
original `SSCRadarContactProperites` body carries a `RadarContactTypeEntry` Reference.
Its base signature, cross-section, emission modifier, death and scan-bounds pointers keep
their own source states and original owned bodies. `roomParams` is an inline class with
`ignoreInteriorVsExteriorCheck`. Additional authored members retain original declarations,
references, order and values in their owner-local source arenas.

Reference payloads retain the original target identity and availability. The export health
section records whether the selected catalog includes a resolved target. Each original
field and retained owned occurrence carries its own source marker. Descriptions reference
`texts.gameTexts` and carry `x-gameText`. Short type classification and amenity labels
reference `texts.publicNames`.

A preset is a reusable authored configuration. The export preserves links as stored.
Placement, travel policy and release status are separate concepts.


## Starmap objects

`definitions.starmapObjects` contains selected physical `StarMapObject` Records with the
canonical Record header. The original `type`, `parent`, `jurisdiction` and
`locationHierarchyTag` are References to `StarMapObjectType`, `StarMapObject`,
`Jurisdiction` and `Tag`, respectively. `affiliation` declares `Faction_LEGACY` and retains
that original Record identity. `amenities` is the ordered Reference array to
`StarMapAmenityTypeEntry`. Repeated and dangling slots retain their original positions.

Object flags retain the same five visibility fields as a preset and the original
`isScannable`, `skipCollisionCheckIfInArrivalRadius`, `overrideRotationSpeed`,
`showOrbitLine` and `noAutoBodyRecovery`. `overrideSpawnNavPoints`,
`overrideShowInAllZones`, `overrideShowInRouteOnly` and `overridePermanent` are
`StarmapBoolOverride` option labels. `respawnLocationType` retains the
`ERespawnLocationType` label, and the rotation speed value is an independent Single.

The object carries the same original display fields as a preset and adds
`locationImagePath`. `name`, `description` and `callout1` through `callout3` use the
protected game-text domain. The object stores `locationParams`, `quantumTravelData` and
`radarProperties` as StrongPointers. `asteroidRings` retains ordered `StarMapAsteroidRing`
classes with the original Single scales and depth and Double inner and outer radii. The
audio play and stop trigger classes retain their original `GlobalResourceAudio` bodies.

`placements.starmapPlacements` joins these definitions by `objectGuid.value` and
`objectRecordIndex.value`. The existing traversal supplies its world position and hierarchy
values separately. Each selected placement cell carries the original root directory and
XML route. Position also uses the local position and the position and rotation of each
ancestor. Entity name uses the leaf attribute, and the nearest parent GUID uses the
original ancestor selector. The markers include encryption of the containing Archive
Entries. A missing encryption declaration can leave the marker unknown even with a
complete contributor set. When two positions establish ambiguity, the absent placement
cells cite their actual comparison inputs. An absence without a selected placement or
an established source survey has incomplete origin and unknown encryption.

### Quantum travel radius units

For route estimates, treat `obstructionRadius`, `arrivalRadius` and
`adoptionRadius` as **metres**. Compare them directly with distances between
`placements.starmapPlacements` positions in the same system. This is a
consumer convention. The DataForge declarations give no explicit length unit
for any of the three radii.

On LIVE build 13468618, 1,642 of 2,134 `StarMapObject` Records have a
`StarMapQuantumTravelDataParams` body. All three radii are `Single` fields.
Check the fields with `p4kx dcb fields Data.p4k StarMapObject --path 'quantumTravelData*'`.
The [reduced export](../crates/p4kx-export/src/reduced_basetool/starmap_objects.rs)
keeps the original scale.

Two comparisons with the system-frame positions support the metre convention.
Join objects to placements by GUID and physical Record index within the same
Build and compute the straight-line distance between their positions.

- Lorville lies about 1,001 km from Hurston's centre. Interpreted in metres,
  Hurston's obstruction and arrival radii are about 1,009 km and 1,050 km,
  respectively. Both lie just beyond the surface location.
- For each of Stanton's four planets, the adoption radius in metres is about
  1.10 times the distance from the planet's centre to its farthest placed moon.
  This ratio describes the observed scale. It does not define a travel rule.

In the reduced Basetool catalog, read each radius under
`definitions.starmapObjects.rows[].quantumTravelData.value`. Use the radius
cell's `value.finite` only when the travel data and the radius are present and
the number is finite. Preserve an explicit zero and leave a missing or
non-finite radius unknown.

## Player storage at starmap locations

The DataForge Records of type `LandingZoneInventory` identify locations with a declared
player inventory. Use the [location inventory SDK query](catalog-location-inventories.md)
to read registrations and follow explicit redirects. To inspect the type in the CLI,
run `p4kx dcb fields Data.p4k LandingZoneInventory`.
Each `locations` slot links to a `StarMapObject` and carries `visibleToPlayer`, `lawful`
and `impoundLocation`. The starmap object's `hideInStarmap` controls map visibility
independently. Compare original location GUIDs when joining the two sources.

LIVE 13220821 and PTU 13329268 and 13340069 each have 782 slots for 776 distinct location GUIDs.
The Pyro Record contains eight explicit `locationRedirects`. Follow each slot's
`location` to `inventoryLocation` to identify the destination inventory. Six connect
Lazarus complexes to their corresponding transport hubs. Two connect Contested Zone
reward rooms to their stations.

QV Logistics has 306 distinct registered locations including `Nyx_Kaboos`. A player
confirmed depositing items at one QV Logistics station and withdrawing them at a second
station on the same account. Consumers can represent these access points with one shared
player inventory. This evidence comes from gameplay. The eight authored redirects cover
other locations. QV Extraction has 50 distinct location GUIDs and requires its own access
evidence. A shared display name or missing position leaves the inventory relationship open.

An inventory declaration establishes which location is registered. To establish freight
elevator access, track evidence of depositing and withdrawing at the location. A shop
terminal, a map amenity or a successful inventory lookup alone leaves those operations
unverified.

## Original source verification

The ignored `original_starmap_types_presets_and_amenities_match_the_catalog` test
compares the four SDK definition families with the original DataForge Records and
declarations. It queries each family with `MarkersOnly` under the same Build
and Archive watch. It checks declaration availability, physical membership,
selected authored values and the original amenity reference order. For a Build
with preset Records, it also requires a comparison of at least one original
owned preset setting.

Set `P4KX_DATA_P4K` and `P4KX_NEW_SDK_BUILD` to the installed Archive path and
expected change number. The test emits aggregate counts for each family.

| Installed Build | Objects | Types | Presets | Amenities | Checked preset settings |
| --- | ---: | ---: | --- | ---: | ---: |
| LIVE 13220821 | 2,094 | 21 | Absent | 25 | 0 |
| PTU 13320575 | 2,094 | 22 | 3 | 31 | 30 |

The Windows AMD64 debug verifier took 8.039 s on LIVE and 8.167 s on PTU.
Its private commit peaks were 1,091,932,160 B and 1,115,430,912 B. Its
working-set peaks were 1,022,451,712 B and 1,032,384,512 B. The executable
SHA-256 was `461ed4a9ca3320574ed2a7b8b47242e850bb9bdcd086cf15f5341315a0fdb3ca`.
The private receipt SHA-256 values were
`2e07320babf338c80e94677595eb261e70b8c2a56b0f92dbf4d5af252c21c8c8` and
`caf87791e0e68dd6fcc337111601cbafcd47372cb5ed265b0699258ae4c7de32`.
