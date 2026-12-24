# Location inventories

Use `p4kx_export::catalog_queries::starmap::with_location_inventories` to read
`LandingZoneInventory` declarations directly from DataForge. This query needs no
localization files, shop scan, placement traversal or catalog export.

The standard catalog exposes the same declarations in `placements.locationInventories`.
Read `locations` in order and keep the original `impoundLocation` flag on each slot.
Only `locationRedirects` declares an explicit link to another inventory. An empty list
leaves the destination unspecified.

A registration identifies an inventory location declared by the game. Actual player access,
freight elevator availability, deposits, withdrawals and account contents require separate
evidence. A shared container configuration describes storage settings. Several places can use
the same settings while keeping separate contents.

## Read the declarations

```rust
use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability};
use p4kx_export::catalog_queries::starmap::with_location_inventories;
use p4kx_extraction::Archive;

fn registration_count(archive: &Archive) -> Result<Option<usize>, CatalogError> {
    with_location_inventories(archive, CatalogRecordSelection::All, None, |snapshot| {
        if !matches!(snapshot.availability(), DatasetAvailability::Available)
            || snapshot.coverage() != &CatalogRecordCoverage::default()
        {
            return None;
        }
        snapshot.rows().iter().try_fold(0, |count, row| {
            Some(count + row.locations().value()?.len())
        })
    })
}
```

This example counts physical array slots, including duplicates. It returns `None` if the
family, coverage or an array cannot establish that count. Inspect individual cells for the
contents of each slot.

Use `with_location_inventories_from` with a decoded `DataForgeEntry` from the same Archive.
For several queries use `CatalogQuerySession::with_location_inventories` or call
`session.parsed(cancel)?` once and reuse `ParsedCatalogQueries::with_location_inventories`.
Each callback borrows source data for its duration. Copy the fields needed by the caller
and publish them only after the outer result succeeds. Cancellation or an Archive change
can invalidate the read even after the callback runs.

For a local preview use
`parsed.values_only().with_location_inventories(selection, cancel, inspect)`.
`LocationInventoryValues` preserves the requested `scope`, `build`,
`availability` and ordered `rows`. Use `selection` to inspect unreadable
headers and bodies. The preview keeps the same `location_index()` lookups,
including conflicts, cycles and incomplete routes. Its `evidence` is
`unassessed`. Use the checked query for encryption markers and field coverage.

## Preserve physical identity

`CatalogRecordSelection::{All, Guid, RecordIndex}` selects declaring Records by exact type
at any path. A GUID selection retains every matching physical owner. Rows sort by textual
GUID and then by physical Record index. To select registrations for a particular place,
inspect their `location` links across the selected owners.

| Original field | SDK getter | Meaning |
| --- | --- | --- |
| Owner identity | `header()` | Canonical physical Record identity, including GUID, index and path |
| `containerParams` | `container_params()` | Reference to the configured `InventoryContainer` |
| `locations[]` | `locations()` | Ordered `InventoryLocation` slots |
| `location` | `location()` | Registered `StarMapObject` |
| `visibleToPlayer` | `visible_to_player()` | Visibility on this registration, independent of map visibility |
| `lawful` | `lawful()` | Authored lawful flag |
| `impoundLocation` | `impound_location()` | Authored impound flag |
| `locationRedirects[]` | `location_redirects()` | Ordered `LandingZoneInventoryRedirect` slots |
| `location` → `inventoryLocation` | `location()` → `inventory_location()` | Explicit source and destination Starmap references |

Keep the Archive and Build identity, owner Record index, array name and zero-based slot
index together. Obtain the Build from `snapshot.build()` when available. Physical indices
belong to that input. Preserve repeated locations and any differing flags. To attach names
or map attributes, join resolved target indices in the same input to
[`with_starmap_definitions`](catalog-starmap-definitions.md) with the Objects family. Its
path selection can omit a target. Keep the registration even when that join has no match.

## Interpret missing values

- `availability()` describes the declared family. An empty selection can still be available.
- `coverage()` identifies unreadable headers, unreadable selected bodies and owners with
  projection errors. Check each `SourcedValue` as well. An absent array, an explicit empty
  array, a null reference, an unreadable slot and a false flag have different meanings.
- A present reference carries its own resolution status. Preserve dangling or wrong-type
  references and their original GUID. Only a resolved target establishes a physical join.
- The query retains encryption markers, including unknown evidence. Its marker-only
  `source_inventory()` contains no physical source or use lists.
- A missing redirect leaves runtime sharing open. Matching names, suffixes, positions,
  kiosks and container configurations cannot establish common storage. Keep independent
  gameplay observations separate from the declared links.

## Follow explicit storage redirects

Call `owner.location_index()` once per physical declaration. Reuse the borrowed
index for all access GUIDs on that owner. `registration_slots(guid)` and
`redirect_slots(guid)` yield zero-based ordinals into the original arrays.
They preserve repeated entries and provide access to the original markers.
A GUID can occur in more than one declaration. Compare those declarations
before choosing a cross-owner grouping.

| `index.resolve(guid)` | Meaning within this declaration |
| --- | --- |
| `NoRedirect` | A registered location has no explicit outgoing link. Shared storage remains possible. |
| `Redirected { destination, hops }` | The chain ends at a registered location. The borrowed final reference identifies that physical Starmap Record. Its markers describe the selected link alone. |
| `NotRegistered(at)` | The input or a referenced location lacks a registration here. |
| `Incomplete(at)` | A required slot or target could not be identified. An unreadable source can affect every route on this owner. |
| `Conflict(at)` | Physical registrations or outgoing targets disagree. |
| `Cycle(at)` | Following links returned to an earlier location. |

Repeated edges with the same physical destination count as one hop.
No shared container configuration, common name, missing map position or
matching visibility flag creates an edge. Keep observations of actual
deposits, withdrawals and shared storage separate. See the
[storage evidence](catalog-starmap-definitions.md#player-storage-at-starmap-locations)
for examples.

## Freight elevator messages

Use localization for the labels an Archive can display. Keep the lookup keyed
by Build, original key and requested languages. A progress label cannot tell
whether a particular transfer ran or whether its items were accepted.

For a known key, set `$key` to its original spelling and run the following in
PowerShell. Choose languages present in `loc languages`. Omit `--fallback` to
check one language in isolation.

```powershell
p4kx loc get Data.p4k $key --lang de --fallback en --json
```

Read `status`, `text_language`, `text` and
`fieldOrigins["/text"].containsEncryptedSource`. A missing key still yields
JSON and exits with code 2. An unavailable language also exits with code 2
and reports an input error. See the [CLI JSON contract](cli-json.md).

For repeated lookups, index the requested languages once. This example
discovers English elevator keys and asks for German with English fallback.
To discover keys unique to other languages, also iterate those languages.
A caller that already knows its keys can skip discovery.

```rust
use p4kx_extraction::{Archive, Language, LocalizationSet};

fn messages(archive: &Archive) -> Result<(), Box<dyn std::error::Error>> {
    let (en, de) = (Language::English, Language::German);
    let set = LocalizationSet::read(archive, &[de, en])?;
    let index = set.lookup_index()?;
    let english = index.texts().ini(en).ok_or("English is unavailable")?;
    for (key, _) in english.iter() {
        if key.get(..PREFIX.len()).is_some_and(|s| s.eq_ignore_ascii_case(PREFIX)) {
            let row = index.lookup(key, de, Some(en))?;
            println!("{}", serde_json::to_string(&row)?);
        }
    }
    Ok(())
}

const PREFIX: &str = "FreightElevator_";
```

`row.lookup` keeps the stored text and actual language. Serialization
decodes line breaks and uses the same JSON as `loc get`. The marker includes
a failed preferred lookup when the fallback supplied the text. An unused
fallback contributes no marker. Use `set.notes(index.texts())` for parse
diagnostics. Treat the returned strings as game text.

## Separate evidence for storage and transfers

| Question | Evidence to retain |
| --- | --- |
| Is the location registered? | Keep each physical `locations` slot and its flags. |
| Where does storage redirect? | Follow the explicit links above. Record observed sharing separately. |
| What capacity is configured? | Follow the resolved `container_params()` reference by `target_record_index()` to `equipment::with_inventory_containers` on the same input. Inspect `inventory_type()` and preserve the [capacity unit](catalog-inventory-storage.md). |
| Can players use an elevator? | Track deposits and withdrawals separately for the tested Build and access point. Leave unverified operations unknown. |
| How many loose items or simultaneous transfers are allowed? | Require a value, unit and scope for each limit. Leave an unknown limit unset. Storage volume, grid dimensions and error labels cannot establish these counts. |

To inspect the original links in the CLI, export the declaration Records,
then export the container at the path in `containerParams`. In PowerShell,
set `$containerPath` to that exact path. Use separate output directories.

```powershell
p4kx dcb export Data.p4k --filter '*inventorycontainers/*landingzoneinventory*' --format ndjson --out registrations
p4kx dcb export Data.p4k --filter $containerPath --format ndjson --out containers
```

The first filter is a path shortcut. Use the SDK type selection for a census
across arbitrary paths. Check the export summaries and match the target GUID
before interpreting `inventoryType.capacity` on a closed container.
