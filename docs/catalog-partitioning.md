# Catalog domain partitioning

## Paired producer measurements on LIVE 13220821 and PTU 13359551

Use the default marker export for values and game markers. Select Full when
you need to trace individual observations to their sources. On these Builds
the marker export saved 19.7 and 23.2 minutes respectively. It reduced peak
private commit by 27.90 and 29.00 GB. Both marker exports still exceeded the
2 GB budget for individual SDK calls. Use [selective queries](catalog-sdk.md)
for an embedded refresh.

The [packaged Windows AMD64 CLI](https://github.com/p4kx-org/p4kx/actions/runs/47481736793)
came from merge `b2412319f`, with the source tree of `1f7afe765`. Its SHA-256
was `e23119e641c23ff3039d71126e831efca724ffa2e8e1046aca402f0986047bfd`.
Each Normal export used one Rayon worker and Zstandard level 3. Each pair
used the same installed Build. These are single runs with the operating
system file cache retained. See the [release checks](release-0.5.0-verification.md#installed-archives-and-exports)
for the separate launcher patch lookup, reduced export and SDK comparisons.

| Export | Seconds | Compressed bytes | Decoded bytes | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE Full | 1621.484 | 1,599,124,265 | 102,455,391,113 | 36,028,624,896 | 34,872,623,104 |
| LIVE Markers | 441.412 | 84,132,101 | 10,212,614,525 | 8,125,857,792 | 7,714,488,320 |
| PTU Full | 1840.062 | 1,727,640,500 | 105,454,564,967 | 37,447,274,496 | 36,247,826,432 |
| PTU Markers | 450.456 | 93,249,912 | 10,757,149,868 | 8,452,182,016 | 8,059,654,144 |

The desktop estimate subtracts peak private commit from 64 GiB. It is a
budget for everything else on a hypothetical host. The two minima and the
page operation counts describe the entire measured host. Temporary storage
counts the sealed row files and temporary publication together. Logical
process writes can include additional files.

| Export | Estimated 64 GiB remainder (B) | Minimum free RAM (B) | Minimum commit headroom (B) | Page reads / writes | Temporary bytes | Logical write bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE Full | 32,690,851,840 | 29,307,478,016 | 53,687,336,960 | 2,854,225 / 39 | 2,398,890,369 | 2,398,900,419 |
| LIVE Markers | 60,593,618,944 | 52,998,012,928 | 79,659,048,960 | 2,405,373 / 0 | 239,696,760 | 239,706,828 |
| PTU Full | 31,272,202,240 | 27,983,921,152 | 52,278,792,192 | 3,282,014 / 30 | 2,586,067,157 | 2,586,077,518 |
| PTU Markers | 60,267,294,720 | 55,694,905,344 | 81,246,527,488 | 883,306 / 0 | 268,767,514 | 268,777,893 |

Independent replay checked each Full frame. The paired comparison removed
the Full proof fields and compared the remaining ordered Catalog tokens.
The retained digests matched on each Build, including all three values of
`containsEncryptedSource`. The default schema matched the explicit marker
schema. Both schemas agreed on the positions of 118 `x-gameText` and 57
`x-gameMedia` annotations. Marker counts below count occurrences in the
document. One physical source can contribute to many values.

| Build | Full physical sources | Full source uses | Encrypted | Plain | Unknown |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 95,261 | 129,712,556 | 1,498,690 | 89,576,735 | 4,981,345 |
| PTU 13359551 | 117,883 | 135,663,303 | 1,503,799 | 93,510,936 | 6,157,720 |

| Export | Frame SHA-256 | Producer receipt SHA-256 |
| --- | --- | --- |
| LIVE Full | `d595e250bf908fcbae1987e1671db79f404775696c6b5700bbc11cabd3f46b6c` | `81ba27aa00dbdfbdea40121e80ba5ad356774ec51945aeeacadec26e76904f85` |
| LIVE Markers | `274ea08916be2b6af07b9747faea51ffaabdca436271f95bc722368bbdb2cc9d` | `8d4d78ac1f0ea0c67a67650a388ee86cd494c8f1b8ddbbb6d3535d7c1f882652` |
| PTU Full | `4cb64501e5f7a197af14a5f84332f5b6206515da62ae06a9e533602d9a31ef76` | `4c746e497adebb135d392ede698da1b760b1c3b25aeb138c263ea3cca6ce855b` |
| PTU Markers | `20191a90465859127e545ca78e42f0364591bb5788a44ce770c71d442c079c48` | `d4db320014ec03c79206a5d467a2c0c099791a8fe2187e024d52e508968b7e45` |

| Build | Full replay receipt SHA-256 | Paired comparison receipt SHA-256 |
| --- | --- | --- |
| LIVE | `bba0169887d7dcb2b56c03776bb02e8d751ddf7991a37195c2532ddb66d1e635` | `f707ccdc7f6f13ab58b8b1bb7754cb606128d17c0d3509739666dd33c4f001a6` |
| PTU | `c3a793fd90e2a9db16747dc079153288cb7a8d9f4624265938f306f86a2933f4` | `6c683bd90a0bd90ce7fcdf0b58db6528355eff26d5c7f7c8f3afaca1e2c76be0` |

## Complete LIVE and PTU measurements

The packaged Windows AMD64 producer at `37605ecae` completed a normal, unfiltered export for
installed LIVE `13165946` with two Rayon workers, all eleven installed languages, and Zstandard
level 3. It wrote 1,206,312,950 encoded bytes with 82,668,352,262 decoded bytes pledged in the frame.
A streaming read verified the checksum, decoded length and single-frame boundary, and measured
the canonical sections. It counted 93,806 physical sources and 88,689,710 source uses. The
section census does not read an independent raw export or validate reference closure.

The producer ran for 19 minutes 27 seconds on a Windows host with 93.67 GiB of system-visible RAM.
Windows recorded a 26.28 GiB process working-set peak. Sampled available system RAM stayed at
or above 25.99 GiB, with at least 69.52 GiB of commit headroom. The sealed row spools held
472,249,284 bytes. Windows reported 1,678,571,916 logical process write bytes, including the
compressed publication. The two historical working-set peaks are below the
current 40 GB limit. Use the candidate Build and binary with all required
memory counters for release acceptance.

| Decoded section | LIVE bytes | PTU bytes |
| --- | ---: | ---: |
| `loadouts` | 30,674,479,268 | 30,687,183,746 |
| `provenance` | 22,358,692,968 | 23,679,210,011 |
| `projections.weaponPlayerAnimationCandidates` | 8,587,490,937 | 8,877,122,157 |
| `configurations.interactions` | 5,000,644,330 | 5,316,102,335 |
| `definitions` | 4,875,971,186 | 5,036,210,389 |
| `placements` | 3,226,353,067 | 3,508,867,924 |
| `texts` | 1,663,834,064 | 1,787,491,424 |

Loadouts, provenance and weapon animation candidates together account for 74.54% of the decoded
LIVE document. The target index and source-use inventory need independent parts. Whole-table grouping
alone would leave several tables above the 1,000,000,000-byte decoded reference limit. At that
limit LIVE would need at least 83 parts and PTU at least 86, before bundle overhead.
Measure each encoded part separately because separate frames change compression.

The size comes from JSON records and their source evidence. A resolved Loadout includes the
ports and attachments under its specific owning entity, including contextual overrides. Each
weapon animation candidate retains the weapon, actor, original database and tag-token match
coordinates. The provenance inventory records 88.69 million source-use relationships separately
from the physical sources. Texture pixels, 3D mesh buffers and audio samples are exported on
request through the [normal file and media exporters](catalog.md#media-files).

The first normal PTU `13228337` run stopped at the publication check on two unmapped
mission-phase values. After mapping the original values, the packaged Windows AMD64 producer at
`1e704c0ae` completed the normal, unfiltered export of the same installed Build. At Zstandard
level 3, the file is 1,287,882,399 encoded bytes, with 85,600,368,941 decoded bytes pledged in
the frame. With two Rayon workers, the producer took 21 minutes 14 seconds and reported a
27.54 GiB Windows working-set peak. Sampled host availability and commit headroom remained at
or above 29.30 GiB and 74.57 GiB respectively. Windows reported 1,807,985,951 logical process
write bytes. The PTU byte census verified the frame and counted 114,513 physical sources and
93,861,565 source uses. [Size investigation](https://github.com/p4kx-org/p4kx/issues/1151)

## Reducing the uncompressed document

The normal writer already emits compact JSON. Domain partitioning changes which data a consumer
fetches. Reducing the total decoded size requires a more compact representation of repeated data.

| Target | Lossless representation | Evidence |
| --- | --- | --- |
| `loadouts` | Store each observed Vehicle XML selection sequence once. A field keeps its local uses and a reference to the exact prefix of that sequence. | The 30.67 GB section contains 10,803 trees and 284,449 ports including descendants. The producer shares selected prefixes in memory and expands them in the JSON of multiple port attributes. |
| `provenance.uses` | Use a typed table with a column declaration and compact row arrays. Encode the three closed scope, role and encryption vocabularies with one-digit codes. | The exact 88,689,710 use rows repeat six required keys of 62 bytes per row. The keys account for 5,498,762,020 bytes. The three vocabularies save at least 2,128,553,040 more bytes with the proposed codes. |
| `projections.weaponPlayerAnimationCandidates` | Store physical weapon, actor, branch and clip-option endpoints once and retain the ordered match relationships by reference. | The 8.59 GB section contains candidate relationships with repeated endpoints and original tag evidence. |

The model for the provenance table alone reduces the current 82.67 GB LIVE document to about
75.04 GB before the small table declarations. Its values, exact coordinates and original IDs
would remain recoverable. Shorter opaque IDs and dictionaries for repeated coordinate names are
additional candidates. Each byte saved per use ID removes 88,689,710 bytes from the use inventory,
plus its occurrences in references. Measure those occurrences and the complete dictionary cost
before choosing an encoding.

A byte census of the completed LIVE file attributed 29,873,701,416 bytes to the
`sourceUsesRefs` arrays for `displayNameKey`, `flags`, `maxSize`, `minSize`, `portTags` and
`requiredTags`. Those arrays contain 690,731,520 reference occurrences. They account for 97.39%
of `loadouts` and 36.14% of the complete decoded file. The census verified the frame and
reconciled its disjoint counts against all 30,674,479,268 bytes in `loadouts`.

In PTU `13228337`, the same six arrays occupied 29,871,113,599 bytes across 10,340 trees and
290,711 ports. The string-compatible encoder at `e29c1ffd5` emits shorter opaque IDs for
known physical CryXml and text XML coordinates. The PTU census priced 509,833,062 eligible
ID occurrences in those arrays using their original coordinate shapes and exact replacement
lengths. The modeled reduction in those six fields is 11,303,107,764 bytes. Applying only
that reduction yields 74,297,261,177 decoded bytes for the complete PTU Catalog.

The paired native Windows AMD64 producer at `8a23763e`, from integration head `e29c1ffd5`,
completed on the same PTU Archive stamp and options. The decoded size fell from 85,600,368,941
to 74,174,978,158 bytes, a reduction of 11,425,390,783 bytes (13.35%). The Zstandard level 3
file fell from 1,287,882,399 to 1,282,450,554 bytes, a reduction of 5,431,845 bytes (0.42%).
A separate read of the completed candidate frame verified the checksum and exact decoded size.
It reconciled both runs at 114,513 physical sources, 93,861,565 source uses, 10,340 loadouts,
290,711 ports and 690,838,290 references across the six dominant fields. The six arrays saved
exactly 11,303,107,764 bytes. Source-use IDs are document-local strings and each field carries
its original schema-v3 encryption and completeness markers.

On the compact PTU baseline, `provenance.uses` occupies 23,581,982,024 bytes.
Applying the positional-row and vocabulary model to its 93,861,565 observed rows
would save at least 8,072,094,590 bytes before table declarations. `loadouts`
occupies 19,384,075,982 bytes, including 18,568,005,835 bytes in the six port-field
reference arrays. Pooling the shared selector prefixes targets that remaining
repetition. The candidate animation relations occupy 8,877,122,157 bytes.

A deterministic one-to-one remap to nine-character ASCII identifiers would retain the current
string schema. It bounds the six arrays at 8,292,191,628 bytes including quotes, separators
and brackets, a reduction of at least 21,581,509,788 bytes for this LIVE inventory. The
identifier strings would change. Each must still resolve to the same source, location, role
and encryption state throughout the generation. The calculation excludes the rest of the
Catalog and the runtime cost of the mapping. It does not reduce the number of reference
occurrences. Sharing prefixes reduces that number, so the savings from the two approaches
overlap.

In a synthetic 128-port model, six attributes per port used the same growing selector prefix
and different local uses. All 768 complete lists were distinct. Sharing the prefixes reduced
1,451,401 bytes to 134,582 bytes and expanded to the exact original values, immediate markers
and sorted unique use IDs. The LIVE census measures the current arrays. Installed-build
savings depend on the observed prefix boundaries, local-use sizes and replacement encoding.

Keep `containsEncryptedSource` and `sourceSetComplete` directly at each datum. The compact
representation must explicitly identify its encoding and resolve every local use, exact
selector prefix, physical source and ancestor in the same generation. Match a prefix against
the observed selection sequence. Provenance inventory order is an independent sort order.
Whole-list interning and prefix sharing can coexist. Text and content dictionaries preserve
the existing public and protected text classification.

Compare the full normalized rows, physical occurrence order, original IDs, expanded use sets,
health and encryption states against the existing writer on synthetic fixtures and the same
installed Builds. Measure decoded and encoded sizes, reader and writer memory, and selective
reference closure. A required wire-shape change needs updated contract and consumer fixtures.
The typed SDK can keep returning the existing domain values and source observations.

## Earlier sizing runs

The installed LIVE `13165946` Starmap diagnostic export was 2.811 GB of decoded JSON. The
PTU `13189690` Nyx Starmap diagnostic export was 2.995 GB. Both Filter-scoped measurements
predate compact source-use IDs.

An unfiltered Windows AMD64 LIVE trial using the release producer for `2f134fbfc`
reached 46.68 GiB of sampled peak working set during `project-contract-generators`.
The host fell below the 12 GiB physical-memory reserve before JSON sizing or publication,
so this run provides no encoded or decoded size. The process working set grew from 6.10 GiB
to 36.70 GiB during `records` and from 40.38 GiB to 44.30 GiB during
`project-mission-broker-entries`. [Release producer](https://github.com/p4kx-org/p4kx/actions/runs/43803352398/job/133089995250)

A second unfiltered trial used the verified Windows AMD64 release producer for
`0e1da3f4a` on the same LIVE Archive. Peak sampled working set during `records`
was 32.37 GiB, down from 36.72 GiB. The run passed `project-contract-generators`
and reached `project-configurations`, where the 12 GiB physical-memory reserve
stopped it at 44.87 GiB working set and 11.96 GiB available on the host. It again
stopped before JSON sizing or publication. The reserves apply to the host's
available physical memory and system commit headroom in the measurement harness.
[Release producer](https://github.com/p4kx-org/p4kx/actions/runs/43813424470/job/133122281746)

A third unfiltered trial used the Windows AMD64 release artifact of merge `867e6b9d9`
on the same LIVE Archive. The peak sampled working set in `records` was 32.39 GiB.
The process reached 41.79 GiB during `project-contract-generators`, also the sampled
peak of that phase in the prior trial. Available physical memory reached 11.97 GiB
while system commit headroom was 38.01 GiB. The physical-memory reserve stopped the
process before JSON sizing or publication. The trial preceded the singleton Entity
class index and prefab-inventory ownership changes.
[Release producer](https://github.com/p4kx-org/p4kx/actions/runs/43826004006/job/133160321493)

A fourth unfiltered trial used the Windows AMD64 release artifact of merge
`bcd39e238` on the same LIVE Archive with four Rayon workers. Compared with
the third trial, the sampled working-set peak fell from 32.39 to 28.05 GiB
during `records` and from 41.79 to 36.37 GiB during
`project-contract-generators`. Available physical memory at launch was
50.41 GiB, compared with 50.34 GiB in the third trial. The new run passed
the contract and configuration phases and reached `project-weapon-animation`.
The local reserve stopped it at 40.61 GiB working set and 42.04 GiB private
bytes, with 11.81 GiB physical memory and 36.78 GiB system commit headroom
available. The writer had yet to size or publish JSON.
[Release producer](https://github.com/p4kx-org/p4kx/actions/runs/43837672769/job/133201840292)

The Windows AMD64 native package at `9ef12b019` completed preparation for installed
LIVE `13165946` with two Rayon workers. Windows reported a 25.34 GiB process
working-set peak. The host retained at least 21.07 GiB of sampled available RAM.
The process reached `export-health` after about 15 minutes and stopped on an
accounting error in the harvest dependency of a verified missing Starmap target.
The memory reserve remained available. No Catalog was published, so decoded and
compressed sizes still require a complete run. The regression is covered by the
Normal publication test on the integration branch. [Measurement](https://github.com/p4kx-org/p4kx/issues/1151#issuecomment-7009858377)

| Section | LIVE | PTU |
| --- | ---: | ---: |
| `placements.containerInstances` | 1.734 GB | 2.046 GB |
| `provenance.uses` and `provenance.sources` | 0.678 GB | 0.659 GB |
| Definitions | 0.177 GB | 0.123 GB |
| `projections.tagPaths` | 0.146 GB | 0.153 GB |

Container placements alone exceed the 1 GB decoded reference threshold in both captures. Their
source-use arrays make up roughly three quarters of that section. Moving only that table would leave
1.077 GB in the LIVE file and 0.949 GB in the PTU file, including the full provenance inventory.
Split large tables at deterministic boundaries in their existing row order. Start a new part at
system changes for world placements where practical. A system may span several parts. Keep a row
and all its nested values together. Treat the requested part size as a target and record an
oversized row with its actual lengths. Test against decoded bytes, stored bytes and consumer
limits separately. Retain the complete single-file Export.

## Consumer reference limits

Basetool at `f19ff0ce` admits LIVE Catalog v2 with a 64,000,000-byte upload limit.
Its default decoded limit is 1,000,000,000 bytes. The separate 128,000,000-byte default
limits the aggregate JSON spans the reader retains for known kinds. The P4KX
0.5.0 reduced-export verification uses the compressed and decoded limits.
Basetool will implement the v3 import and run its own acceptance after the P4KX
release. Verify ingestion with the revision-bound LIVE artifact and test the
expected PTU channel refusal.

### Local consumer refresh

For the 5.9.0 consumer and the separate maintainer trial, see the
[VerseKit integration guide](versekit-integration.md). The measurements below
identify the consumer and SDK revisions used for each comparison.

VerseKit 5.4.1 embeds the P4KX 0.4.2 Rust libraries. It uses raw DataForge and
localization readers and path-filtered calls for contracts, mission locations
and ship inventory. Its overlay also rebuilds the local mining-location cache
when the installed Archive stamp or cache format changes. That refresh uses
`GameData::catalog_all` to build the entire v2 JSON in memory. Its mining projection
uses mineable elements, compositions, provider presets, harvestable locations
and Starmap objects, plus names from DataForge and localization.

For v3, read the authored Starmap definition and its parent chain from
`definitions.starmapObjects`. Resolve placement rows where the projection needs
the physical placement. The existing path Filter selects Records and still
permits substantial world and shared data preparation. Streaming the full
Catalog removes the in-memory JSON buffer while retaining full preparation.

The local mining-location SDK uses `read_mining_locations` for the reachable
Starmap dependencies and the actual mining-resource joins. Its coverage counts verified
missing external references by placement occurrence. Those references were authored, and an
exhaustive directory lookup found no target. Call `has_complete_placement_inventory()` before
using missing placements to remove entries from a consumer cache. Check harvest and definition
coverage separately before replacing those results. `with_mineable_entities` reads physical
scanner definitions and their original scan selectors.
[`with_mineable_breakables`](catalog-sdk.md#breakable-components-and-replacement-classes)
reads piece counts and replacement references separately, without traversing placements.
Join the two results by physical Record index within one Archive. The
standalone `read_planet_resources` query reads terrain resource definitions by
physical Entry, path or GUID. The selected records carry immediate origin markers.
Compare the local projection with the same Build's complete Catalog.
[SDK queries](catalog-sdk.md) An alternative is a
Build-bound derived cache produced on the producer host and imported locally.
Measure cold generation or import, changed Build, unchanged cache, failure
recovery and peak process and system memory. Keep this gate separate from the
full Catalog upload and interchange checks.

### Embedded consumer trial

A maintainer trial based on VerseKit 5.6.1 embedded P4KX
`8637591ab1d69a1d72fd7f672fbc36f13d999cb4` with Rust 1.100.0. The reported inputs
were LIVE `13220821` and PTU `13238477` and `13260598`. For Fundorte, the
`read_mining_locations` result yielded the same cache bytes as the v2 full Catalog
path. The consumer read the `finite` member of v3 numeric values. Preserve an
unavailable numeric value as unknown when that member is absent or null.

| Reported flow without the game running | Selective test time | Selective private memory | 0.4.2 time | 0.4.2 private memory |
| --- | ---: | ---: | ---: | ---: |
| Cold startup | 25.8 s | 1,043 MB | 21.9 s | 1,534 MB |
| LIVE-to-PTU refresh | 22.0 s | 1,092 MB | 26.4 s | 1,560 MB |
| Warm cache | 0.1 s | Unreported | 0.1 s | Unreported |

These are reported integrated application measurements for the tested scope. Helper
peaks, minimum host RAM, scratch writes and the exact consumer commit remain unverified.
With a deliberately truncated Archive and a populated cache, the trial reported errors
from each module and byte-identical previous cache files. The filtered v3 Catalog calls
for contracts, mission locations and reputation returned the incomplete-Catalog error.
`DiagnosticPartial` is the explicit diagnostic export mode. Use the selective readers
for local refresh.

A later maintainer run measured one process per call on LIVE `13220821` with the game
closed. After Archive and DataForge opening, the reported baseline was about
0.8 GB on 0.4.2 and 1.0 GB on the 0.5.0 test revisions.

| SDK call | `8637591ab` elapsed / peak | `fd3160449` elapsed / peak |
| --- | ---: | ---: |
| `with_contract_generators(All)` | 16.5 s / 2.4 GB | 4.1 s / 1.1 GB |
| `with_contracts(All)` | 227 s / 3.1 GB | 120 s / 1.4 GB |
| `read_loadouts(All)` | 85 s / 5.4 GB | 46 s / 3.5 GB |

At `fd3160449`, `visit_loadouts` took 108 s with memory near the reported
baseline. `with_item_definitions` and `with_attachment_constraints` reached
3.1 GB and 3.5 GB respectively. The 0.4.2 contract-generator source read took
1.2 s at 0.8 GB, and its slot workflow took 20 s at 2.1 GB. The pending
consumer refresh measurement uses the compact contract and scoped loadout
routes below. These earlier runs quantify the cost of the individual calls.

The change from 1,028 to 1,033 Ship sources on the same LIVE Build comes from
admission of the ATLS IKTI Akuma, ATLS IKTI Rad and three GEO Collector owners
in [the roster extension](https://github.com/p4kx-org/p4kx/commit/6a7db311544a4df96715b3c7a28942173d1f70f6).
[Exosuit admission](adr/0417-exosuits-share-the-vehicle-catalog.md)

| Consumer data | Selective SDK route |
| --- | --- |
| Fundorte and their resource joins | `read_mining_locations` |
| Contract summaries with titles, offer and location rules, sharing and rewards | `with_contract_summaries` or `with_contract_summary(ContractKey)` |
| Full contract projections by owner or logical identity | `with_contracts` or `with_contract(ContractKey)` |
| Contract blueprint reward pool contents | `with_blueprint_pools` for the pool GUIDs in `blueprint_rewards` |
| Authored mission location templates | `with_mission_location_templates` |
| Faction reputation, scopes, standing thresholds and rank names | `with_reputation(ReputationSelection::contract_requirements(), …)` and one `snapshot.rank_index()` for prerequisites and gains |
| Registered storage locations and explicit redirects | [`with_location_inventories`](catalog-location-inventories.md) and one `location_index()` per owner |
| Authored reputation reward amounts | `with_reputation_reward_amounts`, with per-contract gains from `reputation_gains` |
| Ship values used in the VerseKit slot files and related manufacturer labels | `equipment::with_ship_sources` and `with_manufacturers` |
| Declared port rules and candidate attachment constraints | `equipment::visit_declared_equipment` for both families with the physical Ship or Item owner |
| Resolved Ship and standalone Item ports, including factory equipment | `equipment::visit_loadouts(CatalogRecordSelection::All, …)` for the whole equipment index or `visit_loadout_owners` for a verified batch of physical owners |
| Item definitions for attached and standalone parts | `equipment::visit_item_definitions(ItemDefinitionSelection::Records(CatalogRecordSelection::All), …)` for the complete parts index |

The published VerseKit 5.6.1 slot writer uses the Ship GUID, class name,
English name, vehicle manufacturer GUID and label, playability, `cargoScu`,
and `cargoGridsWithIssue`. The Ship Loadout callback supplies the GUID and
physical index for the SDK join. Read the other Ship fields through
`with_ship_sources` and resolve manufacturer labels through
`with_manufacturers`. The parts file uses each Item's own resolved ports and factory
equipment. The mining file counts resolved module ports on mining heads.
Keep standalone Item Loadout owners alongside Ship roots. A batch limited to
parts fitted to ships would miss standalone Item data.

On LIVE `13220821`, the reported VerseKit trial at SDK revision `75db174a3`
measured `visit_loadouts(All)` at 82.0 s and 1.04 GB private peak,
`with_ship_sources(All)` at 10.3 s and 2.04 GB, and the integrated slot
refresh at 122 s and 2.36 GB. Later isolated, one-worker MarkersOnly release
witnesses on that Build measured an all-owner Loadout visit at 90.823 s
on `71275bd43` and the English 1,033-row Ship-source query at 19.351 s
and 1,785,106,432 B private peak on `04a619da7`. P4KX's SDK and cache harness supplies release evidence for the corresponding
workload. Further VerseKit runs are optional external feedback.
[Resource measurements](catalog-resource-optimization.md#what-the-measurements-establish)

Use a shared `CatalogQuerySession` and parsed view where the routes support it.
The full and summary results contain the referenced authored rules in `location_queries`. The game
chooses concrete locations during mission execution. Resolve protected rank names using
`snapshot.game_text()` in the selected locales. Change cache identity when the
Archive, Build, locale or cache format changes. Replace entries only after
outer query success and accepted coverage. The trial covers Fundorte and the cache
failure path. The P4KX-owned harness covers contracts, reputation, location templates and
ports in the same SDK session.
[Contract queries](catalog-contract-queries.md) · [Selective SDK](catalog-sdk.md)

#### Installed SDK consumer workload

The ignored `installed_consumer_refresh_marker_workload` test reads installed
Archives for two nominated Builds, with one parsed `MarkersOnly` session per
refresh. It exercises compact Contract summaries and their release filters,
Mission Location templates, Reputation ranks and rewards, Manufacturers, Ship
source fields, all Item definitions, all resolved Loadout owners and the
mining-location projection. The Loadout visitor requires resolved rows that join
to both Ship and Item records. The all-owner selection includes Item records
independently of their presence in a factory Loadout. The keyed Contract query must
agree with the ordered refresh output for that same Contract.

Use a native release-profile `real_archive` test executable with the
configured stored Archive key, one Rayon worker and isolated private scratch. Set
`P4KX_DATA_P4K` and `P4KX_NEW_SDK_BUILD` to the input Archive and its exact
change number. Set `P4KX_CONSUMER_REFRESH_CHANGED_ARCHIVE` and
`P4KX_CONSUMER_REFRESH_CHANGED_BUILD` to the second input and its change
number. Set `P4KX_CONSUMER_REFRESH_SCRATCH` to the measurement directory.
Pass `--ignored --exact --nocapture` to the test executable. The full filter
is `real_archive_consumer_refresh::installed_consumer_refresh_marker_workload`.
For a separate fresh-process measurement on one input, use the same filter
prefix and `installed_consumer_single_build_marker_workload`.

To compare bounded parallel resolution, set `P4KX_CONSUMER_LOADOUT_WINDOW`
to a positive owner count and record `RAYON_NUM_THREADS` separately. The
default window is one. Compare the nine ordered route digests and terminal
cache digest on the same Build, with a fresh process per measurement. Include
both lifetime memory peaks. The cache digest covers the consumer selection,
including visible Contract rows after release filtering.

The verifier also accepts `P4KX_CONSUMER_SCHEDULE=overlap`. Its default
is `serial`. This setting belongs to the installed test. An embedding
application chooses how to schedule its own SDK calls. The
[refresh code](../crates/p4kx-export/tests/real_archive/consumer_refresh_routes.rs)
shares one parsed session across up to two extra scoped threads alongside
the Rayon pool. One branch reads Contracts, mission locations, reputation,
rewards and mining locations. The [equipment branch](../crates/p4kx-export/tests/real_archive/consumer_refresh_equipment.rs)
reads manufacturers, prepares Ship and Item indices concurrently and then
visits Loadouts using both indices. Each branch owns its output. The verifier
joins both before publishing the digest in canonical order. Match route logs
by name because completion order can vary. Use total elapsed time for the
refresh. Individual route times overlap.

Each stage reports elapsed time, ordered row counts and SHA-256 digests. The
test writes a 64-byte SHA-256 cache and checks that cancellation and an
unreadable input preserve its bytes. The warm check reads the same cache and
verifies the Archive stamp without opening DataForge. The production SDK
emits the source states and encryption markers consumed by the test. The
digest cache models publication and recovery. The test covers the P4KX-side SDK workflow. Measurements of VerseKit's own
file formats and whole-application refresh are optional external feedback.

#### Bounded Loadout refresh measurements

Windows AMD64 compared `c7121f0ed` (Base) with `43dae5efc` (SDK) on LIVE
13220821 and PTU 13340069. Both executables used Rust 1.100.0, the locked
release profile with optimization level 2, 64 codegen units, LTO off and
debug information off. These are matched development measurements. The
distributed release uses different compiler settings.

Each cold refresh opened a new process with the ordinary OS file cache.
The table reports seconds for the consumer routes, including their digest
callbacks. The total includes opening and parsing and excludes the separate
on-demand check. Memory columns are lifetime peaks rounded up to decimal MB.

| Build | Code | Rayon workers | Owner window | Contracts | Loadouts | Total | Private MB | Working set MB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE | Base | 1 | 1 | 32.8 | 119.5 | 219.9 | 1196 | 1190 |
| LIVE | SDK | 1 | 1 | 19.4 | 85.8 | 172.1 | 1196 | 1190 |
| LIVE | Base | 8 | 1 | 33.0 | 91.4 | 183.5 | 1216 | 1210 |
| LIVE | SDK | 8 | 1 | 18.9 | 67.0 | 142.8 | 1209 | 1203 |
| LIVE | SDK | 8 | 32 | 18.9 | 31.7 | 109.1 | 1273 | 1250 |
| PTU | Base | 8 | 1 | 32.6 | 95.5 | 188.3 | 1246 | 1240 |
| PTU | SDK | 8 | 32 | 18.7 | 36.0 | 116.0 | 1248 | 1241 |

For eight-worker LIVE, the Base and window-32 rows use three runs per
revision in Base/SDK, SDK/Base, Base/SDK order. Times are per-column medians
and memory uses maxima. Total ranges were 179.3–185.0 s and
106.2–109.3 s respectively. Other rows are individual runs.
The first parallel LIVE process also refreshed PTU in 115.2 s.
Its peaks cover both Builds. Cancellation and failed input preserved the last
published cache. The PTU table rows use separate fresh processes.

All nine route counts and ordered digests matched the corresponding baseline
on every run. This includes 10,812 LIVE and 10,363 PTU Loadouts and 4,773 LIVE
and 5,182 PTU visible Contracts. The fixture filters development Contracts
and hashes selected consumer fields. It cannot establish whole-application
timings or equivalence for fields outside that selection.

With the same eight-worker pool on LIVE, the standard single-owner visit
took 67.0 s on the SDK revision. Opting into a window of
32 brought the median to 31.7 s. The compact Contract query automatically
reuses generator data across dependency reads. The new window applies only to Loadouts.
Keep application-owned indices in the memory budget.

#### Overlapping independent SDK queries

The verifier at `0a74ba079` uses the same SDK, Archives, compiler settings
and consumer selection as the bounded comparison above. Each row uses an
owner window of 32. The overlap schedule uses up to two additional scoped
threads. The worker column counts only the Rayon pool.

| Build | Schedule | Workers | Total seconds | Private MB | Working set MB |
| --- | --- | ---: | ---: | ---: | ---: |
| LIVE | serial | 8 | 110.9 | 1217 | 1210 |
| LIVE | overlap | 4 | 68.0 | 1431 | 1445 |
| LIVE | overlap | 8 | 64.5 | 1475 | 1484 |
| LIVE | overlap | 16 | 68.2 | 1451 | 1465 |
| PTU | overlap | 8 | 66.4 | 1475 | 1488 |

The eight-worker LIVE overlap row reports the median of three fresh processes
(62.7–64.5 s) and maximum process peaks, rounded up to decimal MB.
Other rows are single runs. One LIVE process also refreshed PTU in 72.1 s.
Its memory peaks include that transition. The separate PTU row starts fresh.
All nine ordered route digests, row counts and the final cache digest match
the serial baseline on the same Build. Cancellation and failed input kept
the last successful cache. The verifier retains small comparison indices.
Allow additional memory for application data and check both peaks locally.

With eight Rayon workers, overlapping the queries cut the LIVE median by
41% relative to the 109.1 s refresh with sequential queries.
The equipment branch still waits for both indices before reading Loadouts.
A consumer that can stage rows by physical owner can also postpone that
join. Keep the Build, owner kind and Record index together and check missing
matches before publishing. Never carry a physical index across Builds.
See [staging before the join](versekit-integration.md#stage-loadouts-before-matching-owners)
for separate experiments and their digest comparison.

#### Selective Tag queries

Contract and mission location queries use resolved paths without constructing
unused declaration tables. `with_tag_paths` checks the complete graph and
allocates output rows only for the selection. Callers keep the same API.

The comparison uses LIVE `13220821`, MarkersOnly, Windows AMD64 and Rust
1.100.0 with optimization level 2, 64 codegen units and LTO off. Each cell
gives the median and range in seconds for three fresh processes per revision.
The operating system retained its file cache. The path timer includes result
verification and excludes Archive opening. The refresh runs nine queries in
sequence with eight Rayon workers and a Loadout window of 32.

| Workload | `4da76c4ee` | `7824ee919` |
| --- | ---: | ---: |
| All Tag paths | 1.593 (1.575–1.597) | 1.248 (1.237–1.266) |
| Contract summaries within refresh | 18.662 (13.725–19.307) | 16.705 (13.601–20.071) |
| Mission locations within refresh | 3.355 (2.322–3.384) | 3.279 (2.958–3.310) |
| Nine-query refresh | 102.374 (82.781–115.411) | 103.127 (95.984–119.563) |

The direct path median fell by about 22%. All six processes agreed on 18,961
ordered paths, 151,556 immediate markers, values, completeness and graph
coverage. Both revisions stayed below 1,038 MB private and 1,092 MB working
set in this test. The nine-query refresh uses paths internally for Contracts
and mission locations. It never calls the public path query. Its ranges
overlap, so these measurements establish no overall speedup.

All nine ordered route digests, counts and the cache digest matched their
same-Build controls. A separate candidate process refreshed LIVE and then
PTU `13340069`. Its peaks across both Builds were 1,253,208,064 private bytes
and 1,246,142,464 working-set bytes. Cancellation and failed input preserved
the last successful cache. The measurements cover the SDK verifier only.

#### Native refresh measurements

The Windows AMD64 release verifier measured SDK revisions `ecd4a9922d51` and
`a1c96cda4693` on LIVE `13220821` and PTU `13320575`. Both used Rust 1.100.0,
one Rayon worker and MarkersOnly in a shared parsed session per refresh.
Each case started a fresh verifier process. The operating system retained its
file cache.

| Case | `ecd4a9922d51` elapsed | `a1c96cda4693` elapsed | `a1c96cda4693` peak private commit | `a1c96cda4693` peak working set |
| --- | ---: | ---: | ---: | ---: |
| LIVE cold | 163.515 s | 143.665 s | 1,786,548,224 B | 1,772,736,512 B |
| PTU cold | 186.758 s | 154.536 s | 1,830,776,832 B | 1,816,764,416 B |
| LIVE startup, PTU refresh, failed read and warm cache | 324.063 s | 287.118 s | 1,839,890,432 B | 1,824,944,128 B |

All nine route counts and ordered digests matched between revisions for both
cold Builds and both stages of the transition. The Loadout stage on LIVE took
84.538 s, down from 96.996 s, and on PTU took 91.608 s, down from 109.569 s.
In the transition process the PTU refresh itself took 144.535 s. The warm
cache read completed in under 1 ms at the recorded timer resolution. The
failed read and cancellation retained the last good cache. The transition
reported 3,451 logical write bytes.

The greater lifetime peak leaves about 14.29 GiB of a 16 GiB system for the
operating system, desktop and other applications. The observer checked the
host reserves during each run. These figures cover the native SDK harness
process. VerseKit timing, total application memory and slot-file parity are
optional feedback from its own integration.

### Current LIVE and PTU consumer refresh

The native Windows AMD64 Release harness from
`c632c7013cb4226cdafb4ad70ac508d1c4a228c3` exercised MarkersOnly SDK
refresh with one worker on installed LIVE `13220821` and PTU `13329268`.
The standalone and same-Build refresh generations agreed on all nine route
counts, route digests and cache digests. The changed-Build run also verified
the warm cache, cancellation and retention of the last good cache on input
failure. The harness read the installed sources and generated no Catalog.

| Workload | Process wall time (s) | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: |
| LIVE cold | 169.067 | 1,788,084,224 | 1,773,993,984 |
| PTU cold | 147.258 | 1,831,936,000 | 1,817,354,240 |
| LIVE to PTU with warm read and rollback | 304.120 | 1,840,140,288 | 1,825,038,336 |

The standalone cold generations took 167.851 s on LIVE and 146.192 s on
PTU. Resolved Loadouts accounted for 97.204 s and 86.515 s. Within the
transition, the LIVE generation took 146.763 s and the changed PTU
generation took 155.236 s. The warm read rounded to 0 ms at the harness
resolution. The process wrote 1,697 B, 1,695 B and 3,451 B respectively.

The highest measured private commit leaves an estimated 15,339,728,896 B
for the system and other workloads on a 16 GiB host. The measurement covers
the harness process lifetime. These results establish equality across the
standalone and transition SDK paths. Catalog parity uses independent producer
witnesses. Application-level VerseKit measurements remain optional feedback.

The verifier SHA-256 is
`19182f6b36ec84feda543d6cef859bf1fce1ab35b153bc7b8b4f23bbd6641961`.
The combined measurement receipt SHA-256 is
`695ff2129607ab3bbf257956499386f527896a159314c72eb8db1c0bba405d46`.

The Windows AMD64 release verifier also passed at
`6f0958625cbcb3f393b28b74346f3f3108bf976d` using one worker and the same Builds.
The complete process took 388.042 s. The cold LIVE phase took 183.168 s and
the changed PTU phase took 201.804 s. Loadout visitors produced 10,812 and
10,363 rows and took 98.994 s and 110.890 s, respectively. The warm read
rounded to 0 ms. Both cancellation and an unreadable Archive preserved the
last cache.

The 50 ms observer measured 1,839,288,320 B peak private commit and
1,839,661,056 B peak working set. Available physical memory on the test host
was 60,812,623,872 B before launch and 62,691,983,360 B after exit. The higher
peak is below the 2,000,000,000 B SDK budget for this run. The executable
SHA-256 is
`e3612bec0fa471db5111fc1c1f78538525bbca5eb5c90ccbb90d138d5cac9a36`
and the measurement receipt SHA-256 is
`aeb2f418eacdee82824be9585cf83680143bca094577e0cf60e79427ee1a0219`.

A second run with the same executable recorded the same ordered counts and
SHA-256 digests for all 18 route results. It sampled memory and temporary
files 1,537 times over 405.878 s. Peak private commit was 1,837,719,552 B for
the SDK and 1,965,748,224 B combined with the observer. The combined peak
leaves an estimated 15,214,120,960 B on a 16 GiB host. The test host's
minimum available physical memory was 45,931,810,816 B. Workload scratch
held up to 64 B of logical file content. The SDK process reported 3,459 B
of writes, including its activity log. The second receipt SHA-256 is
`57d78c44f72b83ed886ba5c375a216e4c20f7f5b74f4ae451707425d137d39e7`.

The native Windows AMD64 release verifier from
`216baa1449db01a96c802a9ae9560c0dd77c4492` repeated the marker-only refresh on LIVE
`13220821` and PTU `13329268` with one worker. All 18 ordered route counts and
result digests matched the second `6f0958625` run. The warm cache read rounded to
0 ms. Cancellation and an unreadable input preserved the last published cache.

The whole process took 381.201 s. Windows reported lifetime peaks of
1,842,065,408 B private commit and 1,842,204,672 B working set. Across 1,363
samples, the SDK and observer peaked together at 1,966,325,760 B private
commit. That leaves an estimated 15,213,543,424 B for the system and other
workloads on a 16 GiB host. Minimum available physical memory was 48,716,480,512 B.
The host also ran a compiler check during part of the measurement. Scratch
held up to 64 B of logical file content and the process reported 3,459 B of
writes. The executable SHA-256 is
`4974ceb923e32a249d3ba40b0334dbb5c866c68ae045e76f977e4a7632098862`.
The measurement receipt SHA-256 is
`b71e95d34a18acc7e440b75ddc8b1aeadce65ab65c80238b6c9cf1d851865d23`.

## Proposed domains

| Domain | Canonical data | Example cross-domain links |
| --- | --- | --- |
| Shared definitions | Tags, manufacturers and resource types | Entity tags, manufacturers and resource references |
| Equipment and vehicles | Items, ships, loadouts, ports, equipment configurations, ammunition and weapon modes | `itemGuid` in blueprint results and shop inventory |
| Crafting and industry | Blueprints, tiers, ingredient positions, quality, mining and refining | Reward pools, resource types and equipment outputs |
| Contracts and reputation | Mission generators, templates, property sets, factions, requirements and rewards | Locations, spawn targets, items and blueprint pools |
| Economy and loot | Shops, inventory, loot tables and cargo manifests | Item, resource, mission and world-location identifiers |
| World and locations | Starmap definitions and placements, physical container and location occurrences, terrain and planetary configuration | Starmap definitions, parent routes, contextual presets and harvest configurations |

Assign each dataset one owning domain. Check an exhaustive manifest registry of JSON Pointers
against the Schema. Each entry records its shape, row order and key type for arrays and for
`{availability, rows}` objects. Include singleton values and empty datasets so reconstruction
retains every property. Register nested collections inside singleton objects independently
when they need file boundaries, including their parent path and collection order. Keep parent
routes and child instances in the world domain. Shared text and provenance keep their namespaces
across the snapshot and can be fetched within a domain's dependency closure. Protected
`gameTexts` use independent parts. Apply `x-gameText` throughout the bundle, including inline
values such as a container's authored label.

## Selective imports

The domain is the requested scope. Its dependency closure consists of the parts that contain
the rows it actually references. A table-level dependency tells the importer where to look. A
separate, independently readable index maps typed target keys to parts and row ordinals. Shard
this index by table and key range so small imports can fetch only the ranges they need.

- Index targets by table and its documented row identity. A GUID may map to several physical
  rows. Use the occurrence qualifier where the source gives one and preserve ambiguity where
  the logical link is ambiguous. An ordinal by itself only locates bytes in its own table and
  generation.
- Distinguish links that need a target's identity from links that need its values. A contract's
  Starmap identity can resolve in the index. Load the definition when the consumer needs its
  details. For a physical location, fetch its placement part, any required parents and the
  associated source evidence. The index stores locators and keeps protected text and authored
  payloads in their owning parts.
- Route `sourceUsesRefs`, physical source references and text references through the same
  generation. Fetch referenced inventory parts, then follow the dependencies of the rows used.
  Stage resolved link targets even when domains refer to each other. A consumer that only opens
  the requested domain can report an authored link as pending until those parts arrive.

For example, importing a Crafting recipe can resolve its finished item through
`definitions.items` and its resources through `definitions.resourceTypes`. A contract that
awards from a Blueprint pool can look up the pool and fetch any required locations separately.
The existing IDs and source markers travel with each owning row. A part is the fetch unit.
An importer follows the dependencies of the actual rows it needs from that part. Following
every row in a fetched dependency part would make a narrow query load unrelated domains.
One complete bundle reconstructs the logical single-file Export.

## Referential integrity

- Prepare Catalog v3 once and partition that prepared snapshot. A separate filtered Export per
  domain would change its selection, provenance inventory and document-local identifiers. Keep
  table names, selection, availability, ordering and row data. A separate `bundleVersion`
  describes packaging. `schemaVersion` describes the logical Catalog.
- The manifest binds one generation to the source Build tuple, archive receipt, export options and
  each part's relative path, table or row range, row count, stored and decoded length and SHA-256.
  Bind each table to its total row count and assign nonoverlapping half-open row ranges that
  cover that total. Validate unique part IDs and physical row keys while preserving repeated
  authored values at distinct positions. Include publication mode, `exportHealth`, source and
  selection coverage per dataset, and the table dependency index. Bind the separately readable
  target index to the same manifest with a digest for each shard. Validate parts against their
  manifest before combining them.
- Keep GUIDs, physical Record/component ordinals, tier/slot and Loadout paths, and container
  occurrence keys. Source-use IDs are opaque and valid within their generation. Follow
  `sourceUsesRefs` from selected rows, texts and retained inventories until no additional use,
  selector, source or ancestor remains. Physical source metadata and TextForms carry their
  own evidence. Preserve the entire provenance inventory in a complete bundle, including
  observations without an incoming reference. Keep health metadata with its atom table. Preserve
  `containsEncryptedSource` and `sourceSetComplete` on each datum.
- Track download state separately from source state. An unfetched part, a Filter-excluded target,
  a dangling link and unreadable source have distinct meanings. Resolve staged parts and cyclic
  links before applying records. Stage identities in their own generation. A physical Record index
  can only resolve in that generation. Deletion requires the intended build, unfiltered selection,
  every expected part, complete source inventory and Catalog-wide health, including global blockers.
- Stage the component files at immutable generation-specific paths and publish the manifest
  last. Verify digests and reference closure before making an imported scope visible. Failure
  preserves the previous usable snapshot and its part paths.

## Transport options

| Option | Benefits | Costs |
| --- | --- | --- |
| Manifest and independent `.json.zst` parts | Selective and resumable downloads, bounded file sizes | New writer, reader and verification contract. Separate frames lose cross-part compression. |
| Stream complete JSON into a staged import | Lower consumer peak memory with the existing contract | Transfers the complete catalog. Decoder limits and data buffering still need measurement. |
| Archive containing the parts | One artifact for distribution | Selective fetch depends on its index and range support. Packing compressed parts adds little compression. |

Use manifest and parts for selective imports. Measure the current complete export first. Prototype
the world domain with shared inventories and one equipment-to-crafting join. Compare reconstructed
logical Catalog v3 with the single-file export, including row order and source closure. Test
wrong-generation parts, missing dependencies and nested evidence, overlapping or missing row ranges,
dangling and cyclic links, protected text, a global health blocker alongside a healthy domain, cancelled
publication and partial replacement. Check that an equipment-to-crafting join loads zero world
placement or terrain parts, and that resolving a single world location loads just its indexed
parts and dependencies. Measure stored and decoded bytes, generation time and peak producer and
consumer memory. Record selective bytes transferred, including indexes and dependency parts.
The current writer streams serialization from a prepared catalog.
Smaller files alone leave that producer preparation cost in place. If the prepared catalog
exceeds memory before publishing, profile source reading and materialization as their own
work. Keep those measurements distinct from the package reader and the transfer benchmark.

## System memory acceptance

Measure the peak P4KX application footprint on an available test host. The
budgets use decimal bytes.

| Operation | Peak P4KX memory | Target system capacity |
| --- | ---: | ---: |
| Individual API and SDK queries | Below 2,000,000,000 bytes (2 GB) | 16 GiB total |
| Reduced Basetool catalog generation | At most 40,000,000,000 bytes (40 GB) | 64 GiB total |
| Complete unfiltered Catalog v3 export | Below 40,000,000,000 bytes (40 GB) | 64 GiB total |

Subtract the measured peak from the target capacity to estimate the headroom
for the operating system, desktop and other processes. This measurement is
the release criterion and can run on a host with more installed memory.

Measure P4KX and any helpers that run with it. Record peak resident memory
and peak private committed bytes where available. Use the higher observed
value for the budget and identify the counters and sampling method. Also
record the exact Build and binary, host RAM, OS, CPU, baseline workload,
minimum available RAM, paging, elapsed time, process writes and scratch peak.

For cached SDK workflows, exercise cold, changed-Build and warm cases.
Verify the selected data and dependency coverage and confirm that cancellation
or failure retains the previous cache. Measure the SDK harness and record
whole-application memory separately when measuring an embedded integration.
Verify generation and import of the agreed reduced export.

Run the complete normal packaged exporter for installed LIVE and current PTU.
Each complete v3 export preserves all fields, languages, cross-domain links
and per-value origins. Use a single compressed output and verify the decoded
stream from that artifact in a separate replay, so the measured producer runs
once per Build.

The Windows AMD64 portable package at integration revision `25287d184`
completed the normal export for both installed Builds. The package was built
from merge revision `300226ceeeaf522b7d9af790e8fa3698752cf575` with Rust 1.100.0.
Its executable SHA-256 was
`b65c751e4e35e7e9fa9dedc91419af39a67dae4715f3087ea1a7b0438687db70`.
Both runs used one Rayon worker at below-normal priority, Zstandard level 3
and a fixed Unix-epoch export time.

| Build | Wall time (s) | Peak working set (B) | Peak private commit (B) | Minimum available host RAM (B) |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,236.869 | 28,416,077,824 | 29,528,719,360 | 25,586,094,080 |
| PTU `13248297` | 1,389.108 | 29,741,670,400 | 30,899,863,552 | 25,083,817,984 |

| Build | Compressed file (B) | Declared decoded size (B) | Peak temporary bytes (writer) | Process writes (B) |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,197,813,494 | 71,467,922,615 | 1,671,675,932 | 1,671,685,712 |
| PTU `13248297` | 1,245,958,540 | 74,427,393,008 | 1,772,329,634 | 1,772,339,724 |

The host ran Windows build 26300.9974 on a Ryzen 9 9950X3D with
100,573,523,968 bytes of physical memory. Windows reported the two process
lifetime peaks after exit. Host headroom and background activity were
sampled once per second with an 8 GiB reserve. System-wide page reads
increased during both exports and page writes stayed unchanged. The archive
stamps, Build manifests and executable digest were stable across both runs.

The installed mining parity checks streamed both artifacts to completion and
confirmed the recorded decoded lengths. The independent all-field provenance
replay and final integrated release-candidate measurement are separate gates.
The larger private peak leaves an estimated 37,819,613,184 bytes for the OS
and other processes on a 64 GiB host. This measures production with the
specified package. Replaying the raw stream and measuring the final release
candidate are separate acceptance checks.
[Catalog work](https://github.com/p4kx-org/p4kx/issues/1151) ·
[Release acceptance](https://github.com/p4kx-org/p4kx/issues/1116)

### LIVE package rehearsal for integration revision `54121ab3e`

The Windows AMD64 portable package built from merge revision
`23addc5e164f65a28a6f258302b30453b331edce` completed an unfiltered Normal Catalog
on unchanged LIVE `13220821`. The packaged CLI used Rust 1.100.0, one Rayon
worker at below-normal priority, Zstandard level 3 and the Unix-epoch export time.
[Native Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/45359023253/job/138324296731)

| Wall time (s) | Peak working set (B) | Peak private commit (B) | Minimum available host RAM (B) |
| ---: | ---: | ---: | ---: |
| 2,114.990 | 35,562,864,640 | 38,409,072,640 | 9,234,272,256 |

Windows reported both process lifetime peaks after exit. The larger peak leaves an
estimated 30,310,404,096 bytes for the OS and other processes on a 64 GiB system.
The measured host had 100,573,523,968 bytes of RAM and reached a minimum
commit headroom of 23,345,311,744 bytes. The host's page-read and page-write
counters increased by 434,785 and 2,821 during the run.

The Catalog contains 77,896,476,922 decoded bytes and 1,466,041,457 compressed bytes.
The writer reports 1,915,716,829 peak temporary bytes and Windows reports 1,915,726,571
process write bytes. The separate replay uses this same sealed compressed output.

The archive-free verifier replayed the sealed LIVE frame twice and checked the
84,763,855 sourced cells against its original provenance inventory. The passing
test covered 77,896,476,922 decoded bytes, 254 measured sections, 95,261 physical
sources, 120,142,831 source uses and 989 variant source-use sets in 5,536.06 s.
The PowerShell launcher failed while naming its output receipt. An independent
check verified the preserved test transcript, the signed driver and the
unchanged sealed frame and Normal receipt. Terminal replay memory and write
counters were unavailable. The producer measurements above have their own
Windows lifetime counters.

### Packaged Normal measurement on PTU 13260598

Windows AMD64 producer `93d92ca20bef8a8c3731339214a3301124ade7ba` completed
the unfiltered Normal export from the unchanged PTU `13260598` Archive.
The run used one Rayon worker at below-normal priority, Zstandard level 3 and
the Unix-epoch export time.
[Native packaged producer](https://github.com/p4kx-org/p4kx/actions/runs/45375154494/job/138382476262)

| Wall time (s) | Peak working set (B) | Peak private commit (B) | Minimum available host RAM (B) |
| ---: | ---: | ---: | ---: |
| 2,314.908 | 36,488,916,992 | 39,266,893,824 | 14,729,175,040 |

Windows reported the process lifetime peaks after exit. The larger peak leaves
an estimated 29,452,582,912 bytes for the OS and other processes on a 64 GiB
system. The measured host had 100,573,523,968 bytes of RAM and a minimum commit
headroom of 37,464,530,944 bytes. The host counted 554,038 additional page
reads and 218 additional page writes during the export.

The verified frame has 80,616,097,191 decoded bytes and 1,717,255,370 compressed
bytes. The writer reports 2,215,745,998 peak temporary bytes and Windows
reports 2,215,756,050 process write bytes. The separate replay uses this same
sealed compressed output.

The archive-free replay passed in 5,311.84 s. Two streaming passes verified
80,616,097,191 decoded bytes, 254 measured sections, 116,775 physical sources,
125,100,723 source uses, 511 variant source-use sets and 89,005,054 sourced cells.
The decoded SHA-256 was
`1a51de43ba862e2bd66e46910b4afdd1fe56847fcfd2c57b7c7ac5e1e2554978`.

The PowerShell launcher failed while naming its output receipt. Independent
verification matched the closed Rust transcript, original signed preparation
and producer receipts, driver, and complete original compressed frame. A
separate query handle retained through termination recorded 17,111,257,088 bytes
of peak private commit, 16,704,876,544 bytes of peak working set and 23,839
Windows write-transfer bytes for the replay process. The launcher produced
no terminal receipt or process exit code. The producer measurements above
have their own Windows lifetime counters.

### Packaged Normal rehearsal on LIVE 13220821 and PTU 13260598

The Windows AMD64 portable CLI from merge revision
`24c08bcbff2299b88eff84bf3f7e8f592760b99b` completed both unfiltered Normal
exports. Its source tree matches integration revision `270d86626`. Both runs
used one Rayon worker at below-normal priority, Zstandard level 3 and the
Unix-epoch export time. The executable and installed Archive stamps matched
before and after each run.
[Native Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/45478285490/job/138745091943)

| Build | Wall time (s) | Peak working set (B) | Peak private commit (B) | Minimum sampled host RAM available (B) |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,856.028 | 35,521,933,312 | 38,381,113,344 | 14,010,568,704 |
| PTU `13260598` | 2,102.871 | 36,689,035,264 | 39,081,578,496 | 13,142,003,712 |

| Build | Compressed file (B) | Measured decoded size (B) | Peak temporary bytes (writer) | Process writes (B) |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,466,921,003 | 77,928,045,838 | 1,917,192,830 | 1,917,202,572 |
| PTU `13260598` | 1,718,250,277 | 80,649,568,237 | 2,217,352,810 | 2,217,362,862 |

Windows reported both process lifetime peaks after exit. Both private peaks
meet the strict 40,000,000,000-byte producer limit on the measured host.
The independent Windows AMD64 verifier from source revision
`4dbb7572f55b2056488a4f07686db26d9b73e267` replayed both sealed frames.
Two passes checked the decoded SHA-256, structural references and 254
section inventory entries per Build.

| Build | Physical sources | Source uses | Sourced cells | Replay elapsed ms | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 95,261 | 120,213,061 | 84,837,272 | 3,784,553 | 17,111,412,736 | 16,720,453,632 |
| PTU `13260598` | 116,775 | 125,175,330 | 89,082,595 | 4,262,023 | 17,111,347,200 | 16,704,897,024 |

The final release candidate requires its own producer and replay measurements.

### Packaged Normal measurement with updated field provenance

The Windows AMD64 CLI built from merge revision `27da392284eed8c67cf58c15ea473089d6c0a20c`
completed unfiltered Normal exports on LIVE and PTU. It used an explicit Archive key file, one
worker, Zstandard level 3 and a fixed Unix-epoch export time. The executable and the installed
Archive and Build manifest matched their observations before and after each run.
[Native Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/job/138925533389)

| Build | Wall time (s) | Peak working set (B) | Peak private commit (B) |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 1,791.078 | 35,879,813,120 | 38,465,208,320 |
| PTU `13260598` | 2,070.426 | 36,745,424,896 | 39,515,660,288 |

Windows reported the lifetime memory peaks after exit. Both runs used an interactive Windows
11 Pro 26H2 session (build `26300.9974`) on an AMD Ryzen 9 9950X3D host with
100,573,523,968 bytes of physical RAM. The larger private peak leaves 29,203,816,448 bytes
on a 64 GiB system before accounting for other processes and the OS.

| Build | Host samples | Minimum available RAM (B) | Minimum commit headroom (B) | Page reads | Page writes |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,730 | 23,320,309,760 | 51,839,676,416 | 218,075 | 4 |
| PTU `13260598` | 1,995 | 20,344,823,808 | 47,874,867,200 | 49,927 | 27 |

| Build | Compressed bytes | Writer's decoded bytes | Peak temporary bytes | Process write bytes |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,469,260,866 | 78,149,434,545 | 1,919,532,693 | 1,919,542,435 |
| PTU `13260598` | 1,721,110,756 | 80,905,935,181 | 2,220,213,289 | 2,220,223,341 |

The Windows AMD64 executable SHA-256 was
`51509c2938a19b75c9717c1d09973db522f29467d57f3b0cb96412eb618a739c`.
The compressed frame SHA-256 values were
`eff6ccfcecb0eb7cdc6254d0a33ad5777f8d8f2df112851108261bdd347ff40e` for LIVE and
`7e3619c0b2055a7ce6915cab2bf10f40c32f66797c79ec2810998f3f8393d70c` for PTU.

The archive-free verifier replayed each sealed frame twice. It verified the compressed digest
before and after the run, the complete decoded byte count, v3 structure, source-use closure,
and the selected row inventories without opening the game Archive.

| Build | Physical sources | Source uses | Sourced cells | Replay elapsed ms | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 95,261 | 120,328,885 | 84,917,157 | 4,420,201 | 17,111,363,584 | 16,703,672,320 |
| PTU `13260598` | 116,775 | 125,297,240 | 89,165,995 | 4,710,955 | 17,111,736,320 | 16,721,633,280 |

The verifier executable SHA-256 was
`2cc97819308078eb8a5603c8d37b6de9b0901ca5d95e8f350288a57ccdc5d738`.
The full decoded SHA-256 values were
`ca8a18cf99249b94e81f41a4efef8b99dd48657066acc0a95ce343ef896a820a` for LIVE and
`1dc8e6f09663d3266c055cc8a8a996c6890fabbfc64faf5b6b9678b02de36e0e` for PTU.

### Packaged Full measurement on PTU 13273298

The Windows AMD64 CLI from merge `4d334e716cbc87e27525e8e095410a19103c51f5` completed
the unfiltered PTU `13273298` export with one worker and Zstandard level 3 in
4,841.461 seconds. Windows recorded a 39,515,860,992-byte private commit peak and
a 36,655,288,320-byte working set peak. The frame held 1,514,538,432 bytes and its
writer reported 80,930,456,013 decoded bytes.
[Native Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/45576709479/job/139076698399)

The replay read the retained frame, verified the compressed SHA-256 before and
after reading, and reconciled all 80,930,456,013 decoded bytes. It verified
116,947 physical sources, 125,354,936 source uses and 89,200,816 sourced cells.
Its private commit peak was 17,111,584,768 bytes and its working set peak was
16,705,392,640 bytes. The decoded SHA-256 was
`4b19edfe7dbb155612f5af02fc21eb1c19ae8582a13a571f36a97481b40e6adc`.
The producer and replay are the PTU Full baseline for this revision.

### Packaged Catalog provenance mode comparison on LIVE 13220821

The Windows AMD64 CLI from merge `e59c7410f6411302e8101f180751177dd0d6adfb`
read the same LIVE `13220821` Archive in two fresh processes. The executable
SHA-256 was `6c2e74e917908920e588cc0953ec0b73cc532b404ccd2b043d28b0b32cacfb5e`.
Both used one worker, Zstandard level 3, a fixed export time and a 12 GiB
desktop reserve on the same Windows host. MarkersOnly completed first.
An interrupted Full attempt preserved the reserve and the repeat completed
with the same settings.
[Native Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/45633605773/job/139273515249)

| Measurement | Full | MarkersOnly |
| --- | ---: | ---: |
| Compressed bytes | 1,469,191,847 | 80,376,902 |
| Decoded bytes | 78,149,430,408 | 9,131,844,670 |
| Private commit peak (B) | 38,457,364,480 | 8,765,751,296 |
| Working set peak (B) | 35,868,237,824 | 8,329,465,856 |
| Minimum available host memory (B) | 13,352,439,808 | 39,803,142,144 |
| Peak temporary output and spools (B) | 1,919,463,674 | 218,457,199 |
| Process elapsed seconds | 1,972.305 | 709.319 |

MarkersOnly reduced compressed size by 94.53% and peak private commit by
77.21% in this pair. The unfiltered Marker Catalog still used more than the
2 GB budget for selective consumers.

The archive-free replay verified each stored frame and decoded byte count.
After unwrapping the Marker envelope and excluding Full-only proof members,
both streams had 1,100,150,803 retained tokens and the same SHA-256
`555985a56721d1e5da50e9b5e14f98f36e969d320d794a3ac86ccdfaca1009ad`.
All 905,999 encrypted, 79,612,651 unencrypted and 4,060,095 unknown immediate
markers matched. The schemas exported by the same CLI contained the same 118
`x-gameText` annotations. Media assets use separate outputs.

The current Basetool upload accepts LIVE schema v2. The Marker envelope
`p4kx-catalog-markers` v1 contains the v3 values, and its compressed and decoded
sizes exceed the current 64,000,000-byte and 1,000,000,000-byte limits.
The complete Marker Catalog therefore cannot use the current upload.
The reduced consumer projection and its actual import are tracked in #1177.

### SDK provenance mode comparison on LIVE 13220821

The SDK test program built from signed revision
`fe054ccf90bb7eb114148f1c93700e44b1aef225` opened the same installed LIVE
Archive in four fresh Windows AMD64 processes with one worker each. For each
scope it ran Full first and MarkersOnly second. Both modes returned identical
values, coverage and immediate encryption markers. The installed cases had 14
unencrypted markers in the Loadout owner result and 151,556 in TagPaths.
The synthetic mode tests cover encrypted and unknown markers too.

| Scope | Rows | Full peak private bytes | Marker peak private bytes | Full source references |
| --- | ---: | ---: | ---: | ---: |
| Loadout owner | 1 | 1,091,801,088 | 1,091,735,552 | 91 |
| TagPaths | 18,961 | 1,091,801,088 | 1,091,735,552 | 1,725,098 |

Both queries stayed below 2 GB and used 65,536 fewer private bytes in Marker
mode. The Marker results contained zero source references. In this run TagPaths
took 8.86 seconds in Full and 5.45 seconds in Marker mode. The Loadout owner
query took 4.51 and 4.57 seconds, respectively. These are timings for one run
order. The query harness measured in-memory results and the full-catalogue
size is measured separately.

### Bounded resolved Loadout visitor timing on LIVE 13220821

A diagnostic harness based on signed `7ca457080` exercised the normal SDK
visitor on installed LIVE `13220821`. Both fresh Windows AMD64 processes kept
one worker and stopped at the same first 128 owners in canonical order,
including 127 emitted rows. The Marker callback counted typed rows. The Full
callback also serialized each selected row and reconciled its source uses.

| Route | Process seconds | Outside callback seconds | Callback seconds | Peak private commit (B) |
| --- | ---: | ---: | ---: | ---: |
| MarkersOnly typed census | 54.452 | 51.645 | <0.001 | 1,091,764,224 |
| Full row and source-use closure | 69.243 | 54.182 | 12.517 | 1,318,268,928 |

The first owner reached the callback in about 29 seconds in both processes.
This bounded run isolates work before and inside the callback. The all-owner
SDK refresh retains a separate elapsed-time and memory check under #1166.

## Measuring a complete export

The installed regression checks verify decoded and stored byte counts against the actual writer
output and report the corresponding size warnings. Catalog schema, references and replay are
checked at any artifact size. Verify each consumer's import with its own measured limits.

For each Build, record the full Build identity, exporter revision and hash, and archive length
and modification time before and after the export. Run the normal `p4kx catalog` writer with a
fixed export time, default text selection, `--progress-phases` and one private `.json.zst` output.
The completed writer reports `catalog storage:` on stderr. It sums the logical bytes of the
temporary row spools for container instances, locations, Entity tag declarations,
Item and Blueprint definitions, particle libraries,
contract generators, contract templates, mission broker entries, loadouts, item ports,
interactions, inventory item bounds, durability, Facility instances and weapon animation
candidates and fragment selectors. It also reports the final bytes of the publication
temporary. The spools stay
open until publication. The measurement includes open spools with no visible file name. On an
interrupted run, a dedicated scratch volume can provide sampled allocation evidence.
Capture stderr line by line to align process memory samples with preparation, health, provenance,
JSON size measurement and writing. Within input preparation, record `open-dataforge`,
`read-localization`, `index-localization` and `initialize-origins` as separate phase starts.
Within `projections`, record `resolve-loadouts`, `project-locations`, `project-missions`,
`read-mission-dependencies`, `project-mission-definitions`, `project-contract-templates`,
`project-mission-broker-entries`, `project-mission-location-templates`,
`project-contract-generators`, `project-configurations` and
`finalize-projections` as separate phase starts. Record the configuration phases `project-shops`,
`resolve-jump-operators`, `read-independent-configurations`, `project-particle-libraries`,
`project-flare-libraries`, `project-subsumption-events` and `project-weapon-animation` separately. During finalization, distinguish
`project-blueprint-tables`, `resolve-cargo-capacities`, `project-facility-loadouts`,
`project-facility-interiors` when present, `project-resource-topology` and
`project-starmap-placements`.
Pending localization keys retain per-language lookup outcomes and their source uses.
Finalizing the text registries reconstructs the text forms from the in-memory localization index.
These lookups add CPU work and require no temporary storage or additional Archive reads.
Catalog health retains the original coordinates and target identity in compact reference proofs.
It constructs the full diagnostic record when reconciliation needs to report a reference.
Clean field inspections store one optional findings pointer. An allocation holds the
diagnostic vectors only when they contain findings. Captured Record subjects share their
key with the original header receipt and clone the handle. Layout tests verify both
representations and preserve the original evidence and authority checks.

Item definitions and Entity tag declarations are compressed individually as the Record
scan produces them. The indexed writer streams each JSON row into its own checksummed
frame through fixed-size buffers and reuses the compression context. Its index keeps
the exact encoded length, compressed length and physical offset. The publisher replays
the frames in canonical GUID and Record order for each JSON pass. Replay still allocates
the input and output for one frame at a time. The weapon animation join keeps its
original sourced attachment fields in memory. It stages each edge's fragment selectors
in graph traversal order after using them to resolve that edge's candidates. The SDK
returns the same typed original graph. The Catalog replays the fragment rows in the
same graph object and accounts for spool bytes and replay errors.

An isolated Windows AMD64 comparison with identical synthetic rows and pinned libraries
measured the preparation stage in four fresh processes per workload. With two wide
rows, private commit peaked at 211.0 MB with the buffered writer and 2.4 MB with the
streaming writer, with 120–123 ms and 99–100 ms elapsed. With 40,000 small rows, private
commit peaked at 5.2 MB and 5.9 MB, with 83–91 ms and 119–124 ms elapsed. These timings
cover the indexed writer and its final sort. The packaged producer acceptance measures
the complete preparation, publication and replay separately.
Facility instances are staged in one sequential spool. Resolved Loadout occurrences precede
original room occurrences in their existing order. The producer releases each instance after
serialization. Room coverage, installed configuration rows and typed resource joins retain
their existing access paths. The spool contributes to the staged bytes reported by the writer.
The room-helper read validates the selected model, then releases its mesh levels of detail.
The retained node hierarchy and original source ranges supply the room transform.


Inventory item bounds are staged during the same scan in physical Record and Component order.
Inventory storage selections stay in memory for the capacity and facility joins.

The observed ship base reader visits selected ships in physical Record order. Other entity checks
run in parallel within each scan window. The first ship to read a shared file owns the observation.
One observed loadout resolver visits roots in stable GUID order and stages each complete row in
one sequential compressed spool. It retains only the typed Ship port and owner data needed for
crafter, facility and resource topology joins. The joins use the original attachment and name
evidence. The producer releases each tree immediately after joining its resource topology.
Resource-network link bindings occupy a second checksummed frame in the Loadout spool file, and
each table replays only its own byte range.
Each Record-defined port shares the selection evidence for its six attribute fields within
that specific occurrence. Each field retains its own original inputs and completeness. Stage and SDK tests compare the serialized
fields against their flat evidence sets in both provenance modes. Record process writes during
loadout resolution and retained private bytes on entry to location and facility-interior projection.

After each Record and ContractGenerator window and at selected projection boundaries, the
source registry packs unheld DataForge uses into compact coordinates. It keeps live handles and their original authority. A later observation
at the same coordinate reuses the original ID and evidence. The publisher streams the
sorted live and packed rows together with the same IDs, scope, role and encryption.
Each packed row uses the registered ID as its key and shares the original physical source
reference with rows from the same source allocation. The 40-byte map entry on 64-bit
targets holds the ID handle, source handle and typed coordinate with its scope,
role and encryption. The change from 48 bytes saves about 0.54 GiB of inline entry
storage at the observed PTU count of 72,126,576 rows. The Working Set and private-byte
effect require a new measurement.
Sealing moves the packed map into the immutable inventory. The normal publisher can count and
serialize the same sorted rows without copying them into a contiguous array. This storage
uses RAM and adds no provenance spool.

Record peak working set and peak private bytes separately.
Sample host commit and paging counters alongside the process write counter to distinguish process
writes from system memory pressure. Record the exit status, elapsed time, file length and decoded
byte count from the text summary. Count section and decoded bytes by streaming the output through a Zstd
decoder. Reconcile section totals and JSON framing with the writer's byte count. Measure reader
memory in a separate process. Diagnostic results and build or source changes invalidate the
complete measurements.

A normal publication check on LIVE `13165946` at `c9066f14a` refused three required
Starmap container enumeration operations and 30 separate Loot container enumeration operations.
A read-only source audit at `bfc242553` followed the original authoring routes and checked the
root and containing directories. The three Starmap selectors had no candidate in those
directories. Twelve Loot selectors shared a basename with a root Entry. Basename equality
alone does not establish a valid authored target. The verifier inspected the refusal directly
and created no Catalog file. The comparable probe on PTU `13201184` at `bfc242553`
found ten required Starmap enumerations and 37 distinct Loot enumerations. Twelve Loot
selectors shared a basename with a root Entry. The attempts establish the failure scopes
for the two Builds.

The older unfiltered LIVE trial at `bed4144d` peaked at 22.53 GiB working set and
23.31 GiB private bytes during the Record scan, then 33.09 GiB working set and
34.36 GiB private bytes during facility interior projection. It refused publication
after preparing the catalog and recording health. Producer acceptance still requires a
complete normal export with the current packaged producer on the specified producer host.

The discard-sink witness at `4c601317a` checked both installed Archives with four Rayon
threads and stable Archive stamps. It refused normal publication for each Build after health
assessment. The values below are sampled process memory in GiB on a larger host.

| Build | Record scan working set | Record scan private bytes | Peak working set | Peak private bytes | Packed source uses at health |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13165946` | 15.47 | 16.08 | 26.22 | 27.60 | 68,920,610 |
| PTU `13201184` | 16.30 | 16.95 | 28.02 | 31.73 | 72,144,536 |

LIVE reached a sampled 26.22 GiB working set during health assessment. PTU reached its
peak working set during provenance. Both sampled private-byte peaks occurred during
provenance. The first PTU provenance sample rose by 4.85 GiB in private bytes. The packed
array for 72,144,536 rows at 72 bytes each accounts for 4.84 GiB of that reserve.
The packed source-use counts grew by 17,325,165 and 17,974,970 between the Record scan
and health. The pair logged 0.756 GiB of logical process writes and produced
no Catalog file or encoder sizes.

The follow-up discard-sink witness at `0d10b5901` used the same installed Builds, four Rayon
threads and stable Archive stamps. It included the later compaction checkpoints, 48-byte
packed rows and ownership transfer at sealing. The key census was disabled.

| Build | Record scan working set | Record scan private bytes | Peak working set | Peak private bytes | Packed source uses at health |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13165946` | 13.51 | 14.10 | 21.75 | 22.72 | 68,904,364 |
| PTU `13201184` | 14.27 | 14.87 | 22.70 | 23.71 | 72,126,576 |

Both sampled peaks occurred during facility interior projection. Minimum sampled host
available RAM was 28.81 GiB for LIVE and 24.65 GiB for PTU. The pair logged 0.756 GiB of
logical process writes. Both Builds reached the normal health decision and refused publication
before serialization. Encoder sizes and the complete normal run on the producer host remain
unmeasured.

The compressed writer prepares a typed Catalog once. It first counts serialized bytes for the
frame header and then streams serialization into the encoder. A second raw file adds storage
without changing the measured decoded bytes. A comparison with raw writer timing is a separate
experiment.

For byte sizing without creating a catalog file, set `P4KX_DATA_P4K` to LIVE and
`P4KX_DATA_P4K_B` to PTU with the ordinary installed-Archive key configuration. Run the focused
installed-pair test.

```text
cargo test --release --locked -p p4kx-export --test real_archive -- --ignored --exact --nocapture real_archive_catalog_size::normal_catalog_sizes_for_installed_pair
```

The test checks the source Build and Archive stamp, measures the same encoder with a fixed time
and normal health policy, and discards the frame as it is written. Capture the exact producer
revision and binary hash separately.

The sink-only library witness also reports the channel, Build change number and producer
phase on stderr. Use those events to align process memory samples with the producer stages.
A `catalog retained:` line reports distinct registered source uses and the packed subset
at the start of `records`, `projections`, selected projection phases and `export-health`.
The inspected ledgers at each checkpoint supply the field inspection count, capacity
and reserved inline bytes.
Each inspection's nested allocations
and the source registry's own allocation footprint require separate measurements.
The witness reports decoded and encoded sizes on stdout without creating a catalog file.

```text
cargo test --release --locked -p p4kx-export --lib -- build::api::size_witness::normal_catalog_size_phases_for_installed_pair --ignored --exact --nocapture
```

Set `P4KX_CATALOG_PACKED_KEY_CENSUS=1` on the sink-only witness for the packed key count and
UTF-8 bytes at export health. The counters distinguish direct fields and typed sites, and keys
held solely by the registry or shared by a source reference. This pass can affect timing and
resident memory. Measure the producer's peak with the key census disabled.

Set `P4KX_CATALOG_SECTION_CENSUS=1` for section sizes and provenance counts in the same run.
The writer sends the finished Zstd stream through a bounded pipe. The reader checks the
encoded and decoded lengths, counts rows in both provenance inventories, and reports the exact
compact UTF-8 lengths of the top-level members and their registered section members.
Report framing separately and keep nested measurements inside their parent counts.
Source-use arrays are counted by byte length and reference occurrences. Repeated nonempty arrays
are grouped by SHA-256 fingerprint of the emitted array bytes. Their sorted, unique references
make identical arrays share a fingerprint. The measurement does not establish equality across
hash collisions.

The census keeps one counter per nonempty fingerprint and includes the decoder's use of memory
in the benchmark process. Use the sink-only run for producer-only memory measurements. Neither
mode requires another serialization pass. For atomic file publication and actual consumer import,
use the separate evidence above.

### Reconciling an existing measurement

Set `P4KX_CATALOG_MEASUREMENT_DIR` to the private directory containing the completed
normal writer receipt `receipt.private.json` and its `p4kx-catalog.json.zst` output.
Run the provenance replay as a separate process.

```text
cargo test --release --locked -p p4kx-export --test real_archive -- --ignored --exact --nocapture real_archive_catalog_size::replay::replay_completed_catalog_provenance_and_sections
```

Replay checks the measurement's matching archive stamps and the export's Build, Channel, archive
length and modification time. It requires schema v3, complete publication health and an unfiltered
selection. The two decoding passes check the receipt lengths and compare SHA-256 digests of the
decoded bytes. Replay checks source-use IDs, original physical source ancestry, localization selector
roles and per-value encryption markers against the retained inventory. It rejects complete source
sets that contain opaque coordinates.

The verifier keeps original source-use IDs in packed UTF-8 chunks. The lookup index stores
ordinals and compares the original ID bytes for every candidate. Index progress and the end of
the first decoding pass appear in the transcript. Record the verifier's process peak separately
from the producer measurement.

The report includes exact section byte lengths, provenance inventory counts and sourced-value
counts. Row counts cover `/items`, `/definitions/items/rows`, `/definitions/blueprints/rows` and
`/placements/containerInstances/rows`. Replay opens no installed Archive and creates no raw file.
Cross-domain link validation and consumer import measurements remain separate release evidence.

#### Loadout census and independent Assembly comparison

Keep the completed producer's `producer.stdout.log` beside `receipt.private.json`
and the Full Catalog frame in `P4KX_CATALOG_MEASUREMENT_DIR`. Set
`P4KX_CATALOG_REPLAY_RECEIPT` to the completed replay receipt that seals the
producer receipt and transcript and records the decoded frame SHA-256. Configure
the same installed Build with `P4KX_DATA_P4K` and its Archive key.

```text
cargo test --release --locked -p p4kx-export --test real_archive real_archive_loadouts::the_loadouts_of_a_real_archive_resolve_and_match_the_loadout_tree_of_a_ship -- --ignored --exact --nocapture --test-threads=1
```

The comparison streams the retained frame once. It holds compact owner and
attachment identities, code counts, the selected physical 100i row and one
current Loadout row. It reconciles the emitted kind count and recursive port
counts with the sealed producer transcript. Ship and Item joins use the
physical Record index and its GUID. The pinned 100i witness resolves the port
tree directly from Assembly against the matching Archive. The separate
`installed_loadout_visitor_matches_complete_catalog` test covers SDK row and
provenance parity.

The verifier at `01ae3cb78` completed both passes on the installed outputs from
producer `25287d184`. It checked the immediate origin of every sourced cell
present in each artifact and reconciled the decoded bytes with the writer receipts.

| Build | Decoded bytes | Sourced cells checked | Source uses | Peak private bytes | Process write bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 71,467,922,615 | 85,520,379 | 88,973,850 | 8,884,805,632 | 23,057 |
| PTU `13248297` | 74,427,393,008 | 89,964,616 | 94,272,938 | 9,227,853,824 | 23,260 |

Each readback took about 87 minutes. The results identify those two artifacts
and that verifier. The release candidate needs its own producer and replay receipts.

The installed SDK parity check for law, resource-quality quantization, cargo,
turret and radar configuration, resource networks and room associations shares
one streaming read per Build. Use the same measurement directory, set
`P4KX_DATA_P4K` to its Archive and `P4KX_LAW_SDK_BUILD` to its changelist.

```text
cargo test --release --locked -p p4kx-export --test real_archive -- --ignored --exact --nocapture real_archive_batched_catalog_sdk::installed_law_quality_cargo_and_resource_sdk_match_one_complete_catalog
```

It checks availability, ordered physical rows and their exact source references
across the 14 selected tables. Record peak memory for individual SDK queries
separately.
To produce the raw artifact from the same completed measurement, run the reconciliation test.

```text
cargo test --release --locked -p p4kx-export --test real_archive -- --ignored --exact --nocapture real_archive_catalog_size::artifact::reconcile_completed_catalog_artifact
```

One streaming decode produces the section and reference-set census and copies the exact
UTF-8 bytes to `p4kx-catalog.json` in that directory. Publication requires the encoded
and decoded lengths to agree with the writer receipt. An existing raw file is preserved.
The installed Archive is unnecessary for this check.

### Completed PTU 13284307 replay

The packaged Windows AMD64 producer from merge `eada15a2` completed an
unfiltered Normal Full export in 2,296.843 s, using one worker and Zstandard
level 3. Its native lifetime peaks were 36,286,316,544 B private commit and
33,867,112,448 B working set. Both stayed below the 40,000,000,000 B application
ceiling. The completed frame was 1,596,847,563 B. The producer SHA-256 was
`aa3103eb4c39c4a6f483550170984b845786c2d15bfb007875f186aed7a07694`. [Native PTU producer](https://github.com/p4kx-org/p4kx/actions/runs/45811044734/artifacts/15116366395)

The optimized verifier at `9db4a8766` replayed the sealed frame in
4,880.338 s with one worker. It verified the input seals before and after
the run, while the installed Archive remained closed. The compressed frame
SHA-256 was `8bae446e2de13c56f9c848cae5e2fcd6015c06e9d69ebb73aa679a6815f7d280`.
Both passes decoded 84,336,679,622 B with SHA-256
`c1e5b201e85ce2608ae0ebf6464f1cae7f1a66cb3b031ab8f3562cb609fb1b0a`.
The verifier binary SHA-256 was
`746aa923163d8993195912808257f47efce7cadcbb86939f788a7ff8542c6c5b`.

| Replay inventory | Count |
| --- | ---: |
| Physical sources | 116,628 |
| Source uses | 133,034,573 |
| Variant source-use sets | 513 |
| Sourced cells | 96,392,635 |
| Items and item definitions | 24,509 each |
| Blueprint definitions | 1,692 |
| Container instances | 229,728 |

The section report contains 254 measured members. Its 35 top-level members
and 37 framing bytes account for the decoded length. The `/provenance` object
used 33,548,202,851 B, including 33,403,459,131 B under `/provenance/uses`.
`/loadouts` used 19,435,567,420 B and `/placements` used 3,538,770,689 B.
These are value bytes inside the decoded document.

The replay's native lifetime peaks were 8,714,493,952 B private commit and
8,651,968,512 B working set. Minimum sampled host availability was
39,446,003,712 B physical and 56,382,038,016 B commit headroom, above the
respective 12 GiB and 16 GiB reserves. The two earlier host-reserve stops
retain their separate measurements. [Producer and replay measurements](catalog-resource-optimization.md#what-the-measurements-establish)

### Local Windows AMD64 production from signed `84e0a9ca9`

The release-profile executable from signed revision
`84e0a9ca95ca03da3cae281e24240be9377c7ea5` completed Normal Full exports
with the entire catalog scope and default languages on installed LIVE and PTU.
Each used one worker and Zstandard level 3, with 12 GiB of physical availability
and 16 GiB of commit headroom reserved for the host.

| Build | Producer time | Private commit peak | Working-set peak | Compressed file | Producer decoded count |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 2,182.683 s | 35,245,895,680 B | 32,805,855,232 B | 1,576,271,368 B | 95,109,379,589 B |
| PTU `13284307` | 2,445.397 s | 36,299,784,192 B | 33,525,100,544 B | 1,625,070,001 B | 98,173,166,243 B |

Both processes exited successfully. Windows supplied the lifetime peaks through
`K32GetProcessMemoryInfo`. All four peaks were below the 40,000,000,000 B
producer limit. The writer temporary peak was 2,358,013,506 B on LIVE and
2,466,879,589 B on PTU. Row spools accounted for 781,742,138 B and
841,809,588 B respectively.

The host ran Windows 11 Pro 26H2 build 26300.9974 on a Ryzen 9 9950X3D with
32 logical processors and 100,573,523,968 B of RAM. The samples cover the
producer lifetime. The 64 GiB headroom estimate subtracts the larger process
peak from 64 GiB before accounting for the OS and other applications.

| Build | Available before launch | Minimum available RAM | Minimum commit headroom | Estimated 64 GiB headroom | Page read delta | Page write delta | Process writes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 57,574,219,776 B | 23,526,182,912 B | 39,062,331,392 B | 33,473,581,056 B | 1,186,848 | 50 | 2,358,023,306 B |
| PTU `13284307` | 57,781,686,272 B | 20,213,252,096 B | 37,800,472,576 B | 32,419,692,544 B | 347,415 | 51 | 2,466,889,700 B |

The page counters are host totals. The measurement did not instrument
desktop responsiveness.

The before/after executable and Archive stamps agreed. The executable SHA-256
was `d08628363068e0ef672f39430dd8a9c23d09de98ba233ab75853eeb398f30bb8`.
The sealed LIVE frame SHA-256 was
`59d7bb9ce387693b737089efca0e84137b6b4c86f3b85c46512357534546ce5b`.
The sealed PTU frame SHA-256 was
`a9056680c56fd94017b3b512a554a601977dafdf4be194e0b4f8eb7c2db88ac4`.
#### Offline LIVE replay

The optimized verifier from the same signed revision replayed the sealed LIVE
frame in 6,619.026 s with one worker. Both passes decoded 95,109,379,589 B with
SHA-256 `dbd96c2d9fbe7c328367c143f5db89056eab9c13c9be707235718222f0e9a223`.
The verifier confirmed the compressed frame hash after the replay and left the
installed Archive closed. Its binary SHA-256 was
`a7d90528bd267b98823076568bf82f1a08d9f06a3b342fd2dbd358b147fd33f9`.

| Verified LIVE inventory | Count |
| --- | ---: |
| Physical sources | 95,261 |
| Source uses | 127,623,482 |
| Variant source-use sets | 989 |
| Sourced cells | 93,497,114 |
| Items and item definitions | 23,685 each |
| Blueprint definitions | 1,634 |
| Container instances | 196,706 |

The verifier reached 8,552,742,912 B private commit and 8,464,003,072 B working
set. Minimum host availability was 28,468,948,992 B of physical memory and
48,151,416,832 B of commit headroom.

#### Offline PTU replay

The same optimized verifier replayed the sealed PTU frame in 6,723.383 s
with one worker and left the installed Archive closed. Both passes decoded
98,173,166,243 B with SHA-256
`da0338196446000d40eb33b57158c119bbbd176c2c5d31e1ebe6ad03e09036dd`.
The compressed frame hash matched the producer seal after the replay.

| Verified PTU inventory | Count |
| --- | ---: |
| Physical sources | 116,628 |
| Source uses | 133,254,383 |
| Variant source-use sets | 513 |
| Sourced cells | 98,388,081 |
| Items and item definitions | 24,509 each |
| Blueprint definitions | 1,692 |
| Container instances | 229,728 |

The verifier reached 8,727,654,400 B private commit and 8,664,952,832 B working
set. Minimum host availability was 25,365,000,192 B of physical memory and
45,997,916,160 B of commit headroom. These local producer and replay
measurements bind to the signed source revision above. The packaged release
candidate requires its own producer and replay measurements.

### Packaged Normal Full measurement on 9499f7d58

The Windows AMD64 CLI from the Release producer tested merge
`8e2ab5df97cf7c08bd6378606ed232930875586e`. Its verified executable SHA-256
is `2842f28976d0fefbf72546a388362b36e240d7d3efc9f6ff70594ed53dd4ca2b`.
The run selected one worker, Normal Full coverage, the default languages
and Zstandard level 3. The Windows Installer consumer has its own test.
[Native Windows producer](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/job/140537108090) ·
[Packaged producer artifact](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/artifacts/15204943084)

| Build | Elapsed (s) | Peak private commit (bytes) | Peak working set (bytes) | Compressed frame (bytes) | Producer decoded count (bytes) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 2,624.272 | 35,377,819,648 | 32,591,794,176 | 1,576,280,717 | 95,109,379,589 |
| PTU 13284307 | 2,932.659 | 36,296,839,168 | 33,681,752,064 | 1,625,070,804 | 98,173,166,243 |

The interactive Windows 11 Pro 26H2 host (build `26300.9974`) had an AMD Ryzen 9
9950X3D, 32 logical processors and 100,573,523,968 B of RAM. The packaged
binary used Rust 1.100.0. Interactive desktop latency remains unmeasured.

Both producers exited 0. Each Archive stamp and binary digest remained
stable. Windows lifetime counters kept both peaks below decimal 40 GB.
The 64 GiB headroom estimate subtracts the greater process peak before OS
and background workload. Paging is measured across the host.

| Build | Available RAM before launch (bytes) | Host commit headroom before launch (bytes) | Minimum physical RAM available (bytes) | Minimum host commit headroom (bytes) | Estimated 64 GiB headroom (bytes) | Host page reads | Host page writes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 53,853,392,896 | 75,989,966,848 | 17,661,386,752 | 37,267,369,984 | 33,341,657,088 | 817,200 | 53 |
| PTU 13284307 | 51,693,539,328 | 73,356,611,584 | 18,904,772,608 | 39,197,872,128 | 32,422,637,568 | 1,030,917 | 0 |

| Build | Process logical writes (bytes) | Staged row spools (bytes) | Exact writer temporary peak (bytes) |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 2,358,032,612 | 781,742,138 | 2,358,022,855 |
| PTU 13284307 | 2,466,890,460 | 841,809,588 | 2,466,880,392 |

| Build | Compressed frame SHA-256 | Producer receipt SHA-256 |
| --- | --- | --- |
| LIVE 13220821 | `447f8805ca5fdeafa5ef0b6f9af74bf4c7d21db60874fe50880c9cf5c88e0041` | `b6dbec62b1f72447d55e7a5b5feae9c81d4c31633b45f31663af036ca451a340` |
| PTU 13284307 | `25e43ed28c3e603606cbe58f68933fb5bb1c1a28dd5a0e8132fb1c2f5689623c` | `5fa5adc674e9cff54f8f485fc6e0cae9f40a1c76cb630cf5ef2ac263b08ae827` |

### Packaged LIVE Full readback

The separate signed verifier from `84e0a9ca95ca03da3cae281e24240be9377c7ea5`
replayed the packaged LIVE 13220821 frame with one worker and kept the
installed Archive closed. The sealed replay binding matches 29 verifier,
source-accounting and wire-contract files across the two revisions.
Both passes decoded 95,109,379,589 B with SHA-256
`a432f1fa95399837d0cec40d1dbb205aaaa6a7244afe98d13e1ca38934e5c998`.
The final compressed frame hash matches the producer seal.

| Verified LIVE inventory | Count |
| --- | ---: |
| Physical sources | 95,261 |
| Source uses | 127,623,482 |
| Variant source-use sets | 989 |
| Sourced cells | 93,497,114 |
| Items and item definitions | 23,685 each |
| Blueprint definitions | 1,634 |
| Container instances | 196,706 |
| Counted document sections | 254 |

The verifier exited 0 in 6,078.746 s, with 8,551,821,312 B peak private commit,
8,463,880,192 B peak working set and 23,964 B of process write transfers.
Minimum host availability was 41,197,506,560 B physical memory and
61,723,824,128 B commit headroom. A guarded one-job synthetic compilation
shared the host during the readback. The terminal receipt SHA-256 is
`eb72449baf43783075f6676cb86f304f12187b6d39690657d1108350c49cd90b`.

### Packaged PTU Full readback

The same independent verifier replayed the packaged PTU 13284307 frame
with one worker and kept the installed Archive closed. Both passes
verified 98,173,166,243 decoded bytes with SHA-256
`6b0e94358ad66f58c5f56ba4239624490b4d83e05b29ce4450ee31e4ba9c7f2b`.
The compressed frame hash matched the producer seal after replay.

| Verified PTU inventory | Count |
| --- | ---: |
| Physical sources | 116,628 |
| Source uses | 133,254,383 |
| Variant source-use sets | 513 |
| Sourced cells | 98,388,081 |
| Items and item definitions | 24,509 each |
| Blueprint definitions | 1,692 |
| Container instances | 229,728 |
| Counted document sections | 254 |

The verifier exited 0 in 6,346.079 s. Peak private commit was
8,727,318,528 B, peak working set was 8,664,616,960 B and process write
transfers were 24,172 B. Minimum host availability was 38,635,184,128 B
physical memory and 58,139,856,896 B commit headroom. Guarded synthetic
compilation shared the host during part of the replay.

The PTU terminal receipt SHA-256 is
`6aeb71a97d01ec97f9511450dc4aa2ae53af0a57c765bd5702c142b9f8f330af`.
The paired terminal receipt binds both producer frames and both completed
readbacks. Its SHA-256 is
`4c86d9dc8463682ce6054c9880b2ed825a2c400364699489464bd8d3650f3bde`.

### Packaged Normal Full production on f4fabc04d

The Windows AMD64 producer in Release run 46566489977 tested merge
`891044b501f39c4ad9e7f1d048d566c5b1a7656a`. The portable executable's
SHA-256 was `1e3d1ee84ac8f6dcad97b95766572ef225cb0ad2719e795020ce6a958ea445d3`.
Both runs used Normal Full, the default language selection, one worker
and Zstandard level 3. They ran sequentially on an AMD Ryzen 9 9950X3D
host with 32 logical processors, 100,573,523,968 B of RAM and Windows 11
26H2 build `26300.10075`. Desktop responsiveness was unmeasured.
[Native package producer](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/job/142366900239) ·
[Packaged binary](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15450987799)

| Build | Elapsed (s) | Peak private commit (bytes) | Peak working set (bytes) | Compressed frame (bytes) | Producer decoded count (bytes) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 1,981.160 | 35,784,028,160 | 33,246,908,416 | 1,582,260,279 | 95,691,830,204 |
| PTU 13284307 | 2,357.247 | 36,713,590,784 | 34,264,125,440 | 1,631,051,022 | 98,758,185,282 |

Both producers exited 0 with stable Archive stamps and executable hashes.
Windows lifetime counters placed both process peaks below decimal 40 GB.
The 64 GiB estimate subtracts the greater process peak before accounting
for the OS and background workloads. Page counters cover the whole host.

| Build | Available RAM at launch (bytes) | System commit headroom at launch (bytes) | Minimum available RAM (bytes) | Minimum system commit headroom (bytes) | Estimated 64 GiB headroom (bytes) | Host page reads | Host page writes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 55,344,070,656 | 75,379,359,744 | 23,623,081,984 | 40,904,110,080 | 32,935,448,576 | 933,569 | 50 |
| PTU 13284307 | 60,662,325,248 | 77,372,534,784 | 25,147,244,544 | 40,675,971,072 | 32,005,885,952 | 700,097 | 14 |

| Build | Process logical writes (bytes) | Staged row spools (bytes) | Exact writer temporary peak (bytes) |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 2,371,716,111 | 789,446,071 | 2,371,706,350 |
| PTU 13284307 | 2,479,902,837 | 848,841,743 | 2,479,892,765 |

| Build | Compressed frame SHA-256 | Producer receipt SHA-256 |
| --- | --- | --- |
| LIVE 13220821 | `bd9ab8bbb65aaeab16c1f392026462af9954e58044fe32efdf500215be25b98c` | `723cd52fd058e75b02435238bf8b85bc614e71146ea80e8b92c321e5f9f6bb28` |
| PTU 13284307 | `f55caa12e7ca934cfe32ca305d6368c345850a1cf6f320c34ec5027c0e6bdaf9` | `ab389465dcd24663904a64df453d1a4f9077bf07d068ba203c8678cf1cdd18de` |

The decoded byte counts come from the producer receipts.
These two historical receipts do not establish independent replay. The
[paired producer measurements](#paired-producer-measurements-on-live-13220821-and-ptu-13359551)
include replay of the identified Full frames.

### Packaged Normal Full attempt on PTU 13320575

The packaged Windows AMD64 CLI came from Release run `46605527714` at
merge `ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a`. Its binary SHA-256 was
`a6ac38e51608e576f0fa1fc4ec197fbd44fcf3163a14d83c3c858fcb4427f5a0`.
The attempt used all eleven default languages, one worker and Zstandard
level 3. Available host RAM at admission was 37,094,010,880 B.
[Native package producer](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/job/142497648949) ·
[Packaged binary](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15469468415)

The measurement stopped after 867.392 s in Loadout resolution when available
host RAM reached 12,804,755,456 B against the 12 GiB desktop reserve.
System commit headroom was 26,743,668,736 B at that sample. The observed
Windows peaks were 24,128,294,912 B private commit and 22,993,838,080 B working
set. The application ceiling remained 40,000,000,000 B. The stop left no
published frame. These process peaks cover the observed interval.
The attempt receipt SHA-256 is
`255e7153e7cfe2bdc5ced0b62a83aa752da3b41adb87c8be8a9b9154bb36dac7`.

### Completed Normal Full production on PTU 13320575

The same exact packaged producer completed a second run with 48,892,428,288 B
of physical memory initially available. The Archive stamp and published
binary hash were stable. The observed minimum was 17,791,938,560 B of available
physical memory and 23,210,496,000 B of system commit headroom.

| Elapsed (s) | Peak private bytes | Peak working-set bytes | Compressed bytes | Producer decoded bytes |
| ---: | ---: | ---: | ---: | ---: |
| 2,551.888 | 36,794,204,160 | 34,025,476,096 | 1,628,460,459 | 98,561,009,383 |

The producer exited 0 below the decimal 40 GB process limit. The estimated
remaining capacity for a 64 GiB host is 31,925,272,576 B before other workloads.
There were 848,502,009 B of staged row spools, 2,476,962,468 B of exact peak
writer temporary storage and 2,476,972,589 B of logical process writes.

The compressed frame SHA-256 is
`82d8f89ac35cee7fddd2254b1a4b036a3f40c5a3ae58f2299d9ccea0d90a2fc9`.
The measurement receipt SHA-256 is
`ab87b7922d045f8d012b5bf405608c0dc6fca148070edc63c7c6352a212fb3b6`.
The decoded byte count is the producer measurement. Independent readback
is a separate gate.


### Packaged Normal Full attempt on LIVE 13220821

The matching packaged Windows AMD64 producer from merge
`ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a` started with 47,714,816,000 B of
available physical memory. It stopped before publication in
`project-facility-interiors` after 1,709.833 s. At the final sample the host
had 11,843,272,704 B of available physical memory and 24,783,056,896 B of
system commit headroom. The physical memory measurement triggered the
12 GiB desktop reserve.

The observed process peaks were 35,911,827,456 B private commit and
33,046,192,128 B working set. The process working set stayed near 32.8 GB
during the last samples while available host memory fell. Host counters
cover the whole desktop. These peaks describe the sampled interval.
This stopped attempt produced no LIVE frame for independent readback.

The stopped attempt receipt SHA-256 is
`917e93b1f907081ade4772c55cd0ed0ab46b3a31d30d6a6295b4f5d15913dfc7`.

### Independent readback on PTU 13320575

The Windows AMD64 Release verifier from
`2f96f9714df44c2e7d27eacc5872292dc5a4fd8f` read the retained frame without
opening the Archive. Both passes decoded 98,561,009,383 B and agreed on the
SHA-256 `3dc8e87f75a3a13155de7d82db3de6e462ec1147096ab8fccd038986d1f67124`.
The encoded frame SHA-256 matched before and after the replay.

The first pass enumerated 254 sections, 116,721 physical sources and
133,268,319 source uses. These uses are references to original contributions,
including multiple uses of each physical source. The second pass checked
98,610,447 sourced cells against the indexed inventory. The verifier exited 0
in 1,906.328 s and peaked at 8,728,363,008 B of private commit and
8,663,224,320 B of working set. Its input was the full retained Catalog.

Replay receipt SHA-256
`5b4c3afcde529ec1aca4e898a2293cf976ef8ebbdf4b5a1aa3cfb4e70e8051f4`.

### Packaged Normal Full production on PTU 13329268

The native Windows AMD64 portable package from merge
`f02d20e15ee01d8c1a2fd513f61e495709ec17d6` processed the complete installed
PTU `13329268` Archive in Normal mode with Full provenance, the default
language set, one Rayon worker and Zstandard level 3. The Build manifest
reports internal version `5.0.203.25460`. The Archive stamp and producer
binary hash were stable. The producer's final exit code was 0.

| Elapsed (s) | Peak private bytes | Peak working-set bytes | Compressed bytes | Producer decoded bytes |
| ---: | ---: | ---: | ---: | ---: |
| 2,428.178 | 36,800,397,312 | 34,031,857,664 | 1,623,906,219 | 98,565,305,345 |

The Ryzen 9 9950X3D host ran Windows 11 Pro 26H2 (26300.10075) with
100,573,523,968 B total physical memory. Available physical memory started
at 54,697,631,744 B and reached a minimum of 22,070,919,168 B. System
commit headroom started at 81,019,740,160 B and reached a minimum of
44,148,305,920 B. Whole-host paging counters increased by 166,012 page
reads, 121 page writes, 2,396,065 pages in and 15,196 pages out. The
measurement did not instrument desktop responsiveness.

The process passed the strict decimal 40 GB limit. Its observed private
commit peak leaves an estimated 31,919,079,424 B for the system and other
workloads on a 64 GiB host. Staged row spools used 847,651,708 B. Peak
writer temporary storage was 2,471,557,927 B, and logical process writes
were 2,471,568,042 B.

The compressed frame SHA-256 is
`b1c85d73574184916526b070f8f34825907dc6aa71074b27055abe9d14522c95`.
The measurement receipt SHA-256 is
`aff3a8652828da886d8d796db5789937f6789b3ffa3064a1b39c9e7d47a53c85`.
The producer CLI SHA-256 is
`89aacf7c8a87494676541a224120df3557788ced018bf1c22fb2cd0a38c45573`.
The independent replay below confirmed this decoded count.
[Native package](https://github.com/p4kx-org/p4kx/actions/runs/46818543523/artifacts/15576578773)

### Independent readback on PTU 13329268

The optimized native Windows AMD64 verifier from
`c632c7013cb4226cdafb4ad70ac508d1c4a228c3` read the retained frame without
opening the Archive. Both passes decoded 98,565,305,345 B and agreed on
SHA-256 `ee7d9ae9326fe22a77d6b6a34ba0e3efb000b72aa6c25c434918c4a224c0dbf4`.
The compressed frame SHA-256 matched before and after the replay.

The first pass enumerated 254 sections, 116,721 physical sources and
133,279,413 source uses. Each use retains the contribution of an indexed
source to an exported value. The second pass checked 98,614,410 sourced
cells against the inventory and reconciled 24,513 items and item definitions,
1,693 Blueprint definitions and 228,542 container instances.

The verifier exited 0 in 1,740.069 s. Its peak was 8,728,322,048 B private
commit and 8,662,687,744 B working set. Its input was the full retained Catalog.
The replay receipt SHA-256 is
`8439d450ea4a259ef8d7d1150a7cff89c1991b3f6f9c3579e7d1b386ca6572cd`.

### Completed packaged Normal Full producer on PTU 13340069

The Windows AMD64 package from run `47158125878`, artifact `15756538643`,
completed the unfiltered default-language export on PTU `13340069`. The
package used merge `e78d7e64e9884cbd37ed6fdc1ca4c3bbbeb1dd47` of integration
head `f52047773`. Normal mode with full provenance, one Rayon worker and
Zstandard level 3 took 1,825.368 s and exited with code zero.

| Measurement | Bytes |
| --- | ---: |
| Windows lifetime peak private commit | 37,123,436,544 |
| Windows lifetime peak working set | 35,941,163,008 |
| Margin below the 40,000,000,000 B private ceiling | 2,876,563,456 |
| Minimum available host memory across 1,754 samples | 23,860,588,544 |
| Minimum host commit headroom | 51,305,418,752 |
| Sealed row spools | 850,966,124 |
| Published Zstandard frame | 1,677,077,291 |
| Combined temporary storage reported by the producer | 2,528,043,415 |
| Decoded JSON | 104,598,269,098 |

The host had 100,573,523,968 B of physical memory. Subtracting peak private
commit from 64 GiB leaves 31,596,040,192 B before other uses. That is an
estimate for a smaller host.

The retained frame matches SHA-256
`33676b3f3e671ae1c520c4bc448ea91b539d08932c5904ad3ba340de6aff055d`.
The producer receipt SHA-256 is
`b878c6a982a3c73c1fad5246d49bf33f6d00b7746d7d07a83726ba2f4ebfea70`.
The batch summary SHA-256 is
`f99aaef16cb9015190ee9f97efde4330e02edbe566773270e8f0ccbff4e9f07c`.

This run establishes producer completion and memory usage for this package.
Independent replay and release acceptance require matching inputs and revision.

### Packaged Normal Full attempt on PTU 13340069

The native Windows AMD64 v0.5.0 package at merge
`b485647384281cb9ccd7237f5a085741e07bf8b3` opened the initial PTU `13340069`
delivery in Normal Full mode with the default language set, one Rayon worker and
Zstandard level 3. The measurement stopped the producer after 886.725 s
when private commit exceeded the strict 40,000,000,000 B ceiling. The
observed Windows lifetime peaks were 41,312,870,400 B private commit and
36,837,289,984 B working set. At the final sample the host still had
18,801,283,072 B physical memory available. The run did not publish a
Catalog.

The producer entered `resolve-loadouts` at 19,421,052,928 B of private
commit. Its cumulative writes reached 618,862,865 B and stayed level for
the last 164 seconds as private commit grew from approximately 23.41 GB to
41.31 GB. The preceding PTU `13329268` producer entered the same phase at
approximately 19.29 GB and reached 33.94 GB within that phase. The measurements
used different producer revisions and installed Builds.

This phase also covered crafter-host joins, vehicle default mount aggregation,
Ship and Item variant surveys, and the next provenance compaction. Progress
reports now give each operation its own boundary. The original observation
does not identify the allocation among those operations.

The stopped run's receipt SHA-256 is
`85a3c669fa9fd7982fa59ade72116ea2c74fc49fa5a0771524a9f4304dd8874d`.
[Native package](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/artifacts/15696445647)

### Packaged Normal Full attempt on LIVE 13220821

The same native AMD64 v0.5.0 package used the same producer settings in an
independent LIVE run. After 831.629 s the monitor stopped it at the private
memory ceiling during `resolve-loadouts`. The Windows lifetime peaks
were 40,175,079,424 B private commit and 36,217,925,632 B working set.
Process writes plateaued at 588,803,525 B before the sustained rise in
private memory. The stop left no complete Catalog.

The stopped run's receipt SHA-256 is
`3a411cdd8ffb86f05362f3a17b7e5beecc182f8bc89a5920607d5148097245cc`.

### Reusing a selected vehicle XML file

A marker query can read many coordinates from one selected vehicle document.
P4KX checks the original file operation on every access. Within that selection
and input frame it reuses the checked file scopes and directory path after the
first successful read. Each payload still supplies its own coordinate, role
and completeness. Another input frame performs its own checks. Failed reads
can be retried. The selection owns the cached binding and releases it with
the selection.

Full provenance registers both the path and payload each time. This keeps
each streamed batch self-contained when the previous batch has been drained.
The public query signatures and returned fields are unchanged.

On Windows AMD64 the installed single-Build marker workload compared
`ceb9de4ca` with `e32cd3958`. Both used Rust 1.100.0, optimization level 2,
64 codegen units, no LTO or debug information, eight Rayon workers and an
owner window of 32. Each process started with an empty consumer cache.
The OS file cache stayed active. LIVE times are medians of three processes
per revision in alternating order. PTU is a single comparison. Memory shows
the largest process peaks rounded up to decimal MB.

| Build and schedule | Ship seconds | Nine-query seconds | Private MB | Working set MB |
| --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 serial | 18.934 → 15.359 | 79.267 → 80.867 | 1,225 → 1,225 | 1,206 → 1,204 |
| LIVE 13220821 overlap | 19.617 → 15.087 | 48.299 → 43.767 | 1,428 → 1,487 | 1,442 → 1,500 |
| PTU 13340069 serial | 18.745 → 14.141 | 82.707 → 77.789 | 1,241 → 1,247 | 1,236 → 1,241 |

All 14 processes matched the independent same-Build row counts, ordered
digests for nine queries and final cache digest. Serial LIVE totals ranged
from 79.245 to 80.624 s and from 75.307 to 81.205 s. They show no consistent
total gain. Overlap totals ranged from 46.955 to 48.548 s and from 43.688
to 44.464 s. The median fell by 9.4% with about 59 MB more private memory
at peak. The [overlap schedule](#overlapping-independent-sdk-queries)
starts Loadouts after index construction. Applications that join after
visiting can have a different critical path.

### Starting Loadouts before the indices are ready

A separate timing harness used the same compiler, worker count, owner window
and Builds as the XML comparison. Open and parse one session. Start the
ordered all-owner visitor immediately alongside two branches. One reads Ships,
Manufacturers and all Item definitions in order. The other reads Contract
summaries, mission locations, reputation and rewards. Hash each borrowed row
in the callback. Retain its physical owner key and row presence for the join.
Wait for all three branches, match owners, then read mining locations. Check
coverage and the Archive stamp before publishing the cache digest.

Each Build had one serial control excluded from the medians and three fresh timed processes
per revision, rotating the starting revision. The control recomputed the
original interleaved Loadout digest and a split digest for deferred joins.
All 20 processes matched their Build's independent counts, ordered digests
for nine queries and split cache digest. Times are medians in seconds for each
phase. Join and total times start at opening and end at the join or cache
publication. The latter excludes a separate
on-demand check. Peak private memory and working set are maxima in decimal MB,
rounded up. Application indices and file writes are outside this comparison.

| Build | Revision | Ships | Join | Nine queries (range) | Private MB | Working set MB |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| LIVE | `ceb9de4ca` | 22.673 | 34.517 | 45.170 (43.812–46.137) | 1,542 | 1,555 |
| LIVE | `e32cd3958` | 17.279 | 33.205 | 43.911 (41.620–44.324) | 1,598 | 1,597 |
| LIVE | `0f6ccb9b3` | 17.298 | 34.046 | 44.641 (40.892–44.669) | 1,590 | 1,595 |
| PTU | `ceb9de4ca` | 23.012 | 36.657 | 47.862 (47.056–48.679) | 1,579 | 1,594 |
| PTU | `e32cd3958` | 16.907 | 31.265 | 42.500 (41.976–42.856) | 1,635 | 1,649 |
| PTU | `0f6ccb9b3` | 17.135 | 32.122 | 43.295 (42.427–45.443) | 1,627 | 1,641 |

Reusing the selection speeds up Ships on both Builds. Other work overlaps
that gain. From first to last revision the PTU median fell by 4.567 s (9.5%).
The LIVE ranges overlap and the median fell by only 0.529 s (1.2%).
Both final private peaks rose by about 48 MB. The last revision derives
the payload scope from the checked file binding, avoiding a second directory
observation. These runs show no additional elapsed-time gain for that step.

### Reading mining locations before the join

For a single cache publication, run the mining query on the Contract branch
immediately after reputation and rewards. The index and Loadout visitor can
continue while mining runs. Join every branch, check coverage and the Archive
stamp, then publish in the original order. This needs no extra worker. If the
application already reads mining there, the saving is already included.

A separate comparison used the immediate visitor above, one executable built
with `0f6ccb9b3` and the same settings. Only the mining call moved. Each Build
had three alternating pairs of fresh processes. The starting order reversed
between Builds. All 12 matched the independent same-Build counts, ordered
digests and cache digest. Compare within this table. It includes neither the
embedding application's storage nor its UI.

| Build | Mining starts | Nine queries, median seconds (range) | Index branch seconds | Visitor seconds | Private MB | Working set MB |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | After join | 42.746 (41.402–43.638) | 31.107 | 29.873 | 1,601 | 1,603 |
| LIVE 13220821 | After reputation | 34.902 (34.726–34.912) | 33.844 | 32.420 | 1,589 | 1,603 |
| PTU 13340069 | After join | 44.813 (44.359–45.296) | 32.533 | 31.817 | 1,624 | 1,636 |
| PTU 13340069 | After reputation | 36.959 (35.631–37.231) | 35.858 | 35.105 | 1,626 | 1,642 |

The earlier mining call saved 18.4% on LIVE and 17.5% on PTU. Both individual
equipment branches took longer. Their medians measure overlapping intervals.
For the earliest possible slot display, defer mining until both are ready.
Memory columns show the largest process peaks rounded up to decimal MB.

### Port coordinates and Contract inspection

Two experiments aimed to reduce the work per Record. The first borrowed port
and header coordinates during marker queries. The second also indexed Contract
fields during inspection, which required deferring some errors to preserve
their order. Neither change earned its extra complexity in the measured workload.

On LIVE 13220821, three rotating rounds ran the nine SDK queries sequentially
in fresh Windows AMD64 processes with marker output, eight Rayon workers and a
32-owner Loadout window. The OS cache stayed warm. Times are medians in seconds.
Private memory is the largest process peak, rounded up to decimal MB.

| Revision | Loadouts | Contracts | Total (range) | Private GB |
| --- | ---: | ---: | ---: | ---: |
| Reference `01ea77d51` | 29.908 | 17.109 | 99.197 (99.147–101.582) | 1.231 |
| Borrow coordinates `ff2b87d48` | 30.769 | 17.071 | 100.435 (98.926–102.436) | 1.227 |
| Also index during inspection `fc4b6f531` | 30.218 | 17.493 | 100.165 (99.752–101.210) | 1.228 |

All nine runs matched the independent reference for each query's row count
and ordered digest and for the combined cache digest. The ranges overlap.
The implementation retains the simpler readers. This sequence excludes the
standalone Crafting call and uses a different schedule from concurrent refreshes.

### Standalone Crafting query

`read_crafting(&forge, None, None)` searches every Record for placements of
selected reward pools. The direct reader keeps the matches and the information
needed to warn about unreadable Records. The Catalog also inspects the fields
of those Records and keeps an accounting ledger. Constructing that ledger
inside the direct search was expensive because the caller discards it.

The table compares `4da76c4ee` with `47e766d5a` on Windows AMD64, Ryzen 9
9950X3D, Rust 1.100.0, optimization level 2, 64 codegen units and LTO off.
Each cell reports three fresh processes per revision in alternating order
with the OS file cache retained. Times cover the call only, after parsing and
before result verification. Peaks include opening, parsing and verification.
GB uses decimal bytes.

| Build | Rayon threads | Earlier median (range), s | Revised median (range), s | Peak private GB, earlier → revised | Peak working set GB, earlier → revised |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 1 | 22.925 (22.894–22.942) | 10.809 (10.661–10.989) | 1.612 → 1.092 | 1.572 → 1.021 |
| LIVE 13220821 | 8 | 4.958 (4.946–5.092) | 2.193 (2.021–2.351) | 1.645 → 1.092 | 1.610 → 1.021 |
| LIVE 13220821 | 32 | 2.227 (2.168–2.300) | 1.056 (0.949–1.089) | 1.675 → 1.092 | 1.644 → 1.024 |
| PTU 13340069 | 32 | 2.146 (2.137–2.158) | 0.860 (0.851–0.881) | 1.728 → 1.116 | 1.699 → 1.031 |

Memory figures round up to the next MB. Across all 24 processes, ordered
section fingerprints, counts and the additional floating-point bit checks
matched within each Build. The fingerprints use the same compiler's Rust debug
representation and serve only this comparison. LIVE returned 1,634 Blueprints,
176 pools and 1,056 reward sources. PTU returned 1,693, 221 and 1,129.
Neither Build produced warnings or failures. Synthetic tests exercise unreadable
Records, duplicates, ordering across chunk sizes and cancellation.

To repeat the timing, configure the installed Archive and key, set
`RAYON_NUM_THREADS` before starting the process, and run the ignored
test below. It prints the active pool width and aggregate counts.

```powershell
cargo test --locked --release -p p4kx-export --test real_archive real_archive_crafting_details::times_the_crafting_phase_of_a_real_archive -- --ignored --exact --nocapture
```

Measure peak memory in a fresh process. Use the packaged producer separately
for the complete Catalog. A host application can call the reader inside its
own Rayon pool. Check the active width at that call site when comparing times.
These measurements cover two development revisions of the direct reader.
Application refreshes and the 0.4.2 implementation need separate comparisons.

### Packaged Normal Full completion on LIVE 13220821

The native AMD64 package from Actions run `47099511976`, artifact `15721342002`,
completed the unfiltered LIVE export in 3,012.822 s. The producer used all
default languages, Full provenance, one Rayon worker at below-normal process priority, Zstandard
level 3 and the Unix epoch as export time. The package came from merge
`f050ea67770c69099abd5ed7bc11101703e44aa6`, with the same tree as
`4da76c4ee5d32903de953fb144f2e32da7e3a58f`. These results apply to that tree.

| Measurement | Bytes |
| --- | ---: |
| Windows lifetime peak private commit | 37,768,134,656 |
| Windows lifetime peak working set | 35,481,341,952 |
| Estimated space left on 64 GiB using the larger peak | 30,951,342,080 |
| Process writes | 2,383,413,362 |
| Staged rows | 792,836,727 |
| Peak temporary storage including publication | 2,383,403,338 |
| Published frame | 1,590,566,611 |
| Declared JSON length | 101,656,554,697 |

The final Windows process counters include peaks between the one-second
samples. The cumulative private peak rose from 22,799,052,800 B after Ship
variants to 29,904,871,424 B during Item variants. It reached the overall
peak while writing JSON. The intermediate phases each include data retained
from earlier phases. The Loadout phase covered 997 samples, Item variants 156,
facility interiors 279, JSON measurement 85 and JSON writing 560.

The interactive Windows 26H2 host (26300.10075, Ryzen 9 9950X3D, 32 logical
processors) reported 100,573,523,968 B physical RAM. Available RAM started at
52,490,280,960 B and reached a minimum of 19,090,681,856 B. System commit
started at 71,839,174,656 B against a limit of 153,186,873,344 B. Minimum
commit headroom was 43,649,040,384 B. System page input rose by 9,192,661
pages and output by 12,278 pages. Combined page file use rose from 285 to
300 MiB. These host counters include other processes and mapped file reads.
Desktop responsiveness was unobserved.

| Identity | SHA-256 |
| --- | --- |
| LIVE manifest | `8892a1fdce254ca29c5127c90e071f3a4193dd0e4ad5ba8f63bdaacab5e69846` |
| CLI executable | `6143924a0caf68188d1d85e42ac55eda39fef8b7d3319ba201c218c8bcf1e889` |
| Producer receipt | `2d5e34de4ddaae40d33ae95ee3d27ad4decdf3bdf179e1e89215b5e8e363e1fb` |
| Published frame | `09deedd3cb696ef65eccda34ad18301405920659081b2135706afac1812575ee` |
| Decoded JSON | `294e563a1896d7124df5a2d9827d162e9a6d0c34feabeb370e146ccf573311ab` |
| Replay executable | `0fb9ba8ad062dcdd7dd6f9f97a2a8a284742232fbf867b3ebad4aa06cc601fa3` |
| Replay receipt | `fb01d63290a5ef0ffef86b58107c31a2766f70bdbdc5f1c048703b723e90d44b` |

The independent verifier streamed the published frame twice without opening
the Archive. Both passes agreed on the declared length and decoded digest.
The replay reconciled 255 sections, 95,261 physical sources, 129,434,631 source
uses, 989 variant source sets and 95,637,503 sourced cells. It checked 23,685
Items against their definitions, 1,634 Blueprint definitions and 196,706
container instances. The verifier exited 0 after 2,446.700 s. This separate
offline verification peaked at 8,640,086,016 B private commit and
8,562,712,576 B working set.

### Same-package Full exports on LIVE and PTU

The [paired measurements](https://github.com/p4kx-org/p4kx/issues/1151#issuecomment-7399229967)
use one Windows AMD64 executable from [run 47222990481](https://github.com/p4kx-org/p4kx/actions/runs/47222990481),
artifact `15784234028`. The package used merge `18dd16a0db94f397e6825523b3f7f1b65f117c1a`
for integration head `2e0f35090`. The CLI SHA-256 is
`23b73a7c3221278752552ec657e9a22218ba7a20f3533c7f87dc03bfb62f083d`.

Both producers used Normal mode without filters, all default languages, Full provenance,
one Rayon worker, below-normal process priority, export time zero and Zstandard level 3. Each published frame
matches the earlier digest for that Build. The independent reader checked the decoded
stream without reopening the Archive. A physical source can contribute to many values.

| Measurement | LIVE 13220821 | PTU 13340069 |
| --- | ---: | ---: |
| Producer seconds | 1,826.112 | 1,976.410 |
| Peak private commit (B) | 35,874,009,088 | 37,125,734,400 |
| Peak working set (B) | 34,713,296,896 | 35,928,129,536 |
| Space left on 64 GiB after the larger process peak (GiB, estimated) | 30.59 | 29.42 |
| Logical process writes (B) | 2,383,413,393 | 2,528,053,780 |
| Peak temporary storage including publication (B) | 2,383,403,338 | 2,528,043,415 |
| Published frame (B) | 1,590,566,611 | 1,677,077,291 |
| Decoded JSON (B) | 101,656,554,697 | 104,598,269,098 |
| Physical sources | 95,261 | 116,721 |
| Source uses | 129,434,631 | 135,331,923 |
| Independent replay seconds | 1,946.624 | 2,125.691 |
| Replay peak private commit (B) | 8,639,848,448 | 8,830,672,896 |

The host had 100,573,523,968 B of physical RAM. Available RAM stayed above 22 GB
throughout both exports. Windows and other applications share the estimated space
on a 64 GiB host. The linked report records host load, paging and the frame, decoded
stream and receipt digests. Reconcile the final release package separately.

### Marker and Full profiles on the same package

The two [Full exports](#same-package-full-exports-on-live-and-ptu) also have matching
marker exports. Each pair used the same executable, Build, settings and fixed timestamp.
An independent streaming comparison removed the profile envelope and proof fields,
then compared the remaining ordered tokens. Values, states and immediate encryption
markers matched on both Builds. The default schema matched the explicit marker schema.
Both profiles retained the same 118 game-text and 57 game-media schema annotations.

| Marker export | LIVE 13220821 | PTU 13340069 |
| --- | ---: | ---: |
| Generation seconds | 495.733 | 511.649 |
| Peak private commit (B) | 8,118,185,984 | 8,430,333,952 |
| Published frame (B) | 83,448,907 | 92,496,776 |
| Decoded JSON (B) | 10,139,959,036 | 10,677,348,611 |
| Compared tokens | 1,229,548,226 | 1,291,420,511 |
| Encrypted (`true`) | 1,491,588 | 1,496,929 |
| Plain (`false`) | 89,149,340 | 93,032,947 |
| Unknown (`null`) | 4,658,175 | 5,802,780 |

On these Builds the marker producer used about 77% less peak private memory and
finished in about a quarter of the Full generation time. Its compressed output was
about 95% smaller. The decoded documents still exceed the reduced import size limit.
These process peaks describe entire catalog exports. Individual SDK queries have
their own measurements and budget.

The comparison establishes equality of retained fields on these inputs. Field coverage
also depends on the [carrier tests](https://github.com/p4kx-org/p4kx/issues/1125#complete-carrier-routing).
The comparison receipt digests are
`79510b0c9f2a0bc23f7e0e2b2d0d4fbd8214601b68ba430e0fb73f976a7b4593` for LIVE and
`a087c30a50849ca211751934a474ad3f3e7638017f37f9f4ebdf11d31d811f54` for PTU.

A separate check of the required variant decision on every Item and Ship found
24,718 decisions on LIVE and 25,556 on PTU. All satisfy the marker schema's
unreadable-state restriction. Neither Build exercised that state, so the
[marker regression test](../crates/p4kx-export/tests/catalog_schema/marker_profile.rs)
checks true, false and null on synthetic unreadable decisions. The schema correction
changes validation only. The standalone Full schema is unchanged.

### Field coverage and profile parity on PTU 13350365

The [Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/47320090029/artifacts/15838790278)
used merge `4784012e0b619f33031ec3d139a626dc418f193d` with the same tree as
`48d26ceaf`. The CLI SHA-256 was
`ab04a286cadfe83b7c411666657d23da55ff86d3bf0351601e7d7f0ae2cae8ef`.
Both Builds used this executable for the complete Normal catalog and its marker
counterpart. The 40 GB limit applies to each producer. Measure selective SDK
calls separately against their 2 GB limit.

| Measurement | LIVE 13220821 | PTU 13350365 |
| --- | ---: | ---: |
| Full generation (s) | 1,551.804 | 2,069.754 |
| Marker generation (s) | 503.617 | 537.430 |
| Full peak private commit (B) | 36,053,770,240 | 37,356,089,344 |
| Marker peak private commit (B) | 8,123,719,680 | 8,448,045,056 |
| Full frame (B) | 1,599,086,362 | 1,692,093,579 |
| Marker frame (B) | 84,132,101 | 93,234,784 |
| Decoded Full JSON (B) | 102,455,184,255 | 105,455,813,679 |
| Decoded marker JSON (B) | 10,212,614,525 | 10,757,512,106 |
| Physical sources | 95,261 | 118,157 |
| Source uses | 129,712,556 | 135,665,622 |
| Replay (s) | 1,990.864 | 1,980.877 |
| Replay peak private commit (B) | 8,652,869,632 | 8,850,440,192 |
| Ordered tokens compared | 1,237,492,741 | 1,300,209,110 |
| Encrypted | 1,498,690 | 1,503,799 |
| Plain | 89,576,735 | 93,512,701 |
| Unknown | 4,981,345 | 6,159,241 |
| Variant decisions | 24,718 | 25,555 |

Independent replay checked the Full document on each Build. A source counts
once in the physical source table and can contribute to many field values.
After removal of the profile envelope and provenance, both streams matched
token for token, including field states and all three encryption marker values.
Both schemas marked 118 game-text fields and 57 game-media fields. The variant
check covered every Item and Ship. Synthetic tests also exercise unreadable
decisions.

| SHA-256 | LIVE 13220821 | PTU 13350365 |
| --- | --- | --- |
| Full frame | `4c6bf5a855b5e5ae89a7ec6dfb4b12073d43356ec97fbf1a2eddd06fa037441b` | `4a7fb5c56bc4e7d0a60e553ae62519a39900a35edb88201bd3f0617e6cfc3a26` |
| Marker frame | `274ea08916be2b6af07b9747faea51ffaabdca436271f95bc722368bbdb2cc9d` | `c622833a26640b4d8de045276ca467f0c2a9a5caf7025eeb76d8eaa5c1e9143e` |
| Common ordered tokens | `5c50796c503adb799e9eeb2da2c84f7691c6849a57cdce0d7fc32f766aff3d68` | `165e414457325db794ddc80fe9b1b9e17b8b23c7a26713f766b8efadda783ef1` |
| Independent replay receipt | `93a63ac4d38a68bd2bd367fc249b9bfbcf41061538b9a22013c30705b13fb622` | `a4c859cc8265e1dd7cf3c94d16a3e7bdadb8a272c164c0cfc789a8bae079405b` |
| Profile comparison receipt | `162701dc3139e7d16637d792e0744d3f413a98ceb00e9d0650c8320940757b4c` | `77589f1e25e850e425133ea4a0cbcaf7a32bcc22b2835545e510830f2daf92bf` |

The [carrier registry](https://github.com/p4kx-org/p4kx/issues/1125#complete-carrier-routing)
covers 45 families. Including the seven checks below, 139 mappings refer to
132 distinct passing tests. The inventory digest is
`310ff5305de442dccc7aa0db2cbf07caeea9344549073d092dfcf3222d7b1270`.
Compared with `162c870fc`, 15 entries refer to changed code in 14 files.
The Full schema adds `ContractEntry.fieldOrigins`,
`LocalContractGeneratorSource.handlerIndexOrigin` and `Ship.runningGearOrigins`.
The marker profile carries the immediate encryption state for the corresponding
values.

| Additional scope | Where to verify contributions |
| --- | --- |
| Contract terms and standings | [Field origins](../crates/p4kx-export/src/mission_contract_origins.rs), [standing](../crates/p4kx-export/src/mission_standing.rs) and [handler configuration](../crates/p4kx-export/src/local_contract_generator_configuration.rs) distinguish selected inputs and inherited values. |
| Reduced contract fields | [Projection](../crates/p4kx-export/src/reduced_basetool/contracts.rs) and [title schema](../crates/p4kx-export/src/reduced_basetool/schema_mission_titles.rs) retain field markers. |
| Completion groups | [Nested slots](../crates/p4kx-export/src/mission_completion.rs) and [selection](../crates/p4kx-export/src/mission_intro_requirements.rs) keep exclusions separate from intro grants. |
| Vehicle running gear | [Assembly evidence](../crates/p4kx-assembly/src/vehicle/running_gear_evidence.rs) and [catalog fields](../crates/p4kx-export/src/loadout_ledger/running_gear.rs) retain effective values and contributing patches. |
| Harvest placement | [Selection](../crates/p4kx-export/src/harvest_placement_query.rs) and [reading](../crates/p4kx-export/src/harvest_placement_read.rs) stop at the last consulted selector. |
| Navigation | [Navigation points](../crates/p4kx-export/src/starmap_nav_point.rs) preserve keyed routes and ambiguity. |
| Facility panels | [Facility declarations](../crates/p4kx-export/src/catalog_facility.rs) distinguish panel values from attachment candidates. |

### Shared installed SDK parity replay

`installed_mining_turret_and_profiles_match_one_complete_catalog` prepares the
Mining, Turret Health and client profile source comparisons and reads one
complete Normal Full frame. Each domain keeps its own ordered row, availability
and source checks. The shared capture reads the selected Mining routes and
localization entries, both profile document roles and the Turret Health table.
Frame validation requires the exact installed Build, the producer revision,
complete Normal scope, the declared decoded byte length and end of input.

Set `P4KX_CATALOG_MEASUREMENT_DIR` to the matching complete producer and
`P4KX_BATCHED_CATALOG_PRODUCER_REVISION` to its full commit SHA. Use the existing
Archive and key environment. The small prefix preflight checks input binding.
For isolated client profile memory, run
`installed_profile_documents_sdk_cold_all` in a separate process with the
expected `P4KX_NEW_SDK_BUILD`. A shared parity replay and a cold SDK query have
separate lifetime memory measurements.

The signed Windows AMD64 release verifier from `3919dd871` matched the
complete Normal Full frame on installed PTU `13329268`, with producer
`f02d20e15ee01d8c1a2fd513f61e495709ec17d6`. The replay matched 494 logical
Mining locations, 478 Turret Health rows and both client profile documents.
It verified 341,316 source uses and three physical sources across the Turret
and profile projections. The independent single SDK query matched both
client profile documents and verified 3,128 uses of two physical sources.

| PTU witness | Time (s) | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: |
| Shared Full Catalog comparison of the three routes | 655.009 | 3,924,193,280 | 3,732,512,768 |
| Isolated cold client profile SDK query | 0.698 | 973,746,176 | 975,314,944 |

The shared comparison is a producer-artifact replay combined with several
SDK routes. The isolated query supplies the client-profile SDK memory
measurement. The private verified replay receipt SHA-256 was
`07fc74293de61557819d8b03f74f0934e79b019117e1da7c970e60f2924edad6`.

The same signed verifier matched the complete retained Normal Full frame on
installed LIVE `13220821`, with producer
`891044b501f39c4ad9e7f1d048d566c5b1a7656a`. The two-route replay matched
489 logical Mining locations and both client profile documents. Both the
replay and the isolated profile query verified 2,914 profile source uses
and two physical sources.

| LIVE witness | Time (s) | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: |
| Shared Full Catalog comparison of Mining and client profiles | 618.840 | 1,864,470,528 | 1,729,503,232 |
| Isolated cold client profile SDK query | 0.521 | 953,315,328 | 955,052,032 |

The replay receipt SHA-256 was
`be1538fb2ead74b3a1b46eae8dd88b12cfb10dc6f4a7ae1c655018ad31545787`.
