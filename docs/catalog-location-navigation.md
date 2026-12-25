# Navigation at placed locations

Use a physical occurrence as the map key. A single preset can describe many
locations, and the same container can appear on several routes. Keep an outer
join so clusters without mission locations and locations without points survive.

## Catalog and CLI

```powershell
p4kx catalog Data.p4k --out catalog.json.zst
```

The command writes the default marker document. Start at
`catalog.placements.locationInstances.rows`. With `--provenance full`, start at
`placements.locationInstances.rows` instead. All paths below are relative to the
catalog object in the chosen format.

Follow `parentLocationId.value` to `instanceId.value` in that same array, including
the system root, ordered child indices and external steps. An absent parent
ends the chain. A missing row or multiple matches leave it unresolved.
Read each ancestor's `declaration.class` and `locationType`. Nyx examples
use `BaseLocationTemplate` types 1 and 2 for sectors and clusters and
`MissionLocationTemplate` for mission placements. Preserve both class and
number. The number alone also occurs on other classes.

`declaration.navigation` describes the direct
`InstanceMetadata/EntityComponentNavPointMetadata` markers and companion
members in the same physical container. A null link means no survey for that
row. Keep the row's existing position, rotation, tags and context links.

1. Check `status.value`, `inventoryComplete` and placement coverage. Only
   `matched` means one local declaration and one candidate with consistent
   identifiers. `undeclared` means neither marker nor candidate. `missing`
   means a marker lacks a companion. Other states are `ambiguous`,
   `conflicting`, `invalid` and `incomplete`. A truncated descriptor or
   failed companion cannot establish uniqueness.
2. Keep all `candidates.value` entries, including ambiguous matches. Each
   retains the member, node ordinal, entity GUID, action area, target GUID,
   permanence and ordered location name hashes with individual field states.
   A hash is an identifier. Avoid displaying it as a localized name.
   The owner match uses `Entity@CryGUID` and the Child GUID. Another Child
   with that GUID in the same descriptor makes the owner ambiguous, even
   when it lacks `locationType`. The independent `ActionAreaId` must agree
   for a unique link. Folder numbers and labels
   play no part. Directory evidence alone cannot prove the contents of
   unmatched members, so the aggregate source sets remain incomplete.
3. Resolve each `starMapRecordGuid.value` by GUID across
   `definitions.starmapPresets.rows` and `definitions.starmapObjects.rows`.
   Keep missing and multiple targets explicit. Presets nest visibility
   under `visibilitySettings.value`. Objects store it directly.
   Follow the original `type` link into `definitions.starmapTypes.rows`.
   Check the reference status and preserve unresolved or duplicate types.
4. Keep `hideInStarmap`, `blockTravel` and
   `validQuantumTravelDestination` separate. A type can allow quantum
   destinations while the preset hides the point and blocks travel. These
   settings cannot establish a live route, the closest reachable waypoint,
   current board offers or the player's tracked marker.

For a smaller inspection the CLI exposes the raw inputs. Supply the relevant
container path and adjust definition filters for the archive. These commands
leave the joins to the caller.

```powershell
$container = 'Data/ObjectContainers/PU/system/nyx/nyx1.socpak'
p4kx socpak extract Data.p4k $container --filter nyx1.xml --verify --convert --out descriptor
p4kx socpak extract Data.p4k $container --filter entitycomponentnavpointmetadata.xml --verify --convert --out companions
p4kx dcb export Data.p4k --filter 'starmappreset/' --format ndjson --out presets
p4kx dcb export Data.p4k --filter 'starmap/starmapobjecttypes' --format ndjson --out types
```

## Targeted SDK

To read observed locations without source attribution or dependency coverage,
use `catalog_queries::ArchiveValuesOnly::new(archive)`. Its
`read_container_system_roots`, `read_container_placements`,
`read_location_instances`, `visit_container_placements` and
`visit_location_placements` methods use the same physical routes and
companions as the checked queries. They retain unresolved links, malformed
children and observed read failures. Check `observations.failed_entries` for
physical descriptor and companion failures, even if the traversal budget
stopped before the corresponding occurrence. The values-only container visit
emits `ContainerPlacementValueEvent` and reports those failures at
`RootCompleted`. Each sourced field and summary reports
`unassessed`. An empty result cannot establish that the traversal was complete.
Use checked queries for a coverage decision.

Select a physical root with `read_container_system_roots` and
`selected_entry().entry_index()` after checking uniqueness. Query a whole
root for parent walks. A narrower route can omit ancestors. For multiple
roots, build a hierarchy per `visit_location_placements` callback and reuse
one parsed query session for definition lookups.

```rust
use p4kx_export::{CatalogError, StarmapTraversalBudget};
use p4kx_export::catalog_queries::starmap::{
    self, ContainerPlacementSelection, LocationChainStatus, NavigationData,
};
use p4kx_extraction::Archive;

fn inspect(archive: &Archive, root: u32) -> Result<(), CatalogError> {
    let snapshot = starmap::read_location_instances(
        archive, ContainerPlacementSelection::SystemRoot(root),
        StarmapTraversalBudget::new(), None,
    )?;
    let hierarchy = snapshot.hierarchy();
    let mut ids = Vec::new();
    for location in &snapshot.location_instances {
        let parents = hierarchy.ancestors(location);
        if parents.status != LocationChainStatus::Complete {
            eprintln!("Partial ancestry {:?}", parents.status);
        }
        let Some(link) = location.declaration().navigation() else { continue };
        for point in link.candidates.value().into_iter().flatten() {
            if let Some(id) = point.star_map_record_guid.value() {
                ids.push(id.get());
            }
        }
    }
    let targets = starmap::read_navigation_targets(archive, &ids, None)?;
    for id in ids {
        let Some([record]) = targets.candidates(id) else { continue };
        let Some(settings) = record.data.settings() else { continue };
        let Some(reference) = settings.object_type.value() else { continue };
        let Some(ty) = reference.guid().into_value() else { continue };
        if let Some([row]) = targets.candidates(ty)
            && let NavigationData::Type(ty) = &row.data
        {
            println!("{:?} {:?}", settings.visibility, ty.valid_quantum_travel_destination);
        }
    }
    Ok(())
}
```

The example prints a diagnostic subset. For import, retain each original row
and its link status. `NavigationLink::matched()` selects only a unique local
point. `NavigationTargets::candidates` distinguishes unqueried GUIDs
(`None`), absent targets (empty slice), and one or more physical records.
`NavigationData` also distinguishes unrelated, excluded and unreadable
records. Check `incomplete_fields` and the individual field states.
The reader deduplicates input GUIDs, follows one type hop and skips
localization. Use `read_navigation_targets_from` with a decoded entry. For repeated
requests against one Archive, call `read_navigation_targets` on a
`CatalogQuerySession` or `ParsedCatalogQueries` view.

## Isolated placement check

A local check used the planet descriptor and navigation companions from
one Nyx I container in PTU 13340069. It exercised the placement join
independently of the cost of walking all system roots.

1. Repeat the two verified container extractions above **without**
   `--convert`. Keep all extracted bytes local.
2. Using the test fixture builders, put the unchanged descriptor under
   `tsystem.xml` in a `TestContainer`. Include all 1,446 matching
   companion members at their original inner paths. Store this container
   as `Data/ObjectContainers/PU/system/t/tsystem.socpak` in a local
   `ArchiveBuilder` fixture. This deliberately omits unrelated members.
3. Run the placement part of the SDK example against that fixture.
   Count each occurrence whose declared class is `MissionLocationTemplate`.
   Check the nearest two typed ancestors for cluster and sector in that
   order. Collect `starMapRecordGuid.value` only from matched links.
4. Run the target lookup against the original installed Archive. Count
   flags **per placement** after requiring unique preset and type records.

The fixture contained 1,794 location rows. All 1,598 mission placements
had the expected cluster and sector. Of those, 152 were undeclared
and 1,446 matched. The type allowed a quantum destination in all 1,446
matches. Both preset flags for hiding and blocking were set on 1,421
and clear on 25. These counts describe the isolated descriptor. The
check cannot establish a complete system inventory or live travel.
