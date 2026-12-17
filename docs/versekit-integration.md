# VerseKit integration guide for P4KX 0.5.x

Use this guide to migrate an embedded 0.4.2 reader and decide which additional
game data is worth reading. VerseKit 5.9.0 still pins 0.4.2. The maintainer
also tested selective readers on a separate integration. The reported LIVE
13220821 parity covers that trial. The recommendations below describe work
a consumer can choose independently.

## Keep the refresh small

For the ten-table slot and Contract index, start with the
[compact 0.5.3 queries](#compact-slot-and-parts-queries-for-053).
The wider set below covers 0.5.2 readers and additional detail pages.

Open one [CatalogQuerySession](catalog-sdk.md#reuse-an-archive-session) per
Archive refresh and reuse its parsed view wherever available. The table uses
session method names unless it gives a module explicitly. Keep working direct
dictionary, commodity and signature readers. Replace filtered Catalog builds
with selective queries. A diagnostic partial Catalog can contain open links.

| Consumer output | Read during refresh | Defer or reuse |
| --- | --- | --- |
| Contracts, titles and reputation | `with_contract_summaries`, `with_reputation`, `with_reputation_reward_amounts`, `with_mission_location_templates` | Open one logical Contract with `with_contract` for details. Keep parent and optional sub-contract IDs together. |
| Ship list | `with_ship_sources` and `with_manufacturers` | Resolve labels once per Build and language. Keep unknown playability visible as unknown. |
| Ship, part and mining slots | `visit_loadouts` across all owners and `visit_item_definitions` over all Item records | Copy the needed values during each visit. Build all three indices together. A factory-only selection loses standalone parts, clothing, paints and mining equipment. |
| Mining locations | `p4kx_export::mining_locations::read_mining_locations` | Cache the projection per language. It already includes resource links and Starmap ancestry. |
| Warehouse access points | `with_location_inventories` and Starmap definitions | Resolve explicit redirects per inventory owner. Keep user observations overlaid separately. |
| New details | Reuse keys from these indices | Fetch a selected blueprint, paint, host or placement when the page needs it. Batch expensive reverse lookups. |

For selection examples see [equipment scope](catalog-sdk.md#choose-the-equipment-scope)
and [the consumer workload](catalog-partitioning.md#local-consumer-refresh).
The maintainer reported matching slot files and 5,188 matching Contract summaries
on LIVE, including the release filters after their addition. In that trial the
empty all-owner Loadout visit took 82 s and writing slot files took 0.06 s.
Avoid repeating the traversal for each page. The [SDK measurements](catalog-partitioning.md#bounded-loadout-refresh-measurements)
cover specific Builds and a small digest cache. Measure application-owned
indices separately when budgeting a refresh. An application benchmark is
optional feedback.

### Compact slot and parts queries for 0.5.3

Seven calls on one parsed view cover the ten index tables when the summary
pool is sufficient. For a wider index, choose an eighth call based on the
scope below. All three paths skip facility interior placements and Catalog
JSON.
Select English for rank names. Keep the localization keys and inspect all
standings when checking for ambiguous thresholds.

| Data | SDK call | Result |
| --- | --- | --- |
| `ships`, `shipStoreSlugs` | `with_ship_index_and_store_slugs` | Index rows and Store mappings before filtering for playability |
| `items` | `visit_part_index` | All physical Item definitions, including standalone parts |
| `loadouts` | `visit_slot_owners_parallel` | Resolved slot trees for all Ship and Item owners |
| `manufacturers` | `with_manufacturer_names` | Identities and public names |
| `contracts`, `contractLocationQueries` | `with_contract_summaries` | Contract links and the shared pool of authored queries |
| `missionLocationTemplates` | `with_mission_location_templates` | Template rows and tag references |
| `reputationScopes`, `reputationStandings` | `with_reputation(ReputationSelection::ranks(), …)` | Scopes, standings and their links |

Use the typed fields directly. The summaries carry index data. Read a full
Contract with `with_contract` only for a detail page. For the ship index alone,
use `with_ship_index`.

For effective location queries, follow each summary row's `location_queries`
links by `query_guid` into the snapshot's `location_queries` pool. The pool
also contains declarations from generator property sets that no selected row
references. Keep the parent and optional sub-contract GUID, variable, token
and level with each link. A query GUID identifies the serialized rule.
Reading an exclusion distance in `rangeKm` can change this GUID or split one
rule into several. Rebuild the pool and its links together when upgrading
the reader. Read `scoped_location` separately via `property_set_guids` and
`ContractSummaries::location_set`.

If the cache also needs queries declared by admitted Contract Templates, use
`parsed.visit_contract_location_queries(ContractLocationBatch::CatalogTemplates, None, visit)`.
Inspect `coverage` and `failures` before copying the needed fields from each
borrowed snapshot. Merge `rows` with the summary pool by content GUID and
preserve the Contract links. Keep `with_mission_location_templates` for the
separate `missionLocationTemplates` table. Compare the union with the cache
on each Build. This selection makes no claim about arbitrary Catalog filters.

For resource sites, call
`parsed.read_mining_locations(MiningLocationOptions::new(Language::English, None))`
from the same session using `p4kx_export::mining_locations::MiningLocationOptions`.
This replaces a separate unfiltered Catalog read for that projection.
Check placement coverage, unreadable fields, resource types and provider
links before publishing the cache. With enough memory, overlap this call
with the slot visit and measure elapsed time through the final cache write.

For every physical declaration, use
`parsed.visit_contract_location_queries(ContractLocationBatch::All, None, visit)`.
This includes physical mission owners outside the summaries, even development
records. Check each snapshot's `coverage` and `failures`. Deduplicate `rows` by
content GUID across owners and keep `occurrences` for the owner links.
The [physical declarations](catalog-contract-queries.md) can include shadowed
and development records. Their inclusion does not establish global Catalog
admission or the effective locations of an individual Contract.

On 0.5.2, `visit_loadouts` uses a one-owner window. Use
`visit_loadout_owners_parallel` with `LoadoutOwnerSelection::Records(CatalogRecordSelection::All)`
to try a wider window and `with_ship_store_slugs` for the separate mapping.
Try a window of 32 first and measure memory and time together. The compact
visitor retains the same resolution work. If memory permits, start independent
reads concurrently and join the staged rows after every reader succeeds.
See the [compact equipment guide](catalog-sdk.md#build-a-compact-equipment-index)
for selections, ownership rules and the installed check.

Use English and German if a missing English name falls back to German. Keep the
two tag strings on each part separate. To reproduce the consumer's paint
matching, form the offered set from the ship attachment tags, port tags and
required port tags. Check both sets of requirements. Use `visit_item_ports`
for declarations absent from a resolved Loadout. Keep specialized mining
readers for mining details outside this selection.

### Check coverage before replacing the slot cache

Use `summary.owners_with_incomplete_dependencies` to count affected physical
owners, including those that emitted no row. Check `summary.dependencies_complete`
as well. Incomplete Archive coverage can make it false even when the count
is zero. `summary.coverage.incomplete_fields` lists physical Record indices.
Check each owner's coverage before reading its slots.

For `visit_part_index`, check `summary.coverage()` separately. A missing
translation can flag a part that still has a usable GUID and class. Keep
that identity when displaying a fallback label. For ship capacity, check
both `cargo_scu().value()` and `cargo_scu_complete()`. A partial total
can be present even if some grids could not be counted.

| Callback | Coverage | Resolved data |
| --- | --- | --- |
| `visit_slot_owners_parallel` | `owner.dependencies_complete` | `owner.slots` |
| `visit_loadout_owners_parallel` | `owner.dependencies.is_complete()` | `owner.row` |

An unresolved owner can still emit a row. For compact slots, `None` means no
row and `Some(&[])` means a row with no ports. Show partial results explicitly
or keep the last complete generation when a page requires complete data.

Two fresh processes on LIVE `13220821` at `af7ace0c1` counted all owners in
the callback without requesting languages. Both reported an available dataset,
10,955 owners and zero unreadable Record headers or bodies. Changing only how
the Archive was opened yielded these results.

| Opening mode | Rows | Owners with incomplete dependencies | Dependency scope complete |
| --- | ---: | ---: | --- |
| Default open without local key configuration | 10,810 | 2,913 | No |
| Configured read on the same installation | 10,812 | 0 | Yes |

Four of the 2,913 affected owners emitted no row. The other 2,909 emitted a
row with incomplete dependencies. The configured run still reported 226
Record indices with incomplete fields. Track field states separately from dependency
coverage. These counts describe one installation. They cannot establish
another application's configuration.

### Speed up a complete slot refresh

Use this path on 0.5.2 or when full owner and Item details are required.
For the compact index, use `visit_slot_owners_parallel` and `visit_part_index`.

For a background refresh, use the parsed session's
`visit_loadout_owners_parallel(selection, window, cancel, visit)`. Pass
`LoadoutOwnerSelection::Records(CatalogRecordSelection::All)` to keep every
Ship and standalone Item. The callback can keep filling the same local indices.
Use `visit_item_definitions` for the complete part list alongside this pass.

```rust
use std::num::NonZeroUsize;

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use p4kx_export::catalog_queries::equipment::{
    LoadoutOwnerSelection, LoadoutOwnerSnapshot, LoadoutVisitSummary,
};
use p4kx_extraction::CancelToken;

fn refresh_slots<E: From<CatalogError>>(
    parsed: &ParsedCatalogQueries<'_>,
    window: NonZeroUsize,
    cancel: Option<&CancelToken>,
    stage: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    let selection = LoadoutOwnerSelection::Records(CatalogRecordSelection::All);
    parsed.visit_loadout_owners_parallel(selection, window, cancel, stage)
}
```

Check the returned coverage and dependency diagnostics before publishing the
staged indices. Discard the staged results on cancellation or error.

On LIVE 13220821 the [matched SDK comparison](catalog-partitioning.md#bounded-loadout-refresh-measurements)
used a window of 32 and eight Rayon workers. Median Loadout time fell from
91.4 to 31.7 s and the nine-route refresh fell from 183.5 to 109.1 s.
The compact Contract query benefits automatically. Check both process peaks
with the application indices present. The window bounds the number of prepared owners.
The Rayon pool controls worker count. Callbacks remain ordered on the caller.
Choose `visit_loadouts` when the callback must stop the reader before it starts
another owner. Both paths deliver the same row type, markers and diagnostics.

The marker reader also [reuses selected vehicle XML bindings](catalog-partitioning.md#reusing-a-selected-vehicle-xml-file).
This applies automatically. The Ship query got faster on both installed Builds.
The total saving depends on when the refresh needs the Ship index.

With the [all-owner visit starting immediately](catalog-partitioning.md#starting-loadouts-before-the-indices-are-ready),
the nine-query PTU median fell from 47.862 to 43.295 s. LIVE ranged from
43.812 to 46.137 s before and 40.892 to 44.669 s after the changes.
Allow about 48 MB more private memory at peak in this comparison. Keep
the complete Item scan when the index includes parts absent from stock
Loadouts. No SDK call changes are required for the XML savings.

### Run independent queries together

For the compact index, share one parsed session. Start three scoped tasks
for the Ship and Store lookup, the Item index, and the mission queries.
Read manufacturer names and then visit slot owners on the calling thread.
The Rayon pool handles work inside the queries. Its size excludes these
application threads. Join all tasks and verify coverage before publishing.
The following measurements cover the wider refresh.

The [overlapping refresh](catalog-partitioning.md#overlapping-independent-sdk-queries)
took 64.5 s on LIVE with eight Rayon workers and a window of 32. This
requires scheduling calls in the embedding application. The verifier's
`P4KX_CONSUMER_SCHEDULE` variable controls only the test.

1. Open one session and share its parsed view by reference in a thread scope.
2. Read Contract summaries, mission locations, reputation, rewards and mining
   locations in one branch. In another, read manufacturers and prepare the
   Ship and Item indices concurrently. Give each branch its own staged output.
3. Visit Loadouts when both indices are ready. Each callback runs on the thread
   that invoked the visitor. Keep UI changes on the UI thread.
4. Join every started branch, validate coverage and check the Archive stamp
   before replacing the cache. Preserve the previous generation on failure.

The [installed comparison](../crates/p4kx-export/tests/real_archive/consumer_refresh_routes.rs)
shows the scoped calls. See the [equipment join](../crates/p4kx-export/tests/real_archive/consumer_refresh_equipment.rs)
for the complete owner selection. If memory is tight, run the queries in sequence
first and measure again before reducing the visitor window.

### Stage Loadouts before matching owners

For one combined cache, start the visit immediately and read mining locations
on the Contract branch just after reputation and rewards. The
[paired schedule comparison](catalog-partitioning.md#reading-mining-locations-before-the-join)
saved 7.8 s on each Build when moving mining ahead of the join. Keep mining
later if the first priority is showing slots. The equipment index took
about three seconds longer with mining active. Measure the application's
own peak including retained indices.

If a consumer can index slot data without waiting for the Ship and Item
tables, it can start the all-owner visit alongside both queries. Keep the
small per-owner result and its physical identity. Release the borrowed
snapshot after each callback. Match by Build, owner kind and Record index
when all branches finish. Preserve unjoined rows and diagnostics. Discard
the staged generation if a required read fails or the Archive changes.

A separate development experiment on the same Builds used eight Rayon
workers, a window of 32 and up to three additional scoped threads. It
measured **43.4 s** on LIVE (median of three, 41.3–43.9 s)
and **48.8 s** on PTU (one fresh process). Peak private memory across
these compared parallel runs was at most 1593 MB and peak working set
was at most 1603 MB. The test retained only identity and row-presence
information for joining and hashed the selected data during each visit.
Real indices cost additional memory.

This experiment used a separate digest format because the join decisions
arrive after the row data. On each Build the serial control reproduced
the original Loadout digest and computed the split digest on the same rows.
The concurrent run matched that split digest, the other eight routes and
the control cache. The installed verifier's `overlap` setting keeps the
original interleaved format and waits for both indices.

In a second experiment the Item branch started mining locations as soon as
it finished Item definitions. This freed the Contract branch from the mining
query without adding a worker. With the same checks, the LIVE median was
41.5 s (38.2–42.5 s, three runs) and the fresh PTU run took
41.0 s. Peak private memory stayed below 1774 MB and working set below
1790 MB in these runs. Both experiments used a separate, smaller test
executable with the same SDK and compiler settings. Treat these times as
scheduling guidance. The application must implement its own staging.

Between these two schedules, starting mining after reputation used less memory. The two
LIVE timing ranges overlap. Moving mining earlier saved 1.9 s between medians
and raised the largest measured working set by about 187 MB. Neither result
includes the full application indices or their file writes.

### Scheduling with a separate Loadout pool

For one combined cache, start the Loadout visitor alongside three independent
branches. One reads Contract summaries. One reads mission locations, reputation
and rewards. One reads Ships, Manufacturers and all Item definitions. When
memory allows, start mining locations on the reputation thread as soon as it
finishes its other queries. Join all branches before checking coverage and
publishing. If the slot index must appear early or the process is close to
its memory limit, defer mining until after the join.

A separate Windows AMD64 experiment at `af7ace0c1` compared those two orders.
The global Rayon pool had 16 workers. Loadouts used a separate eight-worker
pool with a window of 32. The same instrumented binary ran three alternating
pairs per Build, each in a fresh process with a warm file cache. All twelve
runs matched the independent per-Build counts, nine ordered query digests
and combined cache digest.

| Build | Mining after join, median | Mining after reputation, median | Peak private bytes, late → early |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 58.216 s | 47.093 s | 1,638,404,096 → 1,788,735,488 |
| PTU 13340069 | 60.661 s | 50.797 s | 1,692,119,040 → 1,878,863,872 |

All six pairs finished sooner with earlier mining. The LIVE equipment
branch itself took longer (42.221 → 45.804 s). With mining after the join,
the first Loadout callback arrived at 5.246 s. Batch resolution took
32.344 s of the 39.534 s visit. Ordered delivery took 2.122 s including
1.620 s in the callback. These are separate medians of elapsed intervals.

The verifier used the configured Archive read, English, immediate markers,
Rust 1.100.0, optimization level 2, 64 codegen units and no LTO on a Ryzen
9 9950X3D. It hashed rows and retained join keys. Budget separately for
application indices, callbacks and file writes. Compare each schedule
against its own control. Savings across these experiments overlap.

### Reuse the Record value count

`RecordTree::materialized_value_count()` counts field and array element
occurrences while DataForge builds the tree. A complete field index can
reserve space for those occurrences once. A visitor that may stop early
still grows its index incrementally. Callers can keep the same selections,
including every Item and every Loadout owner.

A separate comparison used the same setup as above, with mining after
reputation in both arms. It compared `af7ace0c1` with only the allocation
change applied. Each of three alternating pairs per Build matched the
independent row counts, ordered digests and combined cache digest.

| Build | Nine queries, median | Item definitions, median | Peak private bytes |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 44.114 → 37.594 s | 22.431 → 13.769 s | 1,797,226,496 → 1,806,868,480 |
| PTU 13340069 | 47.240 → 38.946 s | 19.849 → 14.133 s | 1,869,266,944 → 1,878,990,848 |

All six pairs finished sooner. Maximum private memory rose by less than
10 MB on each Build. These timings include overlapping queries. Measure
the full application separately, including its own retained data.

## First additions

### Match inventory and scans more reliably

Index the original class, GUID, localized long name and `short_name()` from
the same selected attachment. Keep the language and component ordinal with
each candidate. A short label can identify several items. Show alternatives
with manufacturer, type, grade and size before changing a user assignment.
Use typed fields where present and label any description-based fallback.
Keep learned aliases, scans and user corrections across Build changes.
[Item definitions](catalog-item-definitions.md) · [Text forms](catalog-text-forms.md)

### Explain a blueprint unlock

Build a reverse index once. Read each summary's `blueprint_rewards`, expand
referenced pools with `with_blueprint_pools` and retain the path back to
the parent and optional child. Hide development rows from the ordinary
view when any of `not_for_release`, `work_in_progress`, `handler_not_for_release`
or `handler_work_in_progress` is `Some(true)`.
Keep missing flags distinguishable. Show the fixed reward, buy-in, sharing,
cooldowns, giver and offer rules separately. Read the three rank families with
`ReputationSelection::contract_requirements()` and build `snapshot.rank_index()`
once. Its `requirement(term)` matches the faction
reputation, scope and bounds independently, preserving duplicate physical
matches. Use `standing(guid)` for the separate parent bounds. Reuse `faction(guid)`
and `scope(guid)` for reputation gains. Keep the original gain fields for their
states and markers. See [reputation lookups](catalog-sdk.md#reputation). Check the
ordered scope links before interpreting membership. Keep handler, parent and child conditions,
exclusions, faction and guild conditions intact. A missing bound can be
unknown. Show a possible reward separately from a guaranteed grant.

For example, this diagnostic counts lower bounds that have a GUID but no
matching selected row. Save the terms during the summary callback. Check
coverage before interpreting the count as missing data in the Archive.

```rust
use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    ParsedCatalogQueries, ReputationMatch, ReputationSelection, StandingRequirement,
};

fn unmatched_minima(
    parsed: &ParsedCatalogQueries<'_>,
    terms: &[StandingRequirement],
) -> Result<usize, CatalogError> {
    parsed.with_reputation(ReputationSelection::contract_requirements(), None, |snapshot| {
        let ranks = snapshot.rank_index();
        terms.iter()
            .filter(|term| matches!(ranks.requirement(term).minimum, ReputationMatch::NoMatch))
            .count()
    })
}
```

Use [Contract queries](catalog-contract-queries.md) for the exact conditions.
Location queries describe candidate rules. On Builds with board data,
`with_mission_boards` and `with_contract_scopes` can distinguish offer boards
from possible destinations. Allow a Build with no boards. A player's current mission, rank,
payout and blueprint unlock still come from observations. For other sources,
`with_blueprint_reward_sources` can read known enclosing owners. Its reverse
target-pool selection can scan every Record. Schedule that once per Build.
[Reward queries](catalog-sdk.md) · [Blueprint definitions](catalog-blueprint-queries.md)

### Explain which equipment belongs on a ship

Keep the ordered nested port path and the selected default attachment.
Report slot compatibility, factory installation, editability and ownership
independently. Read `mount_flags()` during the vehicle visit for the typed editability and
independent `swap_only` flag. `source_flags()` returns the normalized words and their state.
The convenience getter `flags()` returns an empty list for non-present cells. Preserve
missing, conflicting and unresolved results. An Item can be fixed on one
vehicle and editable on another. Item-only queries can leave
`defaultMountEditability` unreadable without a vehicle survey.
Use `visit_items_with_default_mounts` for the canonical counts and occurrence
paths grouped by Item, including the original spelling and spacing in `rawFlags`.
Check `fleet` and `mounts` on the returned summary. If normalized flags suffice and
the refresh already visits vehicle Loadouts for nested slots, collect those flags
in that pass to avoid resolving the fleet twice.
[Mount rules](catalog-item-definitions.md#default-mount-editability)

For example, a UI can show both the editability and the swap condition on
one row. For an absent or unreadable cell return its original state to the UI.

```rust
use p4kx_export::catalog_queries::equipment::{LoadoutPort, MountEditability};
use p4kx_extraction::SourceValueState;

fn slot_rules(port: &LoadoutPort) -> Result<(MountEditability, bool), SourceValueState> {
    let flags = port.mount_flags();
    flags.value()
        .map(|value| (value.editability, value.swap_only))
        .ok_or_else(|| flags.state())
}
```

Keep the original cell alongside display values if the UI needs its encryption marker.

Use [paint compatibility](catalog-sdk.md#paint-compatibility) for a single
paint or its visitor for the index. Show partial matches with their coverage.
Use [Ship sources](catalog-sdk.md#ship-source-fields-in-the-catalog) for crew,
size, mass basis and manufacturers. Where a pledge carries a store ID,
`with_ship_store_slugs` can supply curated matches. Keep multiple store
identities, retired mappings and manual matches. Use the dated `equipment::ship_store_pledges()` snapshot for store-only entries.
A Ship Record or structural
playability alone cannot establish a pledge, ownership or a loaner.

### Separate a warehouse from its access points

Use [Starmap definitions](catalog-starmap-definitions.md#player-storage-at-starmap-locations)
for location identity, names and amenities. If the map also needs positions,
use [`read_starmap_object_placements`](catalog-sdk.md#starmap-object-placement)
to resolve a set of physical Records in one system traversal. Use the singular
`read_starmap_object_placement` for an individual detail view. Preserve hidden,
unplaced and ambiguous locations. Check coverage before replacing cached
positions. A physical placement identifies an occurrence. Several occurrences
can lead to the same warehouse.

Read [location inventories](catalog-location-inventories.md) with
`with_location_inventories`. Build `owner.location_index()` once per declaration.
`resolve(guid)` distinguishes explicit routes, registered locations without a
declared redirect, absent registrations, incomplete evidence, conflicts and cycles.
`NoRedirect` means the game data declares no outgoing link there. Players may still share storage. Join `locations[].location`
to the original Starmap GUID. Keep the source slot, player visibility,
lawfulness and impound setting. Apply explicit `locationRedirects` from
`location` to `inventoryLocation`. Keep the access GUID on transfers
and count stock once by destination inventory. Flag conflicting or cyclic
mappings. Retain user-created places and observed log aliases.

* Six Lazarus redirects and two Contested Zone redirects were observed on
  LIVE 13220821 and PTU 13340069. Read them per Build.
* Shared QV Logistics storage has gameplay confirmation. Keep that rule
  separately labelled and reversible. Preserve individual QV Extraction
  locations even when their labels match.
* Track registration, a known storage destination, deposit and withdrawal
  separately. A terminal or inventory lookup alone cannot verify elevator
  access. Preserve unknown status for untested sites.

For example, depositing ten units at access A and withdrawing four at B
leaves six units available for crafting across the shared inventory. Show
the latest observed fill level and its timestamp at both access points.
Ask the user to reconcile conflicting old balances before combining them.

### Completion, hauling and equipment details

Read `completion_requirements` alongside standing requirements. A row can
exclude completed tags even with no required intro. Preserve each group's
counts and sharing flag. Show missing input separately from an empty list.
Check `completion_selection_complete` before interpreting missing groups.
Player history is still needed to decide eligibility.

For a hauling hint, follow each summary's property set GUIDs through
`location_set` and inspect the ordered `string_options` and protected texts.
Keep the selected layer and alternatives alongside `hauling_orders`. A hint
alone does not establish a hard capacity check.

For equipment details, [power pools](catalog-resource-topology.md) preserve
slot order and signed limits. A missing slot, a null slot and a negative limit
have distinct representations. Rebuild joins when changing Archives, including
previously missing blueprint targets. [Placement and material queries](nyx-asset-queries.md)
can be deferred until a user opens a specific location or asset.

## Further page improvements

| Existing page | What to add | Where to read it and what to keep separate |
| --- | --- | --- |
| Blueprint scans and crafting | Display tier, ingredient alternatives, quantities, time and quality ranges. Suggest a matching recipe when OCR is uncertain. | [`with_blueprints`](catalog-blueprint-queries.md) provides definitions, tiers and presentation. Keep each tier and source arena with its physical owner. Compare against known recipes before changing a scan. Player discovery and unlock history stay local. |
| Fabricators and “for ship” | Show which installed station could make a recipe and why a size or category check failed. | [`with_crafters` and `read_crafter_hosts`](catalog-sdk.md#crafting-stations) give station limits and ship mount occurrences. Check only the selected ship. Keep active jobs, remaining time and actual installed changes from local observations. |
| Quality and dismantling | Show alternative inputs and supported modifiers. Explain unresolved products. | [Quality definitions](catalog-quality.md), `with_quality_quantizations`, `with_quality_distributions` and `with_dismantle_processes`. Keep measured material quality and unsupported curves explicit. |
| Fleet and salvage | Explain a role with installed facilities and show estimated factory contents separately from recovered goods. | [Facility placements](catalog-sdk.md#facility-placements-from-a-loadout) and resolved port paths. Load interiors on demand. Preserve the consumer's role model. |
| Storage and cargo | Explain container restrictions, dimensions and incomplete ship capacity estimates. | [Inventory configurations](catalog-sdk.md#authored-inventory-configurations), `with_inventory_containers`, `with_item_bounds` and [cargo grids](catalog-sdk.md#cargo-grid-configurations) describe authored storage. Preserve units and axis labels. A dimension or summed volume alone cannot prove a fit. |
| Mining scanner | Link a deposit to possible materials, physical occurrences, refined forms and mining equipment modifiers. | [Mining](catalog-mining-refining.md), `with_resource_types`, `with_mining_lasers`, `with_attachable_modifiers` and [consumables](catalog-sdk.md#direct-mining-equipment-and-consumable-configurations). Keep alternatives for identical signatures. The scanned rock supplies actual composition and state. |
| Refinery comparison | Compare the open speed and quality labels with the existing description reader. | [`with_refining_processes` and mining globals](catalog-sdk.md#mining-globals-and-refining-processes). These labels supply no cost, yield or duration formula. Keep the existing cost source and observed quotes. |
| Goods, shops and routes | Offer an offline list of possible sellers, buyers and rentals. Explain assumed loading and fee inputs. | [`visit_shops`](catalog-sdk.md#physical-shop-rows), `read_shop_inventory_resolutions` and `read_shop_inventories`. Follow the full shop key to a physical Entry and resolve line values in its own document. Keep ambiguous, unavailable and empty distinct. Label [authored fees](catalog-sdk.md#cargo-loading-and-shop-fees), prices and stock as design values. Keep dated market observations for live profit estimates. |
| Translation and overlays | Diagnose missing keys by language and preview the source string beside the rendered label. | Use [text forms](catalog-text-forms.md) for referenced labels and the full localization dictionary for translation work. Preserve tokens, original whitespace and explicit fallback language. Keep player overrides. |
| Controls and Stream Deck | Warn when an action disappeared or its default changed between installations. Compare general and VR defaults separately. | Use `read_action_maps` and [client profile settings](client-profile-settings.md). Keep the player's bindings, device choices and macros authoritative. |
| Patch comparison and organization exports | Compare typed snapshots by identity, locale and field state. Distinguish an unavailable read from a removed definition. | Share compact identifiers and user observations under the consumer's existing policy. Preserve game-content markers. A local Archive supplies no account balance, organization membership, current stock ledger or live telemetry. |

## Identity, markers and publication

1. Include the channel, Archive identity and Build, requested languages, query
   scope, effective read configuration and local format revision in the cache
   key. A delivery can change while its display version stays the same.
   Use a local revision for configuration changes. Keep key material out
   of caches and logs. Invalidate dependent indices together.
2. Use original GUIDs as cross-Build candidates. Within a Build preserve physical
   Record indices, component and slot ordinals, duplicate matches and unresolved
   links. Keep shop registry coordinates separate from DataForge Record indices.
3. The selective Catalog SDK returns marker data. Keep value state and encryption
   (`true`, `false`, unknown) independent. Respect schema annotations `x-gameText` and
   `x-gameMedia` where present. A missing annotation or a plain input grants
   no redistribution permission. A Full Catalog is optional for source tracing.
4. Copy compact keys and needed labels out of callbacks. Stage results until
   outer success, accepted coverage and an unchanged Archive. On cancellation
   or failed reads retain the last good generation and show its Build.
   If a file consumer remains, follow the [v3 data map](catalog-v3-data-map.md)
   for nested rows and sourced values. In the default marker envelope, first
   select `catalog`, then follow `projections.contracts.rows` within v3.

## Installed checks

The ignored `real_archive` tests below run separately with
`P4KX_DATA_P4K`, the matching `P4KX_NEW_SDK_BUILD` change number and the
usual local Archive key configuration. These Windows test-profile peaks
include opening, parsing and the comparison. Each row describes one process.

| Build | Check | Working set peak (bytes) | Private peak (bytes) |
| --- | --- | ---: | ---: |
| LIVE 13220821 | Inventory | 1091575808 | 1021923328 |
| PTU 13340069 | Inventory | 1115447296 | 1032208384 |
| LIVE 13220821 | Contract ranks | 1133584384 | 1129734144 |
| PTU 13340069 | Contract ranks | 1170001920 | 1166786560 |

* `installed_location_inventories_match_original_records` checks each
  declaration against its DataForge tree and follows the original links.
  Both Builds have three owners, 782 slots, 776 distinct locations and eight
  redirects.
* `installed_contract_rank_matches` compares the index with independent
  grouping of the selected physical rows for all summary bounds and prerequisites.
  LIVE has 11,705 lookups across 5,188 summaries. PTU has 13,024 across
  5,633 summaries.
  The counts include repeated references. Every supplied GUID matched exactly
  one selected row on both Builds. Synthetic tests also cover duplicate and
  missing targets, redirect cycles, conflicting mount flags and encrypted slots.

These checks measure SDK correctness and process size. A consumer's refresh
also includes its own indices, language selection and caches.

## Suggested checks for an adopter

* Compare ordered outputs on one Build and locale against the existing cache.
  Include a standalone component, repeated port names, one fixed and one
  editable occurrence, and a partial paint result.
* Check a parent and sub-contract, an explicit development flag, an absent
  flag, an alternative rank requirement and a multi-member reward pool.
* Transfer stock between two confirmed shared access points. Count it once.
  Keep same-name unconfirmed sites separate. Test an explicit redirect and
  a hidden site with unknown elevator access.
* Change language and Build independently. Simulate cancellation after some
  callbacks and an unreadable input. Check that user aliases and the last
  good cache survive. Time cold, changed and warm paths separately.
