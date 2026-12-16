# Paint links

Use `catalog_queries::equipment::paints::visit_paint_links` to look up
compatible vehicles, the logo and the palette uses of a concrete Paint
without building a Catalog. The same method is available on
`CatalogQuerySession` and `ParsedCatalogQueries`.

| `PaintLinkSelection` | Rows returned |
| --- | --- |
| `Paints(CatalogRecordSelection)` | Admitted Paint owners in the selected Record scope |
| `Vehicle(guid)` | Paints that fit this vehicle through the effective Paint ports and tags |
| `Logo(guid)` | Paints whose attachment refers to this manufacturer GUID |
| `Palette(guid)` | Paints that use this palette GUID in any geometry slot |

Each matching physical Paint appears once in GUID and Record order. It retains
**all** compatible vehicle GUIDs and **all** palette occurrences. Template
Records follow the same exclusion rules as the Catalog. A Paint with no
compatible vehicle still appears in an applicable owner, logo or palette
query. A logo or palette query can skip the fleet read when no Paint matches.
Computing compatibility for matching Paints requires the fleet and its
vehicle dependencies.

## Collect palette uses for a vehicle

```rust
use p4kx_export::catalog_queries::equipment::paints::{self, PaintLinkSelection};
use p4kx_extraction::{Archive, Guid};

fn palette_uses(
    archive: &Archive,
    vehicle: Guid,
) -> Result<Option<Vec<(Guid, Guid)>>, p4kx_export::CatalogError> {
    let mut uses = Vec::new();
    let summary = paints::visit_paint_links(
        archive,
        PaintLinkSelection::Vehicle(vehicle),
        None,
        |row| {
            let paint = row.paint();
            if let Some(appearance) = paint.appearance() {
                for slot in &appearance.palette_slots {
                    if let Some(palette) = slot.palette_guid.value() {
                        uses.push((paint.item_guid(), palette.get()));
                    }
                }
            }
            Ok::<_, p4kx_export::CatalogError>(())
        },
    )?;
    Ok(summary.is_complete().then_some(uses))
}
```

Check the returned summary before publishing results. The example collects
one pair per readable occurrence. For a stable key within one Build, keep
`row.record_index()`, `component_index` and `sub_geometry_indices` together.
Physical indices are specific to their Build.

## Check several criteria in one pass

Each visitor call computes vehicle compatibility for its candidates. To
answer several questions about the same fleet, visit all Paints once and
call `selection.matches(&row)` for each criterion. It checks the borrowed
row in memory. A palette used twice on one Paint still counts as one match.

```rust
use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::equipment::paints::{self, PaintLinkSelection};
use p4kx_extraction::Archive;

fn match_counts(
    archive: &Archive,
    criteria: &[PaintLinkSelection],
) -> Result<Option<Vec<usize>>, p4kx_export::CatalogError> {
    let mut counts = vec![0; criteria.len()];
    let all = PaintLinkSelection::Paints(CatalogRecordSelection::All);
    let summary = paints::visit_paint_links(archive, all, None, |row| {
        for (criterion, count) in criteria.iter().zip(&mut counts) {
            if criterion.matches(&row) {
                *count += 1;
            }
        }
        Ok::<_, p4kx_export::CatalogError>(())
    })?;
    Ok(summary.is_complete().then_some(counts))
}
```

## Standard Catalog fields

The full profile uses `paints[]` and the marker profile uses `catalog.paints[]`.
Each standard row carries `itemGuid`, `shipGuids`, their
`fieldOrigins` and `appearance`. The [compatibility query](catalog-sdk.md#paint-compatibility)
exposes the same appearance through `Paint::appearance()`. The reduced
projection omits this field.

- `appearance.logoGuid` records the selected `AttachDef.Manufacturer` reference.
  Use its GUID even when the manufacturer's code is empty.
- `appearance.paletteSlots[]` follows the Paint's geometry components in
  source order and visits each node before its children. Each entry preserves
  the zero-based `componentIndex`, the path of zero-based
  `subGeometryIndices` (empty for the root), node `tags`, geometry `slot` and
  `paletteGuid` from `Geometry.Palette.RootRecord`.
- An empty palette reference produces no slot. Preview and inventory nodes
  that reference the same palette produce two slots. A missing target
  Record can still leave a readable, authored GUID. Verify the target
  separately if you require a resolved palette or logo.
- GUID and label cells carry their source state and field origin. A missing
  field yields a null optional cell. Use the original reference for joins
  even if the corresponding Record has a different name.
