# Inventory storage and item bounds

The schema v3 catalog exposes the authored storage definition, each physical owner that selects it,
and the original item bounds. Each stored datum uses a sourced value cell, including the archive
encryption marker and the original DataForge receipt.

| Dataset | Original owner and fields |
| --- | --- |
| `definitions.inventoryContainers` | Each selected physical `InventoryContainer` Record, with its excluded type/subtype filters, `interiorDimensions` and concrete `inventoryType`. |
| `configurations.inventoryConfigurations` | Item storage from `SCItemInventoryContainerComponentParams`, including `containerParams`, both interaction WeakPointers, `canAutoStoreRestrictedItems` and additional original members. Vehicle storage retains `VehicleComponentParams.inventoryContainerParams`. |
| `configurations.itemBounds` | `AttachDef` stores the item occupancy amount, dimensions, local lower and upper vectors, optional UI override and fixed UI grid. Separate rows retain `VehicleComponentParams.maxBoundingBoxSize` and `SEntityComponentObjectMetadataParams.hasLocalBounds`. |

Container definitions use exact Record types for selection across DataForge folders. Within the
identified build, join a present storage reference's `targetRecordIndex.value` to the definition's
`recordIndex.value` and verify the GUID. A reference can identify an original Record omitted by
the requested catalog filter. The cell retains the authored GUID and distinguishes a dangling
or unexpected target type from a null or absent Reference. Configuration row identity includes
`ownerRecordIndex` and the original `componentOrdinal`. Repeated components retain separate
positions. Assembly placements are a separate relation. [Interaction declarations](catalog-inventory-interactions.md)
retain the physical targets of the storage component's interaction links.

Open storage retains the authored grid cell unit and amount, minimum and maximum item vectors,
external flag, grid offset, destruction parameters and ordered item-type filters. The subtype
arrays carry one sourced enum label per original slot, retaining order and duplicates. Closed
capacity and item occupancy volume retain the concrete cargo unit. The known
amount fields are `standardCargoUnits` in SCU, `centiSCU` in hundredths and `microSCU` in
millionths. Open grid sizes retain authored integer centimetres or metres. Unknown variants
preserve the concrete source type and original members.

Vector members keep the original x/y/z order and IEEE-754 Single bits. The UI grid uses x/y.
The coordinates describe the authoring definition's dimensions, offsets or local bounds.
Zero, signed zero and non-finite bits remain distinguishable; the finite projection is null
for a non-finite original. Stored volume is independent of vector dimensions. The existing
ShipBase cargo calculation retains its existing numeric and geometry rules.

## Joined item storage

```powershell
p4kx catalog item-storage Data.p4k --record-index 17 --json
p4kx catalog item-storage Data.p4k --json > storage.json
```

Use `--guid` for all physical records sharing one GUID. Selection follows the
same item policy as `visit_item_definitions`. The CLI stages JSON on disk
until the last archive check succeeds. Reserve space for the response.
`--json` selects compact output. By default the query returns markers.
Pass `--provenance values-only` for unassessed storage rows and physical
selection diagnostics.

In Rust, `catalog_queries::equipment::visit_item_storage` accepts an Archive,
an `ItemDefinitionSelection`, an optional cancellation token and a fallible
callback over `&ItemStorageRow`. The decoded-entry form is
`visit_item_storage_from`. Both session types expose `visit_item_storage`.
The reader indexes container definitions and original Tag edges once, then
projects each selected item from one physical Record. Copy just the values
needed beyond the callback. Check `ItemStorageSummary` before publishing a
cache. The default [CLI response](cli-json.md#item-storage) serializes those
rows and that summary. Version 2 uses `parsed.values_only().visit_item_storage`
and an `ItemStorageValueSummary` without field coverage.

### Joining storage and tags

* Read `item.source` for the original identity. Preserve physical indices
  alongside GUIDs. Repeated component declarations retain their ordinals.
* `item.components` separates mass, attachment occupancy and storage.
  `containers` follows only the storage components in that same order.
  A null slot retains the original reference on its component, including
  dangling and incompatible targets. Each match requires both the resolved
  physical index and the original GUID. A container can be referenced by
  several items.
* `item.tags` holds direct entity references. Attachment fit strings stay
  separate. For each direct Tag follow every `hierarchy[].parents` edge by
  owner GUID and index, retaining child ordinals. Reverse the collected name
  segments to display each path. `roots` lists explicit database memberships.
  A parent can itself be listed. Multiple parents, repeated slots and cycles
  survive. Stop a walk when the current branch revisits a physical record.
  The graph stores a node once per item to avoid enumerating a potentially
  exponential number of paths.
  `row.visit_tag_paths(cancel, callback)` streams those paths on demand
  from direct assignment to ancestor. The callback receives a `StoragePathEnd`
  and the node slice. A listed root can also have parents. Cycles end on
  the repeated node. Unlisted roots and unresolved references remain distinct.
  Return an error to enforce a caller-defined path budget.
* Preserve positive and negative branches independently. A direct assignment
  to a child can also imply membership under an ancestor. An ancestry match
  alone establishes neither drop eligibility nor a probability. Inspect
  active pool filters and rarity declarations separately. Check the summary
  for missing inputs and unresolved edges before inferring absence.

### Checking an empty container

Keep `StorageOccupancy::footprint()` for each independently stored piece
and `InventoryContainerDefinition::storage_space()` for the selected
container. Call `space.check(&pieces, StorageOrientation::Fixed)` or opt
into `QuarterTurns` to allow axis permutations. Supply integrated pieces
once. Include separate layers only when stored separately.

The check compares the sum of stored volumes in micro-SCU and each piece's
physical dimensions against the interior. UI overrides never enter the
calculation. Unknown units, non-finite values, nonpositive dimensions and
missing links cannot establish a fit. Explicit zero volume remains zero.
The comparison uses the original numeric values without display rounding.

`volume` and `dimensions` report independent results. `arithmetic()`
returns `Exceeded` for a known excess even if another input is missing.
A readable closed policy with an empty exclusion list and two successful
comparisons yields `Within`. Other cases remain `Unknown` unless an excess
is proven. Treat an unresolved container as unknown before calling the
helper. Review open-grid rules, nonempty filters, automatic storage rules,
actual free space, simultaneous packing and permitted rotations separately.
For example, a 52-litre set leaves 2 litres in a 54-litre container.
A separate 7-litre layer takes the total to 59 litres and exceeds capacity.

### Storage values and encryption markers

Each measurement and comparison is a `StorageField`. Read the scalar with
`piece.volume_micro_scu.value()` or `check.volume.value()` when migrating
from direct field reads. Use `.contains_encrypted_source()` on the same
field. `check.arithmetic_field()` also returns the marker for the combined
decision. A volume excess decides that result before dimensions or policy
are needed. A positive decision needs both comparisons and the policy.

The JSON scalar keys stay unchanged. The sibling `fieldOrigins` map
addresses each field by JSON Pointer. A present vector also has an entry
per axis. All three lengths must be usable to emit any axis. An encrypted
input yields `true`, even if the numeric result is absent. Complete plain
input yields `false`. Otherwise the marker is `null`. Use
`StorageFootprint::from_measurements` and `StorageSpace::from_measurements`
for caller values with unknown origins. Keep the original visit rows when
you need the source units or the reason a measurement is unavailable.

### Complete item storage visit

One Windows x64 run of the unoptimized development CLI against PTU
13340069 took 102.47 s including output. Private memory peaked at
1,116,979,200 bytes in samples taken every 40 ms. The process peak
working set was 1,040,822,272 bytes. Compact JSON occupied 542,741,526
bytes. These are observations from one run. The measured executable's
SHA-256 was `2c1d81f148769b412e03d7f3d67fa04551990544a8bee3ab56a3b00d8e87fb6b`.

To repeat, build the CLI in the development profile. Run the command
below in a new process with marker defaults, no selector and a private
output directory. Allow disk space for both staging and the final file.
Record elapsed time through stdout completion. For the same sampling
method, refresh the Windows process every 40 ms and take the maxima
of `PrivateMemorySize64` and `PeakWorkingSet64`. Parse separately so
the consumer's allocations stay outside the measured process.

```powershell
# PowerShell 7.4 or newer preserves native stdout bytes on redirection.
p4kx catalog item-storage Data.p4k --json > storage.json
if ($LASTEXITCODE -ne 0) { throw 'Item storage query failed' }
```

Stream `rows` and compare its length with `summary.items.rowCount`.
The observed 24,513 rows had unique `item.source.recordIndex.value`
values. The item coverage reported 1,173 skipped leftovers. Item,
container and Tag coverage reported no unreadable headers or bodies.
Check each of the following independently.

* Count `containsEncryptedSource` occurrences within rows. All rows
  carried markers, 5,142,049 occurrences in total. The check found
  neither `sourceUsesRefs` nor `sourceSetComplete` in any row.
* Zip components of kind `container` with `containers`, requiring
  equal lengths. Of 2,747 slots, 2,738 resolved. Of the nine null slots,
  eight retained a dangling reference and one an explicit null.
* Count rows with a nonempty `hierarchy` and sum nodes with `direct`
  set. The counts were 13,123 and 68,471 respectively.
  `summary.unresolvedTagEdges` was zero.

These are build-specific cross-checks. Keep the generated data local.
The [synthetic CLI test](../crates/p4kx/tests/it/catalog_item_storage.rs)
covers SDK parity, independent selection, repeated parent paths and
cycles without requiring game files.

## Installed source checks

The [scoped inventory test](../crates/p4kx-export/tests/real_archive/real_archive_inventory_storage.rs)
reads the original DataForge components and follows their container references. It compares
the SDK's values, physical Record indices, component ordinals, field states and encryption
markers for item and ship bounds, a wearable UI override, the stored metadata Bool and item
and vehicle storage. Each build contributes four physical owners, six bounds rows, two storage
rows and one linked InventoryContainer definition.

| Build | Elapsed | Peak private commit | Peak working set |
| --- | ---: | ---: | ---: |
| LIVE 13220821 | 10.53 s | 1,091,948,544 bytes | 1,022,332,928 bytes |
| PTU 13320575 | 10.22 s | 1,115,414,528 bytes | 1,032,380,416 bytes |

Each check ran in a separate Windows AMD64 process with one Rayon worker. The receipt SHA-256
values are `b07c3ff544f4c49d156447249f59af198a79436c5e7bc47f461f365744c8cf29` for LIVE and
`1a41936b73780d962dad7a01d99c5f7bdb98dceeefa6e84295fc4bc29ec6f0ee` for PTU.
