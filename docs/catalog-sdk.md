# Selective Catalog v3 data

For a desktop companion migrating from 0.4.2, the [VerseKit integration guide](versekit-integration.md)
maps each page to selective queries, identity joins and cache checks.

For installed comparisons, see [checking SDK results against a complete Catalog](catalog-sdk-comparisons.md).

## Pick an entry point

Use `p4kx_extraction::Archive` for the opened input and `p4kx_export` for Catalog output and
canonical queries. Choose the route that matches the required output.

| Need | Rust entry point |
| --- | --- |
| Generate a versioned Catalog v3 document | `p4kx_export::build_catalog` for in-memory bytes or `write_catalog_file` for a staged file. Choose `catalog_schema_for(provenance_mode)` for the publication profile. `catalog_marker_schema()` matches the default output and `catalog_schema()` matches Full. |
| Generate the reduced Basetool upload | `p4kx_export::write_basetool_catalog_file` with `BasetoolCatalogOptions`. See the staged file example and scope below. |
| Read one canonical dataset or Record | A domain reader under `p4kx_export::catalog_queries`, such as `read_blueprint_categories` for an owned snapshot or `with_item_ports` for a borrow scoped to a callback. |
| Query the same Archive repeatedly | Open one `CatalogQuerySession`, call `parsed` once and use the resulting view to reuse decoding and lookup indexes. [Session example](#reuse-an-archive-session) |
| Build a consumer-owned equipment index | Use an `equipment` visitor such as `visit_item_definitions` or `visit_loadout_owners` to process readable owners one at a time. Publish staged results after successful traversal and the required coverage checks. |

Return owned values from a `with_*` callback if they must outlive the query. A visitor can call
the consumer before a later failure or cancellation. Stage changes until the operation returns
successfully and review its coverage before replacing cached data. Build ship, parts and mining
indices on the same parsed session. The [equipment selection guide](#choose-the-equipment-scope)
lists the queries for original definitions, declared constraints and resolved default equipment.

For a file export, use `CatalogFile::create_protected` inside the lazy file factory with the
Archive's write protection. Create an `ArchiveWatch` for the same opened Archive and pass it
to `file.commit_if_current(&watch)` after writing succeeds. The commit checks the source stamp
immediately before replacing the destination. A changed Build or cancellation preserves the
prior file and reports any separate cleanup failure. A generic `Write` sink leaves staging
and rollback with the caller.

## Choose the evidence for a read

Existing calls keep their checked defaults. Opt in on the call that needs
values without optional field attribution or dependency coverage. The choice
does not change other callers, including the next read on the same session.

| Input | How to request values |
| --- | --- |
| Direct Archive readers for XML, terrain, Shops and Starmap placements | Use `catalog_queries::ArchiveValuesOnly::new(&archive)` and the corresponding method. The method reads the inputs required by that selection. |
| Session queries, including harvest and facility placements | Choose languages when opening the [session](#reuse-an-archive-session). Use `let parsed = session.parsed(cancel)?;` and call the method on `parsed.values_only()`. |
| Decoded DataForge Entry for a standalone `_from` query | Start with `CatalogQuerySession::from_entry` for the same Archive and Entry, then use the parsed view. An unrelated Entry is rejected. |
| General and VR client settings | Call `read_client_profile_settings` or `read_client_profile_settings_for` on the Archive view. |

For a free function that delegates to a session, use its session method name
on the values view. The following shorter module names and their `_from`
forms all use `CatalogLanguageSelection::Selected(&[])`. Keep the same
selection and cancellation token. The callback receives the values type.

| Function in `catalog_queries` | Method on `parsed.values_only()` |
| --- | --- |
| `quality::with_distributions` | `with_quality_distributions` |
| `quality::with_quantizations` | `with_quality_quantizations` |
| `quality::with_quantization_resources` | `with_quality_quantization_resources` |
| `crafting::with_global_params` | `with_crafting_global_params` |
| `crafting::with_pools` | `with_blueprint_pools` |
| `crafting::with_reward_sources` | `with_blueprint_reward_sources` |

Values results carry `unassessed`. Check the terminal result and the reported
read failures before consuming staged rows. An empty failure list gives no
assurance about completeness or the absence of encrypted input. A caller
that needs either assurance must use the checked read.

`catalog_language_policy` returns the supported language policy.
`ship_store_pledges` parses the bundled snapshot. Neither examines Archive
fields. Likewise, `read_variant_groups` uses vehicle structure, crew and tag
data to decide group membership and ranking. These are inputs to the answer.
None of these operations collects optional field origins.

Catalog files, reduced Basetool uploads, versioned ship exports and origin
receipts require their prescribed checks. A values result cannot supply
those checks. See [ADR 0357](adr/0357-source-encryption-provenance-is-explicit-per-data-value.md),
the [CLI reference](cli-json.md#values-only-queries) and the
[MCP options](commands.md#mcp-server).

## Export a reduced Basetool file

`write_basetool_catalog_file` builds the fixed Basetool scope from one opened
Archive. It takes a caller-owned scratch directory and a lazy `CatalogFile`
factory. The source reads and decoded size check complete before the factory
runs. The returned summary carries the format and wire version plus the
decoded and compressed byte counts. Publish the returned file with a watch
created before the export.

```rust,no_run
use std::error::Error;
use std::path::Path;
use std::time::SystemTime;

use p4kx_export::{BasetoolCatalogOptions, BasetoolCatalogSummary, CatalogFile};
use p4kx_extraction::{Archive, ArchiveWatch, ArchiveWriteProtection, CancelToken};

fn export_basetool(
    archive: &Archive,
    scratch: &Path,
    output: &Path,
) -> Result<BasetoolCatalogSummary, Box<dyn Error>> {
    let cancel = CancelToken::default();
    let protection = ArchiveWriteProtection::new(archive.path(), cancel.flag())?;
    protection.ensure_writable(scratch, cancel.flag())?;
    let watch = ArchiveWatch::new(archive);
    let mut options = BasetoolCatalogOptions::new(SystemTime::now());
    options.cancel = Some(&cancel);
    let (summary, file) = p4kx_export::write_basetool_catalog_file(archive, &options, scratch, || {
        CatalogFile::create_protected(output, &protection, &cancel)
    })?;
    file.commit_if_current(&watch)?;
    Ok(summary)
}
```

The archive-to-file operation uses the reduced producer's memory acceptance
limit. The per-query memory limit applies to individual scoped data reads.
The CLI takes an explicit `.json.zst` destination using
`p4kx catalog basetool <archive> --out <file.json.zst>`. Use
`p4kx_export::basetool_catalog_schema()` for structural validation of the wire
format. [Reduced format and selected fields](catalog-basetool-scope.md)

## Blueprint categories and gameplay properties

Use `p4kx_export::catalog_queries::read_blueprint_category_lists` to read canonical Blueprint
category lists directly from an opened Archive. Supply `CatalogRecordSelection::All` to
read the domain, `Guid` to read all matching physical declarations, or `RecordIndex` to read a
known physical Record in the current DataForge. The physical index is local to the selected
input. The `_from` form reuses an already decoded `DataForgeEntry` from the same Archive.

The query opens the complete DataForge and projects the selected category-list bodies.
Category links retain their target header and resolution state. Their order, duplicates, null
slots and dangling links match `declarations.blueprintCategoryLists` in the complete Catalog.
The snapshot carries family availability, unreadable Record positions and encryption markers.
The query opens no localization or placement payloads.

Use `read_blueprint_categories` or `read_blueprint_categories_from` to read the physical
Blueprint Category definitions in `definitions.blueprintCategories`. The result has the same
eight directly sourced header fields and category selection policy as the full Catalog.
Both Blueprint readers share the DataForge-only read path.

For an import that does not require field origins or dependency assessment,
call these methods on `parsed.values_only()`.

| Method | Retained data |
| --- | --- |
| `read_blueprint_categories` | Owned physical category headers |
| `read_blueprint_category_lists` | Owned headers and every original category slot |
| `with_blueprints` | Definitions, tiers, presentation choices, unsupported ranges and translations |
| `with_blueprint_pools` | Pool definitions, authored name keys and total weights |
| `with_localized_blueprint_pools` | The same pool data with the selected translations |
| `with_blueprint_reward_sources` | Physical occurrences, source and pool read counts, and selection failures |

The two owned readers return `OwnedRecordValues`. The callbacks receive
`BlueprintValues`, `crafting::BlueprintPoolValues` or `crafting::BlueprintRewardValues`.
Results carry `EvidenceStatus::Unassessed`. Keep treating protected text as
protected. Use the checked methods for a completeness or encryption decision.

`BlueprintRewardSelection::SourceOwners` limits the source survey to the selected
owners. An inverse `TargetPools` lookup still reads every possible source when a
target is selected. It retains the physical target index of each match, even for
equal GUIDs. Values-only reads skip the per-record field inspection and the
separate pool completeness check. Failed bodies remain visible in
`source_selection` and `pool_selection`.

Use `read_gameplay_properties` or `read_gameplay_properties_from` to query
`definitions.gameplayProperties` with the same Record selection. The query reads the authored
name, unit format, transformation and ordered name overrides with their field states and markers.

Use `parsed.values_only().read_gameplay_properties(selection, cancel)` for
a `GameplayPropertyValues` result. It keeps the owned rows, the original
transformation order, override slots, referenced public names and localization
notes. Its `selection` reports physical read failures and excluded leftovers.
The field states distinguish absent, unsupported and unreadable values.
The result reports `EvidenceStatus::Unassessed` even when no records match.

Choose `CatalogLanguageSelection::Selected` for specific localization payloads, or
`AllAvailable` for every supported language present in the Archive. An empty selection
returns public-name keys without translations. The snapshot returns referenced public-name
definitions with decoded and display forms. The requested languages describe the session policy.
The available languages list the localization payloads read successfully for this query. A query
with no admitted gameplay-property Record opens no localization payloads and returns an empty
available list. Compare physical Record indices only within the same DataForge input.

## Provenance detail

Selective SDK queries default to `ProvenanceMode::MarkersOnly`. This applies to standalone readers,
decoded-Entry readers, sessions and visitor callbacks. Where the API returns a
`SourceInventory`, it reports the profile and has zero physical source and use rows.
Sourced values serialize with `state`, `value` and `containsEncryptedSource`. Read a payload
when `state` is `present`, including `false`, zero and empty values. The encryption marker
is true for a known encrypted contributor, false when all contributors are known and unencrypted,
and null when the contributors are insufficient to reach either conclusion.

The SDK retains typed game text and media references, physical Record identities and selection
coverage. The Catalog schema uses `x-gameText` and `x-gameMedia` to identify fields with those
roles. Use `CatalogOptions::with_full_provenance` to write a separate Catalog file with
`sourceUsesRefs`, `sourceSetComplete` and their contributing physical source inventory.
Resolve those IDs inside the same Full document. Join SDK results to that document by
physical identity within the same Build.

Measurements below describe the tested revisions. Full SDK timings and inventory counts
document historical builds. Current parity tests can also report source counts from a
separate Full producer or private verification reader.

## Archive source metadata

Read `source.channel` with `p4kx_channels::channel_name(archive.path())`. Use
`Archive::file_len` and `Archive::file_modified` for `source.archiveSize` and
`source.archiveModified`. Format the optional modification time with
`p4kx_extraction::utc_rfc3339` for the catalog wire value.

`Archive::build` and `CatalogQuerySession::build` return the optional manifest
Build. Its `branch`, `version`, `change_number` and `build_id` methods supply the
corresponding catalog fields. For `source.build.publicPatch`, call
`PublicPatches::of(build)` on the launcher-log snapshot supplied to the exporter.
This lookup requires the same change number.

Use all four manifest fields in cache keys, including the full `source.build.buildId`.
Hotfixes can reuse both the version and the change number. The eight-character
prefix in the comparison view is for display only. When retaining a copy of
`Game2.dcb`, also record the checksum of its bytes and the checksum algorithm.
For the archive's declared checksum, locate the entry with
`DataForgeEntry::locate(archive)` and store both `entry.checksum().name()`
and `entry.checksum().hex()`. The directory's SHA-256 covers stored bytes,
whereas its CRCs cover decoded bytes. Hash a standalone copy separately.

On `CatalogError::ArchiveChanged`, discard staged output and reopen the archive,
its DataForge entry and any query sessions. Full catalog builders check the
input before projection and around serialization. A caller-owned stream can
already contain bytes on error. Use `CatalogFile::commit_if_current` with the
watch for the original archive to check again before publishing the file.

The complete Catalog replay on LIVE 13220821 and PTU 13248297 verifies the
channel, size, modification time and four manifest Build fields against the
same receipt and the installed Archive. The installed Launcher logs had no
entry for either exact change number. Both catalogs carried `publicPatch: null`.
Synthetic tests cover a matching Launcher entry and an entry for a different
change number.

For a reproducible comparison, copy the available `log.log` and `log.old.log`
to a private directory before generating the Catalog. Set `P4KX_LAUNCHER_LOGS`
to that directory for **both** the producer and the comparison. Keep the
snapshot unchanged and record its checksums privately. Set `P4KX_DATA_P4K`
to the same Archive and `P4KX_CATALOG_MEASUREMENT_DIR` to the completed
measurement directory for the comparison below.

The test requires at least one log file. An isolated producer profile with
no logs can legitimately yield `publicPatch: null` even when a separate
desktop profile knows the exact patch. A later lookup against that desktop
profile cannot verify the isolated export. The reduced Catalog uses the
same rule at `catalog.source.build.publicPatch`.

```text
cargo test --locked -p p4kx-export --test real_archive real_archive_catalog_table_parity::installed_public_patch_matches_the_same_catalog_build -- --ignored --exact --test-threads=1
```

For a producer known to have had no Launcher logs, point `P4KX_LAUNCHER_LOGS`
at an existing empty directory and run
`real_archive_catalog_table_parity::installed_public_patch_is_null_without_launcher_logs`
instead. Record how the producer was isolated. This checks the explicit null
case only. A positive comparison still requires a matching log entry.

The catalog's writer version, timestamp and Archive-key usage describe its export.
Use immediate field markers in a selective result. A Full Catalog carries the
physical source inventory for resolving its contributor references.

## Original location vocabulary

See the [paired LIVE and PTU comparison](catalog-sdk-comparisons.md#installed-location-and-travel-comparisons).

Use `catalog_queries::location_vocabulary::with_location_vocabulary` or its `_from` form
for the canonical `definitions.locationClasses`, `locationFunctions`, `locationSizes`,
`locationResourceSlots` and `locationRegistries` rows. Query sessions and parsed views
expose the same operation.

Choose one `LocationVocabularyFamily`, then select all admitted Records in that family,
every physical occurrence of a GUID, or a single `CatalogRecordSelection::RecordIndex`.
The snapshot carries the matching typed row variant, Build, family availability,
selection coverage and encryption markers. The rows follow the Catalog's GUID and physical
Record order. Scope labels, resource slot tags and registry members keep the authored
values and original positions. Resolved registry members retain target header evidence.
Use the target family's query to inspect the reached definition.

Use `parsed.values_only().with_location_vocabulary(family, selection, cancel, inspect)`
for a preview of any of the seven families. `LocationVocabularyValues` retains
the typed rows, including definitions with only a header, repeated members,
null slots and dangling references. Its `selection` reports physical read
failures and skipped Records. The result and sourced fields report
`unassessed` even when the selection is empty.

The query reads selected DataForge bodies and any required target headers. It opens
no locale or placement payloads. Before publishing consumer-owned results, check outer
query success and the selected coverage.

The Windows AMD64 `real_archive` test
`real_archive_scoped_equipment_sdk::location_vocabulary_parity::installed_location_vocabulary_cold_query`
ran each family with an `All` selection in a fresh process. Each run used the
installed Archive and checked complete source coverage and the contributing
source closure. All 14 Archive and manifest stamps matched before and after
the runs.

| Catalog dataset | LIVE `13220821` availability and rows | PTU `13260598` availability and rows |
| --- | --- | --- |
| `/definitions/locationClasses` | `Absent` (0) | `Available` (9) |
| `/definitions/locationFunctions` | `Absent` (0) | `Available` (15) |
| `/definitions/locationSizes` | `Absent` (0) | `Available` (5) |
| `/definitions/locationResourceSlots` | `Available` (3) | `Available` (66) |
| `/definitions/locationRegistries/classes` | `Absent` (0) | `Available` (1) |
| `/definitions/locationRegistries/functions` | `Absent` (0) | `Available` (1) |
| `/definitions/locationRegistries/sizes` | `Absent` (0) | `Available` (1) |

The six `Absent` LIVE families each had no matching original type declaration.
The LIVE resource slots and every PTU family traced contributing values to
one physical source per family.

| Build | Maximum Windows lifetime private commit (bytes) | Maximum Windows lifetime working set (bytes) |
| --- | ---: | ---: |
| LIVE `13220821` | 1,091,608,576 | 1,021,853,696 |
| PTU `13260598` | 1,114,972,160 | 1,032,101,888 |

Both lifetime peaks stayed below 2,000,000,000 bytes in every process.
The test executable was built from `1ea6a27fa8a430fd1d7cb1aef97640a846d19fea`
with the location vocabulary witness. Its SHA-256 was
`fe34e0e11643b00a44c21a7f77eec0b039323faf5fae1a8f0cc03f29d1219e01`.
The same executable compared all seven ordered tables with each installed Build's
completed Normal Catalog. The comparison matched the availability states above,
70 contributing uses on LIVE and 1,457 on PTU, each resolving to one physical
source.

| Build | Normal producer | Elapsed seconds | Peak private commit (bytes) | Peak working set (bytes) |
| --- | --- | ---: | ---: | ---: |
| LIVE `13220821` | `23addc5e164f65a28a6f258302b30453b331edce` | 4,126.206 | 1,091,653,632 | 1,023,537,152 |
| PTU `13260598` | `93d92ca20bef8a8c3731339214a3301124ade7ba` | 4,107.900 | 1,114,607,616 | 1,033,596,928 |

## Freight elevator placements

Read [SOC entity attachments](nyx-asset-queries.md#soc-entity-attachments) on
`p4kx_model::SocEntity` for the radius, attachment type, target and local parent
offsets. Keep these attributes separate from location inventory declarations.
A placement alone cannot establish player access or shared storage.

## Location entity declarations

Use `with_location_entity_declarations` or `with_location_entity_declarations_from` for the
canonical `definitions.locationEntityDeclarations` rows. This API supports All, GUID, and physical
RecordIndex selection, with an optional ordinary Catalog path Filter. The same entry points are
available on a query session or its parsed view. The query opens the requested localization
payloads for delivery descriptions after it finds a readable definition. Inside
`with_localized_queries`, checked and values-only reads reuse the selected index and report
their own localization notes. An empty selection or one containing only unreadable definitions
reports no available languages.

Entity declarations, location inventories and vocabulary queries process one decoded owner
tree at a time. They retain the projected rows for canonical ordering and the callback.

The snapshot retains duplicate physical owners, selection coverage, protected texts and
encryption markers. `resolve` joins a compatible resolved Reference from the same DataForge
to a returned physical definition. Consumers distinguish a dangling source Reference from a
resolved target excluded by the active selection using the Reference's source status. A link does
not cause the target's payload to be read automatically.

Use `parsed.values_only().with_location_entity_declarations(selection, filter, cancel, inspect)`
for the same physical rows and selected translations without field origins
or a dependency assessment. The returned `RecordValues` exposes the same
`resolve` join. Its `game_text` lookup keeps delivery descriptions in the
protected domain. Check `selection` for unreadable headers and bodies.

The `hauling_target_bindings()` accessor on a ContractGenerator definition addresses the original
pickup and drop-off arrays through the same definition's source arena. It is available in both the
generator query and the logical contract query. Bindings point to individual owning orders at all
authored levels, including contract and sub-contract overrides.

## Archive values for XML documents and materials

Use `catalog_queries::ArchiveValuesOnly::new(&archive)` with the same
selection and cancellation token as the corresponding free function.

- `read_flare_libraries`, `read_radar_audio` and `read_subsumption_events`
  return `LooseDefinitionValues<Row>`. Check `failed_entries` for documents
  that could not be read or projected. An Event ID selects all matching
  documents and preserves the original event arrays. The checked query
  also assesses whether the match is unique.
- `read_material_surfaces(entry_index, cancel)` returns `MaterialSurfaceValues`
  with the original physical Entry index and ordered material declarations.
  Empty names and missing attributes remain distinct. A failed read or
  malformed document returns an error.

These reads verify payloads and report `unassessed` even for empty results.
Use the checked functions for encryption markers and coverage.

## Lens flare libraries

Use `catalog_queries::flares::read_flare_libraries` to read the physical rows from
`definitions.flareLibraries` without decoding DataForge. Select all, an Archive Entry index,
or an exact Archive-relative path. The query reports parameter encryption markers, directory-only
texture links, and any required library reads or projections that failed. [Lens flare contract](catalog-flare-libraries.md)

## Archive values for terrain and particles

Use `catalog_queries::ArchiveValuesOnly::new(&archive)` to read loose definitions
without opening DataForge. Call `read_soils`, `read_soil_texture_sets`,
`read_ecosystems`, `read_shading_classes`, `read_geology_sets` or
`read_geology_texture_sets` with a `LooseDefinitionSelection` and an optional
cancellation token. For `read_particle_libraries`, pass a
`ParticleLibrarySelection` and the token.

Each call returns `LooseDefinitionValues<Row>`. Both the result and sourced fields
report `unassessed`. The reader verifies checksums, preserves physical row order and
resolves authored links. It reports failed owners and undecidable GUID candidates
in `failed_entries`. Use the checked free functions for encryption markers and
selection coverage, including when a query returns no rows.

## Original ecosystems and terrain shading classes

Use `terrain::read_ecosystems` or `terrain::read_shading_classes` for
`definitions.ecosystems` and `definitions.shadingClasses`. The shared
`LooseDefinitionSelection` accepts all admitted Entries, a physical Entry index,
an Archive path, or an authored GUID. Direct selections open only their
selected owner definitions. Duplicate-owner issues describe that scope.
GUID selection reports unreadable possible aliases separately.

The queries preserve original protected labels, sound declarations,
texture and mask selectors, numeric tokens and additional raw fields with
their encryption markers. Texture paths consult directory Entries and never open
texture payloads. These queries require no DataForge or localization. The
returned data describes the selected original definitions.

## Original geology definitions

`catalog_queries::terrain::read_geology_sets` and
`read_geology_texture_sets` expose the canonical `/definitions/geologySets` and
`/definitions/geologyTextureSets` rows. Both accept all, GUID, Archive path or
physical Entry index selection and return encryption markers and scoped diagnostics.

Geology sets retain the original asset order, numeric tokens and candidate evidence.
Nonzero linked GUIDs use the canonical four terrain families. Texture sets retain
the ground and biplanar layers and use the Archive directory to resolve texture
selectors. Both queries work without DataForge and leave texture payloads unopened.

## Original soil definitions

Use `soils::read_soils` or `soils::read_soil_texture_sets` for `definitions.soils`
and `definitions.soilTextureSets`. Both accept a `LooseDefinitionSelection` by
all admitted Entries, physical Entry index, Archive path, or authored GUID.
They retain physical Entry order, original number tokens and encryption markers.

A direct Entry or path selection opens only its selected owner definitions.
Owner duplicate diagnostics apply to returned rows. A direct selection gives no
evidence of uniqueness outside that scope. A GUID selection discovers all possible
physical owners and reports unreadable candidates separately.

A nonzero texture-set GUID in a selected soil consults the original GUID fields of the
four canonical terrain target families. Matching Entries retain their physical identities
and families. An unreadable possible target can leave the link unavailable while a
readable owner is complete. Scope completeness describes the owner selection.
The Full Catalog keeps the original field contributors for both datasets.

Texture sets resolve texture paths from Archive directory metadata. Neither query
opens DataForge, localization or texture payloads.

## Planet and creature values

Use `catalog_queries::ArchiveValuesOnly::new(&archive)` or
`parsed.values_only()` with `read_climate_assets`, `read_geology_assets`,
`read_creatures` or `read_planet_resources` to skip optional source attribution
and the assessment of selection completeness. Each method accepts the same
selection and cancellation token as its checked counterpart.

The direct methods open DataForge on demand for a selected nonzero Record
GUID or a valid tint palette Record path. Each call shares its database across
the selected links. Use the parsed view to reuse it across calls.

`LooseDefinitionValues<Row>` keeps the Build, availability, physical row order,
duplicate identities, field states and resolved candidates. Each sourced field
and the result carry `evidence: "unassessed"`. The SDK still verifies document
checksums and reads the target definitions and Record headers needed for links.
`failed_entries` identifies unreadable or malformed owner documents by physical
Entry index and diagnostic code, including undecidable GUID candidates.

Use the regular parsed methods when you need encryption markers or proof of
absence. An empty failure list alone cannot establish complete selection.

## Original planet resource definitions

Use `catalog_queries::planet_resources::read_planet_resources` for the typed rows under
`definitions.planetResources`. `EntryIndex` takes a physical directory index in the opened
Archive. `ArchivePath` retains every occurrence of the same normalized path. `Guid` compares
the nonzero authored identity against each eligible resource document and retains duplicate
owners in physical directory order. `All` visits every eligible resource Entry.

The query keeps original GUID spelling, names, the mining flag, tint palette selectors and
both kinds of palette targets. Exact path and Entry selection leave other resource payloads
unread. GUID lookup reads candidate resource documents and resolves palette targets for the
matching rows. Only a selected DataForge palette path requires a DataForge payload. Use
`read_planet_resources_from` or the session and parsed-view methods to reuse an already
decoded Entry. Directory-only palette resolution leaves the target payload unread.

`PlanetResourceSnapshot` includes Build identity, physical Entry availability, encryption
markers and unsuccessful read, projection or GUID-candidate counts. A healthy directory and a
complete selected scan allow the query to prove absence. Palette lookup can still report
unresolved or ambiguous references on readable rows. Identity and links describe the loose
definition, with no planet or biome assignment. The Full Catalog keeps the original
contributors to the resource and palette-link fields.

For the installed witnesses, set `P4KX_DATA_P4K`, the exact Build change number in
`P4KX_PLANET_RESOURCE_BUILD` and one original resource Entry path in
`P4KX_PLANET_RESOURCE_PATH`. Use `installed_planet_resource_sdk_matches_one_physical_definition`
when the path identifies one Entry. Use `installed_planet_resource_sdk_proves_exact_path_absent`
when the path is absent. Run either filter with
`cargo test -p p4kx-export --lib <test-filter> -- --ignored --nocapture`. The tests verify the
archived source or the complete directory lookup and report only the Build and definition count.

## Original climate assets

`catalog_queries::climate::read_climate_assets` reads `/definitions/climateAssets`
by owner GUID, Archive path, physical Entry index or all owners. The typed rows
include authored growth buckets, climate ranges, shading roles and original
sub-asset slots. The matching loose resource and shading GUIDs use the same
candidate links, resolution states and encryption markers as the Catalog.

The standalone query opens DataForge when a selected sub-asset declares a nonzero
Record GUID. The SDK correlates the GUID with the original Record headers.
Applications that already have a query session can reuse its parsed DataForge.
Geometry, material and audio fields retain their authored values. Media payloads
stay unopened.

## Original geology assets and creatures

See [navigation, harvest placements, material slots and particle textures](nyx-asset-queries.md)
for selective joins across authored assets.

`catalog_queries::terrain::read_geology_assets` and
`catalog_queries::creatures::read_creatures` expose
`/definitions/geologyAssets` and `/definitions/creatures` by GUID, Archive path,
physical Entry index or all owners. Both share the canonical Catalog projection
and return the values, field states and encryption markers for the selected rows.

Entity class references use original DataForge Record headers. The standalone
queries open DataForge when a selected owner declares a valid nonzero Entity
class GUID. Query sessions can reuse a parsed DataForge. Geology asset references
use Archive directory lookups for geometry, material and mineable paths. The
queries leave models, materials, textures and audio payloads unopened.

### Installed Terrain cold reads

On Windows AMD64, each standalone query ran in its own process on LIVE
`13220821` and PTU `13260598`. Numeric counts below are Available results.

| Definitions | LIVE | PTU |
| --- | ---: | ---: |
| `ecosystems` | 131 | 163 |
| `shadingClasses` | Absent | 13 |
| `geologySets` | Absent | 6 |
| `geologyTextureSets` | Absent | 3 |
| `geologyAssets` | Absent | 68 |
| `creatures` | Absent | 6 |
| `climateAssets` | Absent | 35 |

All 14 reads completed with stable Build and Archive stamps. The largest
private commit was 1,137,717,248 bytes and the largest working set was
1,058,566,144 bytes. The verifier was built from
`eed6c4b45f7faf4ce325c3a99f6f97281a33b572`.

### Comparison with the complete Catalog

On both Builds, the Full-profile Terrain verifier streamed the complete Normal Catalog
and matched all seven definition tables, including availability, ordered
rows, and the source uses and physical sources referenced by those rows.
LIVE matched 3,669 uses from 132 physical sources. PTU matched 35,554 uses
from 391 physical sources. The largest private commit was 1,138,044,928
bytes and the largest working set was 1,064,734,720 bytes.

The matching Normal Catalog producer revisions were
`23addc5e164f65a28a6f258302b30453b331edce` on LIVE and
`93d92ca20bef8a8c3731339214a3301124ade7ba` on PTU. The verifier used the
same revision as the standalone reads and checked the Build and Archive
stamps before and after each comparison.

The current SDK emits marker-only rows. The comparison validates the Full Catalog
field origins before comparing the selected values, states and markers.

On Windows AMD64 with the marker-only SDK, two fresh processes each completed
one installed scope with an empty source-use and physical-source inventory.

| Build | Definition | Rows | Process time (s) | Peak private memory (bytes) |
| --- | --- | ---: | ---: | ---: |
| LIVE `13220821` | `ecosystems` | 131 | 5.948 | 947,838,976 |
| PTU `13329268` | `climateAssets` | 35 | 9.028 | 968,486,912 |

These process measurements included Archive opening and sampled private memory
every 50 ms. The Windows file cache was retained.

## Arena Commander spawn loadout presets

Use `catalog_queries::game_modes::with_spawn_loadout_presets` to read authored spawn
rules and loadout layers with one DataForge parse. Select all matching Records, one
physical Record index, or the matches for one GUID. Choose the languages for
localized labels. Use `with_spawn_loadout_presets_from` with an already decoded
DataForge Entry, or call the query on a shared `CatalogQuerySession` or
`ParsedCatalogQueries` for repeated lookups.

The marker response includes the authored custom selection policy. A mode can
supply the name and icon directly or declare a custom preset under
`spawning.value.playerSpawnProperties.value.loadoutSetup.value.customLoadout`.
The inline preset has its own localized label reference, icon and ordered default
items. Fields absent in the source retain their `absent` state. Use the mode's
forced-loadout reference to find the layer and its ordered shared and team presets.
Saved player selection and the game's resolved player loadout are runtime state.
The [CLI response](cli-json.md#spawn-loadout-presets) defaults to markers.
Version 2 uses `parsed.values_only().with_spawn_loadout_presets` and retains
physical selection errors alongside the localized rows.

## Weather configurations

Use `catalog_queries::weather::with_electrical_behaviors` for the canonical
`configurations.electricalBehaviors` rows. Select all owners, an original GUID or a physical
Record index. The query shares the catalog's source projection for lightning effects and
their ordered target modes. Reuse a parsed session or an already decoded DataForge Entry
for repeated lookups. [Weather configurations](catalog-weather.md)

## Water interactions

Use `catalog_queries::equipment::water::with_water_wakes` and
`with_thruster_water_effects` for `configurations.waterWakes` and
`configurations.thrusterWaterEffects`. Both accept `CatalogRecordSelection`.
For an interactive inspection, keep a parsed session and call its methods of the same name.

```powershell
p4kx catalog $archive --filter argo_atls_geo_ikti_ntls --provenance full --out wakes.json
p4kx catalog $archive --filter aegs_avenger_thruster --out thruster.json
```

Each row identifies its owner by GUID, record path and physical record index.
`componentOrdinal` indexes the full `StaticEntityClassData` array from zero.
Several wake entries can share one owner. A thruster's `cutoffSpeed` belongs to the
thruster item. Select that item's path or GUID when querying its water effect.

`speedRange`, `foamRange` and `hitDepthRange` keep their authored minimum and maximum.
`foamNoiseStrength`, `foamWidthExponent` and `waterSimSize` are individual numbers.
Read each source state before using its value. An older archive can contain a wake or
thruster entry with absent fields. A present zero retains its floating-point bits.

## Actor and canvas queries

The following session methods also have free functions in
`catalog_queries::equipment::component_definitions::environment`.
Each accepts the same record selection as the water queries.

| Method | Configuration | Data |
| --- | --- | --- |
| `with_actor_force_reactions` | `actorForceReactions` | Sustained wind-to-lean range and wind impulse settings |
| `with_actor_movement_modifiers` | `actorMovementModifiers` | Smoothing, angles, force thresholds and slowdown multiplier |
| `with_actor_status_effects` | `actorStatusEffects` | Stats, effect setups, statuses and ordered triggers |
| `with_canvas_bindings` | `canvasBindings` | Scene and library widgets, export flags, ordered operations and bindings |
| `with_canvas_styles` | `canvasStyles` | Brand, default, embedded and inline rules, scene and library widgets, ordered style tags |
| `with_ui_styles` | `uiStyles` | Reusable style entries, colors and text modifiers |
| `with_ui_external_colors` | `uiExternalColors` | Reusable color definitions and their concrete variants |

Follow `actorStats[i].effectSetup.actorStatuses[j].statusEffectTriggers[k].value`
through the sourced values to inspect `baseDamage`, `minDamage` and `damageFalloff`.
The trigger type and the concrete value type describe how the source stores the effect.
The catalog reports authored values. Applying them to a player requires runtime context.

For a canvas, preserve the indices in `scene[i].styleTags[j]` while reading each slot's
state. An explicit `null` occupies a slot. Filtering it out changes the position of
subsequent tags. Use a present reference's GUID to compare targets across builds.

## Interactions, cockpit displays and UI owners

Open a `CatalogQuerySession` and call `parsed(cancel)?` once for several calls.
Each method accepts a `CatalogRecordSelection`, cancellation token and callback.
Use physical record indices within a single DataForge. Inspect each reference's status
before following it. A GUID can still be present when the target is missing.

| Session method | Free function module under `catalog_queries::equipment` | Table under `configurations` |
| --- | --- | --- |
| `with_interaction_condition_presets` | `interactions` | `interactionConditionPresets` |
| `with_seat_dashboards` | `dashboards` | `seatDashboards` |
| `with_display_view_lists` | `component_definitions::displays` | `displayViewLists` |
| `with_display_views` | `component_definitions::displays` | `displayViews` |
| `with_ui_owners` | `ui_owners` | `uiOwners` |

Read `SharedInteraction::condition_list()` on each present interaction. Its
`preset_list()` contains ordered references. Resolve each distinct physical index
once, then reuse the results at every referenced slot. Keep inline conditions and
hiding predicates separate. The preset rows expose `conditions`, `conditionToHideParams`,
the concrete `sourceType` and the inherited `conditionDisplay`. Inspect
`additionalFields` for subtype-specific data, including nested predicates.
A present condition can have no fields of its own.

For cockpit displays, follow `mfdParams.value.availableViews` to a list. For each
entry in `views`, keep all `masterModeViews` positions, including repeated references
and explicit nulls. Resolve the linked display name through `texts.gameTexts` with
the requested languages. A filtered catalog includes resolved lists and views of
selected dashboards and presets of selected interactions. The selective SDK calls
read each table independently.

`uiOwners` reports `loadDistance` at each component ordinal. A present zero is distinct
from an absent distance. Query `with_canvas_bindings` for `scene` and `library` names,
`exportNode` flags and ordered `operations`. Keep the operation type, path and weak
links with each binding. Match canvas tables by their physical source index.
`with_canvas_styles` remains independent of the operation list.

### Following a canvas style

1. Query the canvas by GUID or physical Record index. Read `style`, the ordered
   `brandStyles` and `defaultStyles`. Each brand keeps its own `brandIdentifier`
   and optional `sharedStyles` link. Preserve repeated entries and null slots.
2. Follow present style links with `with_ui_styles`. Match their resolved indices
   within the same archive. An unresolved link retains its GUID and status.
   Inspect `entries`, the canvas's `embeddedStyles` and each widget's `inlineStyles`.
3. Read each rule's `conditionsList`, `modifiers` and `transitions` in order.
   Each concrete condition or action exposes `sourceType` and `additionalFields`.
   Start at `roots` and follow each field's `value.valueIndex` into that unit's `values`.
   Struct fields and array elements point to their children in the same list.
   Keep the array position even when a child is null. A record reference carries
   the target GUID and resolution status, including for nested modifier operands.
4. Use `with_ui_external_colors` for a referenced external color. Inspect the
   concrete color's members in its own `additionalFields` arena.

A path-filtered catalog includes shared styles selected by its canvases and
external colors used by their rules and style definitions. Each physical
definition appears once. The three SDK queries select their own rows independently.
The Basetool profile omits these UI tables.

## Particle libraries

Use `catalog_queries::particle_libraries::read_particle_libraries` to select the
canonical `definitions.particleLibraries` rows by physical Entry index or across
the family. Exact Entry selection opens only the selected eligible XML or CryXml
payload. The typed rows retain ordered markup, typed rain occlusion and encryption
markers. Use the returned Entry counts to check read and selection coverage.
The [Archive values view](#archive-values-for-terrain-and-particles) keeps the
same XML order and field states while skipping optional evidence.
[Particle library sources](catalog-particle-libraries.md)

## Subsumption Event documents

Use `catalog_queries::subsumption_events::read_subsumption_events` for the
canonical `definitions.subsumptionEvents` documents. An Event ID lookup selects
documents containing that exact ID. Each returned document retains its other
events and their original order. Check the returned selection and read coverage
when distinguishing an unmatched ID from an unavailable configuration.

### Installed Archive XML cold queries

The signed Windows AMD64 debug verifier `db8aab0526b1ba0fcc19359404116791fd7794da`
ran both All queries in fresh processes with one Rayon worker. Archive and
Build stamps stayed stable. Both queries emitted marker rows with zero
physical sources and source uses in their result inventories.

| Build | Dataset | Rows | Elapsed s | Peak private bytes | Peak working set bytes |
| --- | --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | `particleLibraries` | 877 | 11.574 | 953,372,672 | 957,464,576 |
| LIVE `13220821` | `subsumptionEvents` | 1,455 | 4.905 | 953,393,152 | 957,493,248 |
| PTU `13340069` | `particleLibraries` | 882 | 12.818 | 974,225,408 | 994,947,072 |
| PTU `13340069` | `subsumptionEvents` | 1,484 | 5.167 | 974,086,144 | 978,018,304 |

The verifier SHA-256 was
`fc011a15db1d40eca82c6603d4938c453efc7bc3f4adb012f6f211b31c41c0aa`.
The [paired comparison](catalog-sdk-comparisons.md#xml-lookup-evidence)
streams both tables and reports unique, ambiguous and absent Event ID lookups
separately. The installed comparison remains pending.

## Radar audio configuration

Use `catalog_queries::radar_audio::read_radar_audio` to read original rows from
`configurations.radarAudio` by physical Entry or across the selected configuration family.
The SDK retains ordered nodes, values, encryption markers and explicit selector states. The
query reads the configuration directly from the Archive directory and XML. [Radar audio](catalog-radar-audio.md)

## Client profile documents

Use `read_client_profile_settings` for both documents or `read_client_profile_settings_for` with
`ProfileKind::General` or `ProfileKind::VirtualReality` for one payload. The typed rows match
`configurations.clientProfileSettings.documents` in General then VR order. A single-profile
query retains the unselected document's directory candidates and status. Both calls return the
Archive Build, values and encryption markers. Candidate `inputRef` values identify physical
Entries within the report. The standalone CLI report also uses markers by default.
With `--provenance full`, it uses `write_client_profile_settings_with_origins` to include
the detailed source inventory.
[Profile document contract](client-profile-settings.md).

Use the same method names on `catalog_queries::ArchiveValuesOnly::new(&archive)`
to receive `ClientProfileValues`. Both profile slots keep their physical
candidates, selection status and ordered XML contents. A single-profile call
leaves the other payload unopened. The directory must still permit a safe
selection. Ambiguous, unreadable and malformed profiles remain distinct.
The result and its sourced fields report `unassessed` and omit the evidence
inventory.

## Localization Entry metadata

Use `catalog_queries::localization::catalog_language_policy` for the static
`texts.languagePolicy` object. The function requires no Archive or session.
Use `selects_available_supported_languages()` to check whether the Catalog selects the
supported languages with localization Entries available. `uses_translation_fallback()`
returns false because a missing translation stays absent in its language. Individual SDK
queries can request an explicit language subset.

Use `catalog_queries::localization::with_language_sources` for the canonical
`texts.languageSources` map. It reads and indexes the requested localization Entries directly
from the Archive and supplies each Entry's path, encoding, lossy-decoding flag, malformed-line
count and encryption markers. `AllAvailable` returns the same supported-code map as the
complete Catalog. `Selected` returns only the requested codes. The map distinguishes a requested
language absent from the Archive from a language outside the request.

The callback receives the Build and notes with an empty source inventory. The query reads the
Archive directory and localization Entries. A failed requested read returns an error.
Publish caller-owned state after the outer query returns successfully.

Use `ArchiveValuesOnly::new(archive).with_language_sources(selection, cancel, inspect)`
for a request without origin or coverage assessment. The callback receives the
same metadata and decoding notes, including malformed-line counts. Its report
is `unassessed` even for an empty selection. It has no source inventory.
Missing selected languages remain absent. Requested encrypted Entries still
require a valid key.

Verify the original localization Entry metadata on an installed Archive with
P4KX_DATA_P4K and the configured testkit key. Set P4KX_DATA_P4K_B for a second input.
The witness checks the original physical Entries and their independently read metadata.

~~~powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_language_sources_sdk::language_source_sdk_matches_original_archive_entries -- --ignored --exact --nocapture --test-threads=1
~~~

For the complete map and its contributing source rows, use
`real_archive_language_sources_sdk::language_sources_match_the_complete_catalog`
with the same installed Archive. Set `P4KX_CATALOG_MEASUREMENT_DIR` to the
matching completed Normal Full measurement and
`P4KX_LANGUAGE_SOURCES_PRODUCER_REVISION` to its exact producer revision. The
verifier streams the retained Catalog and compares the map for all supported
languages, including entries marked absent.

The signed Windows AMD64 release verifier `ecd4a9922` matched all eleven
language Entries on LIVE `13220821` and PTU `13320575`. Each process-cold
Full SDK run independently reread the original Entries.

| Build | SDK wall time (s) | SDK peak private bytes | SDK peak working-set bytes |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 2.062 | 953,270,272 | 954,978,304 |
| PTU `13320575` | 1.958 | 973,926,400 | 975,491,072 |

Separate processes compared the full map and the contributing source rows
against the independently read same-Build Full catalogs. The LIVE producer
was `8e2ab5df9` and the PTU producer was `ee63dd6d1`. The catalog comparisons
took 596.781 s and 630.934 s respectively. The comparison processes decode
the retained catalog as part of the proof. The SDK timings above come from
the isolated Entry readers. The combined receipt SHA-256 is
`c414dbc9cf185c7ff4de796081355172a0b57ceea9c57aaa30d62a1668b3abd7`.

### Texts referenced by selected records

Localized owner queries supply the typed `texts.publicNames` and `texts.gameTexts` rows
referenced by their selected records. For example, use the query for manufacturer definitions
or `catalog_queries::law::with_law` for the original infraction records and their texts.
Follow a `PublicNameRef` or `GameTextRef` to the corresponding row's `id().value()` in
that query. The original owner field sets the text domain.
The encryption marker describes the contributing inputs independently of that domain.
See the [installed text comparison](catalog-sdk-comparisons.md#installed-sdk-comparisons-for-facilities-mission-locations-and-texts)
for complete table counts and overlapping keys on LIVE and PTU.

Each row's marker reflects the contributing key lookups and inputs in the selected scope.
The same identifier in a Full Catalog can cite additional occurrences from other owners. Use
`CatalogLanguageSelection::AllAvailable` for all available supported locales or `Selected`
for a language subset. Missing translations stay absent in their language.

## Offline shop inventory definitions

Use `catalog_queries::shops::read_shop_inventories` to read original offline inventory
definitions. `EntryIndex` reads one physical Archive directory Entry. `ArchivePath` matches
every eligible Entry at a normalized Archive path. `All` includes every eligible inventory
file. Use the physical index from the opened Archive to read an individual file.

The snapshot uses the same rows as `definitions.shopInventories`. It keeps the original JSON
token order and numeric digits, typed navigation to inventory fields and encryption markers.
A verified empty file retains an absent document. An invalid or unreadable selected Entry
retains its own document state and scoped failure count. `coverage.failures` identifies each
failed Entry by physical index, stage and diagnostic code. Key-required and wrong-key failures
retain their original reason. An indexed lookup retains the selected physical Entry index and
original path. An out-of-range index returns an absent result when directory coverage establishes
that outcome. The query opens neither the shop registry nor DataForge.

Set `P4KX_DATA_P4K` and `P4KX_DATA_P4K_B` to the installed Archives to verify one
original inventory from each Build and an index outside each admitted directory.

```text
cargo test --locked -p p4kx-export --test real_archive real_archive_shop_inventory_v3::sdk::selective_shop_inventories_match_an_original_inventory_and_missing_index -- --ignored --exact --nocapture --test-threads=1
```

## Offline shop inventory resolution

Use `catalog_queries::shops::read_shop_inventory_resolutions` to read the canonical
`declarations.shopInventoryResolution` rows. `All` returns all admitted registry rows.
`Key` matches the exact canonical `shopKey` value, which contains the full normalized registry
ID chain. Rows sharing a normalized key use the first valid registry occurrence. The snapshot's
availability describes the source table. A missing key in an available registry returns no rows.

For a selected shop, the query searches all admitted shop container and prefab declaration
sources. An unreadable or unattributable declaration can leave any dependent result incomplete.
The query surveys the original inventory directory, then reads only uniquely targeted
non-placeholder inventory bodies. Duplicate physical targets stay ambiguous and retain their
individual identities. Values and encryption markers match the canonical catalog rows.
Query coverage reports registry admission, declaration
discovery and required read outcomes. A lookup with no matching registry row skips declaration
discovery.

This query reads the Archive directly without loading DataForge or resolving starmap links.
Use `read_shop_inventories` for the original contents of a specific inventory file.

The Full producer includes the source-use references for the same fields. The SDK parity test
compares the complete table and one exact key on the same Build using values and encryption
markers. Full-provenance comparisons on LIVE 13220821 and PTU 13248297 also validated the
reachable source inventory. Those cold `All` measurements stayed below one billion bytes
for both working set and private commit.

To repeat the parity check, set `P4KX_DATA_P4K` and
`P4KX_CATALOG_MEASUREMENT_DIR` to the Archive and its complete Catalog measurement
directory. For a cold query, set the Archive path;
`P4KX_SHOP_RESOLUTION_KEY` optionally selects a single key.

```text
cargo test --locked -p p4kx-export --test real_archive real_archive_shop_resolution_sdk::installed_shop_resolution_matches_the_same_complete_catalog_and_exact_key -- --ignored --exact --nocapture --test-threads=1
cargo test --locked -p p4kx-export --test real_archive real_archive_shop_resolution_sdk::installed_shop_resolution_cold_query -- --ignored --exact --nocapture --test-threads=1
```

## Physical shop rows

Use `catalog_queries::shops::read_shop` to select a `/shops` row by the original registry
Entry index and the XML node index of a `ShopBackup`. Obtain those coordinates from the
original registry or from the `@ID` use referenced by the Shop's `key` in a Full catalog.
Only the first eligible occurrence of a duplicate normalized key has a row.

The result uses the same sourced fields as the normal catalog. Its compatibility list
follows the catalog's last matching physical inventory rule. The inventory resolution
table can independently report multiple candidates. A shop without a registry location
needs no DataForge lookup. The standalone SDK lookup returns field values, states and
encryption markers.

`read_shops` accepts selections in request order and retains duplicates and missing
positions. Its rows share at most one Starmap name survey.
The corresponding methods on `CatalogQuerySession` and `ParsedCatalogQueries` reuse the
session's decoded DataForge and, in the parsed view, its indexes.

Use `visit_shops` for the complete `/shops` array in canonical key order. It reads the
registry and shop declarations once, opens the last matching physical inventory for
each needed stem, and shares one Starmap survey across located shops. The terminal
summary reports source availability, row count and coverage. Retain callback output only
after checking the terminal result and its coverage.
`visit_shops_from` reuses a decoded DataForge Entry, and sessions and parsed views
expose the same visitor. A standalone visit with no located shops needs no DataForge.
An exhaustive Archive directory with no registry yields `Absent` in this query.
The complete catalog producer can require the registry when exporting Starmap data.

Use `catalog_queries::ArchiveValuesOnly::new(&archive)` for a standalone
read. The visitor can deliver unlocated Shops before the first located Shop
requires DataForge. Treat callbacks as provisional until the visit succeeds.

Call `read_shop`, `read_shops` or `visit_shops` on this view or
`parsed.values_only()` with the
same arguments to skip field origins and dependency assessment. The batch shares one
registry scan, opens declarations only for admitted selections and reads the last
matching physical inventory once per requested stem. Its observations cover the
entire batch. An empty request opens no registry and carries no availability.
The visitor keeps canonical key order. All three expose observed failures, retain
ambiguous and unreadable states and mark their results as unassessed. A missing row
cannot establish absence. Use the checked methods for coverage or encryption decisions.

Synthetic fixtures compare the selected Shop row and the complete ordered array
with catalog output and exercise incomplete and ambiguous location evidence. Isolated Windows debug test processes built from
`0dbe2469c` resolved the original registry coordinate, a complete sourced Starmap
link and one nonempty inventory for one located row per Build.

| Build | Selection | Rows | Peak private commit (bytes) | Peak working set (bytes) | Seconds |
| --- | --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 | Located | 1 | 1,139,449,856 | 1,078,960,128 | 71.426 |
| LIVE 13220821 | Absent | 0 | 953,368,576 | 956,153,856 | 7.035 |
| PTU 13260598 | Located | 1 | 1,165,918,208 | 1,091,411,968 | 67.627 |

The absent LIVE node completed without inventory or Starmap name traversal. The
PTU row matched a fresh nomination from its original registry. The
[installed Shop comparison](catalog-sdk-comparisons.md#comparison-and-process-peaks)
checks the ordered Shop rows and inventory definitions against Normal Full.
Separate cold queries reproduce their ordered marker digests.

## Resolve field origins

With a Full Catalog, read its accompanying `SourceInventory`. `SourcedValue::origin` supplies the
encryption marker, completeness state and contributor IDs. Match those IDs to `iter_uses()`, then join each use's
`source()` to `iter_sources()` by `PhysicalSource::id`. Follow `ancestors()` within the same
inventory. `kind()` exposes the immutable original Entry, limited proof, directory, whole-Archive
file, standalone file or unknown variant. `stored_encryption()` describes the stored source;
`SourceUseDescription::effective_encryption()` describes the actual use's byte domain.
Use `SourceInventory::visit_uses` to process large Full inventories in identifier order.
Each callback borrows the current observation. Packed observations remain compact in the
inventory, and a callback error stops the visit.

The original Entry/declaration views retain typed states, complete integer widths and available
raw bytes. Byte ranges and declaration value offsets are relative to the immediately owning
Archive, including nested containers. A limited proof retains `SourceDetails::CaptureLimited`;
it supplies no invented full path or declaration fields. An unavailable or unknown source never
becomes unencrypted merely because a detail was omitted. These views expose the retained facts
without serialization or changes to Catalog v3.

## Reuse an Archive session

Open `CatalogQuerySession` to decode the original DataForge once for several queries. Use
`CatalogQuerySession::from_entry` when the caller already has that Archive's decoded Entry.
A session retains the opened Build and exact DataForge origin. Each request checks that the
Archive's size, modification time and Build still match. Once a change is observed, reopen the
Archive and create another session. The caller owns completed snapshots across later failures.

```rust
use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, Language};

fn query(archive: &Archive) -> Result<(), CatalogError> {
    let session = CatalogQuerySession::open(
        archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let categories = parsed.read_blueprint_categories(CatalogRecordSelection::All, None)?;
    let category_lists = parsed.read_blueprint_category_lists(CatalogRecordSelection::All, None)?;
    let properties = parsed.read_gameplay_properties(CatalogRecordSelection::RecordIndex(0), None)?;
    let _ = (categories, category_lists, properties);
    Ok(())
}
```

The language policy selects possible localization payloads for the session. Category and category
list requests open none. Gameplay property requests use the configured languages. Mining
requests use their requested language when it is in the session policy, and still return
untranslated keys when it is excluded. Each query reads its own source and dependency
scope and returns field markers. The session retains the decoded DataForge bytes.
Session methods open a parsed view for one request. For consecutive requests,
call `parsed` once and use that borrowed view to retain the DataForge's layout and lookup indexes.
Other input payloads use the Archive's configured key when the query reads them.

For a batch of localized reads, use `with_localized_queries` on the same session.
It reads and indexes the selected languages before entering the callback. A missing
language remains unavailable. An unreadable selected entry fails preparation even
when a later query would find no rows. Prefer `parsed` for sparse requests or when
you need lazy reads.

```rust
use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{CatalogQuerySession, CatalogRecordSelection};

fn counts(session: &CatalogQuerySession<'_>) -> Result<(usize, usize), CatalogError> {
    session.with_localized_queries(None, |parsed| {
        let all = CatalogRecordSelection::All;
        let makers = parsed.with_manufacturer_names(all, None, |result| result.rows.len())?;
        let places = parsed.with_mission_location_templates(all, None, |result| result.rows.len())?;
        Ok((makers, places))
    })
}
```

Contract reads, Ship sources, the part index, localized component definitions,
manufacturers, location entity declarations, mission location templates and
reputation can reuse the index when their language selection matches. Other
selections read their own inputs. Each query keeps its own evidence, notes and
counters. The scope retains the selected
text and index until the callback returns, including during concurrent reads.
The scope checks the Archive and its cancellation token around each query.
Pass the token to each query as well for checkpoints during long reads.

Use `read_harvestable_provider_presets` or its session method to read
`harvestableProviderPresets` by GUID, physical Record index or dataset. The query follows the
provider's actual preset, entity and mining component selectors. It reads no localization,
Starmap or placement payloads. The mining locations query also returns these canonical provider
rows and adds logical and physical placements.

Use `parsed.values_only().read_harvestable_provider_presets(selection, cancel)`
for `OwnedRecordValues` with the same override and preset fallback choices.
Physical selection failures remain visible. Missing mining parameters retain their
field states. This mode skips the dependency assessment and warning inventory.

## Mining resource names

The mining-location query includes the `resource_types` reached from its mineable elements.
Join by the physical `targetRecordIndex` in the element's `resourceType` reference and
the ResourceType row's source `recordIndex`. The same snapshot includes the physical target
of each admitted ore's `refinedVersion` reference. Resolve the short-name IDs in `public_names`
for the selected language. Read the encryption marker on each field.

A missing name can retain its original localization key. Consult `coverage` for unresolved
resource references and unreadable ResourceType Records when converting the snapshot to a cache.

## Measure a local mining cache

The `mining_location_consumer` example exercises the public mining-location SDK using two
installed Archives with distinct Build manifests. Build it with
`cargo build --locked -p p4kx-export --example mining_location_consumer`. Run the built
executable as `mining_location_consumer <old Data.p4k> <new Data.p4k> [language]`.
The example uses the normal archive key lookup and defaults to English.

It keeps the old typed snapshot until a refresh succeeds. It checks that a pre-cancelled
refresh and an unavailable input preserve the last successful snapshot. A warm request
checks the same path, locale, Build and file stamp and reuses the snapshot. The cold phase
starts with an empty consumer cache. The OS file cache is left in its normal state.

The example prints one JSON line per phase with timing, Build or retained Build ID, and
aggregate row and source counts and coverage on successful requests. It writes no Catalog
or persistent cache files. A successful read includes its observed coverage. Inspect that
coverage when deciding which snapshots your application can use.

An application that needs to admit the decoded DataForge input by size can pass
`DataForgeReadOptions` to an Archive DataForge read and bind the result through
`CatalogQuerySession::from_entry`. The allowance covers decoded input bytes for that read.
Measure the query process separately, including indexes, selected data and any helpers.

Run the built executable directly on an available host and verify that the
peak footprint of each SDK workflow stays below 2 GB. Record the exact SDK
revision and executable digest, process and helper peaks, minimum available
system RAM, paging and temporary disk usage. The measured SDK budget informs
the headroom estimate for a desktop with 16 GiB total RAM. Check the integrated
desktop workflow and record its total footprint separately.
[Local consumer RAM acceptance](catalog-partitioning.md#system-memory-acceptance)

A Windows AMD64 harness built at `b8ad606ce` read LIVE `13220821` and
PTU `13248297` with English selected and one Rayon worker. The executable
SHA-256 was
`fb31c11dade76eadaa4a484842737d4dffbadf892f36eecaa4d165c75b4094e5`.
Windows reported 1,226,883,072 bytes peak working set and 1,228,382,208 bytes
peak private commit. The capture sampled a minimum of 56,292,515,840 bytes
available on the host. The initial refresh took 138.775 seconds and the
changed-Build refresh took 143.946 seconds. The warm query reused the cache.
Cancellation and an unavailable input both retained that cache.

The private commit peak leaves an estimated 15,951,486,976 bytes for the OS
and other processes on a 16 GiB system. This measures the mining SDK harness
on the available host. Paging, scratch writes and the integrated application's
total footprint need their own counters.
The Windows AMD64 harness at `4557f2851fd18beac00e829dd2e459165af132f6`
also exercised LIVE `13220821` and PTU `13260598`. The executable SHA-256 was
`e56384e1cf1c3d3d349d80564b0af1f97dc7e3228220aab530d72323f38c9ced`.
The same process retained its previous snapshot across the changed-Build read.
The cold phase took 139.628 seconds and the changed-Build refresh took 141.867
seconds. The warm request reused the PTU snapshot in under one millisecond.
Cancellation and unavailable input both retained the PTU snapshot. Both Archive
and Build stamps matched before and after the run.

Windows reported lifetime peaks of 1,238,855,680 bytes of private commit and
1,222,098,944 bytes of working set. The run took 295.830 seconds, with 247
process samples, a minimum 25,831,206,912 bytes of available RAM and zero
sampled temporary bytes. Windows counted 2,925 process-write bytes. Shared-host
paging advanced by 132,054 reads and 56 writes while the independent Catalog
checks were running. The private peak leaves an estimated 15,941,013,504 bytes
for the OS and other processes on a 16 GiB system.
[Reported integrated consumer trial](catalog-partitioning.md#embedded-consumer-trial)

Installed parity reads the same Build's measured normal Catalog directly from
the compressed artifact. Both checks matched the mineable elements,
compositions, provider presets, harvestable locations, reachable resources,
Starmap links and original localization used by the mining SDK.

| Build | Mining verifier revision | Matching Catalog occurrence routes | Additional SDK occurrences |
| --- | --- | ---: | ---: |
| LIVE `13220821` | `046aa1980` | 1,287 | 1 |
| PTU `13248297` | `6b0d55175` | 1,305 | 1 |

The two checks use the measured Windows portable producer at `25287d184`.
Additional SDK occurrences follow the separate SDK reach described above.
Decoded stream lengths matched the producer receipts.

On PTU `13260598`, the shared Mining query matched the full ordered Catalog
arrays for `/mineableElements` (43 rows), `/mineableCompositions` (231 rows)
and `/harvestableProviderPresets` (49 rows), including embedded source-use
references. The verifier `e35bde456` read the Normal Catalog from producer
`5d3d917f4` in 1,877.068 seconds with 1,869,099,008 peak private bytes,
including the stream replay. This proves the shared mining-location row projection.

Separate verifiers used seven standalone `All` selectors against each matching
complete Normal Catalog. They compared all rows in order and bound the original
source uses to one physical source on each Build.

| Catalog dataset | PTU 13260598 rows compared | LIVE 13220821 rows compared |
| --- | ---: | ---: |
| `/mineableElements` | 43 | 43 |
| `/mineableCompositions` | 231 | 231 |
| `/harvestableProviderPresets` | 49 | 49 |
| `/configurations/miningGlobal` | 8 | 6 |
| `/definitions/refiningProcesses` | 9 | 9 |
| `/definitions/resourceTypes` | 209 | 207 |
| `/definitions/mineableEntities` | 247 | 231 |

The PTU comparison matched 125,893 contributing uses against the Normal Catalog
from `93d92ca20bef8a8c3731339214a3301124ade7ba`. The Windows AMD64 test executable
built from `aca28691148f61a44a825db6b3dcd7979eaeb032` with the standalone Mining
comparator had SHA-256
`fc7ef084e475c03bc51ccaf4e0df56e8c876870d40a12a1b09eee2c4adc446da`.
The SDK queries and one retained Catalog stream took 5,081.889 seconds.
Windows lifetime peaks were 1,368,436,736 bytes of private commit and
1,371,025,408 bytes of working set. The minimum sampled available host memory
was 14,267,056,128 bytes.

The LIVE comparison matched 119,822 contributing uses against Normal producer
`23addc5e164f65a28a6f258302b30453b331edce`. The guard completed in 4,353.446
seconds. Windows lifetime peaks were 1,317,343,232 bytes of private commit and
1,299,329,024 bytes of working set. The verifier used the exact executable
identified with the cold checks below.
[Measured producer and streaming method](catalog-partitioning.md#system-memory-acceptance)

Each of the seven standalone `All` queries also ran in its own Windows AMD64
process on LIVE `13220821` and PTU `13260598` with one Rayon worker. Each process
opened the installed Archive and decoded and parsed DataForge without opening a
Normal Catalog frame. It checked owner and dependency coverage and contributing
source references through their
physical ancestry. Each result traced to one physical source. PTU cold row
counts matched the PTU column above. The Archive and manifest matched their
sealed Build stamps before and after all 14 runs.

| Build | Private commit peak range (bytes) | Working set peak range (bytes) | Minimum sampled host physical available (bytes) | Minimum sampled host commit headroom (bytes) |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,091,407,872–1,091,612,672 | 1,021,788,160–1,048,432,640 | 34,148,630,528 | 59,509,202,944 |
| PTU `13260598` | 1,114,513,408–1,114,980,352 | 1,031,688,192–1,091,035,136 | 30,681,665,536 | 59,481,092,096 |

Windows reported both lifetime peaks below 2,000,000,000 bytes in every
standalone process. The test executable was built from
`485f28b17ae99af1b7872958f1628105ef3b76b2` with the Mining witnesses and Catalog
query changes. Its SHA-256 was
`b582efebce5f6bf1f6040e53946ea38e64dd184f1a57a1597c8f6184bbca2676`.

The synthetic `consumer_refresh` integration cases show how one parsed view can serve several
queries in one refresh. They resolve a reward source to its physical pool and Blueprint and
read a mission location and Item ports. The joined mining case follows the provider,
composition, element, resource and placed location to its localized name. It also shows how a
consumer can retain its last usable cache when an authored composition member is dangling.

`cargo test --locked -p p4kx-export --test it -- consumer_refresh` runs these cases,
including locale invalidation, cancellable queries, failed cache replacement and the source
inventory joins.

The [installed multi-domain refresh measurement](catalog-resource-optimization.md#installed-multi-domain-sdk-refresh)
covers isolated LIVE and PTU reads, a changed Build, on-demand contract lookup
and last-good digest preservation.

## Container traversal allowances

`CatalogOptions::starmap_budget` and `MiningLocationOptions::starmap_budget` use
`StarmapTraversalBudget`. The default reads all selected Child declarations and placement
occurrences without a fixed count quota. Cancellation remains available during both walks.

`source_children` optionally counts declarations once per physical descriptor, shared across
roots. `placed_children_per_system` independently counts Child visits per system, including
repeated instances of the same source. For example, two references to a one-Child tile consume
three physical declarations and four instantiated visits. `Some(0)` is an explicit zero allowance;
`None` imposes no count quota. The builder methods set each allowance independently.

For mining location reads with a positive `source_children` limit, descriptors
at the same traversal depth consume the shared allowance in physical Entry
order. This applies to checked and values-only reads.

An exhausted allowance never certifies a complete snapshot. Catalog normal publication refuses
before the output callback and preserves the last complete generation; explicit diagnostic mode
retains readable rows with incomplete health. The local mining snapshot reports the affected
placement inventory or unavailable occurrences in its coverage. The allowances do not change
cycle detection, original source evidence, coordinate validation or cancellation.

## Mining Starmap ancestry

Use `MiningStarmapObject::parent` to follow the original DataForge parent declaration.
Its reference preserves the original target GUID and resolution state. Use
`placed_under_guid` to follow the nearest enclosing Starmap object in the selected
physical container route. Both relationships carry separate encryption markers. They can
refer to different objects within the same Build.

The mining reader supplies mining-specific placements and coverage. Use
[the container placement query](#starmap-container-placements) for original unresolved Child
occurrences and their Archive lookup and target-body read states.

## Direct quality definitions

Use `catalog_queries::quality::with_distributions` and `with_quantizations`, their `_from`
variants, or a parsed session's `with_quality_distributions` and `with_quality_quantizations`.
The endpoints supply `definitions.qualityDistributions` and `definitions.qualityQuantizations`
through the same immutable canonical types used by the Catalog. Distribution selection includes
both distribution Records and location-override Records. All, GUID and RecordIndex selection
retain the canonical source policy, every eligible physical alias, original nested positions and
GUID-text/physical-index row order.

Inspect `rows()`, their encryption markers and `coverage()` inside the callback. References retain
their original GUID, physical target header and resolution state without opening target bodies.
Numeric getters preserve integer widths, canonical Int64 digits, exact IEEE bits, nulls and
unsupported/unreadable states. Use `raw_bits()` to recover an exact authored Single before
promotion to binary64; `finite()` is a convenient typed value, while its JSON form follows the
ordinary shortest Single decimal representation. It is not an independent precision contract.

These unlocalized endpoints open selected owner bodies only. They compute no quantization
eligibility or inverse ResourceType relation and open no sibling quality, Resource, locale,
world or placement payload to obtain such a relation. A successful query is not a completeness
certificate: inspect header, body and field coverage separately before publishing consumer-owned
cache data after outer success. [ADR-0406](adr/0406-direct-quality-queries-preserve-canonical-definitions-without-inverse-discovery.md)

### Quantization-to-resource membership

Use `catalog_queries::quality::with_quantization_resources`, its decoded-Entry form, or the
session's `with_quality_quantization_resources` method for
`projections.qualityQuantizationResources`. All, GUID and RecordIndex select physical
output rows. The first eligible quantizer in original Record order still receives the
members, including when that candidate is outside the output selection or is a skipped
development leftover. Later same-GUID definitions keep their own eligibility and empty
membership. Distinct matching resource GUIDs are in canonical GUID order.

The snapshot's `projection` supplies rows, schema availability, encryption markers and
selected owner coverage. Each row retains its physical index, eligibility evidence,
member-specific markers and the complete membership survey when it won the first match.
Read `dependency_coverage` separately to detect unsuccessful dependency lookups. Publish
consumer state only after outer success and the necessary coverage checks.

A request without an admitted quantizer performs no dependency survey. A request with
admitted owners surveys original quantizer candidates and only opens ResourceType bodies
when a selected quantizer is eligible. It shares the Catalog's original relationship
rules and opens no unrelated crafting, locale, world or media bodies.

## Mining globals and refining processes

`catalog_queries::mining` exposes `with_mining_global_params` and `with_refining_processes`,
with `_from` functions and the corresponding session/parsed methods. They return the canonical
`configurations.miningGlobal` and `definitions.refiningProcesses` rows with complete immutable
original arenas, exact numeric storage, text and encryption markers. All/GUID/RecordIndex
preserve physical aliases. Only selected owner bodies and demanded requested refining locales are
read; ResourceType/group/world discovery and a complete Catalog are unnecessary. Examine sourced
states and owner/dependency coverage and publish caches only after outer success. See the
[complete contract](catalog-mining-refining.md).

## Choose the equipment scope

| Consumer data | Method on the parsed session |
| --- | --- |
| Resolved default equipment and nested ports for ship roots | `visit_loadout_owners(LoadoutOwnerSelection::Ships, …)`. |
| Definitions of all admitted parts, including unused parts, clothing and paints | `visit_item_definitions(ItemDefinitionSelection::Records(CatalogRecordSelection::All), …)`. Keep the consumer's mining selection across these Items when building its mining index. |
| Authored port containers and attachment constraints for all admitted Ships and Items | `visit_declared_equipment(CatalogRecordSelection::All, …)`. Use this when the index needs authored types, sizes, tags and restrictions. |
| Resolved ports, XML overrides and default equipment for standalone Items as well as Ships | `visit_loadouts(CatalogRecordSelection::All, …)`. All selects the canonical Ship and Item Loadout roots, including Items with an authored Loadout or port slots. |

For a slot index keyed by Ship identity, take `record_index`, `entity_guid` and `entity_kind`
directly from the `visit_loadout_owners` callback. Pair the physical index with the
bound Archive or the Build from the terminal summary when available. A declared equipment
visit supplies the class name and Record path through `DeclaredEquipment::source()`.
Use `with_ship_sources`
when the consumer needs canonical Ship names or other fields from that snapshot.

A `RecordIndices` batch derived from ship Loadouts contains only the selected physical Items
reached as default equipment. For a complete parts index, run the all-Item definition visit.
Compare ordered identities, coverage and the emitted business data before switching a
consumer from resolved loadouts to declarations. Stage the cache until all requested visits
succeed.

### Build a compact equipment index

Use one `CatalogQuerySession` and call `session.parsed(None)?` once per Archive.
Choose the methods on that parsed view independently.
They return typed data without running the facility interior projection, building a
Catalog JSON document or writing a file. Select only the languages the application
uses, including any fallback language. Only the name readers need localization.

| Method | Selection | Values available to the callback |
| --- | --- | --- |
| `with_manufacturer_names` | `CatalogRecordSelection` | Physical index, GUID and full name. Resolve the name with `snapshot.public_name(id)`. The protected text table stays empty. |
| `with_ship_index` | `CatalogRecordSelection` | Ship and vehicle identity, class, name, manufacturer reference, attachment tags, playability, cargo SCU, completeness and grid issues. |
| `with_ship_index_and_store_slugs` | All ships and vehicles | The same index, Store slug rows and a mapping summary, resolved from the same physical identities. |
| `visit_part_index` | `ItemDefinitionSelection` | One physical index and borrowed part per visit, including class, GUID, localized name, type, subtype, size, grade and the two authored tag strings. |
| `visit_slot_owners_parallel` | `LoadoutOwnerSelection` and a nonzero window | Owner identity, dependency status and a borrowed slice of resolved slots with fit rules, flags and factory attachments. |

Choose `with_ship_index_and_store_slugs` when both results are needed. It
uses the embedded mapping and the index's coverage. Filter for playability
after mapping so aliases and retired identities can be checked against the
whole Build. Use `with_ship_store_slugs` for a separate Store query.

Use `row.cargo_by_use().freight_scu().value()` for ordinary freight or
`ship.cargo().by_use().freight_scu().value()` on a Ship source. The same split
offers `crafting_scu()` and `mining_scu()`. Neither dedicated volume is available
for automatic loading. Check `is_complete()` on the split before planning.
An incomplete split can show amounts for observed mounts. A missing
value leaves the amount undecided.

When there are no mounts, the checked split can confirm zero despite an
unavailable vehicle implementation or a cycle that only repeats a fully
resolved ancestor. Nested entries on a refused cycle remain unchecked.
An unresolved attachment or unreadable Loadout can hide a grid, even under
a non-cargo port. Keep missing amounts unknown. Neither the installed sum
nor a zero grid issue count proves absence.
The values-only API reports amounts without certifying completeness.

`row.cargo_scu()` retains the total of all installed grids. The source's
`mount.purpose()` identifies each occurrence and `CargoPurpose::auto_load_eligible`
reports eligibility by role.

Choose `with_ship_sources_and_store_slugs` for Ship insurance, mass or hull
fields alongside Store mappings. It reads all Ship sources in the session's
languages and resolves the mapping from their physical identities. Check
`coverage()` and `dependency_coverage()` on the source snapshot before using
the results. Missing Ship sources can affect stale mapping reports. Apply
playability filters after mapping and publish only after the outer call
succeeds.

Both index calls resolve the factory Loadout and follow the container and port
dependencies needed for cargo capacity. The index skips the exporter's vehicle
totals and measurement evidence for mass and running gear. The resolver still
parses vehicle XML to follow port selections. The slot visitor resolves its
own Loadout tree.
Sharing a parsed session avoids parsing DataForge again. It does not share the
resolved tree between these queries.

For a complete refresh select `CatalogRecordSelection::All`, wrapped in
`ItemDefinitionSelection::Records` and `LoadoutOwnerSelection::Records` for the
two visits. This includes standalone Items with ports. For a detail page, use
`RecordIndex` or the two visitors' `RecordIndices` batches. Never reuse physical
indices across Builds. Several Records can share a GUID.

Join each slot owner by kind and physical index within the same Archive. Each
slot's `parent` points to an earlier position in the same slice. A root has no
parent. Repeated port names are distinct occurrences. `slots == None` means the
owner emitted no Loadout row. A present empty slice means a row with no ports.
Copy only the values the application retains before returning from each visit.

Keep missing translations, incomplete cargo and unresolved dependencies distinct
from zero values. Check field coverage, batch misses and dependency coverage
before publishing a staged cache. A window of 32 bounds read-ahead independently
of the thread count. The [installed refresh test](../crates/p4kx-export/tests/real_archive/real_archive_equipment_index.rs)
shows the combined Store read, checks owner joins and compares selected values
with the fuller SDK readers.

### Slot values without dependency checks

For a local preview that can tolerate missing attachments, use
`parsed.values_only().visit_slot_owners_parallel(selection, window, cancel, visit)`.
The view skips field origins and dependency assessment before projection. It uses
the same physical selection, owner ordering, slot layout and bounded read-ahead.
It leaves the session and concurrent calls unchanged.

For a broad Item selection, `parsed.values_only().visit_slot_owners_with_parallel_survey`
can also survey Item declarations in parallel. Pass the same arguments as for
`visit_slot_owners_parallel`. The survey respects the window and uses at most
eight workers. A window of one keeps the survey serial. Concurrent readers can
compete for these workers. Measure the combined workload before switching.
Both methods deliver owners on the calling thread in catalog order.

`SlotValueOwner.evidence` and `SlotValueSummary.evidence` both report
`Unassessed`, including failed roots and empty selections. The selection
diagnostics still describe issues observed during admission.

A failed root has a `resolution_error`.
An Item with no resolved ports may have no row even when resolving the root
succeeded. A Ship with no ports has a present empty slice. An unresolved
attachment can still name an authored class or GUID.

Use `owner.observed_issues` to flag problems the resolver saw during this
visit. It is absent when the root failed. For a successful root it reports
unresolved attachments, blocking loadout issues and vehicle implementation
issues on visited entities. A docked vehicle can report an ambiguous class
even though traversal stops there. These are counts of occurrences.
They can describe the same dependency. An Item with no row can still have
a read issue. Empty ports, non-blocking notes and deliberate stops at docked
vehicles do not count as failures.

`summary.owners_with_issues` counts each successfully resolved owner with
any reported issue once. Check `summary.failed_roots` and the physical
selection diagnostics separately. Zero reported issues does not establish
dependency completeness. Keep a checked baseline for each Build and input
configuration. Compare the affected physical owners when refreshing a preview.
Use the checked visitor for any result that needs a completeness assertion.

`SlotValueSummary` reports owner and row counts, selection diagnostics, missing
requested indices and failed roots. It provides no assertion about the
completeness of dependencies or the encryption of the inputs. Keep the default
visitor when validating a cache for publication. Handle cancellation and Archive
changes in either mode and discard staged output on failure.

### Physical component values

Use `parsed.values_only().with_thrusters(selection, cancel, inspect)` for a
preview. The callback receives `equipment::ComponentValues` with the Build,
declaration availability, ordered rows and physical selection diagnostics.
Each field keeps its typed state. The result and field origins report
`unassessed`. An empty list of unreadable bodies says nothing about missing
fields, dependencies or encryption. Use the checked methods when a cache
requires a completeness assessment.

The following methods support the same opt-in on a parsed session.

| Component family | Methods |
| --- | --- |
| Flight and water | `with_flight_controllers`, `with_ifcs`, `with_thrusters`, `with_water_wakes`, `with_thruster_water_effects` |
| Equipment | `with_consumables`, `with_suit_armor`, `with_clothing`, `with_item_radars`, `with_turret_health` |
| Mining | `with_mining_lasers`, `with_attachable_modifiers` |
| Interfaces | `with_seat_dashboards`, `with_ui_owners`, `with_mission_boards`, `with_hackable_devices` |
| Other configurations | `with_entity_animation_controllers`, `with_jump_point_configurations`, `with_loot_generation_components` |

Both paths use the same physical Record selectors and component decoders.
The values-only path skips the configuration field audit, the dependency
ledger and the final source inventory. It retains the original input and
type checks needed to read declared components safely. Calling a checked
method within the callback or after it still performs its usual checks.

### Physical equipment values

Use `parsed.values_only().with_fuel_tanks(selection, cancel, inspect)` to
read typed equipment records. Each callback receives `equipment::EquipmentValues`
with the Build, declaration availability, ordered rows, local texts and
physical selection failures. The result and field origins report `unassessed`.

| Equipment family | Methods |
| --- | --- |
| Cargo and trading | `with_cargo_loading_globals`, `with_shop_commodity_globals`, `with_facilities`, `with_cargo_grids` |
| Items and components | `with_item_definitions`, `with_attachment_constraints`, `with_item_bounds`, `with_item_ports`, `with_interactions`, `with_ammo_definitions` |
| Durability | `with_durability`, `with_degradation`, `with_distortion`, `with_vehicle_armor`, `with_shield_generators` |
| Storage and fuel | `with_fuel_tanks`, `with_fuel_intakes`, `with_resource_containers`, `with_inventory_containers`, `with_inventory_configurations` |
| Weapons and devices | `with_hacking_chips`, `with_emp`, `with_explosives`, `with_missile_configurations`, `with_explosion_definitions` |
| Resources | `with_resource_components`, `with_resource_connections`, `with_resource_network_globals`, `with_resource_network_links` |
| Environment | `with_procedural_planet_audio`, `with_room_associations`, `with_item_room_associations` |
| Travel | `with_quantum_drives`, `with_jump_drives`, `with_quantum_interdiction_generators` |

Use the session languages for Item definitions, port labels, interactions and
ammunition names. Attachment constraints and bounds read no locales. The
values-only port query returns borrowed canonical public names. Resolve a
port label with `values.public_name(reference)`.

`with_cargo_grids(record_index, cancel, inspect)` selects a single physical
owner. It and `with_facilities` return rows of type `equipment::FacilityValueOwner`.
Each row retains the storage inputs used to compute capacity.
`inventory_selection` reports unreadable inventory records. An empty list
of failures cannot certify that all capacity inputs were present. Use
`with_facilities` with the session languages to include injury labels.

### Physical equipment visits without optional evidence

Use `parsed.values_only()` to visit one physical owner at a time. The
visitor receives a borrowed `equipment::EquipmentValues` for each owner.
The following methods take the same selection and cancellation token as
the checked visitors.

| Method | Selection | Callback arguments |
| --- | --- | --- |
| `visit_item_definitions` | `ItemDefinitionSelection` | Physical index and definitions |
| `visit_item_bounds` | `CatalogRecordSelection` | Physical index and bounds |
| `visit_item_ports` | `CatalogRecordSelection` | Physical index and ports |
| `visit_attachment_constraints` | `CatalogRecordSelection` | Physical index and attachments |
| `visit_interactions` | `CatalogRecordSelection` | Physical index and configurations |
| `visit_declared_equipment` | `CatalogRecordSelection` | Declarations with their Ship or Item identity |

On success `equipment::EquipmentValueSummary` reports availability, owner
and row counts, and physical read failures. Only a batch selected with
`ItemDefinitionSelection::RecordIndices` reports missing indices. An absent
single `RecordIndex` yields no visits and an empty list of missing indices.
An empty snapshot counts as a visited owner. Check the returned result
before committing staged changes. A callback error or cancellation stops
delivery. The snapshots and summary report `unassessed`.

### Physical definition values

Use `parsed.values_only().with_consumable_subtypes(selection, cancel, inspect)`
to read typed definitions and their local texts. The callback receives
`equipment::component_definitions::DefinitionValues`. It includes physical
selection failures, requested and available languages, localization notes,
public names and game texts. Each result and field origin reports
`unassessed`. Use the checked query to establish dependency coverage.

| Definition family | Methods |
| --- | --- |
| Consumables and presets | `with_consumable_types`, `with_consumable_subtypes`, `with_spawn_loadout_presets`, `with_interaction_condition_presets` |
| Jump travel | `with_jump_drive_flight_tuning`, `with_jump_tunnel_forces`, `with_global_jump_point_configurations` |
| Equipment and damage | `with_damage_resistance_macros`, `with_turret_health_modifiers`, `with_mining_laser_globals`, `with_radar_system_shared_params` |
| Game modes and weather | `with_radar_options`, `with_resource_network_parameters`, `with_electrical_behaviors` |
| Actors | `with_actor_force_reactions`, `with_actor_movement_modifiers`, `with_actor_status_effects` |
| Displays and styles | `with_display_view_lists`, `with_display_views`, `with_ui_styles`, `with_ui_external_colors`, `with_canvas_bindings`, `with_canvas_styles` |

Both paths discover compatible derived turret modifiers through incoming
references. This discovery controls which definitions appear in the result.
An empty selection alone cannot establish that a target is absent.

### Resource groups, commodities and quality values

Call the following methods on `parsed.values_only()` with the same physical
selection, cancellation token and callback shape as their checked counterparts.

| Method | Callback result |
| --- | --- |
| `with_resource_groups` | `ResourceGroupValues` with matching `definitions` and `members` |
| `with_resource_group_parents` | `RecordValues` with the first observed non-self parent for each group |
| `with_commodities` | `commodities::CommodityValues` with matching `definitions` and `presentations` |
| `with_quality_distributions` | `RecordValues` with distributions and location overrides |
| `with_quality_quantizations` | `RecordValues` with authored bands |
| `with_quality_quantization_resources` | `RecordValues` with eligibility and distinct resource GUIDs |

Groups and commodities include the requested local texts. Commodity selection
still accounts for represented resources and eligible fallbacks. Membership
queries keep the first eligible physical winner even when another alias was
requested. Direct quality reads skip the inverse survey.

Each result reports `evidence` as `Unassessed`. Its `selection` lists unreadable
physical headers and bodies and counts excluded leftovers. In `CommodityValues`,
`projection_failures` lists the physical indices of selected entities omitted
because their resource bindings could not be read. An empty relationship does
not prove absence. Use the checked call on `parsed` for field markers and
dependency coverage.

### Contract values

Use the following methods on `parsed.values_only()` to read contracts without
assessing their source origins or dependency coverage.

| Method | Selection | Callback argument |
| --- | --- | --- |
| `with_contracts` | Physical Generator owners | `ContractValues` |
| `with_contract` | One logical `ContractKey` | `ContractValues` |
| `with_contract_summaries` | Physical Generator owners | `ContractSummaryValues` |
| `with_contract_summary` | One logical `ContractKey` | `ContractSummaryValues` |
| `with_contract_summaries_and_ship_spawns` | Physical Generator owners | `ContractSummaryValuesWithShipSpawns` |
| `with_board_candidates` | Physical board owners and all summaries | `BoardCandidateValues` |
| `with_contract_scenarios` | Physical scenario owners | `OwnedRecordValues<ContractScenario>` |
| `with_contract_template_context` | Physical Template owners | `ContractTemplateContextValues` |
| `with_mission_broker_context` | Physical Broker owners | `MissionBrokerContextValues` |

Pass the selection, cancellation token and callback as for the checked query.
Physical queries still resolve global winners. A losing owner supplies no rows
or encounter links. The combined view pairs each summary with its ordered links
through `rows()` and exposes only the referenced pools through `ship_spawns()`.

The details or summaries carry `evidence` set to `Unassessed`. Their
`selection` retains observed failures, shadowed candidates and diagnostics.
Nested sourced values preserve their value states and serialize with
`"evidence": "unassessed"`. Relative field-origin maps are empty. Use the
checked methods on `parsed` when you need origin markers or coverage.

### Standalone Ship base values

Use `catalog_queries::ArchiveValuesOnly::new(&archive).read_ship_base(&options)`
to read the full base measurements and default Loadout. With a decoded
DataForge Entry from the same Archive, use `read_ship_base_from(&entry, &options)`.
Both accept the filter, cancellation token and progress callback from
`ShipBaseOptions`. Export time and public patches apply only to publication.

Each `ShipBaseValue` includes the physical Record index and the measured
`ShipBase`. Technical file and field labels remain part of the measurement
model. The row and its `ShipBaseValues` result carry `unassessed`. Inspect
read failures and the skipped count separately. Use `build_ship_base` or
`build_ship_base_from` when you need the original field evidence, a
completeness decision or a versioned Ship file.

### Ship index values

Use `parsed.values_only().with_ship_index(selection, cancel, inspect)` to
preview physical Ships. For all Ships and curated Store mappings together,
use `parsed.values_only().with_ship_index_and_store_slugs(cancel, inspect)`.
Both callbacks receive `ship_index::ShipIndexValues`. Match public names by
reference and retain the physical Record index when a GUID has aliases.

The preview resolves playability and the default Loadout. It skips the
dependency ledger, mount provenance, coverage assessment and source inventory.
The result lists failed roots separately from unreadable headers and bodies.
There is no completeness flag. A missing playability decision is `None`.
A measured cargo amount can be partial even with zero reported grid issues.
`installed_scu` includes dedicated storage. Only `freight_scu` describes
ordinary freight. Use a checked query to certify capacities for loading.

### Ship source values

Use `parsed.values_only().with_ship_sources(selection, cancel, inspect)`
for insurance, crew, manufacturers, descriptive texts, vehicle measurements
and physical cargo mounts. For the entire fleet with Store mappings use
`parsed.values_only().with_ship_sources_and_store_slugs(cancel, inspect)`.
Both callbacks receive `ship_source_values::ShipSourceValues`. Match
`description` against `game_texts` and name, role and career against
`public_names`. Keep the insurance parameter states and numeric types,
including zero wait times. A missing value does not imply a free claim.

Use `mass.kg` for kilograms and `mass.basis` for the calculation method. Match cargo mounts by
Record index and port ordinals. Display paths can repeat. The index and
source views both expose `cargo.has_unresolved_loadout` for problems
detected during resolution. A false value does not establish completeness.
Check `failed_roots` and `selection` separately. Use the checked query for
evidence, dependency coverage or absence claims. The opt-in applies only
to the selected call, including when a parsed session is reused.

### Canonical Ship values

Use `parsed.values_only().with_ships(selection, cancel, inspect)` for the
same `ship_source_values::ShipSourceValues` with canonical variant decisions.
Each row's `variant_of()` returns `Some` for this query. The Ship source
queries skip the comparison and return `None` from that accessor.

The comparison includes peers outside the selection. For a present target,
use `target_record_index()` alongside `guid()` to distinguish physical
aliases. An absent value means the Ship has no variant link. An unreadable
value means the comparison could not decide. For example, a missing
explicit patch excludes its owner, while a malformed patch can prevent a
decision for other Ships with the same vehicle definition.

Decisions and targets remain unassessed. Use `parsed.with_ships` for
source evidence and dependency coverage.

### Standalone Store values

Use `parsed.values_only().with_ship_store_slugs(filter, cancel, inspect)`
when you need the curated mappings and no Ship details. The query checks
the same physical candidates and reads their bodies one at a time. It
joins the GUID and class name to the curated mapping without evaluating
loadouts, cargo or Ship dependency coverage. `ShipStoreSlugValues` retains
the Build, filter, ordered rows, mapping summary and physical selection
diagnostics. Its `evidence` field reports `Unassessed` even for an empty
selection. Each mapping returned by a values-only query, including a join,
reports `Some(Unassessed)` through `ShipStoreSlug::evidence()`. Mapping
counts describe the completed identity join. An unfiltered stale mapping
describes the identity join only.
The absence of unreadable bodies says nothing about Ship dependencies.

### Part values without field assessments

Use `parsed.values_only().visit_part_index(selection, cancel, visit)` to
read physical part identities, fit fields and public names for a preview.
The callback receives a physical Record index and a borrowed `PartValue`.
Every row carries `Some(Unassessed)` in `evidence`. The `PartValueSummary`
reports `Unassessed` even when no part matches. Both retain this status in JSON.
The first attachment wins even when it lacks a field. A purchase component
can supply the name only when there is no attachment.

`PartNameValue` retains the public identifier and locale token. Its
`translations` map contains one entry per available requested language.
A missing translation is `None`. A present empty string stays present.
`PartTextValue` contains both the decoded and display forms. No fallback
language is added.

Directly declared scalar fields skip the original-field index and per-owner
inventory. Derived pointers, ambiguous declarations and selected field errors
can require the full decoder for that owner. The callback still receives only
values. `PartValueSummary` reports availability, owner count, missing requested
indices and physical selection diagnostics. These do not describe field
completeness or encryption. Use the checked visitor before publishing results.
Both visitors propagate cancellation and callback errors. The Archive is
checked before and after the query. A change during the query can allow
callbacks to run but prevents a successful summary. Discard staged rows
on any failure.

## Declared ship and item equipment

Use `equipment::visit_declared_equipment`, its decoded-Entry variant, or the
parsed session method to build a declared equipment index in one traversal.
Select all Ship and Item Records, every physical occurrence of a GUID, or one
physical Record index. Each callback carries the original Record identity and
canonical kind, the ordered port containers and the attachment declarations.
It also carries coverage, requested port labels and encryption markers.
Readable owners without declarations still have an identity row.

The port rows include authored type and subtype restrictions, sizes, tags and
rules. The attachment rows carry the original type, subtype, size and tags.
Their values describe authored constraints. Use `equipment::visit_loadouts`
when the consumer needs resolved XML ports, Modification overrides or default
equipped items. The declared visitor reads no vehicle XML or shop inventory.
Commit consumer-owned cache changes after the traversal succeeds and its coverage
meets the requested scope.

## Authored item ports

Use `with_item_ports` or `with_item_ports_from` to read `configurations.itemPorts`
for the dataset, a GUID or a physical Record index. A parsed session can call
`with_item_ports` through the same DataForge view as the other domain queries.
The callback borrows the canonical rows and original value arenas. Return
consumer-owned values from the callback and publish them after the query succeeds.

The snapshot carries Record, component and port positions, original value states,
scope coverage, public labels in the selected languages, and field encryption markers.
`with_item_ports` loads requested locale payloads when it reaches the first readable selected
owner. A selection without a readable owner reports the requested languages and an empty
available-language list. An unreadable requested locale fails a query with a readable owner.
The archive-backed loadout resolver supplies equipped-item and XML-override data.

Use `visit_item_ports` or `visit_item_ports_from` to process one readable physical Record
at a time. Requested locale payloads load when traversal reaches the first readable owner.
In a traversal with no readable owners, the visitor reads no locale payloads.
The visitor borrows its port rows, public labels and encryption markers for the current owner.
Empty snapshots count toward the terminal owner count. An unreadable component selection
is included in the terminal
coverage. Commit consumer-owned output only after a successful traversal whose coverage
meets the consumer's requirements.

`ItemPort::detach_direction()` borrows the sourced original `detachDirection` as an
`InventoryVector3`. The vector retains its concrete source type, additional original
members, and separate sourced `x`, `y` and `z` coordinates. Each coordinate keeps its
`ResourceFloat32` IEEE bits and nullable finite value. Coordinates retain their authored
magnitude and sign. An absent declaration stays absent, and a malformed declaration
or coordinate retains its failure state and scoped coverage. The inline `Vec3` field
has no pointer-null representation.

`ItemPort::alignment_axis()` borrows the original axis label.
`alignment_axis_option_status()` borrows its optional `SourcedValue<AttachmentAxisOptionStatus>`.
`Declared` and `Undeclared` describe membership in the original axis enumeration; an undeclared
label remains unchanged. An unavailable label has no membership cell, so inspect the label's own
state to distinguish absent and unreadable input. A retained membership cell preserves its own
value state and encryption marker, including unavailable option evidence. A Full Catalog records
the contributor references and their completeness. This status describes enumeration membership.

## Original loadout assortments

Use `equipment::with_loadout_assortments` or `with_loadout_assortments_from` to read
`definitions.loadoutAssortments` by original Record type. Sessions and parsed queries
provide the same method for all physical Records, a GUID or a Record index. The snapshot
retains the original groups, every alternative, requirements and their complete source arenas.
Repeated labels and pointer slots keep their physical positions. Source-family availability
and read coverage remain explicit. [Original assortment contract](catalog-loadout-assortments.md)

Use `parsed.values_only().with_loadout_assortments` to skip field origins and
completeness checks. The callback receives the ordered alternatives, including
invalid slots, and physical selection diagnostics. Aliases retain their original
Record indices. The result reports `EvidenceStatus::Unassessed` even when empty.

## Original tag definitions and root declarations

Use `catalog_queries::tags::with_tag_declarations` or a parsed session's
`with_tag_declarations` for `/definitions/tags` and `/declarations/tagRoots`.
Choose `TagDeclarationFamily::Definitions`, `Roots` or `All`, then select all
physical Records, every occurrence of a GUID, or one physical Record index.
Definition rows preserve duplicate GUIDs and order by GUID and Record index.
TagDatabase rows order by physical Record index.

Each authored array retains null, dangling, wrong-type and repeated references.
A resolved reference identifies the original target by its physical header. To
read a target's values, use a second declaration query for that Record index.
An empty selection keeps its source family's availability. Check scoped
coverage before treating an empty selection as established absence. The query
reads the selected bodies and resolves target headers without building the
convenience path tree or loading localization.

Use `parsed.values_only().with_tag_declarations(family, selection, cancel, inspect)`
for the same physical declarations and reference states without field origins.
Each requested family retains its availability. The result records physical
failures in `selection` and reports `unassessed` even for an empty selection.

## Canonical tag paths

Use `catalog_queries::tags::with_tag_paths`, its `_from` form or the
parsed session method for `/projections/tagPaths`. The query reads the original
Tag and TagDatabase graph and shares the Catalog's first-readable GUID and depth-first
path selection. It reads no localization and invokes no other Catalog domain.
The full Tag graph supplies ordered roots, ancestors, aliases and competing
edges even when a caller selects a single Record or GUID. The SDK builds path rows
only for the selection and skips the separate declaration tables.

Paths appear in canonical traversal order. A GUID or selected physical Record
returns the winner path. A later physical alias can still be queried through
`with_tag_declarations`. Use the path row's `fields()` method for its typed
path, depth, listed flag and selected parent header. Field markers reflect the selected
contributors. The Full Catalog records the underlying source uses. Graph outcome counts
explain dangling or cut edges independently of the returned rows. Check
`graph_inventory_complete()` before treating a missing row as an absence.

Use `parsed.values_only().with_tag_paths(selection, cancel, inspect)` to
skip path lineage and dependency assessment. The full graph still determines
the winners. Rows borrow the graph during the callback. Their `fields()`
method returns the typed row directly and joins the path on demand. The
result and fields report `unassessed`. Graph issues and failed candidate
Records remain visible even for a missing selection. Only the checked
query can establish graph coverage.

### Installed Tag cold queries

The Windows AMD64 verifier at `8db10c610d05c52fa77e725b9fc97e99b88e7b9a`
ran each complete Tag query in a fresh process with one worker. It used the
installed Archive and preserved the same verified Archive and Build stamps
throughout. Each result cited one physical source and skipped zero owners.

| Dataset | LIVE `13220821` rows | PTU `13260598` rows |
| --- | ---: | ---: |
| `/definitions/tags` | 18,961 | 19,688 |
| `/declarations/tagRoots` | 1 | 1 |
| `/projections/tagPaths` | 18,961 | 19,688 |

| Build | Largest private commit (B) | Largest working set (B) |
| --- | ---: | ---: |
| LIVE `13220821` | 1,091,600,384 | 1,038,782,464 |
| PTU `13260598` | 1,114,959,872 | 1,045,348,352 |

The six queries took 6.039–10.458 seconds. The executable SHA-256 was
`27a81c331df0ede8f2bd66c1a26f19a615d5884e7133cf88fedc8e0f1a7191d`.
The cold tests measure the SDK scope. The retained comparison checks the same
tables and contributing source inventories against the complete Catalog.

On PTU `13284307`, the signed Windows AMD64 verifier at
`84e0a9ca95ca03da3cae281e24240be9377c7ea5` repeated the Full SDK queries in
three separate, one-worker processes. Each verified the same installed
Archive before and after the query, reported one physical source, and
skipped zero owners. The executable SHA-256 was
`a7d90528bd267b98823076568bf82f1a08d9f06a3b342fd2dbd358b147fd33f9`.

| Dataset | Rows | Source uses | Elapsed (s) | Private commit peak (B) | Working-set peak (B) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `/definitions/tags` | 19,688 | 255,815 | 8.832 | 1,115,107,328 | 1,032,069,120 |
| `/declarations/tagRoots` | 1 | 356 | 5.557 | 1,115,103,232 | 1,032,069,120 |
| `/projections/tagPaths` | 19,688 | 315,026 | 8.811 | 1,115,070,464 | 1,043,304,448 |

All three SDK processes stayed below 2,000,000,000 B of private commit.

### Installed Tag retained parity

The Windows AMD64 verifier at `00e050aa9f487b54a3c4310981f299612e454d7e`
compared the same three complete SDK tables against the retained, unfiltered
Normal Catalog from `27da392284eed8c67cf58c15ea473089d6c0a20c` and the
installed LIVE Build `13220821`. In canonical table order it matched 18,961
Tag definitions, one root declaration and 18,961 Tag paths. The comparison
verified row digests, 284,425 distinct contributing source uses and one
physical source from a 78,149,434,545-byte decoded frame.

The one-worker readback completed in 644.916 s with 1,091,432,448 bytes
of peak private commit and 1,029,189,632 bytes of peak working set.
Minimum sampled host RAM available was 35,967,827,968 bytes. The verifier
process recorded 141,143,604 bytes of Windows write transfers, including
temporary comparison data.

The Rust verifier exited successfully. Its launcher's case-sensitive
summary label check rejected the transcript. A separate readback verified
the original transcript, successful exit, process peaks, stable Archive
and Build, signed verifier, and complete compressed input. With the exact
capitalization, the transcript reader accepted the three family counts
and rejected a deliberately mismatched summary count. The original
launcher receipt remains available unchanged. The retained `13260598`
frame still needs a matching installed Archive.

On PTU `13284307`, the verifier and complete Normal Catalog both came from
signed revision `84e0a9ca95ca03da3cae281e24240be9377c7ea5`. The replay
matched 19,688 Tag definitions, one root declaration and 19,688 Tag paths in
canonical order. It matched 295,330 contributing source uses and their one
physical source. The installed Archive and compressed frame seals verified.

The one-worker comparison took 2,206.339 s with 1,114,779,648 B peak private
commit and 1,046,933,504 B peak working set. Minimum available host memory
was 36,210,360,320 B and minimum commit headroom was 59,859,345,408 B.
The elapsed time includes streaming the retained Catalog.
[Same-revision producer and offline replay](catalog-partitioning.md#offline-ptu-replay)

### Packaged LIVE and PTU Tag parity

The one-worker native verifier at `84e0a9ca95ca03da3cae281e24240be9377c7ea5`
compared the three complete SDK tables and their ordered original
contributors with the retained Full frames from packaged producer
`8e2ab5df97cf7c08bd6378606ed232930875586e`. The evidence binding identifies
53 unchanged Tag reader, source-accounting and verification files.
Both installed Archive stamps and frame digests were stable.

| Build | Definitions | Roots | Paths | Distinct contributing source uses | Physical sources | Elapsed (s) | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 18,961 | 1 | 18,961 | 284,425 | 1 | 2,021.067 | 1,091,358,720 | 1,022,861,312 |
| PTU 13284307 | 19,688 | 1 | 19,688 | 295,330 | 1 | 2,081.154 | 1,115,222,016 | 1,047,097,344 |

The elapsed time includes the retained-frame scan. The separate cold
measurements above cover the SDK queries alone. Minimum available host
RAM was 49,283,362,816 B on LIVE and 48,857,452,544 B on PTU.
The terminal pair receipt SHA-256 is
`4f04ae33f4dcd0b22a7698586307252f5593599fbb7ac25862f139655a5ebab1`.
[Packaged producer frames](catalog-partitioning.md#packaged-normal-full-measurement-on-9499f7d58)

## Original Entity tag declarations

Use `catalog_queries::tags::with_entity_tags` or a parsed session's
`with_entity_tags` to read `/declarations/entityTags`. Select all Entities
admitted by the normal Catalog policy, all physical Records with a GUID, or
one physical Record index. The snapshot contains Build identity, declaration
availability, Record coverage and per-value encryption markers.

The shared projector preserves each root `tags[]` occurrence in authored order,
including repeated, null and unresolved references. The Entity Record owns the
occurrence. A readable physical Tag Record supplies its own target-header
evidence. The query uses DataForge and resolves these original headers directly.
It releases each Entity Record tree after projecting its declarations.
See the [Tag contract](catalog-tags.md) for the declaration shape.

Use `parsed.values_only().with_entity_tags(selection, cancel, inspect)` for the
same authored arrays and target headers without field origins. The result
keeps physical failures and exclusions in `selection`. It reports `unassessed`
even for an empty selection.

### Installed Entity tag SDK measurements

The Windows one-worker SDK verifier uses the Entity tag reader from
`810bdef55b9098446ec8bd8dcdd35ece574102f2`. Each cold run uses
`MarkersOnly`, starts in a fresh process and includes opening and parsing the
Archive. The Archive identity remained stable in both runs. Every admitted
Record had complete header, body and selected field coverage.

| Build | Rows | Elapsed (s) | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 25,086 | 44.919 | 1,091,538,944 | 1,020,792,832 |
| PTU 13284307 | 25,936 | 46.964 | 1,114,574,848 | 1,030,529,024 |

The cold receipt SHA-256 values are
`2ed046e747bc5ef75c05c0e04ad2689b236f64f16f8703200e4b2629764422ce` for LIVE and
`767dbb36d50fc6a60ddd3019c7818fcb0ecd05352ce1ada83abebdd049a7854e` for PTU.

The Full SDK verifier matched both retained Normal Full frames from the
packaged producer. The comparison verified the physical owners, ordered rows,
immediate markers and contributing sources. Each measurement includes the frame
scan. The LIVE and PTU comparisons also ran alongside independent local checks.

| Build | Rows | Contributing source uses | Physical sources | Elapsed (s) | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 25,086 | 323,270 | 1 | 1,701.119 | 1,127,006,208 | 1,122,861,056 |
| PTU 13284307 | 25,936 | 321,740 | 1 | 2,240.539 | 1,139,515,392 | 1,135,865,856 |

The retained receipt SHA-256 values are
`cb58efbfe6039f6b696fe7eaf742dfbb1ea952e9869a6ef27311437ca2648bc2` for LIVE and
`80d460491c5b31ea900764848d6c8f80080e7f201b468d76bb001a71390dfe70` for PTU.

## Mission type definitions

Use `with_mission_types`, its decoded-Entry variant or the parsed session method to
read `definitions.missionTypes` by GUID, physical Record index or for the dataset.
Each row has the physical Record header and the protected `LocalisedTypeName`
reference. Use `snapshot.game_text(reference)` to look up its requested translations.
The query reads the selected mission types and their requested localization inputs.
Read the field's immediate encryption marker. The Full Catalog traces the original contributors.

## Mission locality definitions

Use `with_mission_localities`, its decoded-Entry variant or the parsed session
method to read `definitions.missionLocalities` by physical Record index, GUID or
for the dataset. The query reads selected locality Records and resolves original
reference targets from their headers. The snapshot includes the Build, encryption
markers and Record coverage.

Each row's `available_locations()` preserves its authored order, repeated
occurrences, nulls and unresolved GUIDs. A resolved reference carries separate
encryption markers for the array slot and its target header. The query reads no
localization or contract pickup projections.

## Authored mission definitions

The following methods on `parsed.values_only()` accept the same selections
and cancellation tokens as their checked counterparts. Their callbacks
receive values-only results.

| Method | Retained data |
| --- | --- |
| `with_mission_types` | Physical headers, protected type names and translations |
| `with_mission_definitions` | All five definition families, including protected Mission Item text and owner-local arenas |
| `with_mission_properties` | Properties, flows and original arenas for the selected owner family |
| `visit_mission_properties` | One owner's declarations and arena per call, Templates before Brokers |
| `visit_mission_owner_definitions` | One Template or Broker with its declaration links per call |

Use `game_text(reference)` on the localized results. Original arenas and
physical references remain available for joins. Original arenas retain
error details for unreadable values. Typed fields preserve the same value
states as checked reads. The query result or terminal summary reports
physical read failures and excluded development Records in `selection`.
Each values-only result, including each visited owner, reports
`evidence: unassessed`. Use the checked methods for field completeness or
encryption markers. Cancellation, Archive changes and visitor errors still
prevent a successful terminal summary.

Use `mission_properties::with_mission_properties` or its decoded-Entry and session
forms for `configurations.missionProperties` and `configurations.missionFlows`. Select
original Contract Template or Mission Broker Entry Records by physical index, GUID
or the complete owner family. The snapshot supplies property rows in `rows`, flow
rows in `flows` and the exact source arena of each selected owner. Join using the
owner family, input reference, Record index and GUID. Resolve declarations, objectives,
properties, flow triggers and referenced fields with the arena's typed `field` and
`value` methods. Shadowed declarations and objectives retain their physical positions
and original values. The query reads no localization, mission
dependency graphs or contextual projections. Use `with_contracts` for the separate
Generator-authored `missionPropertySets`.

The materialized property query and the Template and Broker context queries
apply the Catalog's development-leftover rules to `All` and `Guid`. Omitted
owners count toward `coverage.skipped_leftovers`. An explicit `RecordIndex`
can inspect a development owner of the matching Record family.

Use `mission_properties::visit_mission_properties` for bounded reads of both tables.
The Archive, decoded-Entry, session and parsed forms visit Contract Templates before
Mission Broker Entries in canonical GUID order, with physical Record order for equal
GUIDs. `CatalogRecordSelection::All` uses the Normal producer's path, type and
development-leftover policies. GUID and physical-index selections apply the same
admission rules. Each callback sees that owner's rows, arena and encryption markers.
Stage consumer changes until the visit returns successfully and its terminal coverage
meets the caller's requirements. The query retains the selected Record headers and
reads one body and its original source closure at a time. Coverage follows Normal
projection rules. Informational unresolved references retain their original
identity and error evidence. Unreadable values and unsupported required flow
interpretations remain incomplete.

Use `mission_definitions::with_mission_definitions` or its decoded-Entry and session forms
to read `definitions.missionScenarios`, `definitions.missionModuleDeclarations`,
`definitions.missionItems`, `definitions.contractTemplates` or
`definitions.missionBrokerEntries`. Choose a `MissionDefinitionFamily` and a physical
Record selection in `MissionDefinitionSelection`. The result preserves canonical
row order, original source coordinates and coverage for the selected family.
For Contract Templates and Mission Broker Entries, `All` and `Guid` follow
Normal Catalog admission and count excluded development leftovers. `Guid`
retains each admitted physical Record sharing that GUID. `RecordIndex` can also
inspect an excluded original Record when its type and path match the family.

Use `mission_definitions::owner_visit::visit_mission_owner_definitions` for an
owner-at-a-time read of Contract Templates or Mission Broker Entries. The
`_from` variant accepts a decoded Entry of the same Archive. Catalog query
sessions and parsed queries expose the same method.

```rust
use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::mission_definitions::owner_visit::{
    MissionOwnerDefinitionRow, MissionOwnerDefinitionSelection,
};

let selection = MissionOwnerDefinitionSelection::MissionBrokerEntries(CatalogRecordSelection::All);
let summary = parsed.visit_mission_owner_definitions(selection, Some(&cancel), |snapshot| {
    if let MissionOwnerDefinitionRow::MissionBrokerEntry(broker) = &snapshot.row {
        stage_broker(broker)?;
    }
    Ok::<(), ConsumerError>(())
})?;
```

The callback borrows the canonical definition, including its source arena,
flow and property links, and game markers. Rows are
visited in canonical GUID order, with physical Record order for equal GUIDs.
The selection policies match the materialized query.

Supply a consumer error type that implements `From<CatalogError>` and stage
changes inside the callback. Publish them after a successful visit with the
expected availability, owner count and coverage. A callback error, cancellation
or Archive change prevents a terminal summary. A readable owner with partial
fields is available to the callback with `fields_complete` set to `false` and
its Record index in terminal `incomplete_fields`.

Contract Template and Mission Broker Entry definitions expose the physical header,
the original source arena and links to that owner's flow and property declarations.
Read those linked declarations with `mission_properties::with_mission_properties`.
The Broker arena also retains authored title keys, reward references, standing
requirements and spawn data. The catalog's `configurations.missionBrokerEntries`
table gives the separately interpreted Broker context. Use
`mission_broker_context::with_mission_broker_context` or its decoded-Entry and
session forms to read those rows. The query retains each original Broker owner
and returns its contextual row only when required context interpretation succeeds.
A reached unreadable Reward body keeps its unreadable amount state and encryption
marker. The query binds the authored target's exact physical Record and
reports Reward read failures separately. Use `snapshot.owner()` to resolve
contextual links into the original source arena.

The snapshot's `ship_spawns`, `npc_spawns`, `entity_spawns` and `location_queries`
contain the distinct content rows from successfully projected Brokers in this selection.
They retain canonical content-ID order. A contextual read failure that prevents a Broker
row also excludes its pools. An unreadable reached Reward still permits the Broker row
and its pools, with the unreadable amount and Reward failure reported separately.
Pool NPC name references resolve through the same snapshot's protected text rows.
Each list's length counts the rows after content deduplication.
The family availability describes declaration of the Broker source family, including
when no owner matches the selection.

Use `contract_template_context::with_contract_template_context` or its decoded-Entry
and session forms for `configurations.contractTemplates`. Select by physical Record
index, GUID, or the complete Template family. The context row's `template()` points
to the original owner returned by `snapshot.owner()`. Resolve its title, objective,
Tag and localization bindings against that owner's source arena.

The snapshot also returns the selected Templates' distinct `ship_spawns`, `npc_spawns`,
`entity_spawns` and `location_queries` in canonical content-ID order. These are the
content rows the same Templates contribute to `contractShipSpawns`, `contractNpcSpawns`,
`contractEntitySpawns` and `contractLocationQueries` in the Catalog. Matching content
from several selected owners appears once. Each list's length counts only the content
emitted for this selection. Family `availability` describes the presence of the Template
source declaration and can be available for an empty selection. The scope excludes
independent Generator and Broker declarations, including their distinct pool IDs.
NPC name references resolve in the same snapshot's protected `game_texts` under the
requested locale policy.

This query interprets the selected Templates and their reached Record dependencies.
It reads the requested available locales for admitted owners and returns the protected
text rows registered by those owners. An actual external Tag reference starts one
canonical Tag-domain ancestry survey. Local, null and dangling references preserve
their original states. Check selection omissions and partial reads in `coverage` and
the separate contextual and Tag failure lists. A readable owner can retain a partial
context row in the query and in a diagnostic Catalog.

For a preview, use `parsed.values_only().with_contract_template_context` or
`parsed.values_only().with_mission_broker_context` with the same arguments.
Both return the original arenas, `owner()` lookup, pools and localized texts.
Each `MissionContextRow` exposes the context as `row.value`. Its serialized
fields include `"evidence": "unassessed"` even for a Broker with no contextual fields.
Check `selection`, `contextual_failures` and `tag_failures` for observed problems.
Brokers also report `reward_failures`. An empty list cannot establish completeness.
Both modes decode one owner at a time and open locales only for readable owners.
The returned rows and arenas remain in memory for the callback.

Scenario rows expose the original field arena. Module rows expose exact module type, property,
location acquisition, spawn and variable declarations. The typed views preserve original slot
order and reference states. References use target header evidence and leave target bodies
for independent selection.

Mission items expose their original tags, entity reference, weighting and localized alternatives.
The query reads the requested available locales for an admitted mission-item selection. Use
`game_text` to resolve the protected references in that result. Scenario and module queries
read the selected DataForge Records and leave unrelated Archive payloads unopened.

To verify a physical mission-item query on an installed Archive, set `P4KX_DATA_P4K`
and use the configured Archive key. The test compares one selected original Record with
the filtered Catalog producer and the SDK. The Full producer supplies the source contributors.
It keeps the filtered output in memory.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    real_archive_mission_items::mission_item_definition_matches_original_variants_and_targets `
    --ignored --exact --test-threads=1
```

## Authored NPC spawn definitions

Use `npc_spawns::with_npc_spawn_definitions`, its decoded-Entry form, or a
parsed session's `with_npc_spawn_definitions` to query one family by GUID,
physical Record index or all admitted Records in that family.

| Family | Catalog dataset |
| --- | --- |
| `Archetypes` | `definitions.npcArchetypes` |
| `ClassPools` | `definitions.npcClassPools` |
| `Spawns` | `definitions.autoSpawns` |
| `Sets` | `definitions.autoSpawnSets` |
| `Encounters` | `definitions.encounterIndices` |

The snapshot returns canonical typed rows, Build when available, physical
Record coverage and encryption markers. Rows sort by GUID then physical
index. Authored arrays preserve duplicate occurrences, order and null slots.
Read encryption markers on individual values. To trace the original body or linked Record
header, use the corresponding cell and inventory in a Full Catalog.

Use `parsed.values_only().with_npc_spawn_definitions` with the same family,
selection, cancellation token and callback shape. The callback receives
`npc_spawns::NpcSpawnDefinitionValues`. Its `rows` preserves the selected
variant of `NpcSpawnDefinitionRows`, including empty lists and unresolved
references. Its `selection` reports physical failures and excluded leftovers.
The result reports `EvidenceStatus::Unassessed` for every family.

The query reads selected bodies and the headers needed to describe their
references. Query a referenced family separately to read its authored body.
It opens no locale or world placement inputs and leaves runtime NPC selection,
conditions and spawning to the game.

On Windows AMD64 all five standalone families returned Absent on LIVE
`13220821`. On PTU `13260598`, they returned 27 archetypes, 314 class pools,
44 auto-spawn configurations, 37 sets and 105 encounter indices, all Available.
The ten separate processes completed with stable Build and Archive stamps.
The largest private commit was 1,115,009,024 bytes and the largest working set
was 1,032,044,544 bytes. These reads used the verifier at
`eed6c4b45f7faf4ce325c3a99f6f97281a33b572`.

The same verifier matched all five tables against the complete Normal
Catalog for each Build. It checked availability, ordered rows, and the
referenced source uses and physical sources. On LIVE, all tables were
Absent and referenced zero sources. On PTU, the rows referenced 25,103
uses from one physical source. Both runs reported zero ignored development
leftovers. The largest private commit was 1,115,025,408 bytes and the
largest working set was 1,043,886,080 bytes.

The Normal Catalog producer revisions were
`23addc5e164f65a28a6f258302b30453b331edce` on LIVE and
`93d92ca20bef8a8c3731339214a3301124ade7ba` on PTU. The verifier checked the
Build and Archive stamps before and after each comparison.

## Mission location templates

Use `with_mission_location_templates`, its `_from` variant or the parsed session method
to read `missionLocationTemplates` for the dataset, a GUID or a physical Record index.
The canonical rows retain authored flags, tag terms and name variants. The query
resolves each original operand against the captured DataForge Tag graph. Use
`MissionLocationTag::path` to read the typed path and its encryption markers.
The query builds the path context without materializing the Tag declaration or path
tables. The snapshot reports Tag graph issues. The Full Catalog provides the source uses
for the operand and each resolved ancestor.
It reads no ContractGenerator, Broker, world placement or mission-query payloads.
The tags describe authored templates. Their use in a search belongs to the consumer.

Borrow `classification()` and `configuration()` to access the existing dictionary references,
module inputs, original module properties, spawn settings, inventories and mission limits.
The immutable views preserve every existing nested field, original slot order, null slots,
repeated occurrences, target header and lookup state. `MissionModuleInputPayload` distinguishes
the existing input interpretations; additional source fields remain available through each
owner's `SourceArenaOutput`. `dangling_guid_source()` exposes the complete optional GUID cell.
Check each cell's encryption marker, including unknown encryption. `source()` supplies the
physical Record header. `disabled()` and
`is_security_network_host()` retain original Bool states. `entity_cluster_member()` supplies the
original sourced Record reference and its target-header state. `names()` preserves the sourced
array and each original slot. Absent, null and failed interpretations remain distinct.

A selection without an admitted template opens no locale payloads and builds no Tag graph.
The snapshot carries protected name rows for the requested locales and encryption
markers for the returned sourced cells. Read the callback's data into consumer-owned
values and publish them after the query succeeds.

For template values alone, call
`parsed.values_only().with_mission_location_templates(selection, cancel, inspect)`.
`MissionLocationTemplateValues` preserves physical aliases, tag paths, authored
slot order and protected translations. Resolve each selected name with
`game_text()`. Inspect `selection` for unreadable headers, unreadable bodies
and skipped development leftovers. An empty selection leaves `tag_issues`
unset. When the query builds the Tag graph, this field reports issues observed
during that lookup. The result and its sourced fields report `unassessed`.
Use the checked method for field coverage and encryption markers.

The Full query completed in a separate native AMD64 Windows process for each
installed Build. Verifier `0c6a32835428872cf8a79305602d4bcd4a9e7c92` used the
binary SHA-256 `cf42dcf36124b543d5b654313159865249bafb5b1f49da58144adeba7f31869f`.
Both checks completed with stable Archive stamps. Each reported 12 deliberately
skipped templates.

| Build | Rows | Source uses | Elapsed (s) | Peak private commit (bytes) | Peak working set (bytes) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 2,093 | 2,101,910 | 5.443 | 1,800,241,152 | 1,792,491,520 |
| PTU 13284307 | 2,101 | 1,970,955 | 5.204 | 1,755,811,840 | 1,730,682,880 |

The 16 GiB estimate leaves 15,379,628,032 bytes on LIVE and 15,424,051,344 bytes
on PTU after subtracting the larger process peak. The operating system and
background applications share that remainder. Complete Catalog parity uses
a separate retained-frame comparison.

## Law and security definitions

Use `catalog_queries::law::with_law` or `with_law_from` to read the canonical
`definitions.infractions`, `definitions.infractionSets`, `definitions.jurisdictions` and
`definitions.securityNetworkManifests` rows. The query session and parsed view expose
`with_law` to reuse the admitted DataForge. Choose one family or `LawFamily::All`, then
select all matching Records, one GUID with its aliases, or a physical Record index.

The result contains the requested tables in canonical GUID and physical Record order,
plus original coverage and encryption markers. A requested family with no matching
rows still has an availability state. Unrequested tables are absent from the result.
Infraction sets retain repeated uses, overrides and unresolved links. Jurisdictions
retain their original parent and possession rules. Security manifests keep protocol,
hostility and variable-effect declarations. A reference records the original target
resolution and does not cause the target body to be read.

Use `parsed.values_only().with_law(family, selection, cancel, inspect)` to
receive `law::LawValues`. Its `selection` reports physical read failures and
excluded leftovers across the requested families. The result and every
selected `LawValueRows` table report `EvidenceStatus::Unassessed`, including
a requested table with no matching records. Unrequested tables remain
`None`. Public names and protected game texts stay in separate tables.

Requested locale inputs supply public names and protected descriptions, warnings and
impounding names referenced by admitted rows. A security-manifest-only query or one
with no admitted rows opens no locale payload. Query the corresponding target family
separately when you need facts from a referenced definition. The returned records
describe authored data and do not evaluate in-game enforcement or jurisdiction inheritance.

## Reputation

Use `parsed.values_only().with_reputation(selection, cancel, inspect)` to
skip optional field origins and dependency checks for the selected families.
`ReputationValues` keeps the selected texts, physical standing lookup and
`rank_index()`. Each requested family has `selection` for unreadable headers,
unreadable bodies and skipped leftovers. An unrequested family remains
`None`. Neither selection diagnostics nor a successful rank lookup establish
complete dependencies. The result and each selected family report
`EvidenceStatus::Unassessed`.

The same view offers `with_reputation_triggers`, `with_reputation_reward_amounts`,
`with_mission_localities`, `with_medical_item_tier_configs` and
`with_cargo_manifests`. Each takes the same selection and cancellation arguments
as its checked counterpart and passes `RecordValues` to the callback. These
five calls read no translations. Use the checked methods for source markers
and field coverage.

Use `with_reputation`, `with_reputation_from` or the parsed session's `with_reputation` to
read `definitions.factionReputations`, `definitions.reputationScopes`,
`definitions.reputationStandings`, `definitions.reputationContexts`, `definitions.reputationPerks`
and `definitions.reputationTriggerRecords`. Each requested family supports `All`, `Guid` and
`RecordIndex`. A requested family can return an empty result with its own availability and
coverage. The faction reputation Records carry a separate identity from the game's Faction
definitions.

For contract prerequisites, read `ReputationSelection::contract_requirements()`
once on the same parsed Archive. It requests all faction reputations, scopes and
standings. Save the compact `StandingRequirement` values from Contract summaries.
Inside the reputation callback, build `let ranks = snapshot.rank_index();` once.
For each saved prerequisite, `ranks.requirement(&requirement)` keeps the original
layer and exclusion flag and looks up `faction`, `scope`, `minimum` and `maximum`
independently. Use `ranks.standing(parent_min_standing_guid)` and the corresponding
maximum for the parent Contract's separate bounds.

A named reference to a missing Record retains its original GUID in contract bounds
and prerequisites. An unset bound carries no GUID.

Each `ReputationMatch` distinguishes `Unspecified`, `NotRequested`, `NoMatch`,
`Single(row)` and `Multiple(rows)`. These describe the selected snapshot. Check
family availability and coverage before treating a missing match as absence.
Follow the scope's own standing links with `snapshot.standing(link)` when exact
physical membership matters. Resolve protected labels with `snapshot.game_text`.
The index borrows the snapshot, preserves physical aliases and performs no
additional Archive reads.

When displaying contract bounds, keep three facts separate.

1. Resolve the referenced standing and retain the original GUID even if resolution fails.
2. Check whether the selected scope links that physical standing. A maximum can still
   resolve after the scope drops the rank. Incomplete links leave membership uncertain.
3. Compare a resolved minimum's authored threshold with the scope's reputation ceiling
   when both numbers are readable and comparable. Report a threshold above the ceiling
   alongside the original condition. Keep exclusions and their layer intact.

These checks describe the stored prerequisites. The server decides player eligibility.
Refresh the scope and standing data even when the contract GUIDs and bounds stay identical.

For a reputation gain, reuse `ranks.faction(gain.faction_reputation_guid.value().copied())`
and `ranks.scope(gain.scope_guid.value().copied())`. Keep the original gain cells
alongside the lookup results to distinguish missing values from unreadable fields.

For a rank index, `ReputationSelection::ranks()` supplies scopes and the complete standing
inventory. A scope's `standings()` retains authored slot order and source states. Use
`snapshot.standing(link)` to join a compatible in-scope link by its original Record index and
GUID. For a separate lookup on the same session, use the compatible link's
`resolved_index()` as a `RecordIndex` selection on standings. The minimum reputation
retains its original numeric storage.

Resolve `display_name()` through `snapshot.game_text()`. The text retains its original key,
available translations and encryption marker. An application can independently apply its rank
display and key-conflict rules. Return consumer-owned results from the callback and publish
them after the query succeeds. A selection that admits no Record opens no localization payloads.

The reputation rows serialize with the original values and field-level markers. Use
`FactionReputationDefinition::presentation`, `relations`, `properties_bb` and `authored_fields`
to inspect the original presentation, typed references, dynamic Blackboard values and retained
additional occurrences. `FactionText` preserves a protected locale reference separately from a
literal String. Unknown Blackboard variants remain `BlackboardValue::Authored` with their
complete original fields in the body's arena.

`ScopeDefinition::standing_map` exposes the map's source state, original ceiling, initial value,
ordered standing links and retained extras. `StandingDefinition::presentation`, `progression`
and `additional_fields` expose the complete original standing. `drift_time_hours` remains the
original Single in hours; no conversion to days or ordinary floating-point normalization is
performed. Exact integer widths, IEEE bits, source states and encryption markers
remain available through the borrowed values.

Use `ReputationSelection::default()` and set `contexts`, `perks` or `trigger_records`
to select one of those families independently. Contexts and perk lists can retain protected
text references. A standalone trigger-record request opens no localization payloads.
Read the primary scope with `primary_scope_context()` and the other authored
scopes with `scope_context_list()`. Each scope selection exposes its physical
link through `scope()`. Use `ReputationPerk::details()` for the authored
reward item and category selectors. Perk entries retain their original scope
and standing links, and each trigger retains its ordered manual slots. The linked Records can
be queried separately by their original physical Record indices.

Use `with_reputation_reward_amounts`, `with_reputation_reward_amounts_from` or the session
method to read `definitions.reputationRewardAmounts` without opening localization payloads.
`All` traverses the admitted family in GUID and physical Record order. `Guid` retains every
admitted physical occurrence of the same GUID. `RecordIndex` selects one physical owner in the
current DataForge. The snapshot reports source-family availability separately from its matching
rows and selection coverage.

Each `ReputationRewardAmountDefinition` exposes its original header, `editor_name()`, signed
`reputation_amount()` and additional authored fields through `authored_fields()`. This lookup supplies
the authored reward amount for a resolved reference. [Contract gains](catalog-contract-generators.md#reputation-gains)
also consider the mission reward folder and select a readable integer across duplicate GUIDs.
The definition query preserves individual occurrences. Include the reader revision in cache keys
or rebuild cached contract results when updating the reader, even on an unchanged Archive.

Use `with_reputation_triggers`, its decoded-Entry form or the session method to read
`configurations.reputationTriggers` from the physical faction reputation Records. An
unlocalized request supports `All`, `Guid` and `RecordIndex` owner selection. The ordered
slots retain null pointers, record links, authored variants and their original source
evidence. The `trigger_records` selection in `with_reputation` reads the reusable targets.
Faction relationships are part of `definitions.factionReputations` through
`FactionReputationDefinition::relations()`.

## Manufacturers

Use `with_manufacturers`, `with_manufacturers_from` or the parsed session's
`with_manufacturers` to read `definitions.manufacturers`. Supply `All` for canonical GUID
order, `Guid` to retain every physical declaration for that GUID, or `RecordIndex` to follow
a resolved manufacturer reference. Inspect the supplied row in the callback and return
consumer-owned results.

Use `snapshot.public_name` and `snapshot.game_text` for the typed references of a selected
manufacturer. The returned text entries preserve the original key, source and display forms
in the requested languages, and per-value encryption markers. A lookup with no admitted
manufacturer opens no localization payloads.

Use `parsed.values_only().with_manufacturer_names(selection, cancel, inspect)`
for physical identities and full public names. For the other definition
fields and protected descriptions use
`parsed.values_only().with_manufacturers(selection, cancel, inspect)`.
Both return `RecordValues` to the callback. They preserve GUID aliases, physical
selection errors and the language selection. Names and descriptions still
use separate text tables. The result and field origins report `unassessed`.
Use `ManufacturerName::evidence_mode` to identify the mode even when keeping
an individual row without its name. These calls cannot establish dependency
completeness or encryption status.

## Contract Generator sources

Use `with_contract_generators`, its `_from` form or the parsed session method to read
`definitions.contractGenerators` for the dataset, a Generator GUID or a physical Record
index. This selection addresses the owning Record. Contract and sub-contract IDs belong
to the derived contract rows.

The result retains every selected physical declaration in original Record order, including
development source owners and equal GUIDs. The definition has the same complete source arena
and completion-tag, physical-item reward and mission-item property interpretations as the
full Catalog. The query uses the shared canonical projector. A field interpretation can fail
while its original source remains in the returned arena. Check `coverage`, `projection_notes`
and `projection_failures` before publishing a consumer cache.

The raw source coverage uses the Catalog's source-error classification. A stored
reference with a missing target or a pointer outside its owner retains its
original error and coordinates in the arena. Only blocking decode or
interpretation failures mark the owner in `coverage.incomplete_fields`.

Read the arena's `roots()` and `values()`, then follow each field's `value()` through
`SourceArenaOutput::value`. A `SourceNode` provides its original `SourcedValue` and any typed
original error. Struct fields and array elements preserve order, repeated occurrences,
null values and unresolved links. Declaration bindings can resolve their original field with
`SourceFieldRef::resolve`. Each link is local to its originating arena. The fields retain
their immediate encryption markers.

Raw text values preserve their original public or protected domain and localization key.
The selected DataForge is the only payload input. `requested_languages` retains the session's language
policy. Reference payloads preserve their target header and resolution state without opening
the target Record's body.

This endpoint supplies the source-definition dataset. Use `with_contracts` for canonical contracts
by physical Generator owner, or `with_contract` with `ContractKey` for one parent/sub-contract
identity. Both return the selected titles, property sets, location queries and spawn pools with
their actual source and dependency closure. Forward inputs are prepared only when the shared
canonical interpreter needs their typed lookup. Check coverage before replacing a consumer cache.

Use `with_contract_generator_facets` for `configurations.localContractGenerators` and
`declarations.contractScenarioRequirements`. The unlocalized query reads the selected
Generator owners and preserves the original ordered Handler settings and scenario
reference arrays. Join each row to its Generator's raw arena by `input_ref()` and
`record_index()`. The `handler()`, `owner()` and `scenarios_value()` links identify
occurrences within that arena. Retrieve the arena for that owner through
`with_contract_generators` when needed. Scenario references retain their original target
headers for independent lookup.

Use `parsed.values_only().with_contract_generators` or
`parsed.values_only().with_contract_generator_facets` to skip field origins and
dependency checks for a single call. Both views preserve physical order, duplicate
GUIDs and schema availability. Check `selection` for physical read failures. Definitions
also retain the original value arena, `projection_notes` and `projection_failures`.
The facet links resolve against the same physical Generator arena. Neither query
opens localization files. Results report `unassessed`. Use the checked methods
for encryption or completeness decisions.

The same typed local settings are available through `local_generators` in the
facets, detailed contract, summary and board candidate queries.

- `default_availability()` preserves the outer read state. On its value,
  `mission_board_availability()` gives the sourced board declaration.
- `local_generator_params()` distinguishes a null or unreadable container from
  present parameters. On its value, read `scope()`, `faction_identities()` and
  `parent_location_general_tags()`. For the latter, inspect `terms()` and each
  term's `positive_tags()` and `negative_tags()`. Keep repeated and null slots.
  For a present reference, inspect `status()` before following its target.
- The handler shortcuts `scope()` and `mission_board_availability()` return
  `None` when the enclosing container has no value. Otherwise they borrow the
  same inner sourced field, including its state and encryption marker.

Facet coverage follows the canonical Catalog's source error policy. A stored
reference with a missing target keeps its authored identity and resolution
state. Blocking decoder or projection errors are reported in the selected
Record coverage.

For authored mission locations use `with_contract_location_queries` for one
physical owner or `visit_contract_location_queries` for several. The latter
shares tag ancestry across the batch. Both methods also accept the same
selectors on `parsed.values_only()`. The callback receives
`ContractLocationValues` with plain content GUIDs, original ordinals,
physical selection diagnostics and observed property and tag errors. The
visit summary reports `unassessed` even for an empty batch. See the
[selectors and callback contract](catalog-contract-queries.md#location-queries-of-a-known-physical-owner)
and [paired measurements](catalog-sdk-comparisons.md#batch-and-individual-mission-location-reads).

See [Contract queries](catalog-contract-queries.md) for callback lifetimes, parsed-session reuse,
global duplicate and intro semantics, complete original views and field markers.

## Loot values without evidence

Use `parsed.values_only()` for an explicitly unassessed read. Pass the same
selectors, budgets, cancellation token and callbacks as for checked reads.
The choice applies only to calls on this view. The default SDK reads and
Catalog exports retain their evidence checks.

| Method | Observations retained |
| --- | --- |
| `with_legacy_loot_tables`, `with_legacy_loot_archetypes` | Physical aliases, nested groups and local references |
| `with_loot_definitions` | Original definitions, weighted views, slot presets and warnings for unreadable dependencies |
| `read_loot_container` | Canonical row and physical occurrence when observed, requested aliases and competing ancestor identities |
| `read_loot_containers` | Ordered rows, tag counts, unresolved parents and observed traversal failures |
| `read_loot_documents` | Original document identities, authored paths, repaired selectors and reached containers |

Weighted and slot-preset rows carry their own `evidence` marker, including
tables without entries. In Rust, read the projection through `.value`.
Serialized rows expose the projection fields and `evidence` together. The
slot preset's `fieldOrigins` map stays empty on this view.

Record availability describes the declared family. A row or collection with
`evidence` set to `unassessed` provides no assurance about encryption or
dependency coverage. Container and document reads report observed failures
in `issues`. An empty result or an empty list of failures cannot establish
absence or an exhaustive search. Use a checked query to make that decision.

## Older loot Record queries

`CatalogQuerySession` and `ParsedCatalogQueries` expose `with_legacy_loot_tables` and
`with_legacy_loot_archetypes`. A typed snapshot returns the same physical rows as
`legacyLootTables` or `legacyLootArchetypes`, with markers and selection coverage.
Pass a physical Record index for one occurrence or a GUID for all admitted occurrences
sharing that identity. The family-specific type and Record path selection stays in effect.
Neither query opens linked target bodies, reads placement files, nor creates a Catalog.
Read the encryption marker from each datum's `containsEncryptedSource`. The row's original
arena is local to that physical owner.

## Original Loot definition queries

`with_loot_definitions` reads the selected definition kind by physical Record index,
GUID or family. Read `rows`, `availability`, `coverage` and encryption markers in the
same callback. A declared family with zero selected rows has availability `available`.
An undeclared family has availability `absent`.

Fourteen Windows AMD64 cold checks used a separate process for each family and
Build. All original Archive stamps stayed stable. Peak private commit across the
checks was 1,114,980,352 bytes and peak working set was 1,032,081,408 bytes.

| Definition | LIVE 13220821 | PTU 13260598 |
| --- | ---: | ---: |
| `lootTables` | 54 | 58 |
| `lootArchetypes` | 34 | 36 |
| `lootPoolFilters` | 15 | 14 |
| `lootSecondaryChoiceSingleLayers` | 10 | 11 |
| `lootSecondaryChoiceMultiLayers` | 15 | 0 available |
| `lootThemes` | 0 absent | 51 |
| `lootGenerationGlobalParams` | 1 | 1 |

The same verifier matched the seven ordered tables and their availability to
each completed Normal Catalog. It bound 30,858 contributing uses on LIVE and
38,965 on PTU, each with one original physical source. The binary SHA-256 was
`8779adcee241c5c1ad8d98d6880a0879b306276a48ae8d19e6824b7932610152`.

| Build | Normal producer | Elapsed seconds | Peak private commit (bytes) | Peak working set (bytes) |
| --- | --- | ---: | ---: | ---: |
| LIVE `13220821` | `23addc5e164f65a28a6f258302b30453b331edce` | 3,846.365 | 1,145,274,368 | 1,151,479,808 |
| PTU `13260598` | `93d92ca20bef8a8c3731339214a3301124ade7ba` | 3,972.778 | 1,216,712,704 | 1,221,267,456 |

## Harvestable slot-preset queries

Use `catalog_queries::loot::with_loot_definitions` with
`LootDefinitionKind::SubHarvestableMultiConfig` to read by physical Record
index, GUID or family. The snapshot's `rows` match the original definitions
under `definitions.subHarvestableMultiConfigs`. Its
`sub_harvestable_multi_configs` contains the Catalog's slot-preset
projection in the same order. A source outside the slot-preset selection
can return its original definition with no projected row.

The convenience rows follow the selected harvestable presets and Entities.
`harvest_dependency_warning` carries failed dependency reads from that
projection. Use the original definitions for authored values, reference
dispositions and field encryption markers.

For one physical SOCPAK, call
`parsed.values_only().read_harvest_placements(entry_index, cancel)`.
`HarvestPlacementValues` keeps the descriptor index, ordered children and
entity documents keyed by their local member indices. Follow each child's
`link` to distinguish a unique physical Record from ambiguous or missing
owners, containers and configurations. The reader verifies each selected
member and stops on malformed XML. The result and its serialized placement,
entity and configuration rows report `unassessed`. Use the checked reader on
`parsed` for the individual encryption markers.

### Installed query memory

On Windows AMD64, a separate fresh process queried all admitted slot presets for each
Build using one Rayon worker and a clean profile. The harness at source revision
`fb86aff58bd10574cb9429acf016cd66399511e4` checked Build identity, available projection,
complete selected headers, bodies and fields, and successful dependency reads.

| Build | Projected rows | Peak private commit (bytes) | Peak working set (bytes) | Elapsed (s) |
| --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 104 | 1,091,567,616 | 1,156,431,872 | 19.399 |
| PTU 13248297 | 106 | 1,115,308,032 | 1,077,690,368 | 21.151 |
| PTU 13260598 | 106 | 1,114,275,840 | 1,072,050,176 | 17.566 |

Each cold query stayed below the 2 GB ceiling and wrote zero scratch bytes.
Star Citizen was running during the measurements, and the operating-system
file cache stayed in normal use.

The ordered replay for LIVE 13220821 matched all 104 rows in the complete
Normal Catalog from producer `300226ceeeaf522b7d9af790e8fa3698752cf575`.
The combined SDK query and replay took 730.014 s, with peaks of 1,091,502,080
bytes of private commit and 1,023,156,224 bytes of working set. The same
producer's complete PTU 13260598 Catalog matched all 106 rows in order.
The SDK query and replay took 642.495 s, with 1,114,333,184 bytes of private
commit and 1,059,139,584 bytes of working set. Both replay workers wrote
zero scratch bytes.

## Complete Loot container list

Use `catalog_queries::loot::read_loot_containers` or the corresponding session
method with `StarmapTraversalBudget::new()` to enumerate `/lootContainers`.
The marker-only query walks the system placements and reachable entity links
once. It keeps the first occurrence of each canonical key in producer order.
The key combines configuration GUID, container path, system and optional
Starmap parent GUID. Keep the parent's source state when the GUID is null.

Check `coverage.is_complete()` before treating an omitted key as absent.
This covers the search and required reads. Individual rows retain missing
targets, unresolved parents and count states. The coverage also reports
competing document declarations. Use `read_loot_container` when the exact
key and physical system anchor are already known.

## Loot container row scope

`catalog_queries::loot::read_loot_container` and the session methods read one
canonical `/lootContainers` key. Pass the physical system Archive Entry
index, the authored multi-config GUID, the exact canonical container path
and either a physical Starmap Record index or the null location key. The
optional Catalog filter and placement budget apply to the original source walk.

The query uses the writer's order for physical seeds and reached placements.
The occurrence identifies the system, seed, outer Archive Entry and nested
EntXML Entry that contributed the row. Inspect the snapshot's scoped coverage
for failed reads. A Full Catalog includes the physical sources of its
placement and link survey inputs.

`Found` identifies a row with complete competing placement and owner evidence.
`NotFound` requires complete coverage of the relevant selection.
`Ambiguous` identifies competing admitted physical Records for the requested
Starmap identity. `Unavailable` can carry an observed row when coverage is
incomplete. A result stays scoped to the requested key.

A focused Normal producer compiled from `c7a033bd5` nominated one original
container occurrence per installed Build. A fresh SDK process matched the whole
row, the original EntXML coordinates and the resolved source-use closure.

| Build | Rows | Peak private commit (bytes) | Peak working set (bytes) | Seconds |
| --- | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 1 | 1,095,925,760 | 1,084,387,328 | 18.812 |
| PTU 13260598 | 1 | 1,479,503,872 | 1,463,521,280 | 27.827 |

The focused timings and peaks are from isolated Windows debug SDK processes.

Compare the complete Loot container rows with a Normal Full catalog from the same Build.
Run the independent marker query to compare ordered rows and markers.
[Installed comparisons](catalog-sdk-comparisons.md#comparison-and-process-peaks)

The package verification for the final candidate is tracked separately.
[Release verification](release-0.5.0-verification.md)

## Loot container-document source scope

Catalog v3 `declarations.lootEntityContainerDocuments` retains original attribute sites only from
EntXML documents actually reached by the existing Loot container walk. It is not a whole-Archive
Entity inventory. The source strategy is the physical containing Entry plus nested Entry and local
node/attribute ordinals; repeated placement roots and equal GUIDs do not replace that identity.
The normalized nodes/configuration references and exact lookup candidates are documented in
[the Loot source contract](catalog-loot-source.md#original-container-link-documents-reached-by-the-loot-walk).
Use `catalog_queries::loot::read_loot_documents` or the corresponding Archive session or parsed
view. `LootDocumentSelection` permits the complete selected scope, a physical containing Entry,
or an exact nested Entry under that containing Entry. Equal paths do not identify an occurrence.
By default the query applies the normal Catalog placement admission. Supply `catalog_filter` to
match a filtered Catalog's original Record scope. The result includes the exact admission Record
when one activates the Loot scope.

The query reads the shared placement descriptors, system-folder fallback sources and original
EntXML reachability. A positively reached exact owner can be read even when another route is
unknown. A missing row under incomplete coverage has unavailable status. The diagnostic Catalog
can still report the documents it observed under partial reachability. Rows use physical Entry
order. The query opens the DataForge Record header index and skips Record bodies, mission and
reward projectors, geometry, location physics grids and SOC tag counts. The complete selection stores the returned typed rows in
memory. Exact selection stops the Loot search as soon as its containing physical Entry is admitted.

For installed verification, run `installed_loot_documents_match_the_same_complete_catalog_and_exact_member`
against the complete catalog for that Build. Its `lootDocumentMarkerExpected`
line gives the containing and nested Entry indices in that order. Use the
same Archive and Build for two fresh processes. Set `P4KX_DATA_P4K`,
`P4KX_NEW_SDK_BUILD` and the usual Archive key input. Run
`installed_loot_documents_cold_all` for enumeration. For
`installed_loot_documents_cold_exact`, also set `P4KX_LOOT_CONTAINER_ENTRY`
and `P4KX_LOOT_DOCUMENT_ENTRY` to those decimal indices. Measure each process
separately so reading the comparison catalog does not affect the SDK peak.

## Physical mineable entities

`with_mineable_entities` and `with_mineable_entities_from` accept `CatalogRecordSelection`.
The session and parsed methods are named `with_mineable_entities`. The returned rows match
`definitions.mineableEntities`. Selection by GUID keeps all physical aliases and the record
index identifies one occurrence. The query opens no localization payloads. When a selected
owner has a signature component, it reads the original global radar selector and reports any
unreadable dependency Record. An unresolved or ambiguous layout yields no scan value.
Selection applies the Catalog admission rules, including the development-leftover exclusion.
Original links retain the physical target even when that target is outside the admitted rows.

Set `P4KX_DATA_P4K` to an installed Build and run
`cargo test -p p4kx-export --test real_archive installed_mineable_entity_sdk_preserves_original_links_and_both_scan_sources -- --ignored --nocapture`
to verify original mining links, physical component positions, and both sources of the scan
signature without building a Catalog.

### Breakable components and replacement classes

Use `catalog_queries::with_mineable_breakables` for the raw declarations behind
crystal replacements. The decoded Entry form ends in `_from`. The session and
parsed view provide the same query. Select all mineable owners, a GUID or a physical
Record index. Join to `with_mineable_entities` by Record index within the same Build
and Archive. This SDK query opens no placements, localization or global radar inputs.

All selections apply the same mineable owner policy, including an explicit
Record index. Inspect `coverage().skipped_leftovers` for excluded development
Records. Use the raw DataForge reader when auditing those declarations or
breakable components outside the mineable family. For example, this DataForge
query includes test and template Records under the mineable path.

```text
from EntityClassDefinition at "*/entities/mineable/*"
select Components[BreakableComponentParams].numPiecesOverride,
       Components[BreakableComponentParams].entityClassOverride.entityClass->Category
```

On PTU 13359551 the raw query returns 286 Records. The SDK admits 247 and
counts 39 exclusions. One excluded template declares a positive override,
which explains the difference between 28 positive raw counts and 27 SDK counts.
A null traversed category alone cannot distinguish an absent replacement
from a failed reference. Use the typed states for admitted owners.

Each owner retains its original header and component slot count. An empty
`breakables` list can mean no matching component. Check `coverage()` for unreadable
owners and incomplete fields first. For every occurrence keep `source_position`,
including gaps. Read the signed `num_pieces_override` as stored. Preserve zero and the
field state. Check the following levels separately.

1. `entity_class_override.state()` describes the enclosing pointer.
2. When present, `entity_class.state()` describes the inner Reference.
3. A readable Reference exposes its original `guid()` and resolution `status()`.
   Use `target_record_index()`, `record_path()` and `target_type()` when available.
   A dangling GUID can have no target index.

Each sourced cell retains its immediate encryption marker. The override describes
authored input. Actual yield, spawn timing and the presence of a deposit at a given
location require separate evidence. The existing mineable catalog rows and
`read_mining_locations` output keep their shapes.

The [installed comparison](../crates/p4kx-export/tests/real_archive/real_archive_mineable_breakables.rs)
checks original component slots and References directly. Run
`installed_mineable_breakables_match_physical_components` with the Archive inputs
and `P4KX_NEW_SDK_BUILD`. Pass its `mineableBreakablesExpected=` JSON value as
`P4KX_MINEABLE_BREAKABLES_EXPECTED` to
`installed_mineable_breakables_marker_cold_query` in a fresh process.

## Mining location values

Use `parsed.values_only().read_mining_locations(options)` for a local preview.
The result is a `mining_locations::MiningLocationValues`. It keeps the Build,
requested language, definitions, resource links, public names, protected text,
Starmap placements, logical locations and physical harvest occurrences. Reached
occurrences keep the root Entry, Child ordinals, external steps, immediate
parent and containing Record. Preserve each occurrence even when several
routes refer to one container. Each logical row exposes its original fields
through `row.location` and the skipped checks through `row.evidence`. Serialized
rows keep those fields together with `evidence: "unassessed"`.

The query honors the session language selection and both traversal limits in
`MiningLocationOptions`. Check `language_available` and `issues` for problems
observed during the read. These include unresolved resource links and logical
locations with a broken parent chain. A system root without a parent is valid.
Missing external targets count as unavailable because
the preview skips the directory proof. The result reports `unassessed` and
cannot certify completeness or distinguish encrypted inputs. Use the ordinary
`parsed.read_mining_locations(options)` and inspect its coverage before pruning
a cache. Discard staged rows on cancellation or an Archive change.

## Mineable and full resource definitions

Use `with_mineable_elements`, `with_mineable_compositions` and `with_resource_types` for
All/GUID/physical Record queries without world placements or complete Catalog construction.
These return the complete canonical source rows and immutable nested views, with text
resolution and encryption markers. ResourceType group membership demands a separate complete group-family survey.
Check owner and dependency coverage before publishing a consumer cache. See
[selective mining and resource queries](catalog-mining-resource-queries.md).

### Mining and resource values

For a preview, call `parsed.values_only().with_resource_types(selection, cancel, inspect)`.
The callback receives `catalog_queries::RecordValues` with typed rows, declaration
availability, physical selection failures and local texts. Use `public_name()`
and `game_text()` on the same result to resolve its text references.

| Method on `parsed.values_only()` | Data retained |
| --- | --- |
| `with_mineable_elements` | Resource links and exact tuning values |
| `with_mineable_compositions` | Ordered parts, shares and protected deposit labels |
| `with_mineable_entities` | Physical component positions, signature slots and the selected scan value |
| `with_mineable_breakables` | Signed piece overrides and replacement pointer states |
| `with_resource_types` | Nested properties, cargo slots, observed group GUIDs, public names and protected descriptions |
| `with_mining_global_params` | Mining parameters and the original field arena |
| `with_refining_processes` | Process labels, protected texts and the original field arena |

All seven methods use the same physical selectors and row order as the checked
queries. An entity with a signature component still needs the radar layout.
An ambiguous layout yields no scan value. A resource query reads eligible
groups once when it first needs memberships. An empty list cannot establish
that a resource belongs to no group. The result and field origins report
`unassessed`. Use the checked methods for coverage and encryption markers.

## Physical Blueprint definitions, tiers and presentation

`with_blueprints` and its `_from`/session forms return complete selected physical Blueprint
source arenas, tier configurations and canonical presentation. All/GUID/RecordIndex selection
preserves physical duplicates and original quality-slot positions. Rules load only the needed
global/category/dismantle inputs; source, text and coverage remain available without `read_crafting`
or a complete Catalog. See [Blueprint queries](catalog-blueprint-queries.md).



## Mission Location source cells

Mission Location rows expose the same [direct source cells](catalog-location-configuration.md#source-identity-flags-cluster-link-and-names)
as the complete Catalog. source() returns the canonical eight-field Header. disabled() and
is_security_network_host() return sourced Bool cells. entity_cluster_member() returns the original
sourced Record link, retaining its authored GUID even when resolution is dangling or incompatible.
names() returns a sourced collection whose individual slots retain their original states and
positions; present members expose the existing Tag operand and protected display-name reference.

Inspect `state()` and `value()` independently of `origin().contains_encrypted_source()`.
An incomplete first-owner selection remains visible on each dependent cell, independently of
complete intrinsic Header metadata. The Full Catalog also supplies the actual source uses.
These values share the same original reader, identities, ordering and text domains in direct
queries and full Catalog production. The old nullable entity_cluster_member_guid() projection is
replaced by the typed link; no legacy wire mirror is emitted.


## Direct resource groups and explicit parent projection

`with_resource_groups` and its `_from`/session forms return selected physical definitions and
all original group/resource membership slots. `with_resource_group_parents` queries the existing
first-parent projection separately through the complete canonical group-family survey, without
Resource/World bodies or locale payloads. Both retain physical GUID aliases, direct source cells,
encryption markers and explicit coverage. See [Resource group queries](catalog-resource-group-queries.md).

Four Windows AMD64 cold checks ran the joint definition and membership query and
the separate parent query in fresh processes on LIVE 13220821 and PTU 13260598.
Each Build returned 19 definitions, 19 membership rows and 19 parent rows with
complete available coverage. The two direct tables shared one query per Build.

The peak private commit was 1,114,550,272 bytes and the peak working set was
1,031,684,096 bytes across all four processes. The Archive and Build stamps
remained stable. The exact test executable SHA-256 was
`6be54c14baffb1f42b44ac22530c0f1890d444b776860ceccb57eaa320b1adf0`.

## Original equipment definitions and configurations

Use `catalog_queries::equipment::with_item_definitions`, `with_attachment_constraints` or
`with_item_bounds` for the corresponding canonical datasets. Each has a decoded-Entry `_from`
form and the same-named session/parsed-view method. Select the dataset, all physical declarations
with a GUID, or a physical Record index. Physical indices are local to the supplied DataForge.

For `with_item_definitions(All)`, the reader decodes at most 32 original Record trees per group.
It retains the projected rows with their encryption markers. Use the visitor to process
rows incrementally.

Use `catalog_queries::equipment::visit_item_definitions`, `visit_item_bounds` or
`visit_attachment_constraints` to process one readable physical Record at a time. Each has
a decoded-Entry `_from` form and a session or parsed-view method. Rows and their encryption
markers are scoped to the current owner. The terminal summary reports availability,
owner and row counts, and selection-wide coverage. Commit consumer-owned output only after
a successful traversal whose coverage meets the consumer's requirements.

Use `ItemDefinitionSelection::RecordIndices(&indices)` to select the listed physical Item
owners in one visit. Collect present `target_record_index()` values from the resolved ports'
`source_constraints().attachment()` results. Both queries must use the same DataForge.
Duplicate indices are visited once in ascending order. The Item definition callback receives
the physical index even when it has no projected row. A readable Record of another kind is
outside the selection. The summary reports absent indices through `missing_record_indices()`.
Use `ItemDefinitionSelection::Records(CatalogRecordSelection::All)` to visit all Item definitions.
The same wrapper accepts selection by one GUID or physical Record index.

`definitions.items` contains original Item presentation, physics and purchase fields. Its nested
immutable getters preserve the original component order, numbers, null/unavailable states,
manufacturer reference or authored value arena and optional personal-weapon motion fields.
Attachment getters also expose original type/subtype/size and unsplit tags/required tags for
foreign authored AttachDef structures; constraint-family admission stays separate. Use
`CatalogLanguageSelection` for referenced public names and protected descriptions. An empty
language selection retains keys without reading locale bodies. These definitions are scoped
canonical facts rather than every value of an arbitrary Entity Record.

`configurations.itemAttachmentConstraints` exposes original type/subtype/size restrictions,
tags, required tags and alignment-axis declarations at each physical component. Both axis labels
retain their optional `AttachmentAxisOptionStatus` cells independently. Bounds expose original
occupancy, vehicle bounding size and object metadata branches, including exact coordinate/unit
values and retained unknown-unit original fields. The configuration queries accept no language
argument; their requested/available locale lists and text registries are empty even when the
session's unused language policy contains languages.

The borrowed `EquipmentSnapshot` supplies rows, family availability, encryption markers, coverage,
Build and the request's text/language metadata. Definitions use GUID/physical order;
configurations use physical Record/component order. Raw numbers and authored value arenas
keep their typed states and encryption markers. To trace contributors and their physical
ancestors, resolve the corresponding Full Catalog references in that document's inventory.

These readers invoke the same original family converters as the producer. They do not build a
Catalog, resolve loadouts, read vehicle XML, discover world placements or project other equipment
families. A selected-Record request does not materialize unrelated owner bodies. Dataset requests
still enumerate their canonical candidate scope and retain the requested rows; they do not imply
a fixed-memory bound. Respect incomplete header/body/field coverage and publish owned cache
updates only after outer query success. Full-Catalog normal-publication guards are unchanged.

On Windows AMD64 with LIVE Build `13220821`, the MarkersOnly
`with_item_definitions(Records(All))` snapshot at `da095f911` matched all 23,685 rows
and the coverage digest of the earlier build. Both runs used the same Rust 1.100.0
diagnostic profile. Peak private commit fell from 3,280,388,096 to 1,091,432,448
bytes. The measured SDK call, including the digest callback, took 34.9 seconds
compared with 45.1 seconds. This measures the English materialized Item snapshot
on that Build and provenance setting.

The Item producer shares these original facts with its sourced header, first physical component
selections, English class and key-only playability. Semantic English admission is independent
of output-language requests; the original-definition query above still needs no English locale
when its requested language list is empty because it does not compute that classification.
Use `equipment::with_item_sources`, `with_item_sources_from`, or the session and parsed-view
methods to read the Item header, first physical component ordinals, sourced `itemClass` and
`playability`. `RecordIndex` selects a physical owner and `Guid` retains each selected alias.
Join the component ordinals to `definitions.items` using the same DataForge input and Record
index. Consult English for classification. Look up presentation translations through the
definition query.

The Item source query reports coverage for its returned fields. An incomplete component
selection or unreadable input to classification or playability identifies the affected owner in
`coverage.incomplete_fields`. An unusable higher-priority purchase name preserves its source
state. The attachment name determines playability when the original decision reaches that rule.
The definition query reports coverage for the full Item definition. Use `equipment::with_items`
or `with_items_from` for the canonical Item row and its original variant decision. The session
and parsed-view methods provide the same selection and result shape. Read `coverage()` for
owner-level gaps. Item fields preserve their values, states and encryption markers.
Use `visit_items` or `visit_items_from` to consume each selected canonical row in GUID and
physical Record index order. Each callback receives the original index and a borrowed Item.
The visit surveys the relevant variant cohorts once, including candidate bases outside the
selection, and releases each projected Item after its callback. The public Item result contains
zero physical source or use rows and zero shared evidence groups. A Catalog produced with
full provenance includes the resolvable source coordinates. Both Item query forms leave
`defaultMountEditability` unreadable when the archive
contains eligible vehicles or a vehicle header cannot be classified. When original headers
prove the fleet is empty, the field contains zero counts. Catalog production can populate
this field from a surveyed vehicle scope. Check terminal coverage before committing staged
rows.

For an unassessed read, call `parsed.values_only().with_item_sources(selection, cancel, inspect)`
or `parsed.values_only().with_items(selection, cancel, inspect)`. The callback receives
`equipment::EquipmentValues`. Both methods keep the same physical rows, first component
ordinals, English classification and playability states. Only `with_items` compares the
unfiltered variant candidates and reports default mount availability. An unreadable
competing candidate can still leave `variantOf` unreadable. Check `selection` for header
and body failures. These calls skip optional field origins and dependency coverage.
Use the checked methods for encryption markers and publication checks.

Use `visit_items_with_default_mounts` when an Item needs the default placements from the
whole vehicle fleet. The free function, its `_from` form, the session and the parsed view
accept the same Item selection and visitor as their `visit_items` counterparts. Even a
single selected Item requires a vehicle survey. The reader resolves one vehicle at a time
and retains occurrences for the selected targets. It returns marker rows in the same Item order.

Check `summary.items` for Item coverage and `summary.fleet` for vehicle admission,
resolution and dependency coverage. `summary.mounts` counts observed vehicles, issues
and unresolved or unbound ports. Resolved siblings still count. A zero describes only
the surveyed scope. If no vehicle row could be observed and the original headers cannot
prove an empty fleet, the cell stays unreadable.

Use `parsed.values_only().visit_items(selection, cancel, visit)` for the
same canonical order, variant candidates and English classification without
field or dependency assessment. Choose `visit_items_with_default_mounts` on
the same view to include placements, original flag text and normalized
flags. This still surveys the whole fleet. `summary.fleet.selection` covers
admission only. Check `summary.fleet.failed_roots` for admitted vehicles whose
Loadouts failed to resolve and `summary.mounts` for unresolved ports or
unbound attachments on observed vehicles.

Use `parsed.values_only().visit_item_storage(selection, cancel, visit)` to
join each physical Item to container definitions and Tag ancestors. The
summary retains missing requested indices, unreadable headers and bodies,
and the count of unresolved Tag edges. Derived measurements and comparisons
expose `StorageField::evidence_mode()`. Values-only results report
`unassessed` even when no Item matches. Use checked calls when you need
evidence of completeness or encryption.

The [fleet comparison](catalog-sdk-comparisons.md#items-with-default-mounts)
checked the complete placement fields and markers on LIVE 13220821 and PTU 13350365.

An earlier `visit_items` comparison on LIVE 13220821 matched 23,685 original rows at 1,091,489,792 bytes of
private memory. PTU 13329268 matched 24,513 at 1,115,262,976 bytes. Both Windows workers
used zero scratch bytes. The captured rows predate `defaultMountEditability`, so its unreadable
state for the unsurveyed fleet was checked separately on every row.
See [ADR-0410](adr/0410-equipment-sdk-shares-original-family-readers-and-canonical-variant-choices.md).

An unclassifiable original component slot or unreadable possible occupancy definition keeps the
queried source scope incomplete. Readable prefix rows remain available; `coverage.incomplete_fields`
identifies the affected physical Record. An explicit null target and a proven foreign declaration
remain separate known exclusions. No unrelated configuration projector runs to manufacture that
coverage result.

## Direct inventory container definitions

Use `catalog_queries::equipment::with_inventory_containers` for the physical rows under
`definitions.inventoryContainers`. The `_from` entry point accepts the already decoded Entry
from this Archive. The query session and parsed view also expose `with_inventory_containers`.
Select all records, every physical owner of a GUID, or one physical Record index in this DataForge.
The result retains the Catalog's GUID order and physical tie order, including duplicate GUIDs.

The query supplies original interior dimensions, ordered item-type restrictions, concrete open
or closed storage policies and additional authored fields. Check family availability and the
selected header, body and field coverage independently. An empty result may follow a valid
selection even when the source family is available. Read field encryption markers directly.
This query opens the original DataForge with no locale, loadout or placement reads.
For resolved Cargo Grid capacity and its associated storage component, use `with_cargo_grids`.

A native Windows AMD64 Release verifier compared this entire dataset with a
matching completed Normal Full Catalog on LIVE `13220821` and PTU `13329268`.
It checked the source census, ordered rows, values and source closure through
the end of each decoded frame. A separate cold MarkersOnly query matched the
retained values, tri-state encryption and coverage digests on each Build.

| Build | Rows | Source uses | Full comparison (s) | Full private bytes | Cold query (s) | Cold private bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 597 | 32,845 | 590.690 | 1,091,928,064 | 1.059 | 1,091,821,568 |
| PTU 13329268 | 595 | 33,313 | 603.802 | 1,115,123,712 | 1.365 | 1,114,861,568 |

Each Build has one contributing physical source and zero skipped leftovers.
The cold working-set peaks were 1,021,059,072 B and 1,030,430,720 B. The larger
cold private peak leaves an estimated 16,065,007,616 B for the system and other
workloads on a 16 GiB host.

The verifier revision was `c632c7013cb4226cdafb4ad70ac508d1c4a228c3` and its
binary SHA-256 was
`19182f6b36ec84feda543d6cef859bf1fce1ab35b153bc7b8b4f23bbd6641961`.
The LIVE producer revision was `8e2ab5df97cf7c08bd6378606ed232930875586e`;
the PTU producer revision was `f02d20e15ee01d8c1a2fd513f61e495709ec17d6`.
The corresponding evidence receipt SHA-256 values are
`1762161e7a944baa12bdb29c8792c31660b02dca7f0efeb58b0fc7ec047f5a5a` and
`3da203dc55c8a41226b4112b0e7b2923a55e9117b7060f2a0b81b738d7475ef5`.

## Original medical item tier definitions

Use `catalog_queries::medical::with_medical_item_tier_configs` for
`/definitions/medicalItemTierConfigs`. `CatalogQuerySession` and
`ParsedCatalogQueries` expose the same query and can reuse the decoded DataForge.
Select every original definition, all physical Records with a GUID, or one
`CatalogRecordSelection::RecordIndex`. The snapshot supplies Build identity,
availability, physical coverage and per-value encryption markers.

The rows use the same projector and order as the Catalog. They retain the
ordered bed tiers and drug declarations, original resource references and
amounts in their concrete units, plus additional authored fields. The query
reads the selected family directly from DataForge. Facilities, placements, referenced
resource definitions and localization have their own source scopes.

## Original flare libraries

Use `catalog_queries::flares::read_flare_libraries` for the physical libraries
under `/definitions/flareLibraries`. `FlareLibrarySelection` accepts `All`, a root
Archive Entry index or an Archive-relative path. Path selection ignores
ASCII case and accepts both separators. It keeps all admitted physical Entry
occurrences in directory order.

The query reads the selected library XML and resolves texture links from
directory evidence. The snapshot reports source-family availability, selected
Entry outcomes and encryption markers. Check these fields before publishing
the resolved rows. The selected XML files supply the payload and Archive
directory entries supply the texture dependencies. A Full Catalog retains
the original XML and directory evidence for those fields.

### Installed library and medical definition verification

The installed medical and flare verification reads both SDK tables from
the same Archive as a completed Normal Full Catalog. Set
`P4KX_CATALOG_MEASUREMENT_DIR` to the retained measurement,
`P4KX_MEDICAL_FLARE_CATALOG_PRODUCER_REVISION` to its exact producer revision and
`P4KX_DATA_P4K` to the matching Archive. The verifier checks the Build binding,
canonical rows and markers. The medical proof also compares contributing
sources where the verifier retains them.

For cold process peaks, run `installed_medical_tier_cold_query` and
`installed_flare_libraries_cold_query` separately with the matching Archive and
`P4KX_NEW_SDK_BUILD`. Record private commit and working set for each process.

On LIVE 13220821, the marker-only flare test verified 69 physical library rows
in 8.538 s with 951,967,744 B peak private memory. The marker-only radar
test verified its one configuration row in 3.979 s with 952,688,640 B.
Each measurement included opening the Archive in a fresh test process
and sampled private memory every 50 ms. The Windows file cache was retained.

The direct original-definition witness at signed verifier revision
`0c6a32835428872cf8a79305602d4bcd4a9e7c92` matched one physical Record,
67 addressed cells and three tier slots per Build. It ran in Full mode
with one worker on native Windows AMD64. Each process checked the installed
Archive stamp and compared the values to the original DataForge. The
private-commit and resident peaks both cleared 2,000,000,000 B. The 16 GiB
estimate subtracts the greater process peak before OS and background usage.

| Build | Process time (s) | Peak private commit (bytes) | Peak working set (bytes) | Estimated 16 GiB headroom (bytes) | Query scratch (bytes) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 0.993 | 1,091,792,896 | 1,021,517,824 | 16,088,076,288 | 0 |
| PTU 13284307 | 1.314 | 1,114,939,392 | 1,031,286,784 | 16,064,929,792 | 0 |

Verifier binary SHA-256
`cf42dcf36124b543d5b654313159865249bafb5b1f49da58144adeba7f31869f`.
The corresponding LIVE and PTU receipt hashes are
`0c5b1a3a86b1fe3cbb0f1e14765baf311f596775aa1b3bd3d5420cd5b306aa6d`
and `99e23f13a1284ad222050a37b06dece89a8d64602d66797dc5c7cf1b587674b9`.
The separate current SDK table queries and retained Catalog comparison have
their own acceptance runs.

## Direct flight configurations

Use `catalog_queries::equipment::flight` to query `configurations.flightControllers` with
`with_flight_controllers`, `configurations.ifcs` with `with_ifcs`, and `configurations.thrusters`
with `with_thrusters`. The free functions have decoded-Entry `_from` forms. The session and
parsed view provide the same methods for consecutive queries against one Archive.

The query selects original Entity owners by physical Record index, GUID or the complete
family. For each owner it keeps every admitted component at its original array position.
Follow the Record index and component ordinal in the same DataForge to link related rows.
Row getters expose original flight limits, IFCS sections and thruster configuration, including
source-backed numeric bits, authored fields and typed references. The borrowed fields carry
their encryption markers.

Use `coverage()` to check the selected owner scope before accepting a result. A missing
component slot, a malformed authored pointer, and an unreadable owner have distinct outcomes.
A different Record lies outside a physical lookup even if it has the same GUID. Family and
GUID queries inspect the admitted physical owners in order. These readers need no locales
or loadout resolution.

## Installed Item gameplay component verification

Each of these nine `/configurations` datasets ran in its own fresh Windows AMD64
process with `CatalogRecordSelection::All` on LIVE `13220821` and PTU `13260598`.
The standalone queries used only the installed Archive. All 18 runs returned
complete available coverage in physical Record and component order.

| Dataset | LIVE rows | PTU rows |
| --- | ---: | ---: |
| `attachableModifiers` | 101 | 101 |
| `clothing` | 4,445 | 5,124 |
| `consumables` | 308 | 308 |
| `hackableDevices` | 14 | 14 |
| `hackingChips` | 38 | 38 |
| `itemRadars` | 110 | 110 |
| `miningLasers` | 52 | 52 |
| `quantumInterdiction` | 6 | 6 |
| `suitArmor` | 2,405 | 2,782 |

One retained comparison per Build verified all nine datasets in a single stream of
the corresponding complete Normal Catalog. Each comparison checked availability,
ordered physical Record and component identities, full serialized row digests, and
the transitive source-use and physical-source closure of those rows. LIVE matched
1,846,727 contributing source uses and PTU matched 2,054,471. Each closure reached
one physical source. The measured scope is the canonical component selection.
The hacking-chip and quantum-interdiction queries each reported 1,160 skipped
leftover candidates on LIVE and 1,172 on PTU.

| Build and mode | Processes | Peak private commit bytes | Peak working set bytes |
| --- | ---: | ---: | ---: |
| LIVE standalone cold | 9 | 1,443,868,672 | 1,419,403,264 |
| PTU standalone cold | 9 | 1,522,737,152 | 1,499,852,800 |
| LIVE retained comparison | 1 | 1,792,245,760 | 1,783,627,776 |
| PTU retained comparison | 1 | 1,884,553,216 | 1,875,632,128 |

All processes stayed below 2,000,000,000 bytes in both native peak counters
and retained matching initial and final Archive and Build stamps. The
`installed_item_gameplay_cold_query` and
`installed_item_gameplay_tables_match_one_complete_catalog` witnesses were
built from `2e31f098fb85a7c70e2180d44b014080545b3517`. The executable SHA-256 was
`6e5389edf2b628292e9f6ce1fc7db1ffab52528d63ab5eac32bea7b7f7345e29`.
The retained Normal producer revisions were
`23addc5e164f65a28a6f258302b30453b331edce` for LIVE and
`93d92ca20bef8a8c3731339214a3301124ade7ba` for PTU.

## Worn gear and item radar

For a clothing row, `head_wear()` reads the concrete type. A present `None`
means a different clothing class. On headwear, `hair_tag()` and
`mask_facial_hair()` preserve the individual authored states. Match
`AuthoredField` before calling `into_value()` when missing, null and unreadable
values matter. Use `contains_encrypted_source()` for the marker. See
[the worn gear fields](catalog-worn-gear.md).

Use `catalog_queries::equipment::worn_gear` for `configurations.suitArmor` with
`with_suit_armor`, `configurations.clothing` with `with_clothing`, and
`configurations.itemRadars` with `with_item_radars`. The free functions also accept an already
decoded Entry through their `_from` forms. The session and parsed view provide the same queries.

The rows keep each original Entity owner and its Components slot, including repeated components
and physical aliases of a GUID. Inline clothing and radar sections keep authored values,
presence and encryption markers. A suit's `damage_resistance()` gives the authored macro reference.
Pass its resolved physical Record index to `equipment::component_definitions::with_damage_resistance_macros`
to read that definition in the same session. The suit query resolves the reference identity without
reading the macro's body.

A single owner query projects the requested family for that physical owner. Check `coverage()`
before accepting the result. These queries do not read locale or model payloads.

## Direct mining equipment and consumable configurations

`catalog_queries::equipment::mining_tools` provides `with_mining_lasers` for
`configurations.miningLasers` and `with_attachable_modifiers` for
`configurations.attachableModifiers`. Use `equipment::consumables::with_consumables` for
`configurations.consumables`. All three have decoded-Entry `_from` forms and matching methods
on the Archive session and parsed view.

These queries retain physical owner and component indices, original ordered contents and
effect slots, and per-value source facts. The consumable capacity retains its authored unit.
Use the physical indices in the mining global and consumable subtype links with the queries
below. Subtype text selection belongs to the separate definition query. Component queries
expose read completeness through `coverage()`.

## Compact Contract summaries with Ship encounters

Use `ParsedCatalogQueries::with_contract_summaries_and_ship_spawns` when a
refresh needs both the summaries and the Ship encounters. The regular
`with_contract_summaries` call keeps its existing payload. Both read the same
summary fields, text references, rewards, locations and coverage.

```rust,ignore
use std::collections::HashMap;
use p4kx_export::catalog_queries::CatalogRecordSelection;

let encounters = parsed.with_contract_summaries_and_ship_spawns(
    CatalogRecordSelection::All,
    None,
    |view| {
        let pools: HashMap<_, _> = view.ship_spawns().iter()
            .map(|pool| (pool.guid.get(), pool))
            .collect();
        let mut counts = Vec::new();
        for (row, links) in view.rows() {
            let parent = row.guid.value().map(|id| id.get());
            let child = row.sub_contract_guid.value().map(|id| id.get());
            for link in links {
                let groups = pools.get(&link.pool_guid.get()).map(|pool| pool.groups.len());
                counts.push((parent, child, link.variable.clone(), groups));
            }
        }
        counts
    },
)?;
```

Check `view.summaries().coverage` before using the results and publish only
after the outer call succeeds. The row iterator keeps physical selection
and canonical parent and sub-contract order, including rows with no links.
An explicit empty override suppresses the inherited link. The pool table
contains only referenced, available Ship pools and retains the detailed
query's ordering. A missing pool leaves its link unresolved. In the example
`None` distinguishes this case from a known group count.

Use the link's variable, token and level in the mission context. A Ship
encounter alone does not establish hostility. Options within a slot are
alternatives. To inspect NPC or entity spawns use the detailed query.

## Mission boards

Use `equipment::mission_boards::with_mission_boards` or its decoded-Entry and session
forms to read original board providers in `configurations.missionBoards`. Select a
physical Entity by Record index, all physical matches of its GUID, or all providers.
The query selects the original provider component even when its Entity is outside
the items and ships datasets.

Each row retains its physical owner and original component ordinal. The sourced
`visibleContracts` is the provider's authored display limit. The current offers
on a board are game state. The sourced board type exposes Base, Career, Notice,
and other authored variants. Career rows
retain the guild reference and the entire ordered faction list, including null,
duplicated, and dangling slots. The snapshot supplies immediate encryption
markers for original values and resolved target headers. The query reads the selected owners
that carry a provider component and uses the original header for referenced factions.

### Static board candidates

`catalog_queries::with_board_candidates`, its decoded-entry form and both
session methods combine the original mission boards with the canonical summary
reader. The physical record selector applies to board owners. All summaries
remain available in canonical order. Each callback borrows a marker-only
`BoardCandidateSnapshot`. Publish output after the call returns successfully.

For a Career board, follow each non-null `tabs` index into `career`, then
resolve that group's `rows` against `summaries`. Notice boards share `notice`.
The join uses the explicit handler faction. A guild, giver or location cannot
substitute for a missing handler faction. Inspect the original board links,
coverage and conditions before presenting a candidate.

Call `snapshot.local_generator(row)` for the original local conditions of a
summary. The lookup uses its physical Record and handler slot. Use
`snapshot.location_override(row, variable)` for the nearest declared
location value and `snapshot.location_set(guid)` to inspect an entire set.
Call `snapshot.item_reward(row, link)` for the item rewards referenced by that
summary. The shared table resolves the reward's entity reference, amount, outcome
flags and delivery settings. The default [CLI response](cli-json.md#board-candidates)
serializes the same snapshot.

For an unassessed SDK read, call
`parsed.values_only().with_board_candidates(selection, cancel, inspect)`.
Resolve the indices in `notice`, `career` and `unassigned_career` against
`values.summaries.rows`. Use the lookups on `values.summaries` for linked
records. The physical selection applies only to boards. Read `board_selection`
and `summaries.selection` separately for observed omissions. The version 2
CLI report exposes these under `selection.boards` and `selection.contracts`.

### Installed mission board and contract scope queries

The parsed `values_only()` view accepts `with_factions`, `with_faction_identities`
and `with_contract_scopes` with the same physical selections as checked reads.
It keeps public names, protected text, duplicate owners and partial field states.
Physical selection diagnostics remain available. These results carry no
assessment of field origins or dependency completeness.

The independent `location_vocabulary::with_contract_scopes` query reads
`definitions.contractScopes` by original Record selection. On Windows AMD64,
both queries ran separately in fresh processes and matched their Build's
complete Normal Catalog for availability, ordered rows and source provenance.

| Build | Contract scopes | Mission boards | Maximum cold private commit (bytes) | Retained private commit (bytes) |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | Absent | Absent | 1,091,493,888 | 1,091,588,096 |
| PTU `13260598` | 1 | 24 | 1,114,501,120 | 1,114,578,944 |

The verifier `fdbebda92b998a21a4b61f0c5bfa6ca2b7103701` checked the declared
family state even when it emitted zero rows. The Normal producer revisions were
`23addc5e164f65a28a6f258302b30453b331edce` and
`93d92ca20bef8a8c3731339214a3301124ade7ba`, respectively.

## Loot-generation components

Use `catalog_queries::equipment::loot_generation::with_loot_generation_components` for
`configurations.lootGeneration`. The decoded-Entry `_from` form, Archive session and parsed
view accept all matching owners, a GUID including physical aliases, or one physical
Record index. Compare the original component ordinal within each owner to identify an
occurrence. Owners outside the item and ship families are eligible.

The snapshot supplies the same ordered authored-field arena as the Catalog, along with
encryption markers and coverage. Resolve arena-local links within their own row.
Authored theme and secondary references keep their physical selectors for a
separate definition query. The query projects the selected
owner's configuration without reading world containers or computing runtime loot outcomes.
See [Loot source definitions](catalog-loot-source.md).

## Item recovery

`catalog_queries::item_recovery::with_item_recovery` supplies the canonical
economy, override and policy projections from one physical
`ItemRecoveryConfigurationParams` Record. Selection admits records by the same
type and entitlement-policy path rules as the catalog. The original path and
then physical index order admitted readable candidates. The first candidate
supplies all three projections. Use an exact Record index to inspect that
policy independently of other candidates.

A snapshot includes the selected original fields, ordered condition and
override slots, protected notification text and encryption markers.
Record links retain header evidence. The query reads the admitted policy
bodies and requested locales and reports unreadable candidates through
`coverage`. Copy any values needed beyond the callback, and publish changes
after the query succeeds.

For a preview, `parsed.values_only().with_item_recovery(selection, cancel, inspect)`
returns `RecordValues` with zero or one `item_recovery::ItemRecovery` row.
The row groups `economy`, `overrides` and `policy` from the same first readable
Record. Use `game_text(reference)` on the result for its notification texts.
`selection` retains unreadable candidates. The fields remain `unassessed`,
so use the checked query for publication decisions.

### Installed Item Recovery verification

The Windows AMD64 verifier at `7e54dec59bc0399fc5c5242147f6c46f49823f27` read the complete
Item Recovery scope with all available locales in a fresh process for each Build. Both returned
one economy, override and policy row for the same physical Record, with ten notification texts.

| Build | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 8,046 | 1,091,620,864 | 1,021,710,336 |
| PTU `13260598` | 8,270 | 1,114,910,720 | 1,031,933,952 |

`installed_item_recovery_matches_one_complete_catalog` compared those three complete tables,
the selected notification texts and their contributing source identities against the matching
retained Normal Catalog from producer `24c08bcbff2299b88eff84bf3f7e8f592760b99b`.
The LIVE and PTU comparisons matched 1,016 and 1,020 contributing source uses respectively,
each across twelve physical sources. Their separate replay peaks were 1,634,037,760 and
1,662,300,160 bytes of private commit. Both Archive stamps and retained frame digests matched.

Set `P4KX_DATA_P4K` and `P4KX_NEW_SDK_BUILD` for `installed_item_recovery_cold_query`. The
parity check also needs `P4KX_CATALOG_MEASUREMENT_DIR` and
`P4KX_ITEM_RECOVERY_CATALOG_PRODUCER_REVISION` for the corresponding completed Normal run.

## Authored hacking chips and devices

Use `equipment::hacking::with_hacking_chips` for chip components on admitted
Item Records. Match the typed `HackingConfiguration` to inspect its charge
count or original ordered removable-chip modifiers.

Use `equipment::hacking::with_hackable_devices` for hackable components on
physical Entity Records. A device row retains its timing and error-check
settings, audio triggers and parameters, and additional authored members.
Both queries accept a physical Record index or GUID and preserve the original
Components ordinal and per-value encryption markers. Use an existing decoded Entry
or parsed query session to avoid reopening the DataForge Entry. These routes
require no locale inputs.

### Installed equipment component cold reads

The Windows AMD64 verifier at `2e31f098fb85a7c70e2180d44b014080545b3517`
ran each component query in its own process without opening a complete Catalog.
Each query selected all eligible owners for its table.

| Configuration | LIVE `13220821` | PTU `13260598` |
| --- | ---: | ---: |
| `attachableModifiers` | 101 | 101 |
| `clothing` | 4,445 | 5,124 |
| `consumables` | 308 | 308 |
| `hackableDevices` | 14 | 14 |
| `hackingChips` | 38 | 38 |
| `itemRadars` | 110 | 110 |
| `miningLasers` | 52 | 52 |
| `quantumInterdiction` | 6 | 6 |
| `suitArmor` | 2,405 | 2,782 |

All 18 calls returned Available and stable Build and Archive stamps. The
largest lifetime private commit was 1,522,737,152 bytes, and the largest
working set was 1,499,852,800 bytes, both on the PTU Clothing query.

## Authored item durability

Use `equipment::durability::with_durability`, `with_degradation` or
`with_distortion` for the three canonical item configuration tables. The
Archive, decoded-Entry and parsed-session forms accept a physical Record index,
GUID or all eligible Item owners. A GUID can select more than one physical
Record. Rows preserve each original Components slot, including repeated Health
components. The Health query supplies the same rows as the staged Catalog table.

These queries project the selected component family on eligible Items.
They require no localization or other Asset reads. The snapshot includes
source-family availability, read coverage and per-value encryption markers. Use
an exact physical index when the caller already knows which Item to inspect.

### Installed Item condition cold reads

On Windows AMD64, each query ran in its own process without opening a complete
Catalog. The tested processes read every eligible owner for their one table.

| Configuration | LIVE `13220821` | PTU `13260598` |
| --- | ---: | ---: |
| `durability` | 6,472 | 6,515 |
| `degradation` | 1,199 | 1,213 |
| `distortion` | 1,225 | 1,228 |
| `emp` | 7 | 7 |

All eight queries returned Available and stable Build and Archive stamps. The
largest lifetime private commit was 1,579,773,952 bytes and the largest working
set was 1,566,150,656 bytes. Both peaks occurred in the PTU durability query.
The verifier was built from `cae92b947dd0b133e0e35fadd4cec8904a47ffd3`.

The four tables also matched each Build's complete retained Normal Catalog
in one Windows AMD64 process. The comparison verified ordered rows, availability
and original contributors. The canonical exclusions were 1,160 on LIVE and 1,172
on PTU and were accounted for before row comparison.

| Build | Normal producer revision | Peak private commit (bytes) | Peak working set (bytes) |
| --- | --- | ---: | ---: |
| LIVE `13220821` | `23addc5e164f65a28a6f258302b30453b331edce` | 1,598,033,920 | 1,577,988,096 |
| PTU `13260598` | `93d92ca20bef8a8c3731339214a3301124ade7ba` | 1,631,551,488 | 1,607,401,472 |

## Vehicle armor

Use `catalog_queries::equipment::vehicle_armor::with_vehicle_armor` for
`configurations.vehicleArmor`. The decoded-Entry `_from` form, session and parsed view select
physical owner Records or GUIDs. The query uses canonical Entity admission and keeps the original
component slot, signal values, concrete damage alternative, penetration and deflection fields, and
ordered health-curve points. A derived damage type with an unrecognized shape retains its authored
fields under `Unknown`.

Check `coverage()` before accepting the result. The query reads no locale or model payloads.
Vehicle armor placements in a loadout still join by owner Record and component identity.

## Direct resource components and connections

Use the queries in `catalog_queries::equipment::resource_network` to read these tables by physical
owner GUID or Record index.

| Catalog dataset | SDK query |
| --- | --- |
| `configurations.resourceComponents` | `with_resource_components` |
| `configurations.resourceConnections` | `with_resource_connections` |

Both queries support the decoded-Entry `_from` form, a session and a parsed session view. They keep
original component slots, field states and encryption markers. Resource components include
ordered states, deltas, control parameters and their physical null slots. Connections retain their
electrical or thermal field types. Inspect `coverage()` before caching the rows.

## Direct fuel and container configurations

Use these queries in `catalog_queries::equipment::fuel` to read original configurations by
physical owner GUID or Record index.

| Catalog dataset | SDK query |
| --- | --- |
| `configurations.fuelTanks` | `with_fuel_tanks` |
| `configurations.fuelIntakes` | `with_fuel_intakes` |
| `configurations.resourceContainers` | `with_resource_containers` |

The decoded-Entry `_from` form, Archive session and parsed view are available for each query.
Container capacity keeps its original unit and numeric representation. Default composition and
restriction arrays preserve physical order, null slots, unresolved original links and field
markers. Tank rows preserve their authored interaction and audio configuration. Inspect
`coverage()` before caching the rows.

## Component definition Records

The functions in the following table are exported by
`catalog_queries::equipment::component_definitions`. Each also has a decoded-Entry `_from`
form and a same-named method on both the query session and its parsed view.

| Catalog v3 table under `definitions` | SDK method |
| --- | --- |
| `damageResistanceMacros` | `with_damage_resistance_macros` |
| `miningLaserGlobals` | `with_mining_laser_globals` |
| `turretHealthModifiers` | `with_turret_health_modifiers` |
| `consumableTypes` | `with_consumable_types` |
| `consumableSubtypes` | `with_consumable_subtypes` |

Select `All`, `Guid` or `RecordIndex`. Results follow physical DataForge Record order. A GUID
selection keeps every admitted physical alias. Use the original Record index in the same
DataForge to follow a resolved Reference. A physical read returns its own borrowed,
typed values, original field states and encryption markers. A Reference retains its authored
target and resolution state. The caller queries the target's definition separately.

Check `coverage()` for selected-owner reads and field inspection. `definition_discovery()`
reports the required dependency survey. Direct Turret selections containing only known
base-definition Records, or containing no matching Records, need only their selected scope.
A selection involving a possible derived definition or all definitions surveys the physical
turret components that can admit additional compatible types. Unclassified owners and failed
reads remain visible in discovery coverage. A family can be available with no rows for the
current selection.

Consumable subtypes use the session's selected languages for public names and protected effect
descriptions. Resolve their typed text references within the snapshot. An empty language
selection retains keys. A read error in a required requested locale returns a query error.
The other four definition readers leave the language and text collections empty. Retain the
current consumer cache until the outer query succeeds and required coverage is complete.

## Verify selected queries against an installed Archive

The ignored `installed_selective_sdk_has_original_owners_and_closed_sources` test decodes
DataForge once for the public query and the independent source witness. It selects one physical owner per available family and
checks mining globals, refining processes, quality distributions and quantizations, ResourceGroup
definitions and membership, and the separate parent projection. The parent projection surveys the
canonical group family. The test checks original Record identity, dependency coverage, and
cancellation before and after a callback. It verifies the SDK payloads and empty inventories
alongside the original source references retained by the separate witness.

Set `P4KX_DATA_P4K` to the installed Archive and configure the Archive key through the normal
test configuration. Set `P4KX_SDK_WITNESS_FILE` to a new absolute JSON path inside the configured
temporary directory. The test writes only aggregate counts and a Build fingerprint to that file
after all checks pass.

On LIVE `13220821`, all six paths returned the expected values and markers with empty SDK
inventories in 8.64 s. Their independent witness registered 899 source uses in total.
The test executable SHA-256 was
`9b32408a98d9f0166f673d7ed76044bdba8083cdbaefcc956e15fcb640f66d55`.
The private receipt SHA-256 was
`64717a799bf35da99a24460e73a76ad6f87858cbc11b06dd43860f94030cc636`.

```powershell
cargo test --locked -p p4kx-export --lib -- `
    catalog_query_session::installed_sdk_witness::installed_selective_sdk_has_original_owners_and_closed_sources `
    --ignored --exact --test-threads=1
```

For a direct Item check, also set `P4KX_CATALOG_ITEM_TEXT_RECORD` to an exact private Record
path with a readable English description. The Item test compares the 13 source fields with
the original Record and verifies the English lookup and field coordinates with a private
diagnostic capture. It compares the public marker row with those values and requires one
physical Record decode and an empty SDK source inventory. The receipt counts diagnostic
sources and uses separately from the SDK decode count. Use a fresh `P4KX_SDK_WITNESS_FILE`
on each run.

```powershell
cargo test --locked -p p4kx-export --lib -- `
    catalog_query_session::installed_sdk_witness::item::installed_item_source_sdk_matches_one_original_record `
    --ignored --exact --test-threads=1
```

On LIVE `13220821`, the unoptimized native Windows AMD64 test executable took 14.33 s
to verify the Item. The SDK read one physical body and retained zero sources or uses.
The diagnostic capture verified 13 fields, the English locale lookup, three physical
sources and 123 uses. The executable SHA-256 is
`647ccbbca9ef6c1584be67edebec4be2ddb08117d87ec1f72bc1087067ac93dd`.
The receipt SHA-256 is
`d7800c96ba8a58df1934e937f41b7fedeb55da5d8da5796957ea0c325de315c`.

To verify the five component definition families, run the installed definition test. It chooses
the first suitable physical Record for each family in original order. The query session and
the independently read Records borrow the same decoded DataForge Entry. The test checks the
Archive Build, selected coverage, sampled original values and exact source positions. For a
specific sample, set `P4KX_DEFINITION_SDK_WITNESS` to a private selection file with the exact Build
identity and physical indices. The default run prints Build metadata and the aggregate count.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    real_archive_definition_sdk::installed_component_definition_sdk_preserves_selected_original_values `
    --ignored --exact --test-threads=1
```

To verify flight controllers, IFCS and thrusters, use the installed Flight test. It discovers
one physical owner for each family and compares the original component slots, representative
raw numeric values and markers with the SDK. It verifies source coordinates separately, checks the Archive Build
and uses one decoded DataForge Entry. The test prints Build metadata and the aggregate count.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    real_archive_flight_configuration::sdk::installed_flight_sdk_preserves_selected_original_components `
    --ignored --exact --test-threads=1
```

The installed worn-gear test compares one selected original suit, clothing and radar component
and one referenced damage-resistance macro to the SDK. It checks the physical component slots,
sampled numbers, reference identity and the original source coordinates. It reuses the decoded
DataForge Entry and prints the Build and aggregate result.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    real_archive_worn_gear::sdk::installed_worn_gear_sdk_matches_original_component_values_and_macro `
    --ignored --exact --test-threads=1
```

On PTU `13329268`, the native Windows AMD64 verifier built from
`e66f88d4fe7e6217b65458c6e1d6c8c9b965776a` confirmed three sampled Worn Gear component
families, their linked damage-resistance macro and five physical component definitions.
In a separate process it confirmed one crafting station. All three checks matched the
marker-only SDK rows and verified the physical contributors in independent scoped Full exports.
The installed Archive stamp and Build stayed stable.

| Verification scope | Process time including Full export (s) |
| --- | ---: |
| Worn Gear and linked macro | 324.50 |
| Component definitions | 289.06 |
| Crafting station | 95.84 |

The test executable SHA-256 is
`b9cd4b851295627961e2522558294f6a0a072803891ef2886e2d73daec487968`.

The installed equipment test compares selected mining laser, attachable modifier and consumable
components with their original fields and source coordinates. It checks linked mining-global and
consumable-subtype definitions separately when the original references resolve. It uses one decoded
DataForge Entry and prints aggregate counts and the Build.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    real_archive_mining_configurations::sdk::installed_mining_tools_and_consumables_preserve_original_values_and_links `
    --ignored --exact --test-threads=1
```

The installed vehicle armor test reads original physical component occurrences and compares
nested damage, penetration and deflection values and their source coordinates. It reuses one
decoded DataForge Entry and prints the Build and aggregate counts.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    real_archive_vehicle_armor::sdk::installed_vehicle_armor_sdk_matches_the_original_physical_tuning `
    --ignored --exact --test-threads=1
```

The original-source witness at `0b64a4a3c` checked one physical occurrence and 19 nested
values per Build on LIVE `13165946` and PTU `13228337`.

For complete table parity, set `P4KX_DATA_P4K` and `P4KX_CATALOG_MEASUREMENT_DIR` to the
matching installed Archive and completed Normal measurement. Set
`P4KX_VEHICLE_ARMOR_CATALOG_PRODUCER_REVISION` to the measurement's exact producer revision.
This test reads every typed Vehicle Armor row and compares original component positions, row
order, availability and source uses with `/configurations/vehicleArmor` in the retained artifact.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    real_archive_vehicle_armor::parity::installed_vehicle_armor_matches_retained_complete_catalog `
    --ignored --exact --nocapture --test-threads=1
```

The Full-profile measurements below covered all 205 physical occurrences on
LIVE `13220821` and PTU `13260598`, with 16,824 source uses and two physical
sources per Build. Each process finished without temporary output. All rows
also matched the complete LIVE Normal Catalog in the
[combined replay](#installed-flight-configurations).

| Build | Wall time (s) | Peak private commit (B) | Peak working set (B) |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 8.356 | 1,091,776,512 | 1,022,832,640 |
| PTU `13260598` | 8.274 | 1,114,603,520 | 1,032,642,560 |

The selective SDK returns markers. Configure the local Archive key, set
`P4KX_DATA_P4K` and `P4KX_NEW_SDK_BUILD` for the same installation, and run
the following check in a fresh process. It verifies all physical owner and
slot pairs, field coverage and encryption markers. Require one passing test.

```powershell
cargo test --locked --release -p p4kx-export --test real_archive -- `
    real_archive_scoped_equipment_sdk::vehicle_armor_cold::installed_vehicle_armor_marker_cold_query `
    --ignored --exact --nocapture --test-threads=1
```

The installed resource-network test compares original resource-state order, power and heat fields,
and their physical source coordinates for selected catalog-eligible owners. It uses one decoded
DataForge Entry and prints the Build and aggregate counts.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    real_archive_resource_components::sdk::installed_resource_network_sdk_reconciles_original_components_and_connections `
    --ignored --exact --test-threads=1
```

The installed fuel test compares original tank multipliers, intake rates, container capacity and
linked source positions. It uses one decoded DataForge Entry and prints the Build and totals.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
    fuel_capacity::sdk_witness::installed_fuel_sdk_preserves_original_values_link_slots_and_origins `
    --ignored --exact --test-threads=1
```

## Original dismantle process definitions

Use `crafting::with_dismantle_processes`, its decoded-Entry variant or a parsed
session to read `definitions.dismantleProcesses` by GUID, physical Record index,
or for the dataset. The query checks the process subtype inside each admitted
Blueprint Record and retains its original owned fields and remaining authored
members. Each duration component retains its numeric representation and encryption
marker. The Full Catalog identifies the components used to derive seconds.

This query uses the selected process Records, with original referenced target
headers where applicable. The snapshot's Record coverage distinguishes unreadable
bodies or incomplete fields in that selection.

The callback of `parsed.values_only().with_dismantle_processes(selection, cancel, inspect)`
receives `RecordValues` with original time units, converted seconds and physical selection
failures. Field origins and dependency coverage are unassessed.

## Interpreted crafting values

For a standalone DataForge, call
`p4kx_export::read_crafting_values_only(&forge, filter, cancel)` to read the
same interpreted crafting data as `read_crafting` without the optional field
walk, source diagnostics or dependency assessment. `CraftingValues.data`
keeps the selected tiers, pool and reward relationships, quality data,
failures and warnings. Its enclosing result carries `unassessed`.

For individual canonical datasets, use the corresponding method on
`parsed.values_only()`. The standalone read does not issue a Catalog
receipt or prove that the selected dependencies are complete.

## Original crafting-global configuration

`catalog_queries::crafting::with_global_params` and `with_global_params_from` return borrowed
`CraftingGlobalSnapshot` values from an Archive or a decoded Entry. Session and parsed-view
methods are named `with_crafting_global_params`. Each uses the same original reader as
`configurations.craftingGlobal`; no complete Catalog, Blueprint, resource body or localization
payload is prepared. A session's unrelated language policy is ignored.

Use `parsed.values_only().with_crafting_global_params(selection, cancel, inspect)` to
receive `RecordValues` with the same default and exclusion slots and physical selection
diagnostics. This mode skips the rule evidence and field completeness checks.

`All`, `Guid` and `RecordIndex` select original physical owners. GUID selection retains every
physical alias. Rows keep canonical textual-GUID/physical-index ordering and expose their complete
typed header, original default-selection concrete type, default Blueprint slots, resource and item
exclusion slots, additional fields, encryption markers, Build, availability and coverage. Arrays keep
nulls, repeats and unresolved/foreign target states; they are not deduplicated sets. Consumers can
union applicable readable GUIDs across owners when implementing the existing interpreted rules.

The Catalog has no merged root `craftingGlobal` compatibility view. The old
`dismantleExcludedResourceGuids` list corresponds to the applicable readable targets in original
`dismantleBlacklistResources`; `dismantleExcludedItemGuids` corresponds to
`dismantleBlacklistEntityClasses`. The original `defaultBlueprintSelection.blueprintRecords`
slots are now available directly. Source states and physical occurrences remain authoritative.
See [ADR-0411](adr/0411-crafting-globals-retain-physical-original-configuration-rows.md).

## Physical Blueprint pools

Use `catalog_queries::crafting::with_pools` or `with_pools_from` with an Archive or a decoded Entry.
The session and parsed-view methods are `with_blueprint_pools`. The borrowed snapshot returns
the original pool rows, weight projections in the same order, the Build, availability, encryption
markers and coverage. The query reads the selected pool family. It also exposes
`blueprintPoolDisplayName` as a protected text reference and
`useFirstElementAsDisplayName` as the original flag. The fast query reads no Blueprint
bodies or localization payloads. Use `snapshot.game_text(reference)` to get the
original locale key. Call `with_localized_blueprint_pools` on the session or parsed
view for the same rows and translations in the session's configured languages.
The complete Catalog resolves these references through `texts.gameTexts`. Use the
authored flag when presenting pool names.

`All`, `Guid` and `RecordIndex` select physical pool owners. A GUID can select multiple original
Records, in textual-GUID and then physical-index order. Join each weight using the input and
physical Record index when combining results from different selections. A slot retains its
authored Reference and exact numeric storage. The projection sums the positive finite decoded
weights in slot order using f32 arithmetic. An overflowing sum still carries its f32 bits.

The complete Catalog also publishes `declarations.blueprintRewardSources`. This direct query does
not survey the other Record families that reference the pool. See
[ADR-0412](adr/0412-blueprint-pools-separate-original-slots-weights-and-reward-sources.md).

## Blueprint reward-source survey

Use `catalog_queries::crafting::with_reward_sources` or `with_reward_sources_from` to read
`declarations.blueprintRewardSources` directly. Session and parsed-view methods are named
`with_blueprint_reward_sources`. `BlueprintRewardSelection` distinguishes two costs and scopes:

- `SourceOwners(selection)` reads the selected original enclosing Records and classifies only the
  pool-GUID dependencies actually observed in their owned bodies. A source can belong to any
  Record family or path. GUID selection retains all physical source aliases.
- `TargetPools(selection)` selects physical pool targets and surveys every source Record when
  at least one target is admitted. An empty target selection skips that survey and reports zero
  source reads. Pool aliases needed for canonical nominal membership are checked separately.

Both modes share the ordinary reward traversal and original pool reader with the Catalog.
They keep scalar Record references, foreign root weak pointers, repeated physical occurrences,
local chance storage and nearest enclosing identity semantics. Raw Reference-array elements, local
weak pointers and nominal self-links retain the existing exclusions. Pool membership comes from
materialized admissible pool bodies, while target selection filters the actual physical
`targetRecordIndex`; the link is never rewritten to another same-GUID alias. A failed physical
target can still have an observed link if a readable alias establishes nominal membership. Its
pool coverage remains incomplete.

Rows expose every serialized field through typed getters and stay ordered by original source
Record index and occurrence ordinal. Filtering does not renumber `sourceOrdinal`. Read each
cell's encryption marker directly. The query reads no localization,
Blueprint, global-configuration, resource or scene dependencies merely to provide these rows;
the inverse mode can read such a Record as a potential source because its survey is global.

Inspect both `source_coverage` and `pool_coverage`, together with `selection`,
`source_records_read` and `pool_records_read`, before interpreting an empty result. Unreadable
possible sources remain gaps even if their type has no readable reward owner. An opaque field
error remains incomplete on a readable zero-match body. The legacy crafting warning heuristic
is not the query's completeness policy. Availability describes the original pool family,
independently of selected row count. No complete Catalog or reverse Reference index is built.
Only the current source tree and the current demanded pool tree are materialized together.
The SDK keeps encryption markers on the returned rows. The Full Catalog retains detailed source uses.
Coverage retains failed physical indices. Publish consumer changes only after the outer
query succeeds.


## Ship source fields in the Catalog

The Catalog Ship root uses an original eight-field Header, exact sourced crewSize and size,
the unmodified authored vehicleDefinition selector, static insurance declarations/parameters
and an authored CrewManifest link. The shared DCB interpreter reads these values in a single
field walk and resolves the crew manifest to its Record header.

Use `equipment::with_ship_sources`, its `_from` form or the session and parsed-view
`with_ship_sources` method for the source-backed Ship fields. Choose `All`, `Guid` or
`RecordIndex`. GUID selection retains every admissible physical alias. Rows keep canonical
GUID order, then physical Record order for ties. The supplied `ShipSource` has immutable typed
getters for the complete original Header, name/description/role/career, crew size, both
manufacturer declarations, original vehicle selector, exact size, insurance and authored
crew-manifest inputs, plus canonical sourced vehicle kind, mass, mass basis, hull health,
running gear and playability. For wheel parts, `ShipSource::running_gear()` returns the
[effective settings](catalog.md#wheel-settings) as one sourced cell. Match wheels by their
part path within the selected implementation. Match gears by their authored names.
Use `ShipSource::running_gear_origins()` for individual markers. Look up a JSON Pointer
relative to the value, such as `/wheels/0/settings/0/axle`. The map is empty when the
cell is absent or unreadable.
The same physical selection includes the supported ATLS Actor owners. Their sourced vehicle kind and
playability retain the original control and driver-seat selectors. For those exosuits,
`name()` uses the selected attachment's `AttachDef.Localization.Name` when the original
vehicle name is absent. `attachment_manufacturer()` preserves the authored reference and
its resolution state. Vehicle-only inputs keep their sourced absent or unreadable states.
The [installed LIVE and PTU comparisons](catalog.md#ship-base-data) cover all nine
supported ATLS owners, one physical Record at a time.

This query shares the Catalog's original reader, Archive-backed ShipPool and per-call
Capture. It uses the Entity header index to open the dependencies reached by the selected owners'
Ship, loadout and cargo resolvers. An all-owner query prepares the original Record bodies
in groups of up to 32 and retains the selected result rows for the callback. An empty
physical selection returns an empty source inventory before locale and Entity index setup.
Use the result's text resolvers to resolve original keys and text identities in the requested languages.

Use the ignored `installed_ship_sources_marker_timing` test for a fresh-process
measurement of the all-owner source query. Set the installed build, the
independently verified row count in `P4KX_SHIP_SOURCE_SDK_ROWS`, and the
consumer's comma-separated locales in `P4KX_SHIP_SOURCE_SDK_LANGUAGES`.
Record private-commit and working-set peaks in the same process.

The installed `installed_ship_base_facts_match_every_canonical_marker_row`
test compares `with_ship_sources(All)` against the complete matching producer
table `/projections/shipBaseFacts`. Provide the separately captured ordered
row stream in `P4KX_SHIP_BASE_ROWS` and its Build-bound receipt in
`P4KX_SHIP_BASE_CAPTURE`. For a Full reference, retain the cells, states,
encryption markers and order when deriving the marker-only comparison.
The test checks every physical Record and all nested cargo fields.

| Build | Ordered rows | Process seconds | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,033 | 132.339 | 1,768,996,864 | 1,781,776,384 |
| PTU `13329268` | 1,043 | 135.965 | 1,814,736,896 | 1,810,223,104 |

Both one-worker MarkersOnly processes compared all values and markers in
order. Each retained four existing incomplete-field diagnostics and had
zero unreadable headers or bodies. The timings include JSON comparison in
the debug harness. The higher process peak leaves an estimated
15,365,132,288 bytes on a 16 GiB host before the OS and other processes.
Minimum available host RAM across the two runs was 56,592,244,736 bytes.
These measurements cover the complete marker projection. Full source-use
comparison is documented separately for individual physical Ships.
[Installed Ship Base Facts verifier](../crates/p4kx-export/tests/real_archive/real_archive_ship_base_facts_parity.rs)

Check `coverage()` for owner selection/read/field gaps and `dependency_coverage()` for actual
failed Record/Entry operations, incomplete source coordinates and directory scope. Known absent,
unreadable and available-but-incomplete cells remain distinct. Preserve the three-valued
encryption marker independently of the dependency coverage. Return consumer-owned values from
the callback, and replace persistent state after the outer operation succeeds and meets the
required coverage.

The sourced `playability()` getter retains the canonical classification and the original
rule inputs, including linked crew or tag results and their physical Record lookup. A computed
classification can carry incomplete source coverage. A failed linked Record read that blocks
the decision yields `unreadable`. Use `equipment::with_ships`, `with_ships_from` or the session
and parsed-view methods for canonical Ships including variant decisions. Each selected
`ShipSource` exposes its canonical `catalog_row()` and `variant_of()`. The snapshot provides
original field coverage through `sources()` and the marker-only inventory through `provenance()`.
See
[the Ship contract](catalog.md#ship-dcb-source-fields) and
[ADR-0410](adr/0410-equipment-sdk-shares-original-family-readers-and-canonical-variant-choices.md).

On PTU `13260598`, each of the four ATLS roles resolved to one exact original
physical Record header. The isolated canonical Ship SDK query and scoped
Normal producer agreed on each playable exosuit row, its local variant
decision and the recursive contributing sources. Each of the four cold
queries ran in its own process. The largest peak private commit was
1,114,398,720 bytes for a cold query and 1,409,536,000 bytes for a scoped
Normal comparison. Admission uses the original evidence in
[ADR-0417](adr/0417-exosuits-share-the-vehicle-catalog.md).

The unfiltered canonical Ship query on PTU `13260598` checked 1,036
rows. The complete original directory proved that three selected
vehicle patches were absent. These owners retained sourced absence for
`variantOf`, and their comparison cohorts retained complete variant
evidence. The query reported zero unreadable variant decisions across
the roster. LIVE `13220821` also reported zero unreadable variant decisions
across its 1,028 canonical Ship rows.

`ShipSource::base_facts()` returns the canonical typed row published in
`projections.shipBaseFacts`. It carries the physical Ship Record index, GUID and cargo
facts with their states and markers. The `cargo()` getter
returns the same row's SCU total, issue count and mount evidence.
Each reached mount keeps its resolved port path, selected physical grid Record, original
storage reference, first physical inventory Record and capacity inputs. Separate mounts of
the same grid contribute separately. With known capacity on only some reached mounts, the
reported sum is a lower bound. If no reached mount has readable capacity, the sum is
unreadable. A Loadout without reached cargo grids retains the canonical zero. Check
`has_unresolved_loadout()` for unresolved or undecided branches that can leave other grids
unaccounted for. A physical mount's `position()` keeps the original Loadout Record index
and nested port ordinals. The Full Catalog lists observed contributors to the aggregate and has incomplete
coverage of exclusion decisions. This state is independent of the result's owner and
dependency coverage and the marker can still be true when a known contributor is encrypted.

`with_ship_store_slugs` and `with_ship_store_slugs_from` supply the same curated
`shipStoreSlugs` rows as the Catalog. Session and parsed views provide the same selection.

The optional `Filter` selects original Ship paths using Catalog matching. Unfiltered
queries include retired mappings whose original Ship GUID is absent from the admitted
Ship rows. Filtered queries publish only active mappings to selected, readable Ships.
The snapshot retains the exact Filter text, curated counts and read coverage of demanded
physical Ship candidates. Check that coverage before treating a missing row as absence.
The query resolves candidates for curated GUIDs, including all admitted physical aliases.

A scoped normal Catalog comparison matched the selected physical Ship, Store
rows and curated summary on installed LIVE `13220821` and PTU `13248297`.
The literal Record path was anchored and its full physical cohort was
checked before generation. Complete unfiltered Catalog parity remains separate
from the cold unfiltered API measurements below.

On installed LIVE `13220821`, the RSI binding refresh matched exact scoped Normal
and SDK rows for Liberator (224), Galaxy (244), both Carrack Expedition Store
identities (205 and 206) and ATLS IKTI Akuma (327). The largest combined Normal
and SDK process peaked at 4,315,688,960 private bytes. The separate cold,
unfiltered Store SDK query returned 227 rows in 63.102 s with 1,572,540,416
peak private bytes and 1,560,834,048 peak working-set bytes.

`catalog_queries::equipment::ship_store_pledges()` loads the bundled `ShipStorePledges`
section shared with Catalog v3. Call `snapshot()` for the source, date, revision and reviewed
candidate scope, `rows()` for all bundled rows in ascending RSI ID order, or
`by_rsi_id(id)` for an exact lookup. The function reads embedded metadata without
an Archive, Filter, session or network. An absent ID has no row in this reviewed snapshot.
Use Archive-backed Ship queries for physical Record identity and structural `playability`.

Installed variant checks at revision `9e2ecedea6b60d0b45a98dc5323a7d592dcabaef`
covered a selected physical Item and an ordinary Ship on each of LIVE `13220821`
and PTU `13248297`. Each cold SDK query returned one row with a present variant
target. The scoped Normal Catalog matched the full row and its source-use closure.
Across the eight separate processes, private commit peaked at 1,421,991,936 bytes.
The highest cold-query peak was 1,115,369,472 bytes.

The Catalog's `mass`, `massBasis` and `hullHealth` are immediate sourced aggregate cells.
Their input sets bind the current physical Record to the original Vehicle XML, the selected
Modification, patch and overrides, and the fields consulted for each metric. A Physics fallback
includes the operand used by ShipReader. Source sets distinguish a failed read from a successful
read whose original field coordinates are unavailable.

The installed Ship witness compares the SDK markers and values for one physical Record with
the scoped Full producer. The producer's inventory establishes the original input coordinates.
Set `P4KX_CATALOG_SHIP_SOURCE_RECORD` to a literal Record path or a unique
`class:<name>` selector. Set `P4KX_DATA_P4K` for the installed Archive and
`P4KX_SDK_WITNESS_FILE` for the private technical receipt. The receipt records distinct SDK
and producer inventory counts and verifies the producer's metric states against the SDK result.

On LIVE `13220821`, the installed `AEGS_Hammerhead_GS` witness verified 90 cells
in 13.89 s. The SDK inventory contained zero sources and uses. The scoped Full proof
contained 3 physical sources and 1,289 uses. The test executable SHA-256 was
`9b32408a98d9f0166f673d7ed76044bdba8083cdbaefcc956e15fcb640f66d55`.
The private receipt SHA-256 was
`3635e6960d024133a172eb8e7d1cd50462e79823f972308b4b8de3bd1cc2d561`.

```powershell
cargo test --locked -p p4kx-export --lib -- `
  catalog_query_session::installed_sdk_witness::ship_source::installed_ship_source_matches_scoped_catalog_projection `
  --ignored --exact
```

### Installed cargo projection

The physical Ship cargo witness compares the selected SDK row with the normal
scoped Catalog, original Loadout and original capacity operands. Its original
path filter is checked against the entire physical path cohort before producing
the file shape. The comparison then selects the nominated physical Record.
Aliases at the same path retain their distinct identities.

Set `P4KX_DATA_P4K` and `P4KX_CARGO_SDK_BUILD` for the installed
Archive and its change number. Set `P4KX_CARGO_SDK_RECORD` to a physical
Record index or unique literal `class:<name>`. Set `P4KX_CARGO_SDK_RECEIPT`
to a new absolute path within the configured temporary directory.

```powershell
cargo test --locked -p p4kx-export --test real_archive -- `
  real_archive_cargo_grid_capacity::sdk::installed_ship_cargo_matches_scoped_producer_and_original_loadout `
  --ignored --exact
```

Run `installed_ship_cargo_sdk_cold_query_replays_one_verified_root` in the same
test module in a separate process with that verified receipt. This path
opens the same Archive and reads one physical Ship through the SDK. It does
not generate a Catalog.

On Windows AMD64, the native Debug test against production code `170144907`
confirmed the scoped producer and original Loadout comparison in LIVE
`13220821` and PTU `13248297`. This revision includes original CargoGrid
admission inputs and consumed port comparisons. A new process with no SDK
cache measured these peaks for the same selected rows.

| Build | Peak private bytes | Peak working set bytes | Elapsed |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 1,091,833,856 | 1,024,466,944 | 10.777 s |
| PTU `13248297` | 1,116,164,096 | 1,034,682,368 | 10.397 s |

Each cold process wrote 304 bytes. Available host memory stayed above
61.19 GB during the two SDK processes.

The observed page-file counters were stable across both SDK processes.
On a 16 GiB machine the higher process peak leaves an estimated 16.06 GB
for the OS and other applications. The test covers one selected Ship per
Build. The full-catalog parity check and the P4KX refresh harness cover the
wider SDK scope.

## Resource topology placements

Use `equipment::resource_topology::read_resource_topology_placements` or its
`_from`, session and parsed variants. Give the physical Ship Record index in
the queried DataForge. The result contains the resolved root `loadout`, the
canonical `resourceNetworkNodes`, `resourceNetworkLinkBindings` and
`roomAssociationBindings` tables, with field states and encryption markers.

Use `loadoutRecordIndex` to identify the root. Follow `portOrdinals` through
that root's resolved ports. The Full Catalog retains the contributing uses
for endpoint selectors, candidates, resource components and vehicle boundaries.
For full original declaration bodies, use the resource-link and room
declaration queries by physical Record index. On a resource-link row,
`power_pools()` gives a [typed view of the declared power pools](catalog-resource-topology.md#reading-the-declared-power-pools)
with their original slot order, signed counts and field states.

Check `root_state`, `coverage`, `loadout_dependencies` and
`declaration_dependencies` before replacing a cached result. Table availability
describes original declaration types. A resolved Ship can have zero rows, and
failed or incomplete dependency reads stay visible independently of row counts.
The query checks structures and only resolves the selected root and its reached
configuration roles. Docked ships can be queried independently. The host keeps
the docking occurrence and any attached resource components it uses.

On `parsed.values_only()`, `read_resource_topology_placements` returns
`ResourceTopologyPlacementValues`. Inspect `root_state`, `selection` and
`resolution_error` to distinguish an empty Loadout from a failed read.
`declaration_failures` lists observed errors by Record and declaration role.
The three tables preserve physical port paths, candidate order, room bindings
and docked vehicle boundaries. Even an unoccupied node carries an explicit
unassessed status. Only a checked read can establish dependency coverage.

On installed PTU `13340069`, the Windows AMD64 debug verifier
`c2cd86b214ed356ca860c115365f01e86680675d` matched both independently
selected Ship roots against their original declarations and scoped Full
producer rows. The comparison included original attachment targets, relay
occurrences, and a retained Loadout diagnostic. Separate SDK-only calls
repeated all ordered marker values.

| Selected root | Network nodes | Link bindings | Room bindings | Peak private bytes | Peak working set bytes | SDK process seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 60 | 52 | 4 | 1,115,787,264 | 1,035,165,696 | 10.940 |
| 2 | 75 | 70 | 2 | 1,115,799,552 | 1,035,116,544 | 10.693 |

The cold calls wrote no scratch payload. The verifier SHA-256 was
`4c96c418b5504dab5eb1d9faa057629eac64e1610a772950421ba4711f49f57a`.
The scoped comparison receipt SHA-256 was
`3fbdda036cc63fa5dc054ff067919212cb087471e68f557e33a7552f5077dea6`.
The complete fleet comparison against the same Build's unfiltered Catalog
remains pending.

## Resolved Loadouts

Use `equipment::read_loadouts`, `equipment::read_loadouts_from`, or the
session and parsed-view `read_loadouts` methods. Choose `All`, `Guid`, or `RecordIndex`
to select the original Ship and Item Records. An admitted Ship can have an empty Loadout.
Items produce a row when resolution returns at least one port.

A row's `record_index()` identifies its physical Record in the queried DataForge.
Its `source_record_index()` gives the same position with its header encryption marker, matching
`sourceRecordIndex` on the Catalog wire. `entity_guid()` and `entity_kind()` return the original
owner identity used for joins. `source_entity_guid()` and `source_entity_kind()` give those values with
their encryption markers, matching the `entityGuid` and `entityKind` cells on the wire. Use
`port(&[0, 1])` for the second nested port of the first root port. The zero-based occurrence
path preserves repeated names and repeated instances of an attached item. It follows resolver
order for that Build.

The query uses the archive-backed Catalog resolver and returns the selected rows in memory.
It resolves original port and attachment definitions for the physical Records reached by those
ports, including dependencies outside the root selection. Stop-at-docked-vehicle rules apply
to the nested results.

`name()` borrows the canonical `SourcedValue<String>` name cell. Read its value, state and
encryption marker independently. Equal spellings can have different contributors in the Full Catalog.

`source_min_size()` and `source_max_size()` borrow the canonical size cells that match
`minSize` and `maxSize` in the Catalog. The value-only getters `min_size()` and `max_size()`
continue to return `Option<u32>`. Check the sourced state to distinguish absence, null,
unreadability and invalidity. For XML-backed fields, the Full Catalog cites the selected vehicle
and Modification, consulted Part and ItemPort candidates, and the actual attribute or checked absence.
Cached XML uses still bind the current physical DataForge Record. Unproved sources or
selection stages keep the field origin incomplete.

During a Loadout visit, `port.mount_flags()` interprets the effective words
at this occurrence using the same rules as the catalog's default mount counts.
Check the returned cell state first. A present cell distinguishes editable,
uneditable, conflicting and unmarked flags. The swap-only condition is independent.
These declarations describe this placement. Runtime permissions can differ.

`source_flags()`, `source_port_tags()` and `source_required_tags()` borrow the separate
sourced list cells. Words within one list share the original field or attribute. The value-only
list getters return an empty slice for non-present cells.

`source_item_guid()` and `source_item_class_name()` borrow the immediate
`itemGuid` and `itemClassName` cells. A resolved class name comes from the
selected Record header. A dangling Reference can still supply its GUID, and an
unresolved class lookup can supply its original name. An unreadable target
keeps the unreadable state. Empty slots keep the absent state. Their Full Catalog origin
remains incomplete when resolution has no observation for the empty selector.

`docked_vehicle()` returns the canonical flag. `docked_vehicle_origin()` borrows its
encryption marker, serialized at `fieldOrigins["/dockedVehicle"]`. A resolved attachment
uses its original `AttachDef.Type` and physical selection. Empty and unresolved ports keep
`false`, with incomplete source evidence in the Full Catalog.

`source_visibility()` borrows the resolved `visibility` cell. The selected
vehicle flags take precedence over the DataForge flags. When the resolver has
no vehicle winner, the marker accounts for available fallback flags. The Full Catalog
records the incomplete selection.

`source_types()` borrows the ordered `types` cell. Each accepted item type
has separate `type` and `subTypes` cells for the original DataForge
fields or effective vehicle XML attributes. In the Full Catalog each DataForge subtype cites
its original array slot. Subtypes split from one XML attribute share that
attribute's conversion evidence. The XML collection remains
incomplete when the capture cannot prove the entire membership survey.
The value getters `item_guid()`, `item_class_name()`, `visibility()`,
`types()`, `item_type()` and `sub_types()` keep their existing signatures.

`source_display_name_key()` borrows `displayNameKey`, including the original empty or placeholder
key and its encryption marker. `display_name_key()` returns a key only when it is present,
nonempty and not a placeholder. Use the original port-definition link for the canonical text lookup.

`source_constraints()` exposes typed physical port and attachment links. Read each link's
encryption marker directly. `coverage` describes the requested
owner selection. `dependencies` records the reached resolver operations and each demanded
alignment role, including failed reads and known exclusions. Check both before replacing a
consumer cache. [ADR-0410](adr/0410-equipment-sdk-shares-original-family-readers-and-canonical-variant-choices.md)

The installed Loadout witness checks the owning GUID, category and physical Record index
against the original headers. It independently compares one port name with the original
DataForge field and checks the payload and declaration inputs. Set
`P4KX_CATALOG_LOADOUT_SOURCE_RECORD` to a literal Record path or a unique `class:<name>`
selector for an owner with a named DataForge root port. Set `P4KX_DATA_P4K` and
`P4KX_SDK_WITNESS_FILE` for the installed Archive and the private technical receipt.

```text
cargo test --locked -p p4kx-export --lib -- catalog_query_session::installed_sdk_witness::loadout_source::installed_loadout_sdk_matches_one_original_port_name --ignored --exact
```

The installed `AEGS_Hammerhead_GS` witness matched all 125 root ports, the physical owner,
dependency coverage and encryption markers on LIVE `13220821` and PTU `13329268`.
The SDK inventory was empty. The private Full verification retained 20,145 uses on LIVE and
21,359 on PTU, with three sources in each run. The same unoptimized Windows x64 test executable
completed the two comparisons in 15.22 s and 16.15 s respectively.

### Visit Loadout owners incrementally

Use `equipment::visit_loadouts`, `equipment::visit_loadouts_from`, or a session or
parsed view's `visit_loadouts` method for a large owner selection. The visitor
follows the canonical GUID order and preserves distinct physical Records and
stable ties. Each callback receives one admitted owner, its canonical row when
resolution emits one, and its field markers and dependency diagnostics.
The scan reuses the entity and XML directory indexes. Visits of multiple
owners also reuse completed canonical Entity trees and decoded XML payloads
from the same inputs. The per-visit cache keeps up to 2,048 Record trees within
a 32 MiB estimated retained-tree budget and 256 XML payloads within 8 MiB of
decoded byte capacity. All-owner and batch visits can retain the admitted Item
trees already decoded during selection in the same tree cache. Seeding fills
spare capacity. Resolver reads can still evict trees and reread them. Dependency
diagnostics include file dependencies and alignment coverage. The visit releases
each resolved row before resolving the next owner.

Item declaration inspection stays serial by default, including during parallel
owner resolution. On a parsed session, use
`visit_loadout_owners_with_parallel_survey(selection, window, cancel, visit)`
to parallelize inspection as well. This opt-in caps the survey at the smaller
of the requested window, available workers and eight builders. Measure the
complete refresh when other queries share the same workers. A shorter survey
can increase CPU time and delay other readers.

For bulk refreshes, `visit_loadout_owners_parallel(selection, window, cancel, visit)`
resolves a bounded group of owners on the current Rayon pool. Both session views
and the standalone `equipment` functions (including the `_from` variant) accept
the same selections. `window` is a `NonZeroUsize` limiting owners in flight.
It does not configure the thread pool. One worker or a window of one preserves
single-owner reads. Larger windows retain at most 32 results plus reusable
worker caches. The
Archive directory, XML reads and Record tree cache stay shared within the visit.

Within a marker query the SDK remembers physical Records that passed a
complete field walk. A later owner can reuse that result after verifying the
Record and tree identity. Failed reads and incomplete inspections remain
owner-specific. Each owner still evaluates its own paths, selections and
diagnostics. Full Catalog accounting keeps its individual inspections.

Callbacks run sequentially on the calling thread in canonical order. A callback
can borrow local state and return its own error. Resolution can already have
read later owners of the current window when an earlier callback fails or
cancels. No further callback runs after an error. Use the ordinary visitor
when stopping before another owner is read matters. Publish staged rows only
after terminal success and coverage checks.

The original visitor accepts the same all-owner, GUID and physical Record selections as
`read_loadouts`. Use `visit_loadout_owners(LoadoutOwnerSelection::Ships, ...)` for Ship roots,
including their resolved default equipment and nested Item ports. This selection skips standalone
Item root admission. Use `RecordIndices(&indices)` to resolve a batch of physical owners in a
single visit. Duplicate indices are resolved once and the canonical GUID order and physical ties
are preserved. Check `missing_record_indices` for absent batch indices before committing cache
changes. The new visitor is available on both session views and as `equipment::visit_loadout_owners`
or `visit_loadout_owners_from`. The ordinary Catalog selection is available through `Records`. A Ship can have an empty row. An admitted Item that resolves to
no ports carries its identity and succeeds without a row. An admitted owner
with a failed resolution can supply diagnostics without a row. Docked vehicles
retain their root occurrence and can be visited independently.

On `parsed.values_only()`, `read_loadouts` returns `LoadoutValues` with
`rows` and a `LoadoutValueSummary`. The same view offers `visit_loadouts`,
`visit_loadout_owners`, `visit_loadout_owners_parallel` and
`visit_loadout_owners_with_parallel_survey` with the same selections,
ordering, bounded windows and cancellation as checked visits. Each callback
receives a `LoadoutValueOwner`. Use `resolution_error` to distinguish a
failed root from an admitted Item without ports. `issues()` also reports
issues on owners without a row. The terminal summary retains physical
`selection` diagnostics, including malformed Item declarations under
`selection.incomplete_fields`, missing batch indices, failed root indices and
the number of owners reporting issues.

The values-only view preserves nested ports, physical configuration links,
authored empty lists and unresolved targets. Field origins and dependency
coverage are unassessed even on empty results. Use the checked methods
directly on the parsed session when a consumer needs these assessments.

The terminal `LoadoutVisitSummary.owners_with_incomplete_dependencies` counts
physical owners for which `owner.dependencies.is_complete()` returned false.
Each callback contributes at most one, even when several dependencies failed
or the owner has no row. Serial and parallel visits count the same owners.
The count can be zero while `dependencies_complete` is false when the Archive
directory is incomplete.

Check `coverage` and `dependencies_complete` on the terminal summary before
committing a staged consumer result. Visitor errors and cancellation stop later
callbacks. The session checks the bound Archive again before returning success.

For a timing run with the default Marker mode, use the ignored
`installed_loadout_visitor_marker_timing` test in a fresh release-profile
process. Set `P4KX_DATA_P4K`, the expected Build in `P4KX_NEW_SDK_BUILD`
and an independent `P4KX_LOADOUT_OWNER_CENSUS`. Run with `--nocapture`.
The test reports Archive and DataForge setup, time to the first owner and
total visitor time with a minimal callback. Measure private-commit and
working-set peaks externally. Use the separate retained Catalog parity
test to compare values, coverage and source references.

The materialized `read_loadouts(All)` retains the returned rows. It resolves
the same physical owners in canonical order and releases temporary resolver
evidence between groups of at most 32 owners. The shared input caches keep
their existing budgets. Resolver coverage keeps the first observation of each
failed Entry operation and the distinct rejected physical Record roles, and
counts blocking diagnostics tied to individual owners.

For the materialized `read_loadouts(All)` route, run
`real_archive_loadout_visitor_sdk::owned::installed_materialized_loadout_all_marker_timing`
in a fresh release-profile process with the same Build and independent census.
It checks the returned rows and marker inventory. Measure its private-commit and
working-set peaks separately from the visitor.

The Windows AMD64 release-profile probe at `62421732e` ran with one Rayon
worker and with the default Rayon configuration. Both Builds returned the same
ordered rows and dependency coverage digests as the unbatched reader.
Their source inventories contained zero physical sources and uses.

| Build | Rayon | Rows | Private commit (B) | Working set (B) | Query seconds |
| --- | --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | Default | 10,812 | 1,877,377,024 | 1,864,970,240 | 75.069 |
| PTU `13329268` | Default | 10,363 | 1,909,977,088 | 1,897,033,728 | 99.182 |
| LIVE `13220821` | One worker | 10,812 | 1,675,984,896 | 1,665,314,816 | 104.634 |
| PTU `13329268` | One worker | 10,363 | 1,712,627,712 | 1,698,267,136 | 113.194 |

The meter used native lifetime peaks. Compilation also ran on the host. The
times are specific to these runs. The default configuration receipt SHA-256
values are `e404552c216d2782ac9694be6a9c5e53434e9594d6313618bd91747a1c5530c1`
for LIVE and `b0112e4f5a307ba79906c87e735d9e3ddb85947bc5598f2525bf865e718e981f` for PTU.
The one-worker receipts are `ace3f67d35340406c5b30b87bd1777a6fb3f40233fdfd3112e02aa148b418e8e`
for LIVE and `fa81f194139e14afe0c91350b76b9318f18a113e10615f33479cfef318a6bde8` for PTU.

The same probe with the default Rayon configuration on PTU `13340069` returned
10,363 rows and zero sources and uses in 100.295 s. Its lifetime peaks were
1,935,171,584 private bytes and 1,922,265,088 working-set bytes. The Archive
changed between the two PTU Builds, which have different row and coverage
digests. The new receipt SHA-256 is
`9b67f0a3917d3c7576ac7d64f684f146f7a365a110e3239bd80f9e8d61026b64`.

The Ship-scope verifier on installed LIVE `13220821` compared resolver input
reuse on and off at signed revision `0ff026d07`. It ran fresh Windows AMD64
processes with Rust 1.100.0, one Rayon worker and Marker provenance. It used
the test profile with `p4kx-export` at optimization level 1 and `serde_json`
at level 3. The operating system file cache was left in place.

| Selection and input reuse | Elapsed s | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: |
| Ships with shared inputs | 899.546 | 1,091,772,416 | 1,024,266,240 |
| Input reuse disabled by the verifier | 1,015.841 | 1,091,702,784 | 1,024,122,880 |
| Ships and Items with shared inputs | 1,062.033 | 1,091,813,376 | 1,024,188,416 |

Both runs delivered 1,033 Ship rows and reported complete owner dependency
scopes. The canonical row, per-owner dependency and selection coverage
digests matched. Both reported 67 incomplete field positions and 80 skipped
leftovers. The broader visit admitted 10,955 owners and delivered 10,812 rows.
Its 1,033 Ship rows and their owner dependency digests matched the Ship
selection.

On installed LIVE `13220821`, the signed `be4719c55` debug verifier ran each
selection in a fresh Windows AMD64 process. The GUID and physical Record index
selected the same one-row owner with 30 source uses from one physical source.

| Selection | Result | Elapsed s | Peak private bytes | Peak working-set bytes |
| --- | --- | ---: | ---: | ---: |
| GUID | Complete | 8.320 | 1,091,813,376 | 1,024,466,944 |
| Record index | Complete | 7.759 | 1,091,801,088 | 1,024,356,352 |
| All | Measurement deadline | 1,800.164 | 1,895,276,544 | 1,775,017,984 |

The all-owner process reached the measurement time limit before returning the
terminal census for its 10,955 expected owners. These peaks establish the
resource use of the observed interval. Complete Loadout parity against the
same-Build Normal Catalog requires a terminal comparison.

A later one-worker Windows AMD64 verifier from signed `e2ec43eef` completed Full
Loadout parity on the same LIVE Build. It visited 10,955 owners, retained 10,812
ordered rows, reported 1,240 skipped leftovers and counted 226 rows with issues.
The retained Normal Full Catalog from `e59c7410f6411302e8101f180751177dd0d6adfb`
matched the rows, 2,379,065 contributing source uses and 374 physical sources.
The visit and replay took 4,624.868 s with 1,667,289,088 peak private bytes and
1,651,183,616 peak working-set bytes. The verifier used a direct JSON conversion
for typed Loadout rows. An exact synthetic check compared it with the wire
roundtrip on a nested Full row, including the canonical hash and its source closure.

On installed PTU `13284307`, the Full Loadout visitor at signed SDK base
`a1b8a0b4fc0ebb125fbfc37d469a758e33abdc44` completed a typed census in a fresh
Windows AMD64 process with one worker. The diagnostic callback inspected each
borrowed owner and its source counts. It visited 12,143 owners, delivered 10,358
rows, reported 1,249 skipped leftovers, and counted 202 rows with issues. Its
901.443 s wall time included the Archive open and retained Catalog metadata
admission. Lifetime peaks were 1,114,587,136 private bytes and 1,048,162,304
working-set bytes.

The retained Full Catalog comparison on the same Build reached 2,024,624,128
private bytes and stopped at the exclusive 2,000,000,000-byte ceiling. A repeat
with more detailed phase markers reached 2,026,184,704 private bytes after
356.817 s. It stopped after materializing the JSON value of physical Record
119601 and before completing that row's ordered JSON fingerprint. The row had
750 top-level ports and 25,644 scoped source uses. The separately completed
typed census establishes the SDK visitor's resource use. Complete PTU row
and origin equality requires a terminal retained Catalog comparison.

## Direct ammunition definitions

`catalog_queries::equipment::with_ammo_definitions` reads independently admitted physical
`definitions.ammoDefinitions` rows using the canonical Ammo reader. Select one original
Record index, all physical aliases of one GUID, or the whole admitted definition family.
The callback supplies the same serializable rows, encryption markers, requested localization
and header, body and field coverage. The typed speed and lifetime accessors retain the
original source bits and per-value markers. The name accessor resolves through the
snapshot's public names.

This query supplies `selected` Ammo definitions. A Catalog scoped to another owner can
instead retain Ammo as a `dependency`. For complete coverage, also collect definitions
reached through `visit_projectile_ammo` and `with_weapon_magazine_dependencies`. Join by
physical Record index. Several routes can reach the same definition.

## Authored weapon actions and ammunition bindings

Use `equipment::with_weapon_sources`, its decoded-Entry form or the corresponding session
methods with one physical Item Record index. The snapshot contains the authored rows of
`configurations.weaponActions`, `configurations.ammoContainers` and `declarations.ammoBindings`
for that Item, with the same values, states and encryption markers as the Catalog.
For weapon components with ports the query also resolves the immediate loadout
and reads the mounted container declarations. Consult the
[default attachment evidence](catalog-basetool-scope.md#default-attachment-evidence)
on each `weaponMagazineSlots` value to check placement coverage.

Use `equipment::visit_weapon_sources` and its decoded-Entry, session or parsed forms for a
full or GUID-scoped scan. It calls the visitor in physical Record order with one owner index
and that owner's typed rows, field coverage and encryption markers. The callback can
consume or serialize each snapshot before the next owner is read. Use the final
availability, owner and row counts, and combined coverage before concluding that an owner
or component is absent. Keep any results
staged until the visitor returns success if a callback error, cancellation or Archive change
must preserve the previous output. `All` selects admitted Catalog Items. `Guid` keeps every
admitted physical occurrence of the requested GUID. `RecordIndex` addresses one owner.

Use `parsed.values_only().with_weapon_sources(record_index, cancel, inspect)` or
`parsed.values_only().visit_weapon_sources(selection, cancel, visit)` when the caller
needs the same action slots, ammunition bindings and immediate mounted containers
without field origins or a completeness assessment. The visitor borrows one owner's
`EquipmentValues` at a time and returns an `EquipmentValueSummary`. It keeps physical
order, repeated GUIDs and unreadable Record indices. A readable Item selected by exact
index still reaches the callback when its rows are empty.

Both results report `evidence` as `unassessed` and omit `defaultAttachmentsComplete`.
Observed placement failures remain in `unplacedAttachments`. For example, an unreadable
component pointer on the mounted magazine prevents the query from treating a readable
container as unique. If `recover(true)` leaves the Archive directory incomplete, a
checked query can add an anonymous `unreadable` entry for missing coverage alone. The
values-only query omits that coverage entry and retains the observed mounts. Use a
checked query to establish attachment coverage or inspect encryption markers. Publish
results only after the outer query succeeds.

The full visitor ran in fresh Windows AMD64 processes without opening a Normal Catalog.
The measured verifier executable had SHA-256
`b582efebce5f6bf1f6040e53946ea38e64dd184f1a57a1597c8f6184bbca2676`.
The Archive and manifest were unchanged at the end of each run.

| Build | Owners | Actions | Containers | Bindings | Elapsed (ms) | Peak Private Commit (bytes) | Peak Working Set (bytes) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 974 | 907 | 483 | 1,390 | 56,275 | 1,091,649,536 | 1,021,804,544 |
| PTU `13260598` | 991 | 924 | 490 | 1,414 | 58,173 | 1,114,898,432 | 1,032,060,928 |

Both process peaks stayed under 2,000,000,000 bytes. The scope is the directly authored
rows and their per-owner inventories.

The same executable matched all three ordered datasets and their contributing source
uses against each Build's complete Normal Catalog. It also checked the producer's
separately linked magazine scope. Each comparison resolved its contributing uses to one
physical source.

| Build | Normal producer | Contributing uses | Elapsed seconds | Peak private commit (bytes) | Peak working set (bytes) |
| --- | --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | `23addc5e164f65a28a6f258302b30453b331edce` | 6,282,132 | 4,771.626 | 1,786,421,248 | 1,787,920,384 |
| PTU `13260598` | `93d92ca20bef8a8c3731339214a3301124ade7ba` | 6,428,761 | 4,462.640 | 1,819,320,320 | 1,821,450,240 |

The weapon component exposes its fire and aim slots, local action nodes and their original
ordinals. `mode_kind()` classifies each action. For single and rapid projectile actions,
`combat_inputs()` borrows the original rate, projectile count and damage multiplier cells.
Inspect their states and encryption markers independently. An incomplete component selection remains
visible in the snapshot coverage even when the readable components produce rows.

The authored query reads components owned by the selected Item. An admitted magazine Item
can be queried separately by its physical Record index. Magazine and Ammo References
report original header resolution. A filtered Catalog can include a linked container outside
the ordinary Item selection as a dependency. The authored query covers the selected owner
and leaves those dependency rows to the primary magazine dependency query. Use the projectile
ammunition query for a resolved action route and its reached Ammo.

## Primary weapon magazine resolutions

Use `equipment::with_weapon_magazine_resolutions` with the physical Item index.
The decoded-Entry, session and parsed forms return the same
`projections.weaponMagazineResolutions` rows and encryption markers.

Use `equipment::visit_weapon_magazine_resolutions` and its decoded-Entry,
session or parsed-view forms to scan admitted physical Items incrementally.
`All`, `Guid` and `RecordIndex` keep canonical Item admission and physical Record
order, including every admitted same-GUID alias. Each callback supplies one
owner index and its canonical primary routes, encryption markers and coverage.
Readable Items without a primary route produce an empty callback. The terminal
summary counts those owners separately from projected rows and retains unreadable
owner coverage. Keep output staged until traversal succeeds and its coverage
meets the caller's requirements.

This query reports the primary route observed by the Catalog, including an
on-item container, a linked physical magazine and slot, a readable target
without a container, an undetermined container and an unreadable target.
An empty row set means the queried Item supplied no observed primary route
within its reported coverage. Read the authored bindings separately to inspect
links that were never followed. Source-body reads are scoped to the selected
Item and any magazine reached by its primary route. Projectile actions, Ammo
definitions and localization are outside the query scope.

Use `equipment::with_weapon_magazine_dependencies` to include the identical primary resolution
and the canonical `configurations.ammoContainers` and `declarations.ammoBindings` dependency
rows. The optional Catalog Item filter applies to both the physical weapon and the reached
magazine. With no filter, an ordinary Item magazine can be read with
`equipment::with_weapon_sources`. A linked magazine outside the ordinary Item selection
contributes the container slot and its binding to this dependency query. Those two rows share
the magazine's physical Record index and component ordinal, and carry each original field's
encryption marker. The Full Catalog supplies the contributor references.

The dependency query also returns `primary_ammo_definition` when the primary reference
resolves to a readable definition, even if the owner has no projectile action. Its
`selection` reflects independent admission under the requested filter. If the target
body cannot be read, the route remains available and `dependency_coverage.unreadable_bodies`
identifies the failed physical Record. The resolution-only query skips the definition
read. For a GUID alias, DataForge determines the physical target of the original reference.

For values without field origins, call `with_weapon_magazine_resolutions`,
`with_weapon_magazine_dependencies`, `with_projectile_ammo` or
`with_weapon_combat_bases` on `parsed.values_only()` with the same arguments.
The same view offers `visit_weapon_magazine_resolutions`, `visit_projectile_ammo`
and `visit_weapon_combat_bases` in physical Item order, including empty callbacks.
Each callback receives `EquipmentValues`. A dependency-bearing owner supplies
`ValueSelection` in `dependency_coverage`, retaining physical body failures.
The values and visit summaries are unassessed. Use checked queries to assess
field completeness or establish publication eligibility.

Verify the primary magazine SDK against one original own container and one
original linked magazine without generating a Catalog. Set `P4KX_DATA_P4K_B`
to include a second installed Build.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_weapon_combat::magazine::weapon_magazine_sdk_matches_original_primary_routes -- --ignored --exact --nocapture --test-threads=1
```

### Installed ammunition container scope

The Windows x64 test executable for revision `73e6dc3b2` ran
`installed_magazine_container_cold_query` in a fresh process for each Build. Each
case includes opening the Archive, parsing DataForge and selecting the original
records for one weapon-owned container and one linked magazine. Both returned
two configuration rows and two container bindings. Each SDK callback reported
zero detailed source uses and zero physical sources.

| Build | Elapsed | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 7.34 s | 1,091,956,736 | 1,023,946,752 |
| PTU 13329268 | 7.07 s | 1,115,119,616 | 1,033,461,760 |

The two runs used one worker sequentially. The peaks cover the test process
over its lifetime. The separate observer was outside the measured process.
The 18-route consumer measurement covers a wider scope. The executable SHA-256
is `d2b49ad33e1ca04b39d624a8c8795adbb272637f851d3f811d60088d3c26555a`.

On the installed PTU `13260598`, an independent original-field check selected
a weapon's own container and a linked magazine container. The typed SDK returned
the two physical configuration rows and their two original binding rows with
complete scoped coverage. The selected capacities matched their authored signed
values. The same process ran one worker on Windows AMD64. It measured 13,735 ms,
1,114,701,824 peak private bytes, 1,032,351,744 peak working-set bytes and a
minimum of 60,785,295,360 host bytes available. Its scratch directory stayed empty.

The separate archive test
`installed_physical_shop_and_ammo_containers_match_retained_complete_catalog`
checks these four rows and a physical Shop in one pass through the exact
same-Build Normal Catalog, including the resolved source-use inventory. The selected four
rows and one Shop row passed on PTU `13260598` against the complete retained package output.
The Shop digest agreed with its standalone SDK query.
[PTU package and replay measurements](ptu-export-compatibility-audit.md#complete-packaged-normal-catalog)

## Projectile ammunition

Use `equipment::with_projectile_ammo`, its decoded-Entry form or the corresponding session
methods with one physical Item Record index. The snapshot carries the original outcomes from
`projections.weaponProjectileAmmoSelections` and the readable `definitions.ammoDefinitions`
reached by those outcomes. Join the action to its authored weapon component and original
action occurrence ordinal. Join a selected Ammo cell to the definition's physical Record
index. Magazine admission checks the original reference's physical header and uniqueness
before opening the magazine body. The query reads only the requested Item and its admitted
magazine and Ammo dependencies. It performs no localization lookups.

Use `equipment::visit_projectile_ammo` or its decoded-Entry, session and parsed forms to
consume this projection incrementally. `All` visits admitted Catalog Items in physical
Record order. `Guid` retains every admitted physical occurrence, and `RecordIndex`
selects one. Each borrowed snapshot contains only that owner's routes, countermeasure
emitters and reached ammunition. Empty Item snapshots still reach the callback.
`EquipmentVisitSummary::owner_count()` includes those callbacks, while `row_count()`
counts nonempty projected owner rows. Count nested route or emitter rows in the callback.
Inspect the final scoped coverage and each owner's dependency coverage before treating
a missing route as absence. Stage results until successful traversal and the required
coverage checks. Cancellation or a visitor error stops traversal. Reuse a parsed session
for repeated selections. These visitors return marker-only snapshots and create no Catalog JSON.

Read the typed route outcome and its source completeness before treating a missing result
as absence. A proved route can still name an unreadable Ammo body in dependency coverage.
`AmmoSelection` reflects the unfiltered Catalog admission policy. The query returns the
source inputs for each action, while combat-base projections apply separate rules.

Read `ProjectileAmmoOwner::countermeasure_emitters` for the selected Item's
`configurations.countermeasureEmitters` rows. One row identifies a proved physical
weapon component, ammunition role, container component and countermeasure Ammo
Record. Repeated actions using that same combination share one row. The sourced
route and its fields retain their immediate encryption markers. Join the route's
`ammo_record_index()` to `ammo_definitions` for the projectile parameters.
Check `dependency_coverage` before treating an empty emitter list as absence.

With `P4KX_DATA_P4K` set to an installed Archive, this verification checks one independently
selected weapon action, its original route and its reached Ammo. Set `P4KX_DATA_P4K_B` to
check a second Archive in the same run. Each check reads DataForge once and creates no Catalog.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_weapon_combat::projectile::projectile_ammunition_sdk_matches_original_sources -- --ignored --exact --nocapture --test-threads=1
```

## Entity animation controllers

Use `equipment::entity_animation::with_entity_animation_controllers` or its decoded-Entry
and session forms to read `configurations.entityAnimationControllers` for the selected
physical Entity Records. The selection accepts a Record index, all physical aliases of a GUID,
or all admitted owners. Each row identifies the original component slot and exposes the
authored Mannequin controller and animation database locators with their immediate source
evidence. Additional authored component members remain accessible in the same snapshot.
The query reads the owner bodies that contain the requested component.

### Installed Entity component queries

Each of the six `All` selectors below ran alone in a fresh Windows AMD64
process against LIVE `13220821` and PTU `13260598`. All twelve queries
reported Available and preserved unique physical Record and component slots.

| Configuration | LIVE rows | PTU rows |
| --- | ---: | ---: |
| `entityAnimationControllers` | 8,076 | 8,219 |
| `explosives` | 99 | 100 |
| `flightControllers` | 277 | 275 |
| `ifcs` | 277 | 275 |
| `lootGeneration` | 1,314 | 1,698 |
| `thrusters` | 1,485 | 1,485 |

The explosives queries counted 1,160 LIVE and 1,172 PTU development
leftovers separately from admitted rows. Build and Archive stamps matched
before and after all twelve reads. The largest private commit was
1,410,879,488 bytes and the largest working set was 1,382,797,312 bytes.
The verifier was built from `914ca2681ec7dc0a4420350c7ba6da0a88237fbc`.

The six tables also matched a single retained complete Normal Catalog per Build.
The witness compared ordered values, availability and contributing source
uses against the original producer, including the exact canonical exclusions.
Each comparison used one Windows AMD64 worker.

| Build | Normal producer revision | Elapsed (s) | Peak private commit (bytes) | Peak working set (bytes) |
| --- | --- | ---: | ---: | ---: |
| LIVE `13220821` | `23addc5e164f65a28a6f258302b30453b331edce` | 1,799.522 | 1,898,024,960 | 1,883,656,192 |
| PTU `13260598` | `93d92ca20bef8a8c3731339214a3301124ade7ba` | 1,857.965 | 1,918,173,184 | 1,904,377,856 |

## Player weapon animation candidates

Use `equipment::visit_weapon_animation_candidates` for a physical Item selection
or an all-Item scan. The SDK prepares the reachable Player graph once and
visits candidate rows in canonical order, including distinct options for the
same authored fragment. The `_from` entry point and the methods on a session
or parsed view share that projection. The terminal result reports the row
count, Item coverage and reached graph and Entry observations. Stage consumer
updates until the visit returns successfully and its coverage is accepted.

Use `equipment::with_weapon_animation_candidates` to read the canonical
`projections.weaponPlayerAnimationCandidates` rows for one physical Item.
The decoded-Entry, session and parsed forms share the Catalog's AttachDef,
Player database, scoped tag and option projection. Rows retain both Entry
identities, original branch and option coordinates, ordered tag matches,
the tool-owned `playback` status and encryption markers. `tagEvidence` carries a
per-candidate marker. Full Catalogs also retain its source references.
`playback` is the literal `unverified` status and has no input origin.
The SDK accessor `playback()` returns the typed status by value.

The query reads the selected Item and the Player context and reachable
Mannequin dependencies required by its personal-weapon attachments. It
matches the source declarations within that graph. Scoped results include
the physical owner coverage, Player and graph observations, and failed
Entry operations. An empty result can be interpreted using those observations.
The query creates no Catalog or temporary row spool and opens no localization
payloads.

Use `equipment::weapon_animation_sources::with_player_weapon_animation_sources` for
the authored graph at `definitions.weaponAnimationSources`. The direct, decoded-Entry
and session forms expose the Player context, actor bindings, controllers, databases,
tag definitions, scopes, branches and fragment selectors as typed values. They read
the exact Player Record scope and follow its selected verified Mannequin documents.
The query does not read Item bodies, localized strings or animation clips. Inspect
the Player and graph coverage and the failed dependency operations before inferring
absence. Graph values carry their immediate encryption markers.

The graph query can read Player sources when the selected Catalog would omit the
graph because no personal-weapon attachment was admitted. Candidate playback and
weapon matching belong to the separate Item-scoped query.

For values alone, call `with_weapon_animation_candidates`,
`visit_weapon_animation_candidates` or `with_player_weapon_animation_sources`
on `parsed.values_only()`. These calls retain physical Entry identities, verified
XML reads, option coordinates and declaration matching. The graph still reports
each link's target and read state. A tag or fragment scope's `coverage` value
describes the declarations used for matching. All three results list failed
physical Entry operations in `failed_entries`. Candidate results also report Item selection
failures and the Player read state when the graph was needed.

The results and their fields carry `evidence: unassessed`. Use the checked
queries to assess encryption and coverage before drawing conclusions about
missing data or publishing a result. A successful values-only visit cannot
establish that every dependency was readable.

### Installed graph parity

The Windows AMD64 release-build verifier at `a1c96cda4693` matched the eight
Player graph datasets against retained Normal Full catalogs from the same Builds.
The LIVE frame was produced at `8e2ab5df97cf` and the PTU frame at `ee63dd6d1e5c`.
The comparison checked values, field origins and surveyed graph coverage. Separate
cold SDK processes matched the same values and encryption markers and stayed below
2,000,000,000 bytes for both lifetime counters.

| Build | SDK elapsed time | Peak private commit | Peak working set |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 10.115 s | 1,824,382,976 B | 1,785,454,592 B |
| PTU `13320575` | 10.873 s | 1,848,602,624 B | 1,825,697,792 B |

These figures measure the standalone MarkersOnly query. The Full comparisons
also read the retained catalog frames and have a separate resource budget.

On PTU `13329268`, the isolated Marker SDK process at verifier `30d0e3399`
matched the historical Full Catalog's Player, seven arrays, values and markers.
It took 98.31 s and peaked at 1,849,450,496 private bytes. The SDK inventory
was empty. The private cold receipt SHA-256 was
`ff97c5a5da7b00ef2304f13ea2475ee0b9b8bcebc326f75c05b992155b8ac5028`.

## Values-only recoil and animation definitions

Call the following methods on `parsed.values_only()` with the same
`(selection, cancel, inspect)` arguments as the checked queries.

- `with_weapon_recoil_definitions` reads action recoil settings.
- `with_weapon_procedural_animations` and `with_weapon_procedural_clips` read
  animation setups and clip fields.
- `with_actor_procedural_recoil_configs` and `with_actor_procedural_recoil_modifiers`
  read actor setups and modifier fields.

The callback receives `equipment::ComponentValues`. Its `rows` preserve
physical GUID aliases, setup order, field states and resolved target indices.
A setup read leaves the linked clip or modifier body unopened. Select the
target with `CatalogRecordSelection::RecordIndex` to read it separately.
Check `availability` and `selection` for declaration presence and unreadable
Records. The result and its fields report `unassessed`. Use the checked
queries below for encryption markers and field coverage.

## Weapon recoil definitions

Read the sourced recoil links and interval from `WeaponAction::recoil()` on a
canonical weapon action. For a resolved regular or grappling link, pass its
physical target Record index to `equipment::with_weapon_recoil_definitions`, the
decoded-Entry form, or the same query on an existing session or parsed view.

The snapshot holds the canonical `definitions.weaponActionRecoilDefinitions`
rows with exact authored hands, aim, body and head values, remaining original
fields and encryption markers. `CatalogRecordSelection::Guid` retains all
matching physical Records, and `All` selects the definition family in original
Record order. Inspect scope coverage before treating a missing row as absent.
The query reads no unrelated Record bodies or localization payloads.

Verify the recoil SDK against an independently selected original action and its
physical definition. Set `P4KX_DATA_P4K_B` to check a second installed Build in
the same run. The witness compares the original references, interval bits,
recoil blocks and nested field origins without generating a Catalog.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_weapon_recoil_sdk::weapon_recoil_sdk_matches_original_action_and_definition -- --ignored --exact --nocapture --test-threads=1
```

## Weapon procedural definitions

Use `equipment::weapon_procedural::with_weapon_procedural_animations` and
`with_weapon_procedural_clips` to read the corresponding `definitions` tables.
Direct, decoded-Entry and session methods select all physical definitions,
a GUID or one physical Record index. The animation row exposes ordered
setup slots, actor-state filters, and original clip References. Pass a resolved
clip's physical Record index to the clip query for its original field arena.

Both queries use the canonical producer row types with encryption markers.
An animation query reads original definition bodies only for
its selected type. Clip References retain their header evidence and state.
Join through the separate clip query to read a clip Record body. Neither
query reads animation media or localized texts.

## Actor procedural recoil definitions

Use `equipment::actor_procedural_recoil::with_actor_procedural_recoil_configs` and
`with_actor_procedural_recoil_modifiers` for the two actor recoil definition tables.
The direct, decoded-Entry and session forms select all definitions, a GUID or one
physical Record index. They retain all physical aliases in original definition
order. Recoil configurations expose ordered setups, source-backed filters and
original modifier links. Join a resolved modifier's physical target index with
the modifier table. The modifier exposes its original field arena.

Both queries share the producer's projection and retain the encryption marker
for each value. Weapon references are unnecessary for admission to these source
families. The queries read neither Item bodies nor localization and leave modifier
bodies unopened when reading a configuration. Check header, body and field
coverage alongside the family's availability.

The Windows AMD64 verifier at `5976b21ebfe85f2c5152b3e0ce3be769ded77d79` compared
all four SDK tables with each matching Normal Catalog from producer
`24c08bcbff2299b88eff84bf3f7e8f592760b99b`. The Archive identity stayed stable
and the retained frame hash was verified for both Builds.

| Catalog definition | LIVE `13220821` rows | PTU `13260598` rows |
| --- | ---: | ---: |
| `actorProceduralRecoilConfigs` | 33 | 33 |
| `actorProceduralRecoilModifiers` | 33 | 33 |
| `weaponProceduralAnimations` | 57 | 57 |
| `weaponProceduralClips` | 287 | 287 |

The ordered rows matched, including 261,601 contributing source uses from one
physical source on each Build. The eight separate cold queries also completed
below 2 GB.

| Build | Retained comparison (s) | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 3,696.182 | 1,091,645,440 | 1,024,065,536 |
| PTU `13260598` | 3,576.380 | 1,114,599,424 | 1,033,732,096 |

## Weapon combat bases

Use `equipment::with_weapon_combat_bases`, its decoded-Entry form or the corresponding
session methods with one physical Item Record index. The result retains every original
fire-action slot in Catalog order, with the same units, formula version, damage channels
and source cells as `projections.weaponCombatBases`. The same read supplies the projectile
route outcomes, reached Ammo definitions and their dependency coverage.

Use `equipment::visit_weapon_combat_bases` or its decoded-Entry, session and parsed
forms for the same incremental Item, GUID and Record-index selections as
`visit_projectile_ammo`. The callback borrows one owner's combat rows and their
projectile dependencies, including beam-only owners without a projectile route.
The final summary counts projected owner rows. Count individual fire modes in the
callback. The same staging, scoped coverage and marker rules apply.

Beam, burst, charge and conditional modes retain their classifications even if the weapon
has no projectile route. Missing or unreadable action slots also retain their own outcomes.
Nominal bullet metrics carry separate source states for fire rate, damage per discharge,
nominal DPS and nominal flight distance. Crafting adjustments and ship loadout totals use
the rules in the [combat quality contract](catalog-combat-quality.md).

With `P4KX_DATA_P4K` set, this verification traces the original mode positions and checks a
nominal bullet mode for independent alpha, DPS and distance values. Set `P4KX_DATA_P4K_B`
to check a second installed Archive. The test reads DataForge once per Archive and creates
no Catalog.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_weapon_combat::sdk::weapon_combat_sdk_matches_original_sources -- --ignored --exact --nocapture --test-threads=1
```

## Location inventories

Use [`with_location_inventories`](catalog-location-inventories.md) to read
registered Starmap locations, their flags and explicit storage redirects.
`owner.location_index().resolve(guid)` follows the declared links within one
owner. Reuse the index for multiple locations. Actual freight elevator access
and additional shared inventories require gameplay evidence.
Use `parsed.values_only().with_location_inventories(selection, cancel, inspect)`
for the same registration and redirect slots without a field assessment.
The `LocationInventoryValues` result retains the requested `scope` and
physical `selection` diagnostics. Its rows support the same `location_index()`.
See [freight elevator messages](catalog-location-inventories.md#freight-elevator-messages)
for reusable language lookups, the configured capacity join and transfer limits.

## Authored Starmap definitions

Use `starmap::with_starmap_definitions` or the corresponding session methods to select
one physical definition family. `StarmapDefinitionFamily::Objects`, `Types`,
`Presets`, `Amenities`, and `ArMarkerConfigurations` return the same typed rows as
`definitions.starmapObjects`, `definitions.starmapTypes`, `definitions.starmapPresets`,
`definitions.starmapAmenities`, and `definitions.arMarkerConfigurations`.
The marker configuration family reads `Marker_Configuration` Records directly,
including the authored `allowScreenSpaceGrouping` value. An undeclared field has
state `absent`. This family reads no localization payloads. The object family uses
the Catalog's original PU path and retains its authored links, presentation,
and navigation. Placement queries have their own inputs. Use
`CatalogRecordSelection` to choose all admitted Records, all physical Records with a
GUID, or one Record index. The rows retain original field evidence and link statuses.
Presets include their owned display, visibility, travel, location, and radar settings.

The query returns only the referenced public names and protected texts under the
session's language policy. It reports family availability, selected Record coverage
and encryption markers. References can consult the original target headers.
The only payloads read are the selected Record bodies and the requested localization. A parsed session reuses the opened DataForge across repeated selections.

Use `parsed.values_only().with_starmap_definitions(selection, cancel, inspect)`
for a `StarmapDefinitionValues` callback. It preserves all five families,
physical aliases, language policy, local texts and observed field issues
under `selection`. Empty selections and marker configurations skip localization.

`parsed.values_only().read_navigation_targets(targets, cancel)` follows
the requested GUIDs and their direct object types without localization.
On `NavigationTargetValues`, `candidates(guid)` returns `None` for an unqueried
GUID and an empty slice for a query with no observed match. Each candidate
reports `unassessed`, including excluded, unrelated and unreadable Records.
Both methods leave the checked view on `parsed` unchanged.

## Starmap object placement

Use `catalog_queries::ArchiveValuesOnly::new(&archive)` with
`read_starmap_object_placement(record_index, budget, cancel)` or
`read_starmap_object_placements(selection, budget, cancel)` to omit
attribution and dependency coverage. Both retain physical Record selection,
world positions, radius states and ambiguous placements. Identical names
can share storage across visits to the same physical Child.

Check `selection` for Record failures and `traversal` for route failures.
A failed descriptor or an exhausted route budget can change the winner,
so the query withholds the affected traversal's rows. The evidence status
remains `unassessed` even if the traversal encountered no failures.

For several objects, call `starmap::read_starmap_object_placements` with the
Archive, a `CatalogRecordSelection`, the traversal budget and cancellation
token. `All` reads the admitted objects in one system traversal. Each result
pairs a status with a canonical row. Keep physical aliases separate even
when they share a GUID. A conclusive unplaced object still has a row with
absent placement cells.

Check the snapshot's `availability`, `record_coverage` and `is_complete()`.
If no owner was admitted, there is no traversal to report. If the traversal
is incomplete, the query withholds all placements because another route
could change the selection. An empty result alone cannot prove absence.

Use `starmap::read_starmap_object_placement` with a physical DataForge Record index
from the queried Build. It returns the canonical `placements.starmapPlacements` row for
that Record. Records with the same GUID have separate physical indices and share the
world placement selected by that GUID.

The query checks the selected Record and all canonical system roots in catalog order.
It reads the reachable placement descriptors without building the complete catalog or
reading localization, location grid, or jump endpoint payloads. The returned status
distinguishes a Record outside the dataset, a complete traversal with no placement,
a selected placement, conflicting placements, and unresolved input. An admitted Record
with a conclusive result has one canonical row, including any absent placement fields.
An unresolved input has no row and keeps its Record or traversal coverage. The caller
may provide a `StarmapTraversalBudget`; exhausted allowances require an unresolved result.
The row retains its physical identifiers, sourced states and game markers. Its source inventory
is empty.

## Jump endpoint inventory

For an explicitly unassessed read, use
`catalog_queries::ArchiveValuesOnly::new(&archive).read_jump_inventory(budget, cancel)`.
`JumpInventoryValues` keeps repeated endpoint occurrences, operating
configurations and candidate identities. Check `record_classification_failed`,
the container and Child counts, and `failed_entries`. Repeated references to
the same failed physical operation share one diagnostic. These observations
cannot establish that a connection is absent.

For a positive shared source Child limit, both standalone reads process each
frontier in physical Entry order. A placement allowance applies separately to
each system. Neither allowance changes the output order.

Use `starmap::read_jump_inventory` for `placements.jumpEndpoints` and
`projections.jumpConnections`. It keeps each physical endpoint in canonical system and
Child order. Use the root Entry index, Child ordinals, and external-step positions from
`JumpEndpoint::instance_id` to identify an occurrence, including repeated placements
that share a Record and world position.

The query checks every admitted system root and reads the Starmap classification,
container descriptors, and original operating Entity dependencies. The snapshot
keeps observed endpoints and coverage when some sources are unavailable. Both tables
return marker-only rows with an empty source inventory. The relationship table currently has an
uninhabited row type. Its availability reports surveyed absence of authored partners
or an unavailable result when the required endpoint or partner scope is incomplete.

The following measurements and source counts were taken with the full-evidence verifier.
Both installed Jump queries matched their complete same-Build Catalogs.
The LIVE query retained seven endpoints and the PTU query retained eight.
Both Catalogs recorded unavailable endpoint and connection inventories with
zero connection rows. The SDK preserved those states and the endpoint
occurrences observed before coverage became incomplete.

| Build | SDK wall time (s) | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 2.555 | 1,091,866,624 | 1,035,517,952 |
| PTU `13320575` | 3.583 | 1,228,210,176 | 1,219,686,400 |

The signed Windows AMD64 release verifier `ecd4a9922` streamed the complete
Catalog once per Build to compare endpoints, connections and
[Loadout facility placements](#facility-placements-from-a-loadout).
LIVE matched 43,712 contributing source uses and 36 physical sources.
PTU matched 44,339 contributing source uses and 38 physical sources.
The comparison ran separately from each process-cold SDK measurement.
The PTU cold query used the exact census from its retained comparison.
The combined receipt SHA-256 is
`7297907aecf6e4ccc87a2faa9596b5c036706e267aa3eecc82d4f108edad5d4e`.

## Starmap container placements

For `placements.locationInstances` and `placements.locationPhysicsGrids`,
use `starmap::visit_location_placements(archive, cancel, visit)`. The callback
borrows one location occurrence at a time in system and Child order. The
same physical container can occur along several routes. Preserve those
occurrences. The returned `location_physics_grids` contains each physical
grid descriptor once in canonical container order.

Stage changes until the visit succeeds. Check `is_complete()` and inspect
both `availability` and `location_physics_availability` before replacing
an existing cache. Keep per-root diagnostics when a descriptor cannot be
read. A callback may have received rows before an error or cancellation.

An empty system directory establishes `absent` only when directory
enumeration is complete. If recovery leaves no observed roots, the Catalog
and both visitors report `unavailable` for the instance and link tables.
A verified missing Child can still have conclusive route coverage. If the
walk finds no grid and a referenced container is missing, the grid table
remains `unavailable` and the location visit returns `is_complete() == false`.
A positive grid declaration establishes `available`. Check root coverage
for any remaining failures.

Use `starmap::read_container_system_roots` to enumerate the original root directory choices
in the Normal writer's system order. Each normalized system folder retains the physical
Entries at its winning path, including ambiguous choices and physical Entry identifiers.
Check `directory_complete()` for complete enumeration and `is_complete()` for
a unique observed candidate in every system. The root query reads directory metadata only.

Use `starmap::read_container_placements` to read the canonical `placements.containerInstances` and
`placements.unresolvedContainerLinks` rows for one original system root. Give a physical root Entry
index to read a whole root. `ContainerPlacementSelection::Occurrence` selects all rows with the
given root-to-leaf Child XML ordinal sequence. `ExactOccurrence` also selects the positions
where Children were read from external descriptors. Use this form with the three coordinates
from a returned `ContainerInstanceKey` when a join needs one physical route. These coordinates
belong to the queried Archive. Empty Child and external-step sequences address the root itself.

The query checks the selected root's reachable descriptor and placement graph. An occurrence
selector limits the rows that are projected. The query reads the Archive directory and the reachable
container descriptors and uses the canonical container projectors to produce the two tables.

The result carries Build, physical identifiers, game markers and selected-scope coverage.
Its source inventory is empty. Check
`coverage.is_complete()` before treating an empty row list as a confirmed absence. Root availability,
Entry failures, malformed or blocked routes and caller-selected traversal allowances remain visible
even if the query could emit some rows.

Both single-root readers report coverage for the whole root, even with
`ExactOccurrence`. An exact row can have a missing sibling outside the selected
path. `verified_missing_containers` counts occurrences whose target absence the
Archive directory proves. Inspect `coverage.traversal` on both readers.

| Wire value | Meaning |
| --- | --- |
| `complete` | All routes were examined or the root is conclusively absent. |
| `verifiedAbsences` | Only proven missing targets prevented full traversal. The full visitor counts those outcomes as conclusive. |
| `incomplete` | At least one outcome remains uncertain, for example after a failed read, ambiguous root or exhausted budget. |

A location can be declared even if its external target is missing. For a
positive match check the selected root, returned identity, table availability
and diagnostics separately. Any missing target still prevents
`coverage.is_complete()`.

Use `starmap::visit_container_placements` for both complete, unfiltered placement tables.
Its visitor receives a single typed resolved or unresolved row in Normal traversal order.
After each uniquely admitted root, `RootCompleted` supplies that root's coverage. The emitted
rows and root summary are marker-only, with empty source registers. The terminal summary retains
the directory choices, row counts and table
availability. An observed missing target with complete lookup evidence contributes an
unresolved row without making traversal incomplete. Commit caller-owned results after the
visit succeeds and its terminal coverage passes the caller's requirements.

The following measurements and source counts were taken with the full-evidence verifier.
A fresh Windows AMD64 process visited both tables for each installed Build.
The unresolved counts contain only links with conclusive missing-target evidence.

| Build | Resolved instances | Unresolved links | Peak private commit (bytes) | Peak working set (bytes) |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 196,706 | 3 | 952,983,552 | 955,281,408 |
| PTU `13260598` | 230,321 | 9 | 973,496,320 | 975,523,840 |

The standalone verifier `c69801a87ad6a7a129e2af69a4473b53f408c2ba` checked
three complete system roots on each Build. Each run used the original Archive and
created no Catalog or row spool.

One retained comparison per Build verified both complete Normal tables in the same stream.
It checked physical occurrence identities, encounter order, authored values and the exact
contributing source uses and physical sources. The original Archive and Build stamps
remained stable, and both runs verified their sealed Normal frames.

| Retained Build | Contributing source uses | Contributing physical sources | Peak private commit (bytes) | Peak working set (bytes) |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 690,538 | 10,121 | 953,085,952 | 956,334,080 |
| PTU `13260598` | 910,628 | 10,685 | 973,496,320 | 989,425,664 |

## Typed location occurrences

Use `starmap::read_location_instances` for the canonical `placements.locationInstances`
rows of one physical system root. `ContainerPlacementSelection` selects the root, an
ordered Child route, or an exact route with its external descriptor steps.

See [Navigation at placed locations](catalog-location-navigation.md) for ancestor
lookup, direct markers, companion candidates and `read_navigation_targets`.

The query checks the reachable descriptor graph and same-container HCD, EntXML and
navigation companions for that root. An exact occurrence limits the materialized rows. Source
coverage still describes the selected root. Input payloads are scoped to those
descriptors and companions. Route keys, authored class names, transforms, metadata and
the companion lookup states match the producer. Inspect `coverage.is_complete()`
before interpreting empty results. The snapshot retains game markers and an empty source
inventory.

## Authored facilities

Use `equipment::with_facilities` or `with_facilities_from` for facility rows with
localization keys. To resolve Medical Bed injury labels, pass the desired languages to
`CatalogQuerySession::open` or `CatalogQuerySession::from_entry` and call
`with_facilities` on the session or its parsed view. Call `facility.surgery_names()`
on each returned facility. It returns `None` for other facility kinds. On a Medical
Bed, inspect the field state before reading a region such as `head()` or `left_arm()`.
Each region retains separate `injury()`, `major()` and `deadly()` references.
Resolve each present reference with `snapshot.game_text(reference)`.
The translation cells retain their encryption markers.
The two standalone functions request no translations. A session keeps its requested
languages even when it skips the language files. It skips them for empty selections
and when the selected component declarations rule out Medical Beds. An uncertain
declaration keeps the language lookup enabled.

The reader selects candidate Records before decoding their bodies in groups of at most
32. Each group releases its decoded trees after projection. The callback still receives
all selected rows together, so the result size also contributes to peak memory.
Select by physical Entity Record index, GUID or the entire facility dataset. A GUID retains
all admitted physical owners carrying that identifier. The result preserves the canonical
`configurations.facilities` rows in component order. The eight kinds are Seat, Medical Bed,
Cargo Grid, Logout, Outfit Hanger, Crafter, Control Panel and Transport Gateway Control Panel.
The query resolves the same authored Cargo Grid capacities as the
Catalog. When a Grid is present, the owner supplies the co-owned storage rows and any inventory
definition admitted to the capacity calculation. Check owner and dependency coverage before
caching the result. Use the typed kind to distinguish facility families. A serialized Facility
row includes all authored fields and encryption markers for that family. The Cargo Grid accessor also
provides typed capacity and its operands.

For a strong-pointer `Components` array, the SDK checks the component types
before decoding the owner. An owner with no matching component can be skipped
when the array and its target slots are readable. Ambiguous layouts and failed
checks go through the ordinary Record reader. A matching Cargo Grid still
brings its co-owned storage and the selected inventory dependency into scope.

To measure this query separately, set `P4KX_DATA_P4K` and
`P4KX_NEW_SDK_BUILD` for the installed Build. Run the ignored `real_archive`
test `real_archive_facility_sdk::installed_facilities_cold_query` in a fresh
process. For complete ordered row and marker comparison, also set
`P4KX_CATALOG_MEASUREMENT_DIR` and `P4KX_FACILITY_CATALOG_PRODUCER_REVISION`
to identify the same Build's completed Normal Full export. Run
`real_archive_facility_sdk::installed_facilities_match_retained_complete_catalog`
separately so the comparison's memory stays outside the SDK measurement.
See [localized facility checks](catalog-sdk-comparisons.md#localized-facility-checks)
for the separate measurement with translations.

## Authored inventory configurations

Use [joined item storage](catalog-inventory-storage.md#joined-item-storage) for a
single item visit with mass, occupancy, container definitions, restrictions and
all reachable Tag parents. The arithmetic helper checks volume and individual
lengths independently of the UI grid.

Use `equipment::with_inventory_configurations`, its decoded-Entry form or the equivalent
session methods to read canonical Item and Vehicle storage configurations. Choose all matching
owners, one GUID with its physical occurrences, or a physical Record index. The rows preserve
component order, authored container References and their encryption markers. The Vehicle row uses its
declared `inventoryContainerParams`; the item row retains the original item storage component.

Use `item_container_params` or `vehicle_container_params` for the typed original Reference
and `with_inventory_containers` to read the linked inventory definition. The storage query
projects its own component fields. Bounds and room associations have their own datasets.

The installed Windows AMD64 verification ran each table as a standalone cold query and compared all
four tables in one complete retained Normal Catalog stream per Build. The port, bounds and attachment
queries used `visit_item_ports`, `visit_item_bounds` and `visit_attachment_constraints`. Storage used
`with_inventory_configurations`. All four routes accounted for 1,332 canonical exclusions in LIVE
`13220821` and 1,341 in PTU `13260598`.

| Configuration | LIVE rows | PTU rows |
| --- | ---: | ---: |
| `itemPorts` | 14,024 | 14,751 |
| `itemBounds` | 25,607 | 26,417 |
| `itemAttachmentConstraints` | 23,201 | 23,977 |
| `inventoryConfigurations` | 3,506 | 3,779 |

The retained comparison verified physical owner and slot order, authored values and contributing
original provenance. It verified 5,179,572 distinct source uses in LIVE and 5,788,426 in PTU, with one contributing
physical source in each Build. Across the eight cold runs, the largest native lifetime private
commit was 1,745,113,088 bytes and the largest working set was 1,757,732,864 bytes.

| Retained Build | Peak private commit (bytes) | Peak working set (bytes) |
| --- | ---: | ---: |
| LIVE `13220821` | 1,658,818,560 | 1,672,790,016 |
| PTU `13260598` | 1,748,770,816 | 1,761,230,848 |

Both retained runs bound the original Archive and Build stamps and the sealed Normal frames from
producers `23addc5e` (LIVE) and `93d92ca2` (PTU).

## Authored interactions

For a carryable configuration, `carryable_equip()` exposes both item-port
interaction links. Its `states()` view also exposes `equipped_to_suit_state()`.
Read each `AuthoredField` separately. A null action and an unresolved target
have different meanings. No single flag establishes that a player can equip
the object. See [the interaction fields](catalog-inventory-interactions.md).

Use `equipment::interactions::with_interactions`, its decoded-Entry form or the
equivalent session methods for the canonical `configurations.interactions` table.
Select a physical Entity Record index, a GUID with all its admitted occurrences,
or the entire component family. Each row retains its original Components slot.
The typed accessors expose interactable declarations, state machines, carryable
grips and the authored kiosk flag. On kiosk rows, `support_walk_to_align_in_vr()`
returns the sourced Bool carrier. Its state distinguishes a stored value, a
missing field and invalid storage. On a carryable row, `grip_data()` retains
the ordered original grip array, hand helper references and carry dimensions.
The dimensions retain the authored Single bits. Serialize the row for the
complete original component, including authored Tag references and additional
fields. [Interaction contract](catalog-inventory-interactions.md)

Use the snapshot's protected-text lookup for reached display names. References retain
the authored target and resolution state. Use the target's physical Record index with the Tag declaration
query to read a linked Tag definition.

For an incremental read, use `visit_interactions` or
`visit_interactions_from` in the same module, or their session and parsed
methods. Each callback borrows one readable physical Record's rows, protected
text definitions and field markers. Callbacks run in physical Record order,
including readable candidates with no rows. Text markers cover the inputs reached
by that Record. A Full Catalog text row can combine contributor references from several
Records. The terminal summary reports family availability, total owner and row
counts, and full selection coverage. Stage consumer changes until the visit
returns successfully and the coverage meets the caller's requirements.

The Windows AMD64 cold runs of verifier `691a8791` read `All` directly from
each installed Archive with an empty locale selection. Both reported
`Available`, exact owner and row order, and complete selection coverage
after accounting for the verified canonical exclusions.

| Build | Owners | Rows | Peak private commit (bytes) | Peak working set (bytes) | Elapsed (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 16,747 | 30,066 | 1,091,502,080 | 1,022,038,016 | 262,359 |
| PTU `13260598` | 17,524 | 31,521 | 1,114,439,680 | 1,031,843,840 | 285,355 |

Verifier `1114c40cd222c428cc917d05e64f214835b38789` compared every interaction
row and its contributing provenance with the matching sealed Normal exports
from producer revision
`24c08bcbff2299b88eff84bf3f7e8f592760b99b`. Both comparisons used an empty
locale selection. The scoped English fixture separately checks the protected
text and its exact source uses.

| Build | Matched rows | Contributing uses | Peak private commit (bytes) | Peak working set (bytes) | Elapsed (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 30,066 | 34,120,354 | 1,091,485,696 | 1,052,872,704 | 4,837,122 |
| PTU `13260598` | 31,521 | 36,137,915 | 1,114,509,312 | 1,033,232,384 | 4,888,600 |

Both retained runs verified the frame hash and a stable Archive. These
measurements cover the dedicated interaction visitor.

## Paint compatibility

Use [Paint links](catalog-paint-links.md) to select Paints by vehicle, logo
or palette GUID and inspect the original palette slots on each row.

Family tags can make a concrete paint fit several base models and their variants.
Use the full list of compatible Ship GUIDs even when a finish has a model-specific selector.
A compatible pair alone cannot establish in-game editability or the rendered appearance.

Use `equipment::paints::read_paint_compatibility` with a physical Paint
Record index, or with a GUID when the original Paint owner is unique. The
query reads the first authored attachment type and its Paint tags. It compares
that owner with the eligible Ship Records and their effective Record and vehicle
XML ports. The result keeps the canonical `paints` row,
physical Ship positions in `ship_record_indices` and the field markers. The `i`th index identifies the original Ship Record for
`row.ship_guids[i]`, including when distinct Records share the same GUID.
`row.item_guid_origin()` carries the encryption marker for the Paint's physical Record header.
The serialized row carries that marker at `fieldOrigins["/itemGuid"]`.
`row.ship_guid_origins()` exposes the typed compatibility origins addressed by
`/shipGuids/{i}` in Rust and under `fieldOrigins` in JSON. Each origin follows
the selected Paint, Ship and effective port, including the
Tag Records and Ship attachment tags consulted for that match. The Full Catalog includes
the corresponding source-use references.

A `Found` row has complete observed inputs for this scope. A `Partial` row
contains the matches supported by the inputs read so far. The snapshot reports
incomplete owner, Ship and vehicle dependencies separately. A vehicle Record that
authors an empty modification string retains that original selector for the base
implementation. The Paint query also closes a missing explicit patch lookup when
the complete original Archive directory proves the exact attempted Entry absent
and the other XML selection evidence is complete. Failed reads and recovered
directory scopes remain incomplete.

An isolated Windows debug query selected one physical Paint and matched its one
observed fitting Ship in each Build. The test resolved the attachment and
vehicle definition selectors to their original DataForge Entry. Both results
reported `Found` and complete fleet scope. The source census reported zero
unreadable or incomplete Ship and vehicle inputs and a complete Archive
directory.

| Build | Matching ships | Incomplete vehicle Records | Peak private commit (bytes) | Peak working set (bytes) | Seconds |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 1 | 0 | 1,203,261,440 | 1,176,604,672 | 75.647 |
| PTU 13260598 | 1 | 0 | 1,228,677,120 | 1,199,923,200 | 75.721 |

The signed verifier at `5c1602209` bound both original coordinates independently
and produced the same one-row digest on both Builds.

The selected Full query with the typed link origin passed again on LIVE
`13220821` and PTU `13284307`. The same Windows debug witness binary
(SHA-256 `89d5932e805e6d1aa74ffa42223d815173afad7d6f30532debf42f25ce708462`)
preserved both addressed field origins and all 7,154 source uses in the
selected compatibility link. Of those, 7,116 were vehicle XML selectors
consulted on the path to the effective port. Both archive manifests were
unchanged during the measurements.

| Build | Peak private commit (bytes) | Peak working set (bytes) | Seconds |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 1,207,160,832 | 1,178,951,680 | 58.244 |
| PTU 13284307 | 1,232,224,256 | 1,204,961,280 | 57.972 |

Set `P4KX_DATA_P4K` and `P4KX_NEW_SDK_BUILD` for the installed source,
then run the scoped witness.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_scoped_equipment_sdk::paint_compatibility::installed_paint_compatibility_keeps_original_record_evidence -- --ignored --exact --nocapture --test-threads=1
```

### Visiting Paint compatibility

Use `equipment::paints::visit_paint_compatibility`, its decoded-Entry form or the
equivalent session method with `CatalogRecordSelection`. The visitor reads the
selected Paint operands and shares the consulted Ship and vehicle inputs
across those rows. It visits rows in canonical GUID and physical Record order,
including duplicates and Paints with no matching Ships. Each callback supplies
the Paint Record index, its canonical row and the physical Ship indices
aligned with `paint().ship_guids()`.

Stage updates until the visit returns and `is_complete()` is true. When
source coverage is incomplete the visitor can still emit rows justified by
the readable portion of the source. Its summary distinguishes an absent
selection from unavailable input. It reports coverage for Paint and Ship
Records, the Tag taxonomy, and vehicle inputs. The visit summary carries the markers and
coverage. The Full Catalog retains the contributing input references.
The exact `read_paint_compatibility` query stays available for single-owner
lookup and detects ambiguous GUIDs.

On `parsed.values_only()`, use `read_paint_compatibility` for one physical
Paint or a unique GUID. Use `visit_paint_compatibility` for a Record selection
and `visit_paint_links` for vehicle, logo or palette filters. All three retain
the original Paint and Ship positions, Tag matching, effective XML modifications
and ordered geometry slots. Each value carries `unassessed`. The fleet report
lists observed failures and is absent when selection required no fleet read.

An exact lookup with several matching Paint owners returns their indices
without choosing a row. Unreadable attachment prefixes, types or Paint tags
prevent an exact row for that owner. `failed_paint_inputs` lists the physical
Item indices affected, including rejected owners. A visit can still return a
provisional Paint with a readable type and its observed fits.

`fleet.failed_vehicles` includes the physical Ship indices of unreadable
`vehicleDefinition` or `modification` selectors. Record ports remain usable,
as do base XML ports when the modification is unreadable. Use the checked
query to establish absence, encryption status or complete compatibility.

The installed release checks use `installed_paint_visitor_matches_complete_catalog`
with a completed same-Build Normal Full Catalog and its exact
`P4KX_PAINT_VISITOR_CATALOG_PRODUCER_REVISION`. The verifier checks every Paint
row in order and validates each reported physical Paint and Ship index against
its DataForge GUID header. Use `P4KX_CATALOG_MEASUREMENT_DIR` for the measurement
and `P4KX_DATA_P4K` for the matching Archive.

For cold memory measurements on LIVE and PTU, run
`installed_paint_visitor_cold_all` in a fresh process with `P4KX_NEW_SDK_BUILD`.
The cold check runs directly against the installed Archive and requires an empty SDK inventory.

## Cargo Grid configurations

Use `equipment::with_cargo_grids`, its decoded-Entry form or the equivalent session methods with one
physical Entity Record index. The snapshot returns the Cargo Grid rows of
`configurations.facilities`, the co-owned item storage rows and the one original
`definitions.inventoryContainers` row consulted by the capacity calculation. The capacity uses the
same original operands, states and provenance as the complete Catalog. Owner and dependency coverage
are reported separately. Before caching a capacity, check its typed status and source-set
completeness as well as coverage. The original Reference and capacity status describe candidates
rejected before a dependency body read.

This query covers authored configuration and the reached inventory definition. Installed ship
totals have their own projection.

## Contract scenario progressions

Use `catalog_queries::contract_scenarios::with_contract_scenarios`, the decoded-Entry form or
the session and parsed-view methods to read the `contractScenarios` rows. Select all applicable
Records, the original Record index, or all physical owners of one GUID. The query shares the
normal Catalog projection and does not need a complete Catalog or localized strings.

The rows borrow the original DataForge and include the selected Faction's physical reputation
Reference when available. Read the encryption markers on their fields.
A scoped query opens only the selected scenario bodies and their reached compatible
Faction bodies. Completion pointers, BlueprintPool targets and periodic scenario References
retain their authored structure or target headers without opening target Records for those links.
Check selection and field coverage before interpreting an empty response.

Use `parsed.values_only().with_contract_scenarios(selection, cancel, inspect)`
for the same physical rows, tier order and reached Faction links without
field assessment. The result retains physical failures in `selection` and
reports `EvidenceStatus::Unassessed`.

## Facility placements from a Loadout

Use `equipment::read_loadout_facility_placements`, its decoded-Entry form or the equivalent
session methods with a physical Ship Record index from the same DataForge. The snapshot returns
the Loadout-kind rows of `placements.facilityInstances` for that ship, including authored Facility
and Inventory storage owners. Use each position's physical root and ordered port ordinals.
The same component can contribute an instance at several distinct positions.
Check the selected Loadout state, its coverage, and the reached configuration dependencies
before interpreting an empty result. Retain its physical position and field markers.

Use `equipment::visit_loadout_facility_placements` to read every admitted physical Ship
in canonical Loadout order. Each callback carries the original Record index, placements,
its Loadout state and dependency coverage, including for empty and unreadable Loadouts.
Each Ship is resolved once and shared configuration dependencies are reused within that owner.
Use the decoded-Entry form or the equivalent session and parsed-view methods to reuse
inputs. Check terminal coverage before committing callback output.

### Values-only facility reads

Use `parsed.values_only()` with the same physical Ship selector and cancellation
token as the checked reads. For a fleet visit, supply the token and a fallible
callback. The visitor delivers one `FacilityPlacementValues` per admitted Ship
in canonical Loadout order, including empty owners and failed resolutions.

| Read | Fleet visit | Scope |
| --- | --- | --- |
| `read_loadout_facility_placements` | `visit_loadout_facility_placements` | Loadout ports only |
| `read_facility_interior_placements` | `visit_facility_interior_placements` | Direct and attached rooms |
| `read_ship_facility_placements` | `visit_ship_facility_placements` | Loadout ports followed by rooms |
| `read_facility_interior_coverage` | — | Room declarations and findings without model helpers |

Placement results expose `rows()`, `availability` and `configuration_read_failures`.
Their `coverage` and the coverage-only result share `FacilityInteriorCoverageValues`.
Inspect `scope`, `ship_record_index`, `root_state`, `loadout_state`, `loadout_selection`,
`resolution_error`, `loadout_issues` and `room_read_failures` there. The room
`rows()` retain physical occurrences and traversal findings. Both accessors borrow
the rows to keep unassessed data separate from checked receipts. The Loadout-only
scope leaves room rows empty because it does not open rooms. The failure lists
retain unreadable Records and malformed component slots alongside any usable
siblings. A recovered directory can leave `loadout_state` unreadable for an
absent root when rooms are requested. Loadout-only reads keep it absent.

`FacilityValueSummary` reports delivered counts, fleet selection, failed
roots and owners with resolver issues. Each result carries `unassessed`
evidence even when no rows were returned. The SDK serializes root resolution
errors by kind. Only the checked view can establish dependency completeness
or supply the version 1 ship facilities response. The separate version 2
CLI report serializes `FacilityPlacementValues` with unassessed evidence.

### Checking Loadout placements

For complete-visit acceptance, run the ignored tests
`installed_all_loadout_facility_placements_cold_visit` and
`installed_all_loadout_facility_placements_match_retained_complete_catalog`
with the exact installed Build. The retained comparison also requires
`P4KX_FACILITY_LOADOUT_CATALOG_PRODUCER_REVISION` and the matching completed
Normal Catalog measurement.

The complete Loadout-kind visits match their retained Normal Full Catalogs
on LIVE `13220821` and PTU `13320575`. Each SDK memory measurement ran in
a fresh Windows AMD64 process.

| Build | Ships | Placements | Ships with incomplete coverage | Elapsed (s) | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,033 | 7,324 | 67 | 60.103 | 1,091,796,992 | 1,020,903,424 |
| PTU `13320575` | 1,043 | 7,448 | 75 | 63.861 | 1,115,324,416 | 1,030,930,432 |

The paired comparison also covered the two
[Jump tables](#jump-endpoint-inventory) in the same pass.
The independent Interior-kind fleet evidence below covers LIVE
`13220821` and PTU `13284307`.

### Installed memory measurements for Store mappings and Loadout placements

Run the ignored tests under `real_archive_scoped_equipment_sdk` in the
`p4kx-export` real-archive test target. Set `P4KX_DATA_P4K` and
`P4KX_NEW_SDK_BUILD` for the installed Archive and its expected change
number. Use the configured archive key. Set `P4KX_STORE_SLUG_SDK_RECORD`
for the selected Store parity test or `P4KX_FACILITY_SDK_RECORD` for the
physical facility Ship. The Facility producer comparison also requires an
anchored `P4KX_FACILITY_SDK_FILTER` and its complete original Record set in
`P4KX_FACILITY_SDK_SELECTED_RECORDS`. Its preflight checks that the selection
includes all reached configuration and alignment owners.

A Windows AMD64 Debug test driver built with production code `5c775c446`
opened the installed Archive in a fresh process for each query. The Store
queries were unfiltered. Each Facility query returned 13 placements for its
selected physical Ship and resolved the row origins through its scoped
source inventory.

| Build | SDK query | Peak private bytes | Peak working set bytes | Elapsed |
| --- | --- | ---: | ---: | ---: |
| LIVE `13220821` | Store mappings | 1,459,482,624 | 1,456,234,496 | 44.03 s |
| PTU `13248297` | Store mappings | 1,482,338,304 | 1,478,729,728 | 45.47 s |
| LIVE `13220821` | One Ship's Facility placements | 1,091,895,296 | 1,024,172,032 | 14.46 s |
| PTU `13248297` | One Ship's Facility placements | 1,116,172,288 | 1,034,334,208 | 14.53 s |

The host had 100,573,523,968 bytes of physical memory. Available memory
started between 62.23 and 62.31 GB and stayed above 60.75 GB. All four
processes remained below 2 GB. The largest peak leaves an estimated 15.70 GB
for the operating system and other applications on a 16 GiB host.
The complete Loadout comparison is recorded above. The P4KX refresh harness
measures the combined SDK workflow. Whole-application measurements from
external consumers are optional feedback.

### Combined ship facilities

Use `equipment::read_ship_facility_placements(archive, ship_record_index, cancel)`
for one physical ship or `visit_ship_facility_placements` for a fallible callback
per ship. Both also have decoded-entry, session and parsed-session forms.
Each query resolves the selected Loadout once and follows the declared rooms.
The snapshot carries Loadout rows first, then direct and attached SOC placements.
The ordinary Loadout query never needs this room traversal.
Serializing the snapshot produces the default [ship facilities CLI response](cli-json.md#ship-facilities).

* Iterate `row.facilities()` to obtain each `(FacilityKind, ComponentOwner)`
  link. Select `Crafter`, `ControlPanel` or `TransportGatewayControlPanel` as
  needed. Use the physical owner index and component ordinal within this Build.
* Use `loadout_position()` for port occurrences. For `interior_placement()`,
  retain the room owner, `object_container_ordinal()`, optional attachment path
  and physical SOC position. The position's container occurrence indexes the
  matching room coverage row's `containers()`. Follow `parent_ordinal` toward
  the root. `instance_guids()` yields the original `EntityCryGUID` values.
  A repeated room can reuse the same identifier. Original entity and child
  attributes retain their source markers.
* Check `snapshot.is_complete()` before treating an empty result as conclusive.
  Inspect the Loadout and configuration dependencies and each room's
  `findings()`. A positive result describes an authored placement. Runtime
  activation, variant selection and access can still differ.

For optional UI details, pass the physical owner index to
`ScreenComposer::screens_of_record` on the same DataForge. This reads only that
class's direct screen and movie references. `None` means the selector did not
identify an entity. An empty listing means no supported references were found.
Pair `listing().screens` with `inputs().screens()` in order for the field,
canvas identifier, physical target and `CanvasInput` read state. Keep
`Unreadable` and `Unproved` distinct. The CLI's `ui screens` command can also
inspect a uniquely named class and its attachments. Only rows with an empty
port belong directly to that root. See [ship facilities](catalog-ship-facilities.md).

For a readable canvas, pass its physical Record index to
`p4kx_screens::CanvasBindings::read(entry, forge, index)` on that same input.
`operations()` borrows the original slots. `linked_operation(reference)` follows a
local link after checking its owner, slot and type. The [CLI JSON guide](cli-json.md)
describes the matching `ui bindings` output, including styles and widget declarations.

For a shared style link, call `p4kx_screens::style_record_index(&forge, selector)`
and pass the physical index to `p4kx_screens::StyleBindings::read(&entry, &forge, index)`.
The returned declarations retain the original rule order and field markers. The
[shared style command](cli-json.md#shared-style-declarations) exposes the same data.
Both binding views expose `header_origins` for the physical index, GUID and Record
path. Its pointers start at the result root. The pointers in `field_origins`
start inside `declarations`.

### Interior room coverage

`read_facility_interior_coverage(archive, physicalShipIndex, cancel)` reads the
selected ship's `placements.facilityInteriorCoverage` rows. The direct ship
room declarations are read independently of the Loadout. Attached rows keep
their original ordered port path. The query reads both declaration families,
the reached room descriptor and SOC streams, and the physical DCB aliases
of observed classes. It uses no room model geometries.

The result includes Loadout, declaration and class dependency coverage.
`complete` describes the selected scope and is conservative about traversal
findings, unreadable declarations and unresolved operations. Known rows
and findings remain available with their original field sources.

### Interior facility placements

Use `equipment::read_facility_interior_placements`, its decoded-Entry form or
the equivalent session methods to read the Interior-kind rows of
`placements.facilityInstances` for a physical Ship. The query uses the canonical
room model helpers and SOC transforms. It returns direct placements before
placements reached through attached rooms. The separate coverage query avoids
opening room models when an application needs only the traversal results.

`FacilityInstance::interior_placement()` exposes the room owner, attachment
position, physical SOC coordinates, class and transforms. The instance's
configuration links retain the original physical owner identities. Check
`availability` and `coverage` before interpreting empty rows. Both row sets carry their field markers.

Use `equipment::visit_facility_interior_placements` for all admitted physical
Ships. The free function, decoded-Entry form, session and parsed session share
the same fallible callback. Each callback borrows one Ship snapshot, including
Ships with no rooms and Ships with incomplete coverage. The final summary
counts Ships, placements, room coverage rows and incomplete Ships alongside
the original Ship admission coverage. The placement and room rows retain their physical
positions and encryption markers.

Callbacks follow canonical Loadout owner order, with GUIDs compared by their
text form. Each Ship's direct rooms precede rooms reached through its attached
items. To reproduce the full Catalog's global order, emit all direct rooms in
physical Ship Record order first, then emit the attached rooms in callback
order with their original port traversal order.

For an installed coverage comparison, set `P4KX_DATA_P4K`, the normal stored
key and the expected change number in `P4KX_NEW_SDK_BUILD`. Select a physical
Record in `P4KX_FACILITY_INTERIOR_SDK_RECORD`. The ignored
`installed_facility_interior_nominate_record` test accepts a unique original path
in `P4KX_FACILITY_INTERIOR_SDK_RECORD_PATH`. Use the physical index for the
separate `installed_facility_interior_cold_query` and
`installed_facility_interior_placements_cold_query` measurements in fresh processes.
`installed_facility_interior_placements_match_retained_complete_catalog`
compares the selected Interior placements and coverage in one stream. The
retained comparisons read `P4KX_CATALOG_MEASUREMENT_DIR` and verify the nominated
producer revision from `P4KX_FACILITY_INTERIOR_CATALOG_PRODUCER_REVISION`.
The ignored `installed_all_facility_interior_placements_match_retained_complete_catalog`
test compares both datasets and their referenced physical sources for all Ships
in one stream. It reconciles the resolved Ship roots with the published Loadout
owner sequence, including published Ships with no Interior rows. The separate
`installed_all_facility_interior_placements_cold_visit`
test measures the default provenance mode with the same installed Build.

On installed LIVE `13220821`, the selected placement query verified
`AEGS_Hammerhead_GS` at physical Record index `98717`. An unoptimized native
Windows AMD64 test binary with one Rayon worker returned 18 room coverage rows,
one Interior placement, 396 contributing uses and 19 physical sources. Its
lifetime peak was 1,091,923,968 B private commit and 1,024,147,456 B working set.
The test process elapsed time was 15.657 s with the archive-free verifier
running on the same host. The binary SHA-256 was
`879b1b59a248c712fb154672b8d52ac7e7b106cdc7ef4fc16a4a2b90562cb6e7`.
The release-profile test at signed revision `4aa8bcfa2` matched those 18
coverage rows, one placement, 396 source uses and 19 physical sources against
the complete same-Build Catalog from `e59c7410f`. The test verified the
archive and retained producer receipt, then compared the two tables and their
source closure in one streamed read. Its SHA-256 was
`8bfc79fcc0227d0a419762cb12181f89ea190af6b8dfc044ad078ae6f8b2f951`.
This verification took 554.417 s with a 1,091,801,088 B private-commit peak
and a 1,039,769,600 B working-set peak. The elapsed time includes reading
the complete retained frame.

The same release verifier matched all 1,033 resolved Ship roots on that
Build, including 76 with incomplete Interior coverage. The streamed
comparison matched 4,519 coverage rows, 2,447 placements, 62,094 contributing
source uses and 944 physical sources. Elapsed time was 938.526 s, including
the retained Catalog decode. Lifetime peaks were 1,468,084,224 B private
commit and 1,352,679,424 B working set. This run establishes LIVE parity
against the nominated producer and includes the verifier overhead.

On PTU `13284307`, the same one-worker release verifier matched 1,041
resolved Ship roots against the retained Normal Full Catalog from
`eada15a2`. It verified 4,583 coverage rows, 2,414 placements, 62,232
contributing source uses and 949 physical sources. The SDK and Catalog
agreed on the 86 incompletely covered Ships. End-to-end verification took
1,074.500 s with 1,491,918,848 B lifetime private commit and 1,373,360,128 B
working set. The time includes the streamed Catalog read. The bound
producer and replay evidence are recorded in the
[PTU replay](catalog-partitioning.md#completed-ptu-13284307-replay).

Independent cold `MarkersOnly` runs visited the same owners and matched the
coverage, placement and incomplete-owner counts for both Builds. Each run
started a new Windows AMD64 process with one Rayon worker and the existing
OS page cache. The unoptimized verifier came from hosted artifact `15321699995`
at source `66c13d266`. Both installed Archive stamps were stable.

| Build | Private commit peak (B) | Working-set peak (B) | Development test time (s) |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 1,450,856,448 | 1,344,917,504 | 1,809.673 |
| PTU `13284307` | 1,473,286,144 | 1,366,691,840 | 1,713.139 |

The paired measurement receipt SHA-256 is
`b3191dd9ab02fc7edb1ba9fe43b5f44465ff49095bd28064971a3e7bba1e7fc4`.

## Installed flight configurations

Use `equipment::read_installed_configurations`, its decoded-Entry form or the equivalent
session methods with one physical Ship Record index. The query returns that vehicle's
`placements.installedConfigurations` rows for Flight Controller, IFCS and Thruster
components. The same Loadout resolver selects each original attachment and its physical
Record. Occurrences retain their distinct root and port-ordinal coordinates. The query
reads the flight configuration owners reached by that resolver and reuses a physical
owner across repeated ports. A partially readable component list retains its valid rows
and reports the unresolved original member in configuration dependency coverage.

Read `loadout_state`, `loadout_coverage`, `loadout_dependencies` and the per-owner
`configuration_dependencies` before interpreting omitted or empty rows. The
`availability` field describes the declared flight component families. Preserve the
same Build when interpreting physical identities. Compare a selected
Ship with the rows for its physical Record in the complete producer or an equivalent
scope whose Record selection includes all reached flight owners.

Use `equipment::visit_installed_configurations` for all admitted Ships in canonical
Loadout order. Each callback receives the same snapshot shape as the selected
query, with its physical Ship Record index, rows and encryption markers.
An empty resolved Loadout can return zero configuration rows with complete
coverage. A failed Loadout retains its physical owner and unreadable state.
Use the decoded-Entry form or the equivalent session and parsed-view methods
to reuse inputs. Check the final count and Ship admission coverage before
committing staged results. Cancellation or a callback error stops the visit.

Use `parsed.values_only().read_installed_configurations` for one physical Ship or
`parsed.values_only().visit_installed_configurations` for the fleet when you need
the links alone. Both preserve Loadout order, repeated positions and original
component ordinals. Check `loadout_state`, `resolution_error` and `loadout_issues`.
The lists `unreadable_configuration_headers` and `unreadable_configuration_bodies`
identify physical Records and component families, including failed reads with
recoverable siblings. The fleet summary carries Ship selection failures and
failed roots. Field origins and dependency completeness remain unassessed.
Use the checked methods when those guarantees matter.

A cold query on installed PTU `13260598` matched the twelve independently
nominated Flight rows. It completed in 14.623 s with 1,114,664,960 peak private
bytes and 1,032,646,656 peak working-set bytes. The witness retains the original
attached Record, the ordered Loadout position and the owning component.

The retained Normal Catalog from producer
`5d3d917f424657990fd775b8fae8ac843a3fd528` matched all twelve ordered rows
for the same physical Ship on PTU `13260598`, including source-use and
physical-source identities. The optimized verifier completed in
1,723.431 s with 1,114,714,112 peak private bytes and 1,048,502,272 peak
working-set bytes.

On PTU `13273298`, a Windows AMD64 verifier from signed revision
`e2ec43eef7eb6217c695102d824ce5f6b5aa09e9` checked one independently nominated
physical Ship with Full provenance and one worker. The twelve selected rows
matched in both queries. The retained comparison against the complete Normal
Catalog from `4d334e716cbc87e27525e8e095410a19103c51f5` also verified their order,
contributing source uses and physical-source identities.

| Flight verification | Elapsed s | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: |
| Cold selected-Ship query | 10.728 | 1,114,898,432 | 1,048,842,240 |
| Retained complete Catalog comparison | 1,752.497 | 1,114,927,104 | 1,032,990,720 |

On LIVE `13220821`, one replay of the complete Normal Catalog from producer
`23addc5e164f65a28a6f258302b30453b331edce` matched the 12 selected Flight rows,
all 205 Vehicle Armor rows and all 14,024 resource network link rows. The three
tables resolved 1,048,291 source uses to one physical source. The verifier
completed in 1,991.235 s with 6,538,014,720 peak private bytes and
6,376,349,696 peak working-set bytes. This measurement includes the combined
comparison and the streaming Normal replay.

For the installed checks, set `P4KX_DATA_P4K` for the original Archive,
`P4KX_NEW_SDK_BUILD` for its exact change number and
`P4KX_FLIGHT_SDK_RECORD` for the physical Ship. Choose a Ship with a complete
Loadout and an attached Flight configuration whose nonempty port-ordinal path
and original owner have complete source evidence.
The parity check also uses `P4KX_FLIGHT_SDK_FILTER` and
`P4KX_FLIGHT_SDK_SELECTED_RECORDS` to bind the exact producer scope.

```text
cargo test --locked -p p4kx-export --test real_archive real_archive_scoped_equipment_sdk::installed_configuration::installed_flight_cold_query -- --ignored --exact --test-threads=1
cargo test --locked -p p4kx-export --test real_archive real_archive_scoped_equipment_sdk::installed_configuration::installed_flight_matches_exact_scoped_normal_producer -- --ignored --exact --test-threads=1
```

For a retained complete Normal Catalog, set `P4KX_CATALOG_MEASUREMENT_DIR` to its measurement
directory and `P4KX_FLIGHT_CATALOG_PRODUCER_REVISION` to the exact producer revision. The comparison
binds the installed Archive and matches each row for the selected physical Ship in producer
order, including source-use and source identities. The combined check compares every Vehicle
Armor row in the same Catalog stream.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_scoped_equipment_sdk::installed_configuration::retained_parity::installed_flight_matches_retained_complete_catalog -- --ignored --exact --nocapture --test-threads=1
cargo test --locked -p p4kx-export --test real_archive real_archive_scoped_equipment_sdk::installed_configuration::retained_parity::installed_flight_and_vehicle_armor_match_retained_complete_catalog -- --ignored --exact --nocapture --test-threads=1
cargo test --locked -p p4kx-export --test real_archive real_archive_scoped_equipment_sdk::installed_configuration::retained_parity::installed_flight_vehicle_armor_and_resource_links_match_retained_complete_catalog -- --ignored --exact --nocapture --test-threads=1
```

### Complete Flight fleet verification

Run both fleet tests in separate processes for each installed Build. For both,
set `P4KX_DATA_P4K`, `P4KX_NEW_SDK_BUILD` and
`P4KX_FLIGHT_CATALOG_PRODUCER_REVISION`. Set
`P4KX_FLIGHT_FLEET_MARKER_RECEIPT` to a new JSON path in the private temporary
directory. The Marker test writes this receipt. Keep the same receipt and
set `P4KX_CATALOG_MEASUREMENT_DIR` to the matching completed Normal
Catalog measurement before running the Full test.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_scoped_equipment_sdk::installed_configuration::fleet_witness::installed_flight_fleet_cold_marker_visit -- --ignored --exact --nocapture --test-threads=1
cargo test --locked -p p4kx-export --test real_archive real_archive_scoped_equipment_sdk::installed_configuration::fleet_witness::installed_flight_fleet_matches_retained_complete_catalog -- --ignored --exact --nocapture --test-threads=1
```

The Full test compares the physical Ship census, ordered values and immediate
markers with the Marker receipt, then checks the original contributors against
the retained Catalog. The terminal census reports incomplete owners separately
from parity. Measure memory in the cold process independently of the retained
comparison.

A native Windows AMD64 verifier at `a5908ee05513f35c4a790b4f7ea106a8eb7e6b5c`
visited every admitted Ship with one Rayon worker and an empty application
cache. Its executable SHA-256 was
`b5f8c29863b2b226c1a03de9a920938bda92626198849acc0457ee5af1bbf274`.
Both Archive stamps remained stable. The measurements cover the cold Marker
visitor and its verification receipt. The PTU run overlapped unrelated
compiler processes, so its elapsed time describes that shared host run.

| Build | Ship owners | Placements | Incomplete owners | Elapsed (s) | Peak private commit (bytes) | Peak working set (bytes) | Minimum available host RAM (bytes) | Peak scratch (bytes) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 1,033 | 20,630 | 67 | 517.133 | 1,091,563,520 | 1,021,820,928 | 50,312,564,736 | 872 |
| PTU `13284307` | 1,041 | 20,905 | 79 | 561.211 | 1,114,730,496 | 1,031,749,632 | 39,858,872,320 | 870 |

Both processes stayed below the 2 GB query ceiling. The larger peak leaves
an estimated 16,065,138,688 bytes for the OS and other processes on a 16 GiB
system. The cold results establish the census and process footprint.
The retained Full comparison independently verifies canonical occurrence
parity and contributor coverage.

A verifier built from `a518fa0628038efc361148c29878f910ac0464a6` reused the
DataForge component probes across owners. It ran once per Build with one
Rayon worker and a stable Archive. The executable SHA-256 was
`698f46d4b32c965c1aea04accf17bd089379be79e8781936a064ca8b453f2f46`.

| Build | Elapsed (s) | Peak private commit (bytes) | Marker receipt SHA-256 |
| --- | ---: | ---: | --- |
| LIVE `13220821` | 280.140 | 1,091,465,216 | `968ef32394fb180e3d19cdb927304b93893aa532f922c29b09b054c567f979b5` |
| PTU `13284307` | 315.902 | 1,114,738,688 | `2a2c194522cc0d7f1e26f492802c1bc59567daf40acf20a9701eb1acff5dfcb4` |

Each Marker receipt was byte-identical to its baseline. The independent LIVE
processes showed 45.8% lower elapsed time. The earlier PTU measurement shares
the host with other builds, so its elapsed time is contextual. The separate
Full retained comparison covers occurrence and contributor parity.

The retained LIVE and PTU comparisons used the same a518 verifier and its
exact Marker receipt for each Build. The complete Normal Full Catalogs came
from `84e0a9ca95ca03da3cae281e24240be9377c7ea5`. Both installed Archives
stayed stable and both compressed frame hashes verified before replay.

| Build | Physical Ships | Ordered placements | Present-empty | Incomplete | Skipped leftovers | Contributing uses |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 1,033 | 20,630 | 56 | 67 | 80 | 108,961 |
| PTU 13284307 | 1,041 | 20,905 | 55 | 79 | 76 | 110,217 |

The tests matched the terminal census, ordered values and immediate
encryption markers. Each Build matched one referenced original physical
source and had zero absent or unreadable owners.

| Build | Decoded Catalog bytes | Full visit and evidence (s) | Process elapsed (s) | Peak private commit (bytes) | Peak working set (bytes) |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 95,109,379,589 | 1,177.618 | 3,271.411 | 1,091,399,680 | 1,023,107,072 |
| PTU 13284307 | 98,173,166,243 | 1,184.556 | 3,282.121 | 1,115,090,944 | 1,033,609,216 |

Both processes remained below 2,000,000,000 bytes. The receipt SHA-256
digests are `768ed7de2c51a782a2f1d8b055cc84da6802d880947b2df047614555b7935e51`
for LIVE and `10e41132f27a51a10473c91f4eb400c53ced0a35310faec1945d294950862158`
for PTU.

## Original cargo manifests

Use `catalog_queries::cargo_manifests::with_cargo_manifests` for
`definitions.cargoManifests`. The `_from` form accepts a decoded Entry from the
same Archive. Reuse `with_cargo_manifests` on a query session or parsed view. Select
all original manifests, every admitted physical occurrence of a GUID, or one
`CatalogRecordSelection::RecordIndex` in this DataForge. Equal GUIDs and paths retain
each physical Record index. The canonical table orders rows by GUID and Record index.

Typed getters expose original fill settings, ordered resource slots and allocation
bounds, ordered spawn rules, quantity algorithms and remaining authored fields.
The snapshot includes Build identity, family availability, selected Record coverage
and per-value encryption markers. Resource and entity references retain original
target identities. Query the target's own dataset to read its body. This route reads
only admitted manifest bodies and the metadata needed to resolve reached references.
Publish consumer-owned results after query success and after checking the required coverage.

## Crafting stations

Use `catalog_queries::crafting::with_crafters` to read `definitions.crafters`.
The decoded-Entry form and the session methods support All, GUID and physical Record index
selection. The query reads admitted Entity Records and their original authored crafting
component, plus the selected attachable component. It does not read localization or Loadouts.
Check Record coverage before caching a result.

Crafting station rows carry their exact original values and independently sourced array slots.
Use `crafting::read_crafter_hosts` or the decoded-Entry, session or parsed-view form for
`projections.crafterHosts` on one physical ship Record index. The same Loadout resolver
and mount projector serve both the full Catalog and this query. The query reads the selected
ship's Loadout plus relevant resolver dependencies and attached station candidates. Each physical
target is checked once. Repeated mounts retain distinct sourced positions in their original order.

On `parsed.values_only()`, use `with_crafters(selection, cancel, inspect)` for
`RecordValues` or `read_crafter_hosts(ship_record_index, cancel)` for
`CrafterHostValues`. Both retain physical selection failures and report unassessed evidence.
The host query resolves one ship, preserves the host state and groups all mount positions
by physical station. It skips resolver coverage and field attribution. Empty results cannot
certify that a ship has no station.

A present host state with an empty row list means the selected Loadout resolved. Check
`loadout_coverage`, `crafter_coverage` and the resolver dependencies before treating the list as
complete. An absent host state means the physical selection has no admitted ship. An unreadable
host state distinguishes an unreadable header or a selected ship whose Loadout could not be
produced.

For an installed Crafter witness, configure `P4KX_DATA_P4K` and
`P4KX_CRAFTER_WITNESS_BUILD` with the matching archive and expected changelist. The
station test selects one original component using metadata and a component probe.
Use the configured Archive key or set `P4KX_KEY_FILE` or `P4KX_ARCHIVE_KEY`.
Optionally set `P4KX_CRAFTER_WITNESS_STATION_INDEX` to a private exact physical index.

The positive host witness also requires `P4KX_CRAFTER_WITNESS_SHIP_INDEX` and
`P4KX_CRAFTER_WITNESS_FILTER`. It resolves the selected original Loadout and proves
the single filter selects exactly that ship and all independently reached crafter Records
before generating the filtered Catalog. If the scope cannot be expressed by a single
filter, use a current complete producer artifact for a same-Build scoped comparison.
These tests emit aggregate counts and retain no exported files.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_crafter_sdk::installed_crafter_station_matches_original_sdk_and_literal_producer -- --ignored --exact --nocapture --test-threads=1
cargo test --locked -p p4kx-export --test real_archive real_archive_crafter_sdk::installed_crafter_hosts_match_original_sdk_and_exact_filtered_producer -- --ignored --exact --nocapture --test-threads=1
```

For the cold host measurement, set `P4KX_CRAFTER_WITNESS_NOMINATION` to
an unused absolute receipt path in a private output directory. The first
test identifies an original complete Loadout with at least one Crafter
mount. `P4KX_CRAFTER_WITNESS_SHIP_INDEX` can pin a particular original host.
The second test requires that same receipt and Build and checks the
public SDK's physical mounts and empty source inventory.

```powershell
cargo test --locked -p p4kx-export --test real_archive real_archive_crafter_sdk::nomination::nominate_original_crafter_host -- --ignored --exact --nocapture --test-threads=1
cargo test --locked -p p4kx-export --test real_archive real_archive_crafter_sdk::nomination::installed_crafter_host_cold_query -- --ignored --exact --nocapture --test-threads=1
```

On PTU `13260598`, the original source nominated one mount group and one
port route. An isolated Windows AMD64 debug process checked the group in
13.068 seconds. Its peak private commit was 1,114,697,728 bytes and its peak
working set was 1,033,297,920 bytes. Exact producer parity is a separate
acceptance requirement.

### Installed Crafting Group on PTU 13320575

The Windows AMD64 verifier at `2f96f9714df44c2e7d27eacc5872292dc5a4fd8f`
matched eight SDK tables against the retained Normal Full Catalog from
producer merge `ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a`. The replay matched
946,324 contributing source uses from one physical source. It took 511.591 s
and peaked at 1,324,646,400 B private commit and 1,315,201,024 B working set.
The original Archive and retained Catalog seals matched before and after the
comparison.

Each separate `MarkersOnly` SDK query ran in a fresh native process. The
operating-system file cache was not reset. The SDK values, field markers and
coverage matched the same scopes in the Full comparison.

| Scope | Rows in canonical table order | Seconds | Peak private commit (B) | Peak working set (B) |
| --- | --- | ---: | ---: | ---: |
| Blueprints, tiers, presentation | 1,693 / 1,693 / 1,693 | 2.130 | 1,114,849,280 | 1,028,939,776 |
| Blueprint pools and weights | 221 / 221 | 0.849 | 1,114,660,864 | 1,028,542,464 |
| Reward sources | 1,124 | 14.644 | 1,114,689,536 | 1,028,317,184 |
| Crafters | 4 | 0.847 | 1,114,689,536 | 1,028,526,080 |
| Dismantle processes | 1 | 0.816 | 1,114,669,056 | 1,028,321,280 |

Every standalone query stayed below 2,000,000,000 B in both counters. The
paired-run summary SHA-256 was
`c14ffc7d1353346634114b1924e1ef777c615157881ae4b1f8edba9d3f43a164`.
The retained comparison receipt SHA-256 was
`bd24b4a5a3d8d9f6ed7b01d4713f4473582b6d4c6469a68c836102389440d01e`.

### Installed Crafting Group on LIVE 13220821

The same signed verifier matched the eight tables against the retained Normal
Full Catalog from producer merge `8e2ab5df97cf7c08bd6378606ed232930875586e`.
The replay matched 916,384 contributing source uses from one physical source.
It took 493.693 s and reached 1,287,458,816 B peak private commit and
1,280,569,344 B peak working set. The Archive stamp and retained Catalog seal
matched before and after the replay.

| Standalone `MarkersOnly` scope | Rows in canonical table order | Seconds | Peak private commit (B) | Peak working set (B) |
| --- | --- | ---: | ---: | ---: |
| Blueprints, tiers, presentation | 1,634 / 1,634 / 1,634 | 2.059 | 1,091,743,744 | 1,021,034,496 |
| Blueprint pools and weights | 176 / 176 | 0.800 | 1,091,719,168 | 1,021,038,592 |
| Reward sources | 1,056 | 13.829 | 1,091,805,184 | 1,021,042,688 |
| Crafters | 2 | 0.812 | 1,091,772,416 | 1,021,054,976 |
| Dismantle processes | 1 | 0.788 | 1,091,801,088 | 1,021,042,688 |

Each separate query ran in a fresh native process and matched the values,
field markers and coverage from the retained comparison. The largest cold
private peak across LIVE and PTU leaves 16,065,019,904 B of a nominal 16 GiB
before the OS and other applications. The LIVE paired-run summary SHA-256 was
`66a594367d92cd8b9027de7e60da39f3ebaad705fad9bcd7a76cf780c725adfa`.
The retained comparison receipt SHA-256 was
`586cc07bc265d82a7d70f1c5e9ef8e9b7e1879b48621c39396f2d08ff7a46fb8`.

## Cargo loading and shop fees

Use `equipment::cargo_globals::with_cargo_loading_globals` and
`with_shop_commodity_globals` for
`configurations.cargoLoadingGlobals` and `configurations.shopCommodityGlobals`.
Both have a decoded-Entry `_from` form and equivalent session and parsed-view methods.
Select all rows, a GUID with all its physical occurrences, or a physical Record index.
The rows use canonical GUID order with physical Record index as the tie-breaker.

Both queries share the Catalog's authored projection. Typed getters return sourced exact Float32
times, signed Int32 fees, SCU-keyed box cells and the retained original fields outside the typed
projection. Read each cell's encryption marker directly. The queries
read selected DataForge bodies without localizing values or opening Loadouts. Check availability
and coverage separately. Publish consumer-owned changes after outer query success and after
checking the required coverage. [Cargo loading contract](catalog-cargo-loading.md).

## Authored shield generators and quantum drives

Use `equipment::ship_systems::with_shield_generators` and `with_quantum_drives` for
`configurations.shieldGenerators` and `configurations.quantumDrives`. Both support
the decoded-Entry `_from` form and equivalent session and parsed-view methods.
Select a physical Item Record index, all physical Item Records with a GUID, or the
complete authored component family. The rows keep physical owner and original
component order, including multiple components on the same Item.

The SDK and Catalog use the same authored projection. Shield rows expose health,
regeneration, reserve ratios, stun and ordered resistance and absorption slots. Drive
rows expose fuel and range, standard and spline profiles, heat and boost. Each cell
keeps its original storage and encryption marker. Additional fields preserve original
members outside the typed projections. The queries use selected DataForge bodies
without opening locales or resolving installed ship loadouts. Check coverage
before caching the configurations.

For the consumer convention on quantum acceleration, see the
[quantum drive contract](catalog-quantum-drives.md).

## Authored EMP and ordnance configurations

Use `equipment::ordnance::with_emp`, `with_explosives` and
`with_missile_configurations` for the original selected Item components. Each
result retains physical Record and Components positions. The explosive and
missile tables represent distinct projections of the same physical missile
component. Missile configuration uses authored ordnance field states to retain
only genuinely unmapped additional fields.

Use `with_explosion_definitions` in the same module for independently selected
`ExplosionRecord` definitions. A reference in another dataset can provide its
physical Record index. The query preserves original null, unresolved and
unreadable reference states without materializing foreign definition bodies or
media. Every route has a decoded-Entry form and can reuse a parsed session.

Rust callers can inspect the canonical payloads directly. Match
`ExplosiveConfiguration` for the authored component variant, and read
`ExplosionDefinition::explosion_params` for an independent explosion Record.
EMP settings and missile guidance, targeting and shake expose the original
`SourcedValue` fields, including absence, null and per-value encryption markers.

To compare selected Missile and Explosive rows with the same installed
producer and original field contributors, set `P4KX_DATA_P4K` to the installed
Archive and use the normal stored key lookup.

```powershell
cargo test -p p4kx-export --test real_archive real_archive_missile_configuration::source_selected_missile_signal_families_match_original_guidance_and_targeting -- --ignored --exact --test-threads=1
```

The test selects one physical Item per original missile signal family. It
builds filtered Catalog excerpts in memory and checks each against a query
for the same Record. This verifies selected rows and their field origins.

The all-Record cold queries ran separately in fresh Windows AMD64 processes.
Missile configuration was available with 67 rows on both Builds. The Explosion
definition type was declared with no admitted rows on either Build, so its
availability was `Available` with an empty table.

| Build | Missile peak private commit (bytes) | Explosion definition peak private commit (bytes) |
| --- | ---: | ---: |
| LIVE `13220821` | 1,091,457,024 | 1,091,448,832 |
| PTU `13260598` | 1,114,476,544 | 1,114,427,392 |

The verifier was `c69801a87ad6a7a129e2af69a4473b53f408c2ba`.

One complete retained Normal Catalog comparison per Build verified both
tables in the same stream. It compared all 67 Missile rows in physical
owner order, the declared empty Explosion table, and 13,578 distinct
contributing source uses backed by one original physical source on each Build.
The Missile selection accounted for 1,160 canonical exclusions in LIVE and
1,172 in PTU.

| Build | Retained peak private commit (bytes) | Retained peak working set (bytes) |
| --- | ---: | ---: |
| LIVE `13220821` | 1,091,563,520 | 1,023,234,048 |
| PTU `13260598` | 1,114,963,968 | 1,041,694,720 |

Both comparisons retained stable Archive and Build stamps and used the
sealed Normal frames from producers `23addc5e` (LIVE) and `93d92ca2` (PTU).

## Jump drives and quantum interdiction

Use `equipment::ship_systems::with_jump_drives` and
`with_quantum_interdiction_generators` for `configurations.jumpDrives` and
`configurations.quantumInterdiction`. Select an Item Record by GUID or physical index,
or read the complete component family. Results preserve the physical owner and original
Components ordinal. Device settings, weak interaction links, and ordered visual states
use the same sourced fields as the Catalog.

Use `equipment::component_definitions::with_jump_drive_flight_tuning` for
`configurations.jumpDriveFlightTuning`. Its selection addresses the definition's own
Record. A device's `flightTuning` reference provides the target Record index, which can
be passed as `CatalogRecordSelection::RecordIndex`. The definition returns its original
ordered field arena. All three queries accept the original decoded Entry through `_from`
and are also available on the query session and parsed view. Each result reports
encryption markers and coverage. [Jump-drive definitions](catalog-jump-drives.md).
[Quantum interdiction](catalog-quantum-interdiction.md).

## Authored jump-travel configurations

See the [paired LIVE and PTU comparison](catalog-sdk-comparisons.md#installed-location-and-travel-comparisons).

Use `equipment::jump_points::with_jump_point_configurations` for the
`configurations.jumpPointConfigurations` table. It selects original Entity
Records and returns each authored `SJumpPointParams` component with its
physical Components slot and original values.

Use `equipment::component_definitions::with_global_jump_point_configurations`
for the union of global point and global tunnel-host Records, and
`with_jump_tunnel_forces` for the tunnel-force definition linked by a jump drive.
These two queries return the selected definition's original field arena.
Choose an exact physical Record index from a reference when it is available.
The Archive, decoded-Entry and parsed-session forms use the original DataForge
and report availability, selection coverage and per-value encryption markers.

Ten standalone Windows AMD64 checks ran each exact family selector in a fresh
process on LIVE 13220821 and PTU 13260598. Both Builds returned the same
family counts and complete owner and definition discovery.

| Dataset | Rows per Build |
| --- | ---: |
| `jumpPointConfigurations` | 1 |
| `globalJumpPointConfigurations` | 2 |
| `jumpDrives` | 8 |
| `jumpDriveFlightTuning` | 5 |
| `jumpTunnelForces` | 7 |

The largest observed private commit was 1,114,955,776 bytes. The largest
working set was 1,032,163,328 bytes. The Archive and Build stamps remained
stable throughout. The exact test executable SHA-256 was
`4c0431fef6a45951d3cf5e5597865f53656e6aeb0a5699ed0017dbace3cf0ccf`.

The installed comparison `installed_jump_configurations_match_one_complete_catalog`
streamed each Build's complete Normal Catalog once and checked all five tables'
availability, ordered values and contributing source uses. The LIVE and PTU
producer revisions were `23addc5e164f65a28a6f258302b30453b331edce` and
`93d92ca20bef8a8c3731339214a3301124ade7ba`, respectively. Each comparison
matched 28,359 uses from one physical source. The larger private commit was
1,151,631,360 bytes and the larger working set was 1,161,601,024 bytes.
The strict SDK ledger recognizes these five source tables.

## Recorded comparisons with the complete Catalog

The verifier at `7fcf8ee5ceb64eb2570223e320fe3da1cb0ebd9f` passed
`installed_catalog_sdk_matches_seventeen_tables_in_one_pass` for installed LIVE and PTU.
Both complete Normal Catalogs came from the packaged producer at
`300226ceeeaf522b7d9af790e8fa3698752cf575`. Each comparison bound the installed
Archive to its matching Build and streamed its stored Catalog once. It checked table availability,
ordered row values, and the source uses and physical sources referenced by those rows.

The compared configurations were `cargoLoadingGlobals`, `quantumDrives`, `radarAudio`,
`radarOptions`, `resourceNetworkParameters`, `shieldGenerators`, `shopCommodityGlobals`
and `turretHealth`. The declarations were `itemRoomAssociations`, `resourceNetworkLinks` and
`roomAssociations`. The definitions were `infractionSets`, `infractions`, `jurisdictions`,
`resourceNetworkGlobals` and `securityNetworkManifests`. The projection was
`qualityQuantizationResources`. Both Builds had an empty `infractionSets` table and two
physical sources referenced by the compared rows.

| Build | Rows compared | Source uses compared | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 15,993 | 2,016,887 | 4,399,018 | 13,502,959,616 | 12,778,622,976 |
| PTU `13248297` | 16,749 | 2,069,882 | 4,319,906 | 13,810,839,552 | 13,098,971,136 |

The SDK coverage registry accepts installed parity for the two cargo globals, the four law
definitions, `qualityQuantizationResources`, `quantumDrives`, `shieldGenerators`,
`radarOptions`, `resourceNetworkParameters`, and `resourceNetworkGlobals` through these
same-Build comparisons. The historical `turretHealth` comparison covers the row shape
used by those Builds. The current row shape includes `allowVehiclePilot`. Compare the
complete table against Normal Full from the same Build and repeat the marker query in
a fresh process. [Turret configuration](catalog-sdk-comparisons.md#turret-configuration)
[Historical Turret Health measurements](catalog-turret-health.md#historical-full-sdk-cold-measurements)

Each run used one worker. The timing and peaks cover the combined verifier and Catalog replay.
For the separate 2 GB SDK acceptance, measure each nominated query in its own cold process.

### ATLS owners and configuration parity

The LIVE `13220821` census read all nine ATLS owner bodies and found no
components that could add rows to `roomAssociations` or `itemRoomAssociations`.
The complete same-Build comparison above therefore covers both declarations
with the expanded ATLS owner selection. All nine owners had an original port
container with network-link members. The complete LIVE `13220821` comparison
covers all 14,024 `resourceNetworkLinks` rows with those owners included.

On PTU `13260598`, the [resource supply comparison](catalog-fuel-capacity.md#installed-sdk-parity)
covered all five tables before the ATLS selection expanded from four to nine owners.
The census read the five newly selected owner bodies and found no components that
could add rows to `fuelTanks`, `fuelIntakes`, `resourceContainers`, `resourceComponents`
or `resourceConnections`. The retained comparison covers all five tables.

### Store slug comparison

The installed Store slug test ran with one worker on Windows AMD64 against the matching
LIVE and PTU Archives. It queried every `/shipStoreSlugs` row, streamed the complete Normal
Catalog from producer `300226ceeeaf522b7d9af790e8fa3698752cf575`, and verified that every
ordered row agreed. The verifier was built from `65f8caf1c2d435c31242dde85d7b16367cfb6fa2`
with the comparator tests. The two executables used different build profiles.

| Build | Rows compared | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 205 | 3,641,070 | 1,511,899,136 | 1,500,471,296 |
| PTU `13248297` | 203 | 1,838,634 | 1,532,948,480 | 1,532,145,664 |

The measurements above include SDK execution and complete Catalog replay.
`installed_store_slugs_cold_unfiltered_query` ran separately for each Build in a new native
Windows AMD64 process with one worker. Each returned the full corresponding row count.

| Build | Rows | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` (earlier mapping) | 205 | 38,367 | 1,512,280,064 | 1,493,921,792 |
| PTU `13248297` | 203 | 38,613 | 1,531,928,576 | 1,514,065,920 |
| LIVE `13220821` (current mapping) | 227 | 46,036 | 1,571,835,904 | 1,558,986,752 |
| PTU `13260598` | 225 | 58,167 | 1,591,414,784 | 1,581,993,984 |

All four fresh processes stayed under 2 GB and created no scratch files.
The earlier LIVE `13220821` and PTU `13248297` cold executables had SHA-256
`07e7e6cdddec71523c305330088c4d79f7f35f2612b00690e9f9b0be245a35b5`.
The current LIVE `13220821` and PTU `13260598` cold checks used the Store SDK from
`b3c0e21abea216d676b7921c64ef6a45a2153f9b` and had SHA-256
`5273ad4eb7fb673b440cde789239af3b1c92390a1d38cb6c2d5dbf0409768475`.
The installed Archive and manifest matched before and after the standalone query.
The complete ordered Store comparison against current PTU Normal producer
`93d92ca20bef8a8c3731339214a3301124ade7ba` matched all 225 rows. The guarded
run took 4,378.194 seconds, with peaks of 1,590,845,440 bytes of private commit
and 1,579,806,720 bytes of working set. Its executable SHA-256 was
`b582efebce5f6bf1f6040e53946ea38e64dd184f1a57a1597c8f6184bbca2676`.
The current LIVE comparison matched all 227 rows alongside the pledge data.
[Store and pledge evidence](catalog.md#reviewed-store-ship-pledges)

The test `installed_mining_and_store_slugs_match_retained_complete_catalog`
shares one stream of the verified Normal Catalog for the mining consumer and the
complete ordered Store slug array. Set `P4KX_CATALOG_MEASUREMENT_DIR`,
`P4KX_STORE_SLUG_CATALOG_PRODUCER_REVISION` and `P4KX_DATA_P4K` to the matching
measurement, producer revision and installed Archive. Use the standalone cold
queries to measure each workflow's process peak.

### Radar Audio in a separate process

On Windows AMD64, `installed_radar_audio_cold_query` ran the all-Entries Radar Audio
SDK query in a new process with one worker at `8d6cab94e`. Each run returned one
configuration with 98 source uses and two physical sources. The executable SHA-256 was
`263881e9be9a6ed90779c3b89db0329df80bf6defe4b5a7259ed9e8f77b119b9`.

| Build | Elapsed ms | Peak private bytes | Peak working set bytes | Minimum host RAM available in bytes |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 3,020 | 953,016,320 | 953,585,664 | 61,809,094,656 |
| PTU `13248297` | 3,342 | 973,185,024 | 973,549,568 | 61,868,814,336 |

The test left the scratch directory empty. System-wide counters recorded 229 pages
read from disk on LIVE and 118,587 on PTU, with zero pages written in either interval.

### Mission definitions, crafting metadata, reputation and factions

The Windows AMD64 verifier compared each group's typed SDK routes with one stream
of the same Build's complete Normal Catalog. It checked availability, ordered
values, original physical Record identity and contributing source uses. The
reputation and faction comparison also checked the selected localized values
and their source contributors.

The row counts below follow these table orders.

- Mission definitions include `missionScenarios`, `missionModuleDeclarations`
  and `missionItems`.
- Crafting metadata includes `craftingGlobal`, `blueprintCategories` and
  `blueprintCategoryLists`.
- Reputation and faction data includes `factionReputations`, `reputationScopes`,
  `reputationStandings`, `reputationContexts`, `reputationPerks`,
  `reputationTriggerRecords`, `reputationTriggers`, `reputationRewardAmounts`,
  `factions` and `factionIdentities`. The LIVE `factionIdentities` declaration
  was absent.

| Group | Build | Ordered row counts | Source uses | Physical sources | Peak private bytes | Peak working set bytes |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Mission definitions | LIVE `13220821` | 15, 8, 228 | 13,989 | 1 | 1,091,522,560 | 1,022,967,808 |
| Mission definitions | PTU `13260598` | 15, 52, 263 | 21,925 | 1 | 1,114,521,600 | 1,042,501,632 |
| Crafting metadata | LIVE `13220821` | 1, 21, 1 | 324 | 1 | 1,091,538,944 | 1,031,643,136 |
| Crafting metadata | PTU `13260598` | 1, 21, 1 | 324 | 1 | 1,114,558,464 | 1,042,477,056 |
| Reputation and faction | LIVE `13220821` | 39, 46, 380, 27, 2, 3, 39, 58, 60, 0 | 40,700 | 12 | 1,445,834,752 | 1,337,544,704 |
| Reputation and faction | PTU `13260598` | 49, 46, 380, 28, 2, 3, 49, 70, 92, 14 | 47,823 | 12 | 1,495,089,152 | 1,385,889,792 |

The standalone cold measurements each ran one full route in a fresh process
with one worker and no retained Catalog. The table reports the largest
lifetime process peaks over the LIVE and PTU queries in each group.

| Group | Cold runs | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: |
| Mission definitions | 6 | 1,114,861,568 | 1,055,703,040 |
| Crafting metadata | 6 | 1,114,869,760 | 1,055,703,040 |
| Reputation and faction | 20 | 1,114,898,432 | 1,045,016,576 |

The complete Normal producer revisions were
`23addc5e164f65a28a6f258302b30453b331edce` on LIVE and
`93d92ca20bef8a8c3731339214a3301124ade7ba` on PTU. Mission definitions and
crafting metadata used the signed verifier source
`e21ded16a9b2e72ff04fef458e0daf98a17e0e4d` and executable SHA-256
`c6497b77771f5553b5cde4e04b3d5a5e9a7cea095e3c17a4a812b5590b20deee`.
Reputation and factions used signed verifier source
`6c917387ba663a8f06643d1de9fe64fcbe0d6877` and executable SHA-256
`d8be9805427c93f78fd6090e5d45e03c0fbca9d86eb6abd43c4e135eb9e52b18`.

#### Mission type and locality cold queries

The signed Windows AMD64 debug verifier `4c559e76a634a1bc906212e8e5c4b5e7c309e246`
used the public All selections, one Rayon worker, and a fresh process for
each query. The installed Archive and Build stamps stayed stable. The
operating system file cache was retained. Both result families used the
marker profile and retained zero physical source and source-use records.

| Build | Dataset | Rows | Elapsed s | Peak private bytes | Peak working set bytes |
| --- | --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | `missionLocalities` | 20 | 6.033 | 1,091,825,664 | 1,024,184,320 |
| LIVE `13220821` | `missionTypes` | 42 | 9.490 | 1,091,850,240 | 1,024,131,072 |
| PTU `13340069` | `missionLocalities` | 20 | 7.335 | 1,115,848,704 | 1,034,727,424 |
| PTU `13340069` | `missionTypes` | 42 | 9.250 | 1,115,914,240 | 1,034,731,520 |

The verifier SHA-256 was
`2c53e14aad678dfb1d8cf5e601e180ec3daddb83382cfb802cb45f58378a1f08`.
The [paired mission checks](catalog-sdk-comparisons.md#installed-mission-definitions-and-inputs)
compare both families with complete Normal Catalogs on LIVE 13220821 and PTU 13359551.

### World definitions

The retained comparison uses one Windows AMD64 worker and the complete Normal
Catalog for the same installed Build. It compares Starmap objects, types,
presets and amenities, soil definitions, soil texture sets, planet resources
and procedural planet audio in that order. The current comparison uses marker rows for
soils, soil texture sets and planet resources. It still checks exact source evidence for
the other tables in the same Catalog pass. An absent dataset remains distinct
from an available empty dataset. LIVE had no Starmap presets, soils, soil
texture sets or planet resources. Both archives had 30 Starmap object leftovers.

| Build | Ordered row counts | Source uses | Physical sources | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 2,094, 21, 0, 25, 0, 0, 0, 2 | 492,373 | 12 | 1,864,872 | 1,360,826,368 | 1,266,413,568 |
| PTU `13260598` | 2,094, 22, 3, 31, 9, 2, 24, 2 | 496,579 | 48 | 2,004,311 | 1,373,339,648 | 1,267,765,248 |

The measurements above used Full rows for all tables at verifier revision
`be4c401b02dbcb91e54396397b439108cb4c3404`.
The producer revisions were `23addc5e164f65a28a6f258302b30453b331edce` on
LIVE and `93d92ca20bef8a8c3731339214a3301124ade7ba` on PTU. The retained
frame digests and installed Archive stamps matched in both runs.

The 16 cold runs opened one route per process with verifier source
`b7863d56c089f4ed19d9fd847b20d933392b7952` and the same two installed Builds.
The largest cold private commit was 1,114,873,856 bytes and the largest
working set was 1,111,523,328 bytes. Each cold run passed the strict
2,000,000,000-byte process limit.

### Economy definitions and mission configuration

The Windows AMD64 verifier at `1114c40cd222c428cc917d05e64f214835b38789`
read installed LIVE `13220821` and PTU `13260598` with the matching complete
Normal Catalogs. The producer revisions were
`23addc5e164f65a28a6f258302b30453b331edce` on LIVE and
`93d92ca20bef8a8c3731339214a3301124ade7ba` on PTU. Each run used one worker
and a 2,000,000,000-byte process cap, preserved the Archive stamp and verified
the retained frame digest.

The economy comparison covered `manufacturers`, `commodities`,
`commodityPresentation`, `cargoManifests`, `gameplayProperties`,
`qualityDistributions` and `qualityQuantizations`. The mission visitor compared
`missionProperties` and `missionFlows` plus the original `contractTemplates`
and `missionBrokerEntries` owner arenas that those rows refer to. Counts follow
those orders.

| Group | Build | Ordered row counts | Source uses | Physical sources | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Economy definitions | LIVE | 1,237, 170, 170, 81, 29, 21, 62 | 181,145 | 12 | 1,953,847 | 1,308,413,952 | 1,219,248,128 |
| Economy definitions | PTU | 1,239, 170, 170, 81, 29, 21, 62 | 181,282 | 12 | 2,086,697 | 1,321,877,504 | 1,237,241,856 |
| Mission configuration | LIVE | 4,340, 2,925, 497, 2,428 | 6,047,646 | 1 | 2,426,895 | 1,091,637,248 | 1,023,356,928 |
| Mission configuration | PTU | 4,669, 3,039, 611, 2,428 | 6,251,579 | 1 | 2,611,972 | 1,114,521,600 | 1,064,378,368 |

The peaks cover the typed queries and the retained Catalog replay. The
verifier executable SHA-256 was
`0bc4d9a475361f84cb2a24f857bbddccdd08dcb433db6cfbe7055f362182ae3f`.

### Installed mission context query parity

The Windows AMD64 verifier at revision
`399d2d171c0cdf165f40f6048d46f17d12a0af99` compared both Builds with their
retained complete Normal Full Catalogs. It matched ordered values, dataset
availability, reached localization, source uses and physical sources.
The table reports the SDK query and retained replay together.

| Build | Retained producer | Source uses | Physical sources | Elapsed ms | Peak private bytes | Peak working-set bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | `8e2ab5df97cf7c08bd6378606ed232930875586e` | 5,425,676 | 12 | 688,586 | 3,978,260,480 | 3,914,276,864 |
| PTU `13320575` | `ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a` | 5,812,723 | 12 | 715,322 | 4,006,752,256 | 3,927,818,240 |

For each Build, five fresh processes queried the matching Archive with
`ProvenanceMode::MarkersOnly`, one worker and the normal operating-system file
cache. Each matched the value, marker and coverage digests derived from the
verified Full result. Both lifetime memory counters stayed below 2 GB. The
Archive stamp and sealed input digests matched before and after each run.

| Build | Dataset | Rows | Elapsed ms | Peak private bytes | Peak working-set bytes |
| --- | --- | ---: | ---: | ---: | ---: |
| LIVE | `definitions.contractGenerators` | 112 | 10,143 | 1,787,146,240 | 1,703,419,904 |
| LIVE | `contractScenarios` | 2 | 800 | 1,091,571,712 | 1,018,982,400 |
| LIVE | `configurations.contractTemplates` | 497 | 1,997 | 1,091,563,520 | 1,018,970,112 |
| LIVE | `configurations.missionBrokerEntries` | 2,428 | 6,115 | 1,537,916,928 | 1,523,695,616 |
| LIVE | `missionPropertySets` | 5,478 | 61,470 | 1,524,047,872 | 1,463,373,824 |
| PTU | `definitions.contractGenerators` | 130 | 11,003 | 1,834,840,064 | 1,747,210,240 |
| PTU | `contractScenarios` | 2 | 821 | 1,114,681,344 | 1,028,501,504 |
| PTU | `configurations.contractTemplates` | 612 | 2,254 | 1,114,697,728 | 1,033,805,824 |
| PTU | `configurations.missionBrokerEntries` | 2,428 | 6,298 | 1,562,148,864 | 1,547,743,232 |
| PTU | `missionPropertySets` | 5,975 | 64,470 | 1,594,695,680 | 1,531,039,744 |

The verifier executable SHA-256 was
`4e8117b4297ad8b9b96e9b085d53c2a5f1f2f7d978373a1c28b88a2f06758df0`.
The paired LIVE and PTU receipt SHA-256 was
`b8766f5f8f841ba50e84b7caa7398843933cd8bf413b4b7eac69413dc0bd93e8`.

The SDK coverage audit accepts these five routes. Each uses the
`All` selector. `missionPropertySets` comes from `with_contracts`.
The route selectors, row projectors and source schema match the measured
revision. The shared original-field index now skips rendering unused paths.
Its fixture verifies the same original facts, container spans and
reconstructed paths against the observed traversal and checks cancellation.
The memory figures apply to the pinned verifier.

### Installed Mission Owner Definition visitor parity

The Windows AMD64 verifier at `ecd4a9922d51a1d41da937e9eeebeaf28edb95c9`
used `visit_mission_owner_definitions` on LIVE `13220821` and PTU `13320575`.
It compared both typed visitor families with their same-Build complete
Normal Full Catalogs. The comparisons preserved physical owner order,
canonical row payloads and the original source-use joins. Both retained
frame digests and Archive stamps were verified before and after each run.

| Build | Contract Templates | Mission Broker Entries | Source uses | Physical sources | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 497 | 2,428 | 6,064,858 | 1 | 613,390 | 1,114,312,704 | 1,042,104,320 |
| PTU `13320575` | 612 | 2,428 | 6,270,403 | 1 | 637,880 | 1,143,349,248 | 1,058,185,216 |

The complete producer revisions were
`8e2ab5df97cf7c08bd6378606ed232930875586e` on LIVE and
`ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a` on PTU. The verifier
executable SHA-256 was
`078a3ca1b8833084bd38f2713725a4b29116c87ad8c40bc0ee110da644a3b722`.
The table reports the separate retained comparisons, including spill and
replay work.

#### Full provenance cold queries

This historical comparison used an SDK build that supported Full provenance.

Each fresh native process opened the Archive, decoded DataForge and visited
one family with Full provenance and no localized text. The verifier checked
the actual callback census and each owner's physical source inventory. The
operating-system file cache was left in place. The measure applies to these
visitor calls. The materialized `with_mission_definitions(All)` path has a
separate memory profile.

| Build | Visitor family | Owners | Excluded leftovers | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | Contract Templates | 497 | 0 | 3,935 | 1,091,534,848 | 1,018,884,096 |
| LIVE `13220821` | Mission Broker Entries | 2,428 | 156 | 19,924 | 1,091,555,328 | 1,018,867,712 |
| PTU `13320575` | Contract Templates | 612 | 0 | 4,515 | 1,114,710,016 | 1,028,161,536 |
| PTU `13320575` | Mission Broker Entries | 2,428 | 156 | 19,797 | 1,114,660,864 | 1,028,435,968 |


#### Marker-only cold queries

The Windows AMD64 verifier at `b214073e379cbc721209595a8686f6427700bb1b`
ran each visitor in a fresh process with one worker and
`ProvenanceMode::MarkersOnly`. It checked owner order, field marker shapes,
and the absence of retained source-use registries on every callback. Both
installed Archive stamps remained stable. Times include the per-owner
verification work.

| Build | Visitor family | Owners | Excluded leftovers | Elapsed ms | Peak private bytes | Peak working set bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| LIVE `13220821` | Contract Templates | 497 | 0 | 26,779 | 1,091,665,920 | 1,020,416,000 |
| LIVE `13220821` | Mission Broker Entries | 2,428 | 156 | 151,852 | 1,091,661,824 | 1,020,395,520 |
| PTU `13284307` | Contract Templates | 611 | 0 | 38,049 | 1,115,070,464 | 1,030,549,504 |
| PTU `13284307` | Mission Broker Entries | 2,428 | 156 | 122,375 | 1,114,722,304 | 1,030,291,456 |

The verifier executable SHA-256 was
`8976cd9ab07c46471e633022a99f938dcbf33b47e45a90425cede76f1b2228ba`.

### Loot and Harvest cold queries

The Windows AMD64 verifier at `56e65a9bbd0370283c0d68f1fd3346f822ea6883`
ran seven cold queries against each installed Build. The multi-config query
also covered the slot-preset projection and checked the field-origin markers
on its rows. Each run used one worker, kept the Archive stamp stable and
stayed below 2,000,000,000 bytes.

| Build | Slot preset rows | Inventory uses for multi-config and slot rows | Peak private bytes across all seven queries | Peak working set bytes across all seven queries |
| --- | ---: | ---: | ---: | ---: |
| LIVE `13220821` | 104 | 575,025 | 1,265,541,120 | 1,251,733,504 |
| PTU `13260598` | 106 | 612,834 | 1,331,302,400 | 1,317,150,720 |

### Loot and Harvest LIVE comparison

The Windows AMD64 verifier at `56e65a9bbd0370283c0d68f1fd3346f822ea6883`
compared all eight paths with the sealed LIVE `13220821` Normal Catalog
from producer `27da392284eed8c67cf58c15ea473089d6c0a20c`. The Archive stamp
stayed stable and the retained frame hash matched its measurement receipt.

| Dataset | Matched rows |
| --- | ---: |
| Hierarchical contextual data presets | 0 (Absent) |
| Sub-harvestable configurations | 118 |
| Sub-harvestable multi-config definitions | 104 |
| Loot tables | 54 |
| Loot archetypes | 34 |
| Legacy loot tables | 161 |
| Legacy loot archetypes | 233 |
| Sub-harvestable slot preset projection | 104 |

The comparison matched 688,154 contributing source uses from one physical
source. It took 3,980.811 seconds with peaks of 1,349,705,728 bytes of private
commit and 1,343,963,136 bytes of working set.

### Loot and Harvest PTU comparison

The Windows AMD64 verifier from test overlay `0fa1508a72556a978c788d9694396b7f96f19359`
ran the seven isolated cold queries and the combined readback on installed
PTU `13284307`. The query and proof code matched the owning source blobs in the
integration tree. Each process used one Rayon worker and observed a stable
Archive. The cold queries took 5.736 to 12.785 seconds, with lifetime peaks
of 1,330,765,824 bytes private commit and 1,313,624,064 bytes working set.
The cold multi-config query returned 106 slot preset rows and verified
613,494 source uses across those rows and their definitions.

The complete Normal Catalog from producer `8e2ab5df97cf7c08bd6378606ed232930875586e`
matched the following ordered rows and 742,618 contributing uses from one
physical source. The finished readback recorded five excluded Loot Table
leftovers and verified the retained frame's SHA-256 before replay.

| Dataset | Matched rows |
| --- | ---: |
| Hierarchical contextual data presets | 11 |
| Sub-harvestable configurations | 122 |
| Sub-harvestable multi-config definitions | 106 |
| Loot tables | 59 |
| Loot archetypes | 37 |
| Legacy loot tables | 161 |
| Legacy loot archetypes | 233 |
| Sub-harvestable slot preset projection | 106 |

The readback took 2,151.075 seconds with lifetime peaks of 1,427,066,880 bytes
private commit and 1,415,700,480 bytes working set. SHA-256 of the readback
receipt is `80b6f772979807d5387822e98ad9153f81388c1a747cc421131d10f7dbf0f937`.
The batch receipt SHA-256 is
`e30449beb54a5a0fc51dac8165a6b68f96542abc368383897ef9b7788ac4b527`.

### Component definition cold queries

The Windows AMD64 cold verifier ran each of five standalone SDK queries
against LIVE `13220821` and PTU `13260598`. Both Builds returned 12
damage-resistance macros, two mining-laser globals, one turret health modifier,
six consumable types and 83 consumable subtypes. The turret query completed
physical discovery on both Builds. The subtype query resolved ten public names
and ten protected effect descriptions and opened all 11 requested locales on
each Build.

| Build | Peak private bytes across the five queries | Peak working set bytes across the five queries |
| --- | ---: | ---: |
| LIVE | 1,091,608,576 | 1,038,618,624 |
| PTU | 1,114,984,448 | 1,032,249,344 |

Each run used one worker and verified a stable Archive stamp. The cold
executable was built from the test overlay with Git tree
`d245a55901713a9d4953c2b1953e015e29f93abd` over
`7f78af9a2636d137461bab9e101f8cd9bddeed65`.

### Component definition comparisons

Verifier `ac572e896cfaf9e13b27e41f4eabec9164e4c36c` compared all five definition
tables with the sealed same-Build Normal Catalogs from producer
`24c08bcbff2299b88eff84bf3f7e8f592760b99b`. Both matched 104 ordered rows and
11,105 contributing uses from 12 physical sources, including the selected
locale values. Each Archive stayed stable and its retained frame hash matched
its measurement receipt.

| Build | Retained comparison (s) | Peak private bytes | Peak working set bytes |
| --- | ---: | ---: | ---: |
| LIVE `13220821` | 4,012.130 | 1,235,394,560 | 1,134,284,800 |
| PTU `13260598` | 4,063.266 | 1,250,463,744 | 1,149,874,176 |

## Paired SDK cold reads on LIVE and a retained PTU

The paired profiles below belong to the measured revision. Current public SDK queries use markers.

Ten Windows AMD64 release-profile test processes read the installed LIVE
Archive and a retained, physically bound copy of PTU 13284307. The signed SDK
revision was `8315866bdb0d86b0646108fb37d1040b55680059` and the test binary
SHA-256 was `6628d0cb36011dca4817fc4b292efd72698ed7a0a37fe34e62bc35edbbb258ee`.
Each fresh process included Archive opening and DataForge loading. Timing
includes process startup. Windows recorded each process's lifetime private
commit and working-set peaks.

| Build | SDK scope | Seconds | Peak private bytes | Peak working-set bytes |
| --- | --- | ---: | ---: | ---: |
| LIVE `13220821` | Paint visitor, MarkersOnly | 18.045 | 1,091,883,008 | 1,021,538,304 |
| LIVE `13220821` | Paint visitor, Full | 23.294 | 1,430,712,320 | 1,390,424,064 |
| LIVE `13220821` | Flare libraries, Full | 2.340 | 953,331,712 | 955,572,224 |
| LIVE `13220821` | Medical tiers, Full | 1.030 | 1,091,911,680 | 1,021,501,440 |
| LIVE `13220821` | Generator facets, Full | 1.288 | 1,091,891,200 | 1,021,542,400 |
| PTU `13284307` | Paint visitor, MarkersOnly | 18.980 | 1,114,939,392 | 1,031,323,648 |
| PTU `13284307` | Paint visitor, Full | 25.538 | 1,461,772,288 | 1,423,122,432 |
| PTU `13284307` | Flare libraries, Full | 2.196 | 973,713,408 | 975,785,984 |
| PTU `13284307` | Medical tiers, Full | 1.063 | 1,114,902,528 | 1,031,352,320 |
| PTU `13284307` | Generator facets, Full | 1.376 | 1,114,894,336 | 1,031,364,608 |

LIVE delivered 1,098 Paint rows and PTU delivered 1,097 in each origin mode.
The Paint visitor reported identical counts for rows, matches, links and
leftovers across the two modes on each Build. Full captured 970,165
contributing uses on LIVE and 989,724 on PTU. Both Builds delivered 69 Flare
rows and one Medical tier row. The Generator facet query reported Local
Contract Generators absent on LIVE and available on PTU with 338 rows. It
returned 3,400 and 3,861 Contract Scenario Requirement rows respectively.

Both native memory counters stayed below 2,000,000,000 bytes for every
process. The largest was 1,461,772,288 private bytes for the PTU Full Paint
visitor. The matrix establishes cold resource use and the structural checks
of these SDK scopes. Same-Build Catalog row and origin comparisons are a
separate test. The PTU result applies to Build 13284307. The measurement
summary SHA-256 is
`ba105f42dbee856bc9be401ad03202073408abab0e401212afdebc784ecce9e7`.

### Medical and Flare on PTU 13320575

Fresh Windows AMD64 processes from signed SDK revision
`2f96f9714df44c2e7d27eacc5872292dc5a4fd8f` read the installed PTU Archive in
Full mode with one worker. The direct queries include Archive opening and their
required parsing.

| Scope | Rows | Source uses | Physical sources | Seconds | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Medical tiers | 1 | 2,747 | 1 | 1.136 | 1,115,029,504 | 1,031,073,792 |
| Flare libraries | 69 | 436,194 | 124 | 2.206 | 973,869,056 | 976,003,072 |

Both direct queries stayed below 2 GB private commit and wrote no worker scratch
files. The Flare query selected all 69 entries and skipped none. The minimum
available physical memory was 45,026,205,696 B for Medical and 44,417,773,568 B
for Flare.

The joint comparison matched `/definitions/medicalItemTierConfigs` and
`/definitions/flareLibraries` against the complete Normal Full Catalog on the
same Build. It checked the 70 rows, 438,073 source references and 125 physical
sources. The comparison used the packaged producer merge
`ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a` and the retained frame SHA-256
`82d8f89ac35cee7fddd2254b1a4b036a3f40c5a3ae58f2299d9ccea0d90a2fc9`.
The comparison took 660.164 s and peaked at 4,048,646,144 B private commit. That
process included the full-frame decoder. The individual SDK measurements are in
the table above. Archive and retained-frame identity were verified around the
comparison.

The measurement summary SHA-256 is
`9a0ab20f7975e2524ab0260e9315b9fac85367d992df2d4721c8f17af8ab0a4c`.
### Medical and Flare on LIVE 13220821

The same signed SDK revision completed both isolated Full queries on installed
LIVE. Each process opened the Archive, returned the complete selected table and
wrote no worker scratch files.

| Scope | Rows | Source uses | Physical sources | Seconds | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Medical tiers | 1 | 2,747 | 1 | 1.405 | 1,091,883,008 | 1,038,278,656 |
| Flare libraries | 69 | 434,588 | 124 | 2.064 | 953,180,160 | 954,904,576 |

Both SDK processes stayed below 2 GB private commit. Minimum available physical
memory was 61,466,320,896 B for Medical and 61,332,770,816 B for Flare.

The combined comparison matched both tables against the independently read-back
Normal Full Catalog from producer merge
`8e2ab5df97cf7c08bd6378606ed232930875586e` for the same LIVE Build. It checked the
ordered rows, availability and contributing origin ledger for 70 rows, 436,467
uses and 125 physical sources. The compressed frame SHA-256
`447f8805ca5fdefafa5ef0b6f9af74bf4c7d21db60874fe50880c9cf5c88e0041` matched before
and after the comparison. The process included the frame decoder, took 757.036 s
and peaked at 4,025,368,576 B private commit and 3,927,986,176 B working set.
Minimum available physical memory was 56,514,949,120 B.

The comparison receipt SHA-256 is
`ece586b13a9357708d12e3fd978eb32c30a286e15b1ebbd0e71fdcae2aa53383` and the paired
measurement summary SHA-256 is
`6577ba894d7cd3bf9e58daf150b5087c3e5dd17c0af867af540b7f891337b395`.
This evidence covers both SDK routes on LIVE and PTU. The current paired producer
measurement remains tracked in
[Catalog partitioning](catalog-partitioning.md#paired-producer-measurements-on-live-13220821-and-ptu-13359551).

### Mission inputs on PTU 13320575

Fresh Windows AMD64 processes from signed SDK revision
`2f96f9714df44c2e7d27eacc5872292dc5a4fd8f` read the installed PTU Archive in
Full mode with one worker. Elapsed time includes opening the Archive.

| SDK scope | Seconds | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: |
| Mission location templates | 5.922 | 1,756,311,552 | 1,731,227,648 |
| Local generators and scenario requirements | 1.239 | 1,114,697,728 | 1,028,747,264 |

The location query returned 2,101 rows and agreed with the independent
12-skipped-owner census. The generator facet query returned 339 local
generators and 3,863 scenario requirements. Both processes stayed below 2 GB.
The cold receipt SHA-256 digests are
`992426c75c2d88fca12576d9a1bd4f55bee16f3af73de17cb028241ac46bd7b1` and
`b80445b89645f7dea3db8694359bfb3d693036fe8d6f1e17148e5768899aafcc` respectively.

The retained comparison matched `/missionLocationTemplates`,
`/configurations/localContractGenerators` and
`/declarations/contractScenarioRequirements` against the complete Normal Full
Catalog from packaged producer merge `ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a`.
It compared the ordered rows, availability, linked text scope and 1,691,702
contributing uses from 12 physical sources. The process included the complete
frame decoder. It took 694.953 s and peaked at 10,082,500,608 B private commit
and 9,680,773,120 B working set. Its minimum available physical memory was
25,316,253,696 B. The encoded frame identity matched before and after the
comparison.

The retained comparison receipt SHA-256 is
`37c0a560e833596e1f5dcf3f85c9c95a498ca602eca50e41443933a16ccd60f8`.

### Mission inputs on LIVE 13220821

The same signed `2f96f9714df44c2e7d27eacc5872292dc5a4fd8f` verifier
completed both isolated Full SDK queries on installed LIVE `13220821`.

| SDK scope | Seconds | Peak private bytes | Peak working-set bytes | Minimum free physical bytes | Process write bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Mission location templates | 7.786 | 1,800,302,592 | 1,776,680,960 | 38,345,371,648 | 315 |
| Local generators and scenario requirements | 1.304 | 1,091,497,984 | 1,019,445,248 | 40,310,829,056 | 467 |

The location query returned 2,093 rows and matched the independent census
of 12 skipped owners. The facet query returned the local generator table
as `Absent` with zero rows and the scenario requirement table as `Available`
with 3,400 rows. The cold receipt SHA-256 digests are
`007a3deeb33cb08861d57f8dc7b6a99d12f3af2740aa2f48def0a9746abc2957` and
`c5ca8c898646477be27ac5997e49ac76582d79e93b3ef4c64f0e2a207fdbd903`.
The largest cold private peak across both Builds leaves 15,379,566,592 B
of a nominal 16 GiB before the OS and other applications.

The retained comparison used the sealed, independently read-back Normal
Full Catalog for the same LIVE Build from producer merge
`8e2ab5df97cf7c08bd6378606ed232930875586e`. It matched all three datasets,
including the observed `Absent` state, ordered rows, linked text scope and
1,825,418 contributing uses from 12 physical sources. The process included
the complete frame decoder. It took 707.604 s and peaked at 10,909,106,176 B
private commit and 10,481,025,024 B working set. Its minimum free physical
memory was 26,333,634,560 B. The encoded frame SHA-256
`447f8805ca5fdefafa5ef0b6f9af74bf4c7d21db60874fe50880c9cf5c88e0041`
matched before and after the comparison.

The retained comparison receipt SHA-256 is
`d6114e352106c57ef496e89ae08c14f55583dc358106c6df04ba2876991c07e4`.
The SDK coverage registry accepts the three mission input routes from this
paired evidence. The current paired producer measurement remains tracked
in [Catalog partitioning](catalog-partitioning.md#paired-producer-measurements-on-live-13220821-and-ptu-13359551).

## Verify dataset coverage

The SDK coverage audit checks canonical dataset boundaries against calls to the public typed
queries. It compares the generated row schemas with the corresponding Catalog schemas. A route
with partial selection or missing parity evidence fails the audit.

The strict audit runs in the schema suite. Run it on its own with the following command.

```text
cargo test --locked -p p4kx-export --test catalog_schema dataset_ownership::sdk_dataset_coverage::every_catalog_v3_dataset_has_a_verified_sdk_query -- --exact
```

The audit names any dataset with an absent witness or outstanding evidence.
It checks schema boundaries, typed row shapes and whether each route has recorded acceptance.
The [installed comparisons](catalog-sdk-comparisons.md) independently verify complete selection,
same-Build parity and process memory.
Reproduce the
[installed comparisons](catalog-sdk-comparisons.md) separately to verify
the underlying receipts and memory limits.

The [installed location checks](catalog-sdk-comparisons.md#installed-location-results)
cover both `/placements/locationInstances` and `/placements/locationPhysicsGrids`.
The [facility comparison](catalog-sdk-comparisons.md#installed-facility-results)
covers `/configurations/facilities` on the same two Builds.
The [mission comparisons](catalog-sdk-comparisons.md#installed-mission-definitions-and-inputs)
also cover `/definitions/missionLocalities` and `/definitions/missionTypes`.
The [batch and individual reads](catalog-sdk-comparisons.md#batch-and-individual-mission-location-reads)
cover `/contractLocationQueries` in physical owner order.
Run the strict audit above to identify the outstanding paths for a given tree.

### Earlier coverage measurements

The Windows AMD64 audit used Rust 1.100.0 and passed all 123 ordinary schema
tests. The strict test identified 66 routes with outstanding acceptance. The
paired comparison removed exactly `/placements/jumpEndpoints`,
`/projections/jumpConnections` and `/placements/facilityInstances` from the
69-route report. That audit receipt SHA-256 is
`822ef419537efa684a18f7bce0187eff7b5daeb0ccb695e501b98801afa447df`.
Paired LIVE and PTU evidence also covers
[Entity Tags](#original-entity-tag-declarations), [Loot and Harvest](#loot-and-harvest-ptu-comparison)
and the [complete Flight fleet](#complete-flight-fleet-verification).

The Windows AMD64 audit passed all 123 ordinary schema tests. Its strict
report lists 43 pending acceptance routes with a registered query witness
for each. That set excludes the five [installed mission routes](#installed-mission-context-query-parity)
and the eight [installed Crafting routes](#installed-crafting-group-on-ptu-13320575).
The ordinary and strict log SHA-256 values were
`27a27fdbd5a223be51eb359f1c880b0a3626cd17614b30313b010898c8b0b2fc` and
`affa7f64e09402bc4a932474f53b084a37e887228b90cc95e4d11e00f16ab1ff`.
The direct Crafting readers were unchanged since the signed verifier.
A separate regression matched the facts, paths and container events of the
current common index traversal against its observed form. Its log SHA-256
was `0db18dd7c697b0de053b172579bb30611f66810a3e718c18f8df2bd2e8e4acfb`.

| Catalog boundary | Pending routes in the 43-route audit |
| --- | ---: |
| Definitions | 10 |
| Configurations | 4 |
| Declarations | 1 |
| Placements | 6 |
| Projections | 8 |
| Texts | 2 |
| Standalone top-level datasets, including provenance | 12 |

The marker-only audit at the `10ca53733` package candidate passed 132 ordinary
schema tests. The strict check with the evidenced Harvestable Locations route
reports 38 pending acceptance routes. Its log SHA-256 is
`be0c8e75a93a59f14c08e085ff077c6ebea7818f154ca0a25f827c2c4bd5ec02`.
Run the strict test for the outstanding evidence at the revision under test.

The Harvestable Locations route has same-Build Normal Catalog parity on LIVE
`13220821` and PTU `13248297`. The later marker-only refresh on LIVE `13220821`
and PTU `13329268` also exercised `read_mining_locations`, including its
logical rows and physical occurrences. The SDK and observer peaked together
at 1,966,325,760 B.
[Installed parity](#measure-a-local-mining-cache) and
[marker-only refresh measurement](catalog-partitioning.md#system-memory-acceptance)
record the builds, executable digests and limits.
[Facility Interior verification](#interior-facility-placements) records
all-owner comparison and cold evidence on both nominated Builds.
