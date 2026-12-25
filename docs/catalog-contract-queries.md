# Selective canonical Contract queries

The archive-bound `CatalogQuerySession` and its reusable `ParsedCatalogQueries` view expose
`with_contracts(selection, cancel, callback)`. One-shot `with_contracts` and
`with_contracts_from` wrappers are available from `p4kx_export::catalog_queries`. The `_from`
form checks that the decoded Entry belongs to the opened Archive. Publish consumer-owned cache
changes only after the outer query returns successfully; cancellation and Archive freshness are
checked by the same session contract as other domain queries.

## Location queries of a known physical owner

Use `catalog_queries::contract_locations::with_contract_location_queries`, its
`_from` form, or the method on a session or parsed view to inspect a Generator,
Contract Template or Mission Broker Record. `ContractLocationSelection::owner(index)`
returns the distinct normalized `/contractLocationQueries` rows stated by the
selected Record. Generators use handler, contract and sub-contract overrides. Templates
and Brokers use their root properties and the Catalog's admitted objective properties.
`ContractLocationSelection::content(index, guid)` keeps one
canonical content GUID and every matching original occurrence within that Record.
The GUID is calculated from the query operands. To read by GUID the SDK evaluates
candidate location properties in that owner. It opens tag ancestry only when an
original tag reference needs it. Contract summaries, spawn pools, localization
and other mission owners are outside the read scope.

Each occurrence retains its original value ordinal and sourced content GUID.
The snapshot identifies the Build, physical Record and original owner GUID. Cache physical indices with their Build. A duplicate
owner GUID can have different declarations at another physical index. The public query
reports the effective encryption and completeness of the content calculation. Its source
inventory is empty. The Catalog producer can retain detailed original inputs.

Inspect `coverage`, `failures` and `owner_guid` before using an empty result as
evidence of absence. A positive occurrence establishes the selected owner's
declaration. Global Catalog admission, shadowing between Broker Records, and
inherited template declarations on a resolved contract are separate queries.
Use `with_contract` for the effective locations of a contract or sub-contract.

For many owners use `visit_contract_location_queries(batch, cancel, visit)` on
the session or parsed view. The free functions take the Archive first and the
`_from` variant also takes its decoded Entry. Import the batch selector, visit summary and the
free functions from `catalog_queries::contract_locations`.

- `ContractLocationBatch::All` visits physical Record order. It includes
  directly selectable development leftovers, empty owners and unreadable
  headers that might belong to a mission family. It skips unrelated Records.
- `ContractLocationBatch::CatalogTemplates` visits Contract Templates in
  physical order using the same admission rules as the full Template context.
  It includes empty owners and possibly matching unreadable headers. It skips
  Generators, Brokers and development leftovers. Availability covers only
  the Contract Template family. The visitor reads location declarations
  without projecting other spawn pools or looking up localized text.
- `ContractLocationBatch::Selected(&requests)` delivers one snapshot per
  `ContractLocationSelection`, preserving request order, duplicates, missing
  indices and per-owner content filters.
- The callback borrows one `ContractLocationSnapshot` at a time. Check its
  coverage and failures before interpreting missing content. The visit shares
  one lazily built tag ancestry survey. Only owners that request it report
  `tag_ancestry_surveyed` and any failures from that survey.
- The terminal `ContractLocationVisitSummary` counts callbacks, rows, physical
  occurrences and callbacks needing ancestry. Counts include repeated
  selections. Distinct query GUIDs can recur across owners. Commit staged
  consumer output only after success, including the final Archive check.

On a parsed view, `parsed.values_only().with_contract_location_queries` and
`parsed.values_only().visit_contract_location_queries` use the same selectors
and owner admission rules. The single-owner callback receives an owned
`ContractLocationValues`. A batch callback borrows one at a time and the
visit returns `ContractLocationValueSummary` with the same delivery totals in
`counts`. Its `evidence` is `unassessed` even for an empty batch.
Each `ContractLocationValueOccurrence`
pairs the original `value_ordinal` with the plain `query_guid` of its row.
Repeated occurrences keep their distinct ordinals.

Check `selection` for unreadable headers or bodies and `failures` for
property or tag errors. An owner that requests a cached tag survey receives
the same survey failures as the first requester. Each result reports
`evidence` as `unassessed`. The query omits field attribution, the source
inventory and dependency assessment. Empty diagnostics cannot establish
complete dependencies or unencrypted inputs. Use the checked methods when
you need those assessments.

On the two measured Builds the checked batch read every owner in under three seconds.
See the [paired timings and memory bounds](catalog-sdk-comparisons.md#batch-and-individual-mission-location-reads).
A session that detects an Archive change stops delivering snapshots even if the
original Build file is restored. Open a new session and retry before publishing.

For a comparison across all physical owners, follow the
[installed comparison and separate SDK run](catalog-sdk-comparisons.md#contract-location-queries-by-physical-owner).

For the batched comparison, run
`installed_contract_location_visit_matches_verified_markers` on the same Build
in a separate fresh process with the same
`P4KX_CONTRACT_LOCATION_MARKER_EXPECTED`. The verifier checks physical order
and reconstructs the sealed direct digest by family using per-owner hashes.
It checks summary counts, original slots, marker values and omissions against
that proof. Compare the separate `contractLocationTagDemand` count and digest
from both current runs to verify the same requesting indices. This supplemental
observation leaves the sealed digest unchanged. Measure elapsed time and private
peak for both processes including the harness. The verifier also reads source
headers and hashes the results, so these timings include comparison work.

The ignored `contract_location_queries_match_installed_physical_values` test reads
one positive owner per family from `P4KX_DATA_P4K`. Set `P4KX_CONTRACT_LOCATION_OWNER`
to repeat one physical case. An optional `P4KX_CONTRACT_LOCATION_EXPECTED_ROWS`
JSONL file of canonical `contractLocationQueries` rows from the same Build adds
a full row comparison for each selected content GUID.

On LIVE 13220821 the three sampled physical owners (Broker 14, Generator 1335,
Template 1362) matched their source property ordinals, count and condition shape,
query flags and encryption markers. Every emitted row matched its content GUID
in the retained 4,009-row MarkersOnly Catalog produced at `149878f5`. The
Windows debug test used 1,091,473,408 bytes peak private commit in 8.55 seconds,
including Archive opening, independent source reads and the reference comparison.

The [complete owner comparison](catalog-sdk-comparisons.md#installed-sdk-comparisons-for-facilities-mission-locations-and-texts)
checks all three families on LIVE and PTU, including directly selectable leftovers.

## Root selection and dependency scope

`CatalogRecordSelection::Guid` selects every admitted physical `ContractGenerator` Record with
that owner GUID. `RecordIndex` selects one physical owner. These are Generator identities;
they are not the logical contract `id` or sub-contract `id`. `All` returns the canonical complete
Contract and mission-title projections in ordinary Catalog order. Raw source-only and development
owners remain individually accessible through `with_contract_generators`.

`with_contract(ContractKey::new(contract_guid, sub_contract_guid), cancel, callback)` selects
one exact logical identity instead. The one-shot and `_from` forms are exported alongside
`with_contracts`. `None` selects only the parent row; `Some(sub_guid)` selects only that
sub-contract under the supplied parent. The native input key is separate from the sourced output
identity and the physical Generator GUID. The result contains zero or one canonical row and its
paired mission-title row. Every physical owner of the exact pair remains eligible until the shared
whole-owner validation and global duplicate selection finish; an invalid earlier candidate cannot
hide a later valid owner. Shadow coverage is restricted to that exact logical pair.

A narrow query reads the source dependency closure required by the selected roots:

- Forward-linked Contract templates, mission types, organisations, rewards, mission items,
  localities, brokers, faction names and starmap name/type facets use the existing canonical
  constructors and duplicate-candidate policies. Every physical candidate under a required nominal
  GUID remains eligible; mission-item text identity retains its exact physical Record index.
- A source-only survey of Generator owners finds relevant outside-root intro grants, logical-ID
  contenders and property-set aliases. It does not run their unrelated sibling projectors or the
  projectors of unrelated Generator owners.
- Related Generator owners pass the shared whole-Generator Contract transaction before they can
  supply a positive grant or a duplicate contender. An invalid unrelated entry in that owner
  prevents its entire derived contribution, as in the canonical producer.
- Canonical property alias handling and global logical duplicate ordering run before root output
  filtering. `coverage.shadowedCandidates` identifies selected rows replaced by a winning outside
  owner. Dependency-only rows do not become selected output rows.

This scope is independent of the complete producer's existing path Filter. A filtered producer
run is not used as the narrow query implementation. It could omit a needed outside intro and
produce a misleading empty join.

## Result and typed traversal

`ContractSnapshot.rows` contains canonical `ContractEntry` rows. `mission_titles` contains the
paired titles and descriptions with the same physical `ContractOccurrence`. `generators` and
`dependency_generators` contain original source definitions in the logical result's closure;
source-only owners without an admitted logical row are queried with `with_contract_generators`.

`mission_property_sets`, `ship_spawns`, `npc_spawns`, `entity_spawns` and `location_queries`
retain canonical typed dependency data and their stable identifiers. Owner selections retain their selected physical owners' authored property sets, including source
declarations not selected by a runtime layering decision. Exact logical-key selections retain only
the effective property sets linked by their returned row. Their reverse alias and intro selection
uses that row's own effective set links and requirements, so another row's intro provider does not
become a validation dependency. Canonical conflicting aliases stay quarantined with explicit diagnostics.
Spawn tables may include other declarations in an admitted complete source transaction. Consumers
join them using the ordinary pool and query GUIDs; they need not recompute stable identifiers.
The SDK pool arrays are scoped to reached Generator transactions and their admitted dependencies.
The complete Catalog also includes independently admitted Template and Broker property pools.
Read authored operands from the selected Generator's original arena. Each sourced cell carries
its read state and encryption marker. The content-addressed ship and entity descriptions and location queries carry
their normalized values directly.

All exported nested data has a public typed view: layered facts, cooldowns, rewards, hauling
alternatives, scoped-location filters, investigation clues and names, owner-local references,
property options, spawn groups and title token outcomes. `MissionPropertyText.published()` returns
the protected text cell after the canonical publication step. `ContractOccurrence` exposes its
physical owner and original arena value references; `GeneratorDefinition.source()` exposes the
shared original ordered typed arena. A consumer can follow the derived row to its exact source
without serializing either value.

`public_names` and `game_texts` contain referenced canonical text rows. Each sourced value carries its
immediate encryption marker. The public snapshot's `source_inventory` is empty. For per-field
source-use references, generate a Full Catalog for the same Build. The query preserves the
requested language policy. `available_languages` lists only payloads actually available and read. A selection without an
admitted logical contract does not open localization or world/media payloads. Contract place
joins use only starmap name/type facets; container placement, SOC scenes and world coordinates
are separate domain queries.

Detailed Contract queries and summaries read the Tag graph for path resolution. They
retain dependency diagnostics, including skipped duplicates and dangling edges, and
skip building the separate Tag declaration and path tables. Request `with_tag_paths`
or `with_tag_declarations` when you also need those rows.

## Contract summaries

`with_contract_summaries(selection, cancel, callback)` and
`with_contract_summary(ContractKey, cancel, callback)` on both session views return the same
canonical winner and ordering for each selected parent or sub-contract. The one-shot functions
of the same names and their suffix forms with `_from` are exported from
`p4kx_export::catalog_queries`. The suffix forms verify that the decoded Entry belongs
to the Archive. Reuse a parsed view for a refresh that makes several queries.

Each summary contains
its original logical IDs, physical Generator record index, debug name, blueprint and successful
fixed rewards, giver faction, offered locations, sharing, cooldowns and their source layers,
buy-in, reacceptance after abandoning or failing, authored location-query links, reputation gains
and protected localized title and description. The result includes the shared authored
location-query rows, protected text lookups and coverage. Blueprint rewards link to their
original pool IDs. Runtime results of location rules are outside this Archive query.

`item_reward_results` preserves the ordered links in the selected result block.
Use `snapshot.item_reward(row, link)` to read each resolved link's entity reference,
amount, outcome flags and delivery settings. The compact snapshot and the board
snapshot each include one typed row per referenced physical occurrence in
`item_rewards`. The table retains separate occurrences even if their settings match.
Use `with_contract_generators` when you need the original value arena for a linked
notification or another raw source field.

Read `field_origins` on the summary or the detailed contract base for plain
fields. In JSON, look up the relative pointer in `fieldOrigins`. For example,
`/notForRelease` and `/handlerNotForRelease` describe separate flags.
`/standingRequirements` describes list membership. For the sharing condition
on its first row use `/standingRequirements/0/includePrerequisiteWhenSharing`.
The marker describes the contributing inputs even when the field is null.
Keep an unknown encryption marker distinct from an unencrypted input.
Fields that already return a sourced value keep their marker on that value.

On a local generator configuration, `handler_index_origin()` gives the origin
of the selected physical slot. Its JSON path is `source.handlerIndexOrigin`.

Use `completion_requirements` in both views for the [authored tag groups](catalog.md).
An exclusion-only group can restrict an offer even when the positive intro join
is empty. Keep the handler, contract and sub-contract conditions separate.
The board snapshot borrows the same summary rows.

`hauling_orders` retains the detailed projection's ordered alternatives and
source layers. In Rust, the three SCU quantities are `Option<serde_json::Number>`.
Read fractions with `as_f64()` and exact integers with `as_i64()` or `as_u64()`.
`None` represents an absent or non-finite quantity. A `max_scu` of 0 and a
`max_container_size` of -1 mean no limit. Follow `property_set_guids` to the shared `location_sets`
for Generator overrides. A string-hash slot exposes `string_options`, including
weights, dependencies and protected display-name references. Match the authored
token even when the variable name is empty. A localized ship-size hint, the
quantity to transport and the maximum container size answer separate questions.
The Archive cannot establish which option a server selected.

Each hauling order carries a `fieldOrigins` map (`field_origins` in Rust).
Look up the JSON Pointer relative to that order, for example
`/requirements/0/options/0/0/maxContainerSize`. The indices follow the emitted
alternatives. The marker applies to that quantity and the inputs that selected
it. A sibling quantity, another declaration with the same name or an encrypted
localized title cannot supply its marker. `source` identifies the winning
layer. Full catalog provenance additionally records the physical inputs.
Array markers describe membership, including empty alternatives.

Both property views keep scalar values unchanged. Read `fieldOrigins` by JSON
Pointer relative to the object holding the map. Declaration entries cover
`/variable`, `/token` and `/valueType`. For a string hash the detailed declaration
also marks `/value/type` and the `/value/options` array. The summary exposes that
array at `/stringOptions`. A null array member has its own indexed entry.

Each string option carries its own map for `/value`, `/textId`, `/weighting`,
`/debugForceChooseThisOption` and the shape of `/dependentProperties`. Dependency
value arrays and null links have individual entries. Array markers describe the
declaration and its shape only. Follow a non-null link to its individual entries
such as `/dependentProperties/0/property/variable` or
`/dependentProperties/0/values/0/location`. Full retains the original pointer and
the specific Record header, instance steps or variable used for each field.
Unresolved links mark the stored pointer coordinates and diagnostic when present.
Their null target fields describe the failed resolution. They provide no evidence
about another owner's contents. Keep the protected `displayName`
reference and its localized text markers separate from the authored token.

The SDK and marker catalog expose `containsEncryptedSource` on each entry. Full
adds the original source uses and their completeness. Equal physical aliases
compare by authored payload and retain the selected occurrence's evidence.

`notForRelease` and `workInProgress` copy the parent contract's flags for both parent
and sub-contract rows, with `null` for an absent flag. The SDK returns the same
canonical rows regardless of these flags. The enclosing handler has independent
`handlerNotForRelease` and `handlerWorkInProgress` flags. A consumer hiding development
content can exclude a row when any of these four flags is explicitly true. Missing flags
stay unknown. This filter alone cannot establish that the server offers a contract.

Within one Build, use `sourceRecordIndex` and the zero-based `handlerIndex` to address
the original Generator array slot. Null slots count. The separate `sourceHandler`
points into that record's value arena. Retain the parent and optional sub-contract
GUIDs for logical identity.

The detailed, compact and board snapshots expose `local_generators` once per linked
handler with local settings. In Rust call `local_generator(row)` on the snapshot. In
JSON match `source.recordIndex` and `source.handlerIndex` to
the summary indices. Read the authored parent-location tag conditions, faction
identity restrictions and sourced enum states there. The separate Generator facets
query also covers handlers whose contracts did not survive selection.

Use [board candidates](catalog-sdk.md#static-board-candidates) or
`p4kx catalog board-candidates Data.p4k --json` to join board tabs and summaries.
Resolve [scoped location overrides](scoped-locations.md) within that same snapshot.
Board membership, rank limits and location requirements describe candidates.
Only a running server can confirm which offers are currently available.

`missionBoardAvailability` and `localGeneratorScope` preserve the original nonempty
handler enum names. A missing or unreadable value remains null. Check the separate layered
`hideInMobiGlas` decision for visibility. The explicit handler `faction` is the
Career tab join key. The inferred `giverFaction` can come from other evidence.
`templatePreShowObjectives` copies the referenced template's display setting.
`hasCalculatedRewardOnSuccess` identifies a calculated success result separately
from fixed payouts. An absent result list or an undecidable success flag gives null
unless another entry explicitly confirms the reward. The selected list follows
the entry's nonempty sub-contract results, falling back to its parent.

Use [scoped locations](scoped-locations.md) for the linked override arrays, their
variable references and the distinction between a candidate and a live assignment.

For each successful reputation gain, P4KX follows the reward GUID to an
`SReputationRewardAmount` in any folder. The mission reward folder also
admits other source types. Full contracts, summaries and board candidates
use the same selection. Preserve an absent amount separately from an
explicit zero. A change to a referenced reward can affect many contracts,
so refresh cached contract rows when their reward definitions change.

The parent contract's standing bounds use `minStandingGuid` and `maxStandingGuid`.
`standingRequirements` retains the authored reputation prerequisites at the handler, contract and
sub-contract levels, in that order. A row carries its faction and scope GUIDs, standing bounds
and exclusion flag when stated. The optional `includePrerequisiteWhenSharing` flag belongs
to that single prerequisite. Keep it separate from whether a contract can be shared.
A guild requirement can use these links to resolve the standing
in the queried reputation data.

The summary projection skips building Generator source arenas, retains neither ship, NPC nor
entity spawn pools across Generator transactions, and skips property-set text publication. It
still reads each required whole Generator and performs the canonical dependency, intro and alias
joins. The ordinary contract queries supply the complete derived and original-source projections.
Summary cells follow the same marker-only contract as the other public queries.

### Reproducing the contract and board checks

Point `P4KX_DATA_P4K` at the installed Archive and set `P4KX_NEW_SDK_BUILD` to
its change number. Run the two ignored tests separately from the workspace root.

```powershell
cargo test -p p4kx-export --test real_archive installed_contract_summary_projection -- --ignored --nocapture
cargo test -p p4kx-export --test real_archive installed_board_candidate_links -- --ignored --nocapture
```

The first test compares ordered compact rows with an independent projection of
the detailed rows, including marker states, local configurations and referenced
location sets. It omits localization to isolate the joins. The second reads all
available languages and checks the original faction slots, shared group indices,
Notice membership and handlers without a faction. An Archive without declared
boards can still supply contracts. For a CLI check, compare the same Build and
language selection and keep both coverage reports with the result.

### Installed LIVE comparison

An SDK comparison at source revision 2dabe115f used LIVE Build 13220821 and one Windows
AMD64 verifier binary. Each run opened a fresh process, selected All and English, used
MarkersOnly, and set one Rayon worker. The verifier used an opt-level 1 export test build
with debug information disabled and serde_json at opt-level 3. The operating-system file
cache was left in place.

| Query | Whole process | SDK excluding callback | Peak private commit |
| --- | ---: | ---: | ---: |
| `with_contracts` | 268.00 s | 263.31 s | 1,488,257,024 bytes |
| `with_contract_summaries` | 90.76 s | 86.12 s | 1,164,017,664 bytes |

Both queries returned 5,188 contract rows and 1,886 authored location rules with the same
coverage. Separate hashing runs agreed on the ordered physical and logical contract identities,
the fields of that revision's summary, the authored location rules and the applicable protected
text lookups. The figures measure the SDK query, including preparation in the whole-process
column. Integrated consumer refresh, cache and slot processing have separate costs.

### Paired SDK measurements

Use separate verified binaries for revision comparisons. The installed SDK probe
can compare the complete ordered summary rows, authored location rules, text tables
and diagnostics. Bind each executable to its actual freshly compiled changed
libraries as well as its source tree. A shared Cargo target can reuse libraries
across separate source snapshots with archived timestamps. Record elapsed time
and process peaks independently of semantic comparison.

A separate release-flag check at `26f3646e3` read LIVE Build 13220821 with English
and MarkersOnly in one parsed session. The compact and full queries agreed on
all 5,188 ordered combinations of physical Record position, parent and sub-contract
identities, `notForRelease` and `workInProgress`. Both flags were stated on every
row in this Build. A filter that excludes rows when either flag is `true` removed
415 rows from that complete query.

### Generator admission comparison

A matched Windows AMD64 comparison used LIVE 13220821, English, MarkersOnly,
one worker and fresh processes. The signed baseline `9499f7d58` captures
each admission inside the attempt. The trial `bae8d5eb3` captures it once per
Generator and reuses it across demand retries. Both binaries used the same
Rust 1.100.0 test profile and measurement overlay.

| Count order | Query excluding callback (s) | Whole process (s) | Peak private commit (B) |
| --- | ---: | ---: | ---: |
| Baseline | 80.781 | 85.516 | 1,162,678,272 |
| Trial | 81.931 | 86.717 | 1,162,522,624 |
| Trial | 81.889 | 86.542 | 1,161,994,240 |
| Baseline | 80.778 | 85.512 | 1,162,231,808 |

All six processes returned 5,188 summaries, 1,886 location-query rows and
the same coverage. The separate digest runs took 81.527 s for the trial
and 81.621 s for the baseline, excluding callbacks. Their full semantic
and component digests matched. Maximum private commit was 1,163,726,848 B
and maximum working set was 1,170,354,176 B across the comparison.

Both count runs with reused admission were about 1.4% slower and memory
peaks were close. That admission-only trial was dropped. The paired
measurement receipt SHA-256 is
`97baadb338f7fee9db6a34be06e894726833ad160c30b3809c8343c15062e1cc`.

### Shared location publication comparison

A Windows AMD64 trial registered each physical location record once per
successful Contract query. The baseline was signed `d0f2a83a0`. The
six fresh processes used LIVE `13220821`, English, MarkersOnly, one worker
and the same Rust 1.100.0 test profile.

| Count order | Query excluding callback (s) | Whole process (s) | Peak private commit (B) |
| --- | ---: | ---: | ---: |
| Baseline | 80.495 | 85.362 | 1,161,375,744 |
| Trial | 81.181 | 85.844 | 1,161,056,256 |
| Trial | 80.394 | 85.208 | 1,159,245,824 |
| Baseline | 80.539 | 85.165 | 1,162,285,056 |

Every process returned 5,188 summaries, 1,886 location rows and matching
coverage. Both digest trials returned
`83fad819cc043aea7a0511527a400150a81f81784fee6511c66029a8f83e39e6`.
Peak private commit across all six was 1,162,825,728 B. Peak working set was
1,150,271,488 B.

The paired count runs showed no repeatable query-time improvement. The
trial averaged 0.34% longer in the query and 1.68 MB lower private commit.
The release registers location text within each successful selected
transaction. The paired private measurement receipt SHA-256 is
`d10271f422c2149756cae610415b7c8ae67e63a064689e1d8d1fa17207441870`.

## Coverage and cache updates

The result separates selected-owner coverage, reverse-survey scope, related Generator owners,
forward candidates, canonical projection failures, shadowed candidates and field diagnostics.
The absence of a reverse candidate is established only by the actual source survey. An unreadable
header/body is an explicit gap, and the affected intro join has incomplete source coverage rather
than a complete empty value. Source-only positive observations never bypass canonical Generator
failure. Per-field `SourceValue` state continues to distinguish absence, null, unsupported,
unreadable and invalid values.

A consumer may refresh the selected roots and their joined dependencies after the complete query
returns successfully. It must not interpret a coverage gap as proof that cached rows were removed.
It must also preserve globally shadowed-row information rather than resurrecting a selected loser
as a local winner. Keep each result's Build, physical owner, field states, text domains and coverage
with its cached values. Public query results have empty source inventories.

The SDK adds no Catalog wire fields or schema-version change. Public visibility and documentation
can regenerate equivalent schema annotations; Catalog schema v3 remains the emitted contract.

See [ADR-0401](adr/0401-contract-sdk-selection-retains-global-join-dependencies.md).

## Logical lookup resource policy

Finding a logical pair requires an archive-wide source-only Generator survey because the pair is
nested inside its physical owner. This is not a full Catalog projection or a global MissionIndex.
The logical planner retains trees only for exact matching owners and keeps compact grant-tag and
authored-set identity summaries for the remaining owners. Once the target's dependencies are known,
it materializes only related outside owners again for their canonical whole-owner transaction.
The decoded DataForge Entry and parsed layout/reference indexes are reused; this trades extra tree
materialization for avoiding retention of every Generator tree. Survey coverage and the selected owners' source arenas contribute to memory use.

Whole-owner validation may return other source declarations and spawn pools from an admitted
transaction. The exact-key row and title projection remains singular; extra source closure data
is identified by its original physical owner and stable pool or set identity. A readable exact
identity remains a validation candidate when a later survey field fails. The original failure is
reported, and uncertain reverse scope never proves complete absence or bypasses source validation.

## Canonical dependency preparation

Forward dependencies are requested by the shared typed Contract interpreter at the exact lookup
that needs them. Original raw references and unused tokens remain available in the source arena;
they do not activate their target bodies. A dependency key includes its canonical family and
nominal GUID, or the original physical Record index for a static mission item. Each nominal lookup
prepares every eligible physical candidate in original order before absence, fallback or duplicate
selection is interpreted. Starmap candidates use the same PU path and leftover admission as the
complete producer. Reward lookup retains its canonical last-usable candidate policy.

The query caches one GUID header index and every required body read, including failures. A private
typed preparation request suspends the current whole-Generator transaction before source-error
classification. It does not become a public diagnostic or a missing-value fallback. Once the
requested group is prepared as proven, absent or failed, the same owner is retried. Every retry
requires a previously unknown key; repeating an already prepared request is an accounting error.
There is no fixed retry quota or truncated successful result.

Both queries inspect the original fields, register authored property sets and
capture their location descriptions once per generator. Detailed queries also
build the generator definition and source arena once. When projection requests
another dependency, the next attempt reuses this immutable input. Each attempt
gets a fresh text registry and its own derived rows, grants and spawn pools.
Only the completed attempt receives the retained property sets and descriptions.

Probe texts, rows, pools and intro grants stay private. The completed attempt contributes its
derived rows and grants directly. A successful selected owner commits its local text registrations
and the names of the exact physical Starmap Records consulted by that attempt. Local registrations
from outside owners, incomplete attempts and failed owners stay private. Finalization publishes
texts needed by retained sets and dependency pools. Required body errors retain their original
physical identity in forward coverage and canonical failure diagnostics. The complete producer
uses its existing fully prepared inputs.

## Opt-in installed source witness

The ignored test
`real_archive_contract_sdk::selected_contract_sdk_matches_original_owner_and_logical_slots`
checks one explicitly selected physical Generator and two parent/sub-contract identities selected
from its original source. Set `P4KX_DATA_P4K` and `P4KX_CONTRACT_SDK_SELECTOR_FILE`; the latter names
a private JSON object with `recordIndex`, `branch`, `version`, `changeNumber` and `buildId`.
All four Build strings must match the opened Archive. Missing selectors and insufficient source
features are errors rather than a skipped or empty successful witness. The selected source must
exercise a parent, a sub-contract, an effective property-set link and a direct Record reference.

The witness decodes one DataForge Entry, shares one parsed SDK session across the three queries,
and opens an independent original view over those same bytes. It checks exact original handler,
contract and sub-contract value positions, logical IDs, direct source fields and reference targets,
property-set source locations and typed Boolean values when present. The verifier checks
the public cells' encryption markers against the independently observed physical Entry. A
shadowed owner must be explicitly covered; a logical query's actual winner is compared to its own
original physical body. Known source-coverage gaps fail this focused acceptance run.

The requested language list is empty. With an existing selector, the test emits one aggregate success line of at most 256
bytes and writes no files. It does not build or serialize a Catalog and does not read localization,
world placements or media payloads. Canonical reverse surveys still examine Generator sources and
the needed closure can include outside owners. Full-dataset parity and
application memory have their own acceptance measurements.

If no suitable private selector exists, set
`P4KX_CONTRACT_SDK_DISCOVER_SELECTOR_FILE` instead to a new absolute private file path. The same
ignored test then examines Generator headers and one original candidate tree at a time until the
first source owner supplies all required witness features. It retains that exact tree and continues
the SDK comparisons using the same decoded Entry and parsed session. There is no separate full
payload pass. Discovery writes at most 4 KiB of private selector JSON with the full Build identity
and optional typed `discovery` counters for inspected headers, candidate bodies and source gaps.
The file is created without replacing an existing path and is immediately re-read through the
strict ordinary selector reader. Discovery records source selection; only the subsequent completed
SDK check establishes an acceptance result. Setting both selector modes, setting neither mode,
or finding no suitable source owner is an error.
