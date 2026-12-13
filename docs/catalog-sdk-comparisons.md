# Checking selective SDK results against a complete Catalog

Use the same installed Archive, Build and complete Normal Full export for
each comparison. Keep the producer revision, executable identity, measurement
directory and frame hash together. Record the SDK verifier revision separately.
An installed comparison proves only the selected Build and the rows it checks.

## Check what a narrow query reads

Run `cargo test -p p4kx-export --lib exact_library_query_skips_other_inputs_and_catalog_output`
without a game installation. The [scope test](../crates/p4kx-export/src/sdk_scope.rs)
traces Entry reads, producer stages and the Catalog JSON writer on the calling thread.
Selecting one particle library by Entry index reads only that payload. A diagnostic
Catalog export of the same fixture also reads the sibling library, reports a failed
checksum for a flare library and invokes the JSON writer. This test covers the synchronous
library query. Measure other routes separately.

## Comparison and process peaks

Run the ignored cases in the `p4kx-export` target `real_archive`. Resolve each
name below to its full module path with `-- --ignored --list`, then run one
case per process with `-- --ignored --exact <path> --nocapture`. Supply the
usual Archive key input, `P4KX_DATA_P4K` and the expected change number in
`P4KX_NEW_SDK_BUILD`. For comparisons set `P4KX_CATALOG_MEASUREMENT_DIR` and
the producer revision variable listed below. Use the revision embedded in
the producer measurement, which can be a CI merge.

| Scope | Installed comparison | Producer revision variable | Separate SDK process |
| --- | --- | --- | --- |
| Ships | `installed_ships_match_complete_catalog` | `P4KX_SHIP_FLEET_PRODUCER_REVISION` | `installed_ships_cold_all` |
| Selected contracts | `installed_selected_contract_matches_complete_catalog` | `P4KX_CONTRACT_PROJECTION_CATALOG_PRODUCER_REVISION` | `installed_selected_contract_cold_query` |
| Item definitions | `installed_item_definitions_match_complete_catalog` | `P4KX_ITEM_DEFINITION_CATALOG_PRODUCER_REVISION` | `installed_item_definition_cold_query` |
| Durability | `installed_durability_matches_complete_catalog` | `P4KX_ITEM_CONDITION_CATALOG_PRODUCER_REVISION` | `installed_item_condition_cold_query` |
| Quantum drives | `installed_quantum_drives_match_complete_catalog` | `P4KX_QUANTUM_DRIVE_CATALOG_PRODUCER_REVISION` | `installed_quantum_drives_cold_query` |
| Shield generators | `installed_shield_generators_match_complete_catalog` | `P4KX_SHIELD_GENERATOR_CATALOG_PRODUCER_REVISION` | `installed_shield_generators_cold_query` |
| Crafting hosts | `installed_crafter_fleet_matches_retained_complete_catalog` | `P4KX_CRAFTER_CATALOG_PRODUCER_REVISION` | `installed_crafter_fleet_cold_query` |
| Loot containers | `installed_all_loot_containers_match_retained_complete_catalog` | `P4KX_LOOT_CONTAINER_CATALOG_PRODUCER_REVISION` | `installed_all_loot_containers_cold_query` |
| Game texts and public names | `installed_sdk_texts_match_the_complete_catalog` | `P4KX_TEXT_CATALOG_PRODUCER_REVISION` | Measure the owning queries separately. |
| Locations and grids | `installed_all_location_placements_match_complete_catalog` | `P4KX_PLACEMENT_CATALOG_PRODUCER_REVISION` | `installed_all_location_placements_cold_query` |
| Starmap objects | `installed_all_starmap_placements_match_complete_catalog` | `P4KX_PLACEMENT_CATALOG_PRODUCER_REVISION` | `installed_all_starmap_placements_cold_query` |
| AR marker configurations | `installed_ar_marker_configurations_match_complete_catalog` | `P4KX_WORLD_DEFINITION_CATALOG_PRODUCER_REVISION` | Measure the SDK query below in a fresh process. |
| Resource topology | `installed_all_topology_placements_match_complete_catalog` | `P4KX_PLACEMENT_CATALOG_PRODUCER_REVISION` | `installed_all_topology_placements_cold_query` |
| Facilities | `installed_facilities_match_retained_complete_catalog` | `P4KX_FACILITY_CATALOG_PRODUCER_REVISION` | `installed_facility_marker_cold_query` |
| Loadout assortments | `installed_loadout_assortments_match_one_complete_catalog` | `P4KX_LOADOUT_ASSORTMENT_CATALOG_PRODUCER_REVISION` | `installed_loadout_assortment_marker_cold_query` |
| Paints | `installed_paint_visitor_matches_complete_catalog` | `P4KX_PAINT_VISITOR_CATALOG_PRODUCER_REVISION` | `installed_paint_marker_cold_query` |
| Shops and inventories | `installed_all_shops_match_retained_complete_catalog` | `P4KX_SHOP_CATALOG_PRODUCER_REVISION` | `installed_shop_marker_cold_query` for `/shops` and `/definitions/shopInventories` |
| XML definitions | `installed_archive_xml_definitions_match_one_complete_catalog` | `P4KX_XML_DEFINITION_CATALOG_PRODUCER_REVISION` | `installed_xml_marker_cold_query` for `/definitions/particleLibraries` and `/definitions/subsumptionEvents` |
| Cargo globals | `installed_cargo_sdk_matches_the_same_complete_catalog` | `P4KX_CARGO_CATALOG_PRODUCER_REVISION` | `installed_cargo_global_cold_query` |
| Resource supply | `installed_resource_supply_sdk_matches_one_complete_catalog` | `P4KX_RESOURCE_SUPPLY_PRODUCER_REVISION` | `installed_resource_supply_cold_query` |

For AR markers, measure a fresh process that opens a query session on the same
Archive with `CatalogLanguageSelection::Selected(&[])` and calls
`with_starmap_definitions` with `StarmapDefinitionFamily::ArMarkerConfigurations`
and `CatalogRecordSelection::All`. Record its availability, row count and peak
memory. The Full comparison checks the ordered rows and markers under
`/definitions/arMarkerConfigurations`. The independent
`installed_ar_marker_configurations_match_original_records` check also reads
original DataForge records. Report its peak separately from the SDK query.

For crafting hosts, both processes normally require mounted stations and at least
one verified route. If the same Build explicitly declares an available, empty
`/projections/crafterHosts` table in Normal Full, set
`P4KX_CRAFTER_EXPECT_EMPTY_HOSTS=1` in **both** processes. Leave it unset for
a populated fleet. Any other value fails. Both cases require station definitions
and a complete traversal of the admitted Ship Loadouts, including their nested
ports and the exact list of owners with reported issues.

The empty case rejects any mounted station. It queries the lowest Ship Record
index without reported Loadout issues and requires a present host, complete
coverage and zero groups. Retain matching `Crafter SDK unmountedShipRecord=`
lines for that case. In both cases compare the fleet counts and the entire
`Crafter SDK stations=` line, including `markerSha256`, between processes.
The comparison checks the ordered station and host tables against Normal Full.
A missing or unavailable table cannot establish an empty result.

For `/configurations/facilities`, `/definitions/loadoutAssortments` and `/paints`,
keep the `recordMarkerExpected=` JSON value from the matching comparison. Set
`P4KX_RECORD_COLD_DATASET` to the exact path and `P4KX_RECORD_MARKER_EXPECTED`
to the complete value. In a fresh process require success and a matching
`recordMarkerVerified=` result, including the ordered digest.

For Shops and XML definitions, retain both `entryMarkerExpected=` lines from each
successful comparison. Run the corresponding cold query once per path in a fresh
process. Set `P4KX_ENTRY_COLD_DATASET` to the exact path and
`P4KX_ENTRY_MARKER_EXPECTED` to its complete JSON value. Require a successful exit
and matching `entryMarkerVerified=` output. The comparison binds the Build,
availability, Entry counts and ordered marker rows. Keep physical Entry indices.
An absent XML dataset can have zero rows. Retain the
[XML lookup evidence](#xml-lookup-evidence) with the comparison.

For cargo globals and resource supply, keep each `supplyMarkerExpected=` line
from a successful comparison. Run one fresh process per dataset. Give
`P4KX_SUPPLY_MARKER_EXPECTED` the entire JSON value after the first `=` and
`P4KX_SUPPLY_COLD_DATASET` its exact `dataset` path, including `/configurations/`.
Cargo covers `cargoLoadingGlobals` and `shopCommodityGlobals`. Supply covers
`fuelTanks`, `fuelIntakes`, `resourceContainers`, `resourceComponents` and
`resourceConnections`. Require a successful exit and a matching
`supplyMarkerVerified=` value. It binds the Build, table, availability, counts
and ordered marker rows, including physical identities and encryption states.

For the unfiltered contract comparison, retain all three
`contractProjectionMarkerExpected=` lines from
`installed_contract_projections_match_one_complete_catalog`. Each identifies the
owner dataset and records the ordered row count and SHA-256 digest for each of
the four pools that owner contributes to. The Generator route also covers
contracts and paired mission titles. Keep separate contributions even when
two owners reference the same pool.

Run `installed_mission_context_routes_match_one_complete_catalog` on the same Build.
For each `missionContextRouteMarkerExpected=` line, pass the complete JSON to
`P4KX_MISSION_CONTEXT_ROUTE_MARKER_EXPECTED` and its `scope.dataset` to
`P4KX_MISSION_CONTEXT_ROUTE_COLD_DATASET`. Run
`installed_mission_context_route_marker_cold_query` in a fresh process.
Require success and the matching `missionContextRouteMarkerVerified=` result.
For each of the three contract owners, match its entire `contractMarkers` map
against the independent contract comparison by dataset, including empty pools.

For each selected contract comparison, set `P4KX_CONTRACT_PROJECTION_SELECTION` to a
nonempty selection from the same Build. Exercise all three forms.

| Selector | Expected result |
| --- | --- |
| `record/<index>` | The ordered rows for one physical Generator record index |
| `key/<parent-guid>` | The logical parent contract |
| `key/<parent-guid>/<child-guid>` | The logical sub-contract |

Repeat the same selector in the fresh process. Match the row count and
`contractSelectionSha256`. The comparison binds the selected rows and titles
to the complete projection and checks the referenced pools and text. The
fresh process reads only the selection. Measure its peak separately.

For the isolated durability process set `P4KX_ITEM_CONDITION_SDK_COLD_DATASET`
to `/configurations/durability`. The quantum drive and shield generator tests
each select their own table. For each of the three tables, match the
`componentMarkerSha256` value, availability and row count between the successful
comparison and the fresh process. The digest covers each physical owner index,
component ordinal and marker row in order. Record peak memory separately for
each fresh process. Keep the broader item condition and ship system checks.

Copy the entire value after the first `=` on the indicated output line.
Keep punctuation, order and case intact. Set the variable for the fresh
process that reads the same Archive.

| Comparison output | Cold process variable |
| --- | --- |
| `shipFleetMarkerExpected` | `P4KX_SHIP_FLEET_EXPECTED` |
| `locationAllExpected` | `P4KX_LOCATION_ALL_EXPECTED` |
| `starmapAllExpected` | `P4KX_STARMAP_ALL_EXPECTED` |
| `topologyAllExpected` | `P4KX_TOPOLOGY_ALL_EXPECTED` |

For Items, hosts and Loot containers compare the printed ordered marker digest across the
two processes. Keep the independent single-owner and occurrence checks.
The [Loot document checks](catalog-sdk.md#loot-container-document-source-scope) use
two physical Entry indices from their own comparison.

Compare the SDK values, source states, ordered identities and immediate
markers with the marker projection of the Full rows. Check the original
Full reference closure in the matching replay. The text comparison combines
the owners' public names and protected texts across languages. An owner
slice can omit keys that remain present elsewhere in the complete tables.

Use fresh processes for SDK peaks. Include opening, parsing and all workers.
Record elapsed time, peak private bytes, peak working set, available RAM,
scratch bytes and the exact selection. Apply the 2,000,000,000-byte SDK
limit to the standalone reads. Report verifier and producer costs separately.
A passing synthetic fixture, a matching row count or a successful comparison
alone cannot establish the installed memory result.

## One physical Loot container and one Shop inventory path

The complete Loot and Shop comparisons above also select a physical example.
Keep the comparison output private. After exactly one successful test, pass the
entire JSON value following each named output to its own fresh SDK process.
Use the same Archive, Build and verifier. Measure each process separately.

| Comparison output | Cold process variable | Installed test |
| --- | --- | --- |
| `lootContainerExpected` | `P4KX_LOOT_CONTAINER_EXPECTED` | `installed_loot_container_cold_exact` |
| `shopPathExpected` | `P4KX_SHOP_PATH_EXPECTED` | `installed_shop_inventory_path_cold_query` |

The Loot comparison searches for a unique admitted parent. A duplicate GUID
outside that scope does not disqualify it. If no suitable row exists,
`lootContainerNotSelected` leaves the exact lookup open while retaining the
table result. For a selected row, the comparison checks the marker projection
against the complete list and excludes an absent key. The cold process repeats
the four physical occurrence indices. The synthetic fixture checks their
independent expected positions. The Shop comparison checks the ordered
physical members of one path under a case and separator alias, replays one
Entry and excludes a missing path. Both cold reads check the Build and marker
digest. A missing positive example leaves its proof open.

## Items with default mounts

The [installed Item test](../crates/p4kx-export/tests/real_archive/canonical_item_visit.rs)
at SDK revision `d7296d332` read every Item with `visit_items_with_default_mounts`,
`All` and an empty language selection. It compared each physical identity and complete
ordered marker row against the same Build's capture from the `48d26ceaf` producer
(merge `4784012e0`). Both runs covered every admitted fleet owner and reported complete
dependencies. No Item headers, bodies or fields were missing from the survey. The
comparison included `defaultMountEditability`. The returned source inventory was empty.

| Windows AMD64 comparison | LIVE 13220821 | PTU 13350365 |
| --- | ---: | ---: |
| Item rows | 23,685 | 24,512 |
| Fleet owners observed | 1,033 | 1,043 |
| Elapsed including comparison | 93.199 s | 122.639 s |
| Worker peak private bytes | 1,091,395,584 | 1,115,578,368 |
| Console host peak private bytes | 1,495,040 | 1,474,560 |
| Sum of private peaks | 1,092,890,624 | 1,117,052,928 |
| Sum of working set peaks | 1,045,852,160 | 1,039,876,096 |
| Minimum available RAM in bytes | 57,859,522,560 | 56,058,429,440 |
| Sampled scratch peak in bytes | 0 | 0 |

Summing process peaks gives a conservative bound even when they occur at different
times. The higher private bound leaves about 14.96 GiB of a nominal 16 GiB for other
uses. The timings include parsing, reading the captured rows and comparing them.
An earlier PTU attempt rejected the console host. The reported repeat verifies its
identity and counts its memory. Historical captures that lack the placement field
exercise the separate `visit_items` path.

## Measuring text contributors

The complete text comparison merges keys across all owners. Its process
peak includes the comparison tables. Measure each contributing SDK query
in a fresh process with all available languages and the same selection.
Reuse a standalone result only when the Build, revision and options match.

For the following contributors run `installed_text_contributor_cold_query`
once per value of `P4KX_TEXT_CONTRIBUTOR` on each Build.

| Group | Values |
| --- | --- |
| Locations and standing | `law`, `joint_reputation`, `location_declarations` |
| Missions | `contract_scopes` |
| Equipment | `ship_sources`, `equipment_texts`, `item_ports`, `declared_equipment`, `interactions` |
| Resources | `blueprints`, `resource_groups` |

The query reads the same slice as the complete comparison and reports
distinct public and protected key counts. Its peak includes the keys and
fingerprints retained for that slice. Use the corresponding standalone
domain checks for the other contributors. Keys can occur in several
slices, so adding the counts cannot establish complete coverage.

## XML lookup evidence

Keep the `xmlLookupCoverage=` JSON line from a successful XML comparison
alongside its two Entry claims. The verifier checks the selected documents
against the complete query in physical order and requires the same candidate
count for every Event ID search.

| Field | Evidence |
| --- | --- |
| `unique` | One declaration of this ID in the complete query, or null if no such example exists. |
| `ambiguous` | Multiple declarations of this ID, possibly in one document, or null if no such example exists. |
| `notFound` | A nonzero ID absent from the complete query. Its lookup returned no documents and an explicit `NotFound`. |

The `eventIdLookups` count includes only the two possible positive examples.
A count of one alone cannot distinguish them. A zero count leaves positive
lookup coverage open even if table parity passes. Likewise, require
`particleLookups=1` to claim a matching physical particle Entry. Keep missing
examples visible when reporting installed coverage.

## Installed location and travel comparisons

The [Windows x64 producer](https://github.com/p4kx-org/p4kx/actions/runs/47481736793)
at `b2412319f` and the verifier at `1f7afe765` share the same source tree.
The verifier SHA-256 was
`b33f41a0daa1e5990fa5b997faab63144d3328dc70458ee4505a209701ed33f3`.
The ordered tables and their availability matched each Build's Normal Full
export. Separate SDK processes each read one complete family with one worker.
The times include process startup and exclude the Full comparison. The memory
column gives the largest measured process group bound across those calls.

| Build | Query group | Calls | Seconds per call | Upper bound in bytes |
| --- | --- | ---: | ---: | ---: |
| LIVE 13220821 | Location vocabulary | 7 | 1.016–1.073 | 1,092,849,664 |
| PTU 13359551 | Location vocabulary | 7 | 0.857–1.035 | 1,116,901,376 |
| LIVE 13220821 | Jump configuration | 5 | 0.996–1.332 | 1,092,808,704 |
| PTU 13359551 | Jump configuration | 5 | 1.045–1.297 | 1,116,913,664 |

LIVE supplied three location resource slots. The other six location families
were absent. PTU supplied nine classes, fifteen functions, five sizes, 68 slots
and one registry each for classes, functions and sizes. Both Builds supplied
one jump point configuration, two global configurations, eight drives, five
flight tuning rows and seven tunnel force rows.

Separate comparisons checked the following distinctions on the same inputs.

- Jump inventory retained seven endpoints on LIVE and eight on PTU. Both
  endpoint inventories were incomplete. Both connection tables were
  unavailable with zero rows. A consumer cannot infer that no connections exist.
- Inventory container definitions matched 597 rows on LIVE and 595 on PTU.
  The independent location inventory check found 782 entries across three
  owners, 776 distinct locations and eight redirects on each Build. A declared
  location alone cannot establish access to storage at a particular elevator.
- The language source query matched all eleven original language entries and
  the complete Catalog on each Build.

## Installed mission definitions and inputs

The two Builds and Windows verifier are the same as in the
[location comparison](#installed-location-and-travel-comparisons).
On each Build, four independent comparisons read the corresponding Normal
Full export. They covered mission definitions, Template and Broker definitions,
mission configuration, and location templates with Generator requirements.
The definition check matched ordered marker rows and the referenced protected
texts. The five counts below follow the order of scenarios, module declarations,
items, localities and types.

| Build | Definition counts | Template rows | Broker rows | Location templates | Local generators | Scenario requirements |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 15 / 8 / 228 / 20 / 42 | 497 | 2,428 | 2,093 | Absent | 3,400 |
| PTU 13359551 | 15 / 52 / 289 / 20 / 42 | 612 | 2,428 | 2,101 | 339 | 3,863 |

The Broker and location template readers reported 156 and 12 excluded leftovers
respectively on both Builds. Each Build also ran ten SDK calls in fresh processes
without the Full decoder. Times include process startup. Each query used one
worker. The process group bound includes the console host. The scratch sampler
observed zero bytes.
Subtracting the largest process bound from 16 GiB gives the desktop estimate.

| Build | Seconds per call | Largest group bound (B) | Minimum free RAM (B) | Minimum commit headroom (B) | Estimated 16 GiB remainder (B) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 1.002–4.430 | 1,123,495,936 | 61,633,753,088 | 87,152,271,360 | 16,056,373,248 |
| PTU 13359551 | 1.060–4.614 | 1,146,028,032 | 61,664,952,320 | 87,685,648,384 | 16,033,841,152 |

| Build | Largest verifier private peak (B) | Largest verifier working set (B) | Largest console host private peak (B) |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 1,114,591,232 | 1,114,603,520 | 1,490,944 |
| PTU 13359551 | 1,137,283,072 | 1,137,131,520 | 1,490,944 |

The individual peaks can occur at different times or in different calls.

For a locality or type check, run `installed_mission_definitions_match_one_complete_catalog`
with `P4KX_MISSION_DEFINITION_CATALOG_PRODUCER_REVISION`. Then run
`installed_mission_definition_cold_query` once per exact
`P4KX_MISSION_DEFINITION_SDK_COLD_DATASET` path. The additional Full decoder
and comparison tables belong to the first process only.

| Build | Locality call (s) | Type call (s) | Full definition comparison receipt SHA-256 |
| --- | ---: | ---: | --- |
| LIVE 13220821 | 1.059 | 1.236 | `6d539c7417a76d3dbe8738262ee61543efde5571d9d2810084276c99bde61fb6` |
| PTU 13359551 | 1.075 | 1.255 | `f5b05c8e04bb84aadb80f26f7b501e4333dc98fa94f98b6721402a58b42a3523` |

## Contract location queries by physical owner

Run `installed_contract_location_queries_match_complete_catalog` with
`P4KX_CONTRACT_PROJECTION_CATALOG_PRODUCER_REVISION`. It visits each physical
Generator, Template and Broker separately, including owners with no locations.
It checks the original property positions and the ordered occurrences that
refer to each normalized query. Repeated occurrences may share a content GUID.
The comparison pools admitted content by GUID for the complete Catalog check.
Directly selectable Template and Broker leftovers remain in the owner digest.

Pass the full JSON value printed as `contractLocationMarkerExpected` to
`P4KX_CONTRACT_LOCATION_MARKER_EXPECTED` in a fresh process on the same Build.
Run `installed_contract_location_queries_match_verified_markers`. This measures
the SDK traversal and digest without reading the Full export. Both tests also
check a missing owner and distinguish absent source families from an empty result.

## Installed SDK comparisons for facilities, mission locations and texts

The Windows x64 verifier used source tree `df65d49c8`. It read the
[retained Full exports](https://github.com/p4kx-org/p4kx/actions/runs/47481736793)
from the tree of `1f7afe765` for the same game Builds. Each of the seven
checks per Build ran in a separate process. Times include startup and
verification. Memory bounds include helpers and round up to decimal MB.

| Build | Facility rows | Injury labels | Localized SDK | Bound |
| --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 1,215 | 18 | 5.26 s | 1,093 MB |
| PTU 13359551 | 1,230 | 18 | 5.46 s | 1,117 MB |

The localized query reproduced the ordered facility and protected label
digests with all available languages. Separate enumeration and marker
queries also matched on each Build.

| Build | Physical mission owners | Published location queries | Direct SDK replay | Bound |
| --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 3,193 | 4,009 | 436.36 s | 1,093 MB |
| PTU 13359551 | 3,326 | 4,013 | 456.57 s | 1,117 MB |

The complete comparison matched published content and original occurrences.
The direct replay reproduced the ordered owner digest without reading Full.
It includes 156 development Broker Records per Build. Multiple owners can
contribute to one published query.

| Build | Protected texts | Public names | Comparison | Bound |
| --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 14,724 | 9,796 | 629.00 s | 1,576 MB |
| PTU 13359551 | 15,795 | 10,159 | 649.86 s | 1,652 MB |

The combined keys and values matched both complete tables. On LIVE, 2,327
protected keys and 1,145 public keys occurred in multiple snapshots. On PTU
the counts were 2,308 and 1,114. These peaks include the reference comparison.
[Measure individual contributors](#measuring-text-contributors) separately.

## Batch and individual mission location reads

Use `visit_contract_location_queries` for a list of owners or an entire Build.
A batch reads tag ancestry once if needed. A single-owner call reads only
the selected owner and its dependencies but repeats the survey across calls.

| Build | Owners needing ancestry | Individual reads | Batch | Time ratio | Individual / batch memory bound |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 2,568 of 3,193 | 437.02 s | 2.55 s | 171.4× | 1,093 / 1,093 MB |
| PTU 13359551 | 2,575 of 3,326 | 436.11 s | 2.62 s | 166.3× | 1,117 / 1,117 MB |

Both reads reproduced the ordered owner and occurrence digest from the
[Full comparison](#installed-sdk-comparisons-for-facilities-mission-locations-and-texts).
The number and digest of physical indices requesting ancestry also matched.
Each pair used the same optimized Windows x64 verifier from tree `84d4bd813`.
The individual traversal ran first. Each timing covers one fresh process,
including Archive opening and verification with one worker. The OS file cache
was retained. Neither timed path read the Full export. The batch increased
the helper-inclusive bound by 57,344 bytes on LIVE and 114,688 bytes on PTU.
The ratios apply to these traversals. See the
[reproduction steps](catalog-contract-queries.md#location-queries-of-a-known-physical-owner).

## Localized facility checks

The facility comparison checks the Medical Bed injury references against the
session's protected text IDs. It compares the selected translation cells with the
matching Full rows. Keep both `recordMarkerExpected` and `facilityLabelsExpected`
from a successful comparison on the same Build.

Run `installed_facility_marker_cold_query` for the standalone query. For the
session with all available languages, run `installed_localized_facility_marker_cold_query`
in another fresh process. Use the same Record marker inputs and set
`P4KX_FACILITY_LABELS_EXPECTED` to the complete second JSON value. Require both
the Record result and `facilityLabelsVerified` to match. This second digest covers
only the protected texts referenced by the selected facilities.

## Installed facility results

The [Full producer](https://github.com/p4kx-org/p4kx/actions/runs/47481736793)
and Windows x64 SDK share the tree of `1f7afe765`. Each Build used three
processes. The complete comparison checked ordered rows against Full and
resolved their original source references. Separate SDK calls enumerated
the owners and reproduced the ordered marker digest without opening Full.

| Build | Owners | Rows | Full comparison | SDK enumeration | SDK digest | SDK memory bound |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 1,175 | 1,215 | 530.81 s | 5.19 s | 5.16 s | 1,093 MB |
| PTU 13359551 | 1,190 | 1,230 | 546.34 s | 4.95 s | 5.16 s | 1,117 MB |

Times include process startup. The last column takes the larger of the two
SDK bounds including helpers, rounded up to the next decimal MB.
For a repeat, pass the comparison's `recordMarkerExpected` JSON as
`P4KX_RECORD_MARKER_EXPECTED` and set `P4KX_RECORD_COLD_DATASET` to
`/configurations/facilities` for `installed_facility_marker_cold_query`.
Use `installed_facilities_cold_query` for the separate enumeration.

## Exact locations and physical grids

Use `P4KX_PLACEMENT_CATALOG_PRODUCER_REVISION` and select one positive
`P4KX_LOCATION_OCCURRENCE` and one `P4KX_GRID_OCCURRENCE`. Supply the complete
`instanceId.value` JSON for each. Match the grid to its physical container.
Run `installed_occurrence_placements_match_retained_complete_catalog` when both
roots have complete coverage. Pass its two claims as
`P4KX_LOCATION_OCCURRENCE_EXPECTED` and `P4KX_GRID_OCCURRENCE_EXPECTED` to
`installed_location_occurrence_cold_query` and
`installed_grid_occurrence_cold_query` respectively.

If a root has proven missing siblings, first check the complete unresolved
link table and the full visitor. Count missing **occurrences** per selected
root, including repeated targets. Reject other unresolved causes. Set
`P4KX_LOCATION_VERIFIED_MISSING` and `P4KX_GRID_VERIFIED_MISSING` to those
independent counts, including zero for an unaffected root. Append
`_with_verified_absences` to all three test names. The comparison still
requires exact positive rows and a matching physical grid descriptor. It
checks the strict coverage result against each count. Keep the unresolved
links and the source count with the evidence. A positive match cannot
establish the absence of additional rows under a missing target.

### Installed location results

On Windows x64 the SDK at `1f7afe765` and the
[Full Catalog producer](https://github.com/p4kx-org/p4kx/actions/runs/47481736793)
used the same source tree. Both ordered tables matched on each Build.
A separate comparison checked a physical grid on each Build and a positive
location occurrence on PTU. LIVE used the empty-table procedure below.

| Build | Typed locations | Physics grids | Missing container references |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 0 | 517 | 3 |
| PTU 13359551 | 3,211 | 536 | 6 |

Three fresh SDK processes per Build reproduced the ordered digests. Times
include process startup. The memory bound includes helpers and is rounded up
to the next MB. The four comparisons that also read Full are timed separately
from these SDK calls.

| Build | All rows | Location selection | Grid selection | Highest bound |
| --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 4.589 s | 1.679 s | 1.421 s | 963 MB |
| PTU 13359551 | 6.530 s | 1.927 s | 1.479 s | 983 MB |

These results cover reachable rows under all three roots per Build.
Missing containers may have further children. A placement alone cannot
establish whether a player can access local storage.

### Available location table with zero typed rows

Use these cases only when the complete Catalog has an available, empty
`locationInstances` table and positive physical grids. Keep the positive
location comparisons for Builds with typed rows. Use the same producer,
Build and separate processes as above.

1. Inspect every root and all unresolved links independently. Reject
   unexplained gaps. Set `P4KX_LOCATION_ROOT_MISSING` to a JSON array of
   `[rootEntryIndex, verifiedMissingOccurrenceCount]` pairs. Include every
   physical root exactly once, even roots with zero missing occurrences.
2. Run `installed_empty_locations_match_complete_catalog`. It compares
   both complete ordered tables and checks visitor coverage against the
   counts. Keep the counts configured and pass `emptyLocationAllExpected`
   as `P4KX_EMPTY_LOCATION_ALL_EXPECTED` to
   `installed_empty_locations_cold_query`.
3. Choose a positive `P4KX_GRID_OCCURRENCE` in a root without missing
   siblings. Run `installed_empty_location_and_positive_grid_match_complete_catalog`.
   This checks the empty location query on that route and independently
   matches the exact container, grid and physical descriptor.
4. Keep the route configured. Pass `emptyLocationOccurrenceExpected` as
   `P4KX_EMPTY_LOCATION_OCCURRENCE_EXPECTED` to
   `installed_empty_location_occurrence_cold_query` and
   `gridOccurrenceExpected` as `P4KX_GRID_OCCURRENCE_EXPECTED` to
   `installed_grid_occurrence_cold_query`.

Both empty location digests bind the branch, version, change number and
Build ID from the manifest. The complete digest covers the expected root
counts and ordered tables. The exact digest covers the selected route and
measured traversal coverage. An empty query echoes the requested route even
when it has no matching location. Require the positive grid comparison and
its cold replay on that same route before accepting the exact result.

Report both comparisons together. Zero typed rows describes the reachable
Archive data. A missing descriptor can hide further children. This case
cannot demonstrate a positive typed occurrence or replace a positive
comparison on a Build with such rows.

## Two individual Starmap objects

Choose two physical Records placed in different systems. Set
`P4KX_STARMAP_PLACEMENT_MANIFEST_SHA256` to the SHA-256 of the installed
`build_manifest.id` for all three processes. For the comparison, set
`P4KX_STARMAP_PLACEMENT_CATALOG_PRODUCER_REVISION` and put the two decimal
indices, separated by a comma, in `P4KX_STARMAP_PLACEMENT_RECORDS`. Run
`installed_starmap_placements_match_retained_complete_catalog`.

Match each `starmapPlacementExpected` line by its Record index. The comparison
orders the samples by GUID, which can differ from the supplied order. For
each index run `installed_starmap_placement_cold_query` in a fresh process.
Set `P4KX_STARMAP_PLACEMENT_RECORD` to that index and
`P4KX_STARMAP_PLACEMENT_EXPECTED` to the full `index,sha256` pair.
Both values must match the retained comparison.

## Seven related equipment tables

Run `installed_equipment_markers_match_retained_catalog` against the retained
Normal Full catalog for the same Build. Set
`P4KX_EQUIPMENT_MARKER_PRODUCER_REVISION` to the revision that wrote that
catalog. The five query groups share a parsed session and release it before
the Full comparison. One group supplies three tables. Direct definitions
must arrive in GUID order with physical Record index as the tie breaker.
Dependencies may repeat a physical Record only with consistent values.

Read the JSON after `equipmentMarkerExpected=`. For each entry in `queries`,
start a fresh process for `installed_equipment_marker_cold_query`. Set
`P4KX_EQUIPMENT_MARKER_QUERY` to the entry key and
`P4KX_EQUIPMENT_MARKER_EXPECTED` to its complete JSON value. Require a
successful test and one matching `equipmentMarkerVerified=` result.
Record all five private memory peaks, including child processes, separately
for each Build. The two-billion-byte SDK limit applies to each cold process.


### Installed equipment results

Compare the equipment tables in order with the Normal Full Catalog from the same Build.
Run the cold selections above in fresh processes and confirm the same marker digests.

## Installed resource topology and crafting stations

Compare `resourceNetworkNodes`, `resourceNetworkLinkBindings` and
`roomAssociationBindings` with the complete Catalog. Compare the station definitions
and `crafterHosts` separately. Include a Ship with no authored host and check coverage
before interpreting an empty result.
[Topology test](../crates/p4kx-export/tests/real_archive/real_archive_topology_sdk_fleet.rs)
[Crafting station test](../crates/p4kx-export/tests/real_archive/real_archive_crafter_fleet.rs)

### Selected weapon sources

Compare the ordered weapon actions, ammunition containers and bindings against Normal
Full for the same Build. Repeat the marker-only visitor in a fresh process.
[Selected weapon source tests](../crates/p4kx-export/tests/real_archive/real_archive_selected_weapon_sdk.rs)

### Turret configuration

Compare `turretHealth` rows in order. Verify that `allowVehiclePilot` preserves explicit
booleans, null pointers and absent values. Repeat the marker query in a fresh process.
[Turret schema](catalog-turret-health.md)
[Turret configuration tests](../crates/p4kx-export/tests/real_archive/real_archive_turret_health_sdk.rs)

### Selected collections on LIVE and PTU

Compare ordered Loadout assortments and Paints with each same-Build Full catalog.
Reproduce the marker digests in independent cold processes.

### Second Starmap placement selection

Select a second physical Record per Build and compare its scoped query against the
ordered Full projection. Retain the Record identity and its matching input frame.

### Facility Interior comparison

Compare ordered Interior coverage, placements and source references against same-Build Full.
Retain scopes with unresolved placements and measure cold SDK calls separately.

### Public-name and game-text contributors

Compare each contributor against the same-Build Normal Full public-name and game-text
tables. Include helper processes in the isolated memory measurements.

### Contract summaries and boards on PTU

Compare summary rows, selected board rows and career groups. Retain the selected scope
and measure its cold query separately.
