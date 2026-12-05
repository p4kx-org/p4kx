# Navigation, harvest placements, material slots and particle textures

These selective readers follow original declarations in one opened Archive.
Entry and Record indices belong to that input. Keep the Archive identity when
caching them. The helpers leave the Catalog wire format unchanged.

## Navigation volumes

Parse the selected SOC with `p4kx_model::SocEntityFile::parse`. For each
`entity_chunks()` result, visit `entities()` and `navigation_volumes()`.
Each volume exposes its authored version, exclusion flag, height and bounds.
Visit `shapes()` and then `vertices()` for ordered positions. Each level
retains its physical sibling ordinal and original XML element. Inspect
`SocSourceValue` before using a coordinate. The values remain in their
authored frame. An entity can declare a navigation volume independently of
an area component. The flag alone cannot establish which agents use it.

## SOC entity attachments

To inspect a freight elevator in a `.socpak`, start with its physical Archive Entry.
The [installed comparison](../crates/p4kx-assembly/tests/real_archive/real_soc_attachments.rs)
uses this sequence.

1. For a verified outer container, consume
   `archive.open_entry_verified(entry)?.reject_overlong()` to EOF and check the result.
   Use a sink to avoid retaining a second copy.
2. Call `archive.open_container(entry)?`. Iterate the returned Archive's direct
   `.soc` Entries. Keep the outer and inner Entry indices to distinguish repeated paths.
3. Read each member through the **inner** Archive's `open_entry_verified` reader.
   Apply `reject_overlong()` and read to EOF, as in the
   [member reader](../crates/p4kx-assembly/tests/real_archive/real_soc_rooms.rs).
   Pass that member's bytes to `p4kx_model::SocEntityFile::parse`.
4. Check each result from `entity_chunks()` before iterating `chunk.entities()`.
   Treat a failed chunk or `chunk.document().is_lossy()` as incomplete coverage.
   Keep `chunk.chunk_index()` and `entity.ordinal()` with each observation. The
   ordinal counts the original siblings, including those skipped by the iterator.

For each `SocEntity`, read these attributes independently.

| Method | Direct Entity attribute | Present value |
| --- | --- | --- |
| `radius()` | `Radius` | Finite scalar, including zero |
| `attachment_type()` | `AttachmentType` | Borrowed text with its original spelling |
| `attachment_target()` | `AttachmentTarget` | Borrowed target name, including any spaces |
| `parent_offset_position()` | `ParentOffsetPos` | Three finite components in source order |
| `parent_offset_rotation()` | `ParentOffsetRot` | Four finite components in source order, without normalization |
| `parent_offset_scale()` | `ParentOffsetScale` | One finite scalar |

Each method returns `SocSourceValue`. A missing unqualified attribute gives
`Absent`. Repeated attributes, blank labels and malformed numbers or vectors
give `Invalid`. Use `element().attributes()` for the original values, order
and source positions. A caller can keep an unfamiliar attachment type even
when the parent pose is unavailable.

`local_transform()` still uses only `Pos`, `Rotate` and `Scale`. Resolving a
moving platform requires separate evidence for its parent and pose. Neither
the radius nor a cargo grid attachment establishes scanning range, player
storage access or a shared inventory.

### Check installed SOC attachments

Set `P4KX_DATA_P4K` to the installed Archive and configure the usual test key
(for example, through `P4KX_KEY_FILE`). Set `P4KX_SOC_CONTAINERS` to one or more
full Archive Entry paths to freight elevator containers, one `.socpak` per line.
Keep those paths private. Run the following command from the workspace root.

```text
cargo test --frozen -p p4kx-assembly --test real_archive real_soc_attachments::installed_soc_attachments_match_entity_xml -- --ignored --exact --nocapture
```

The check verifies each selected container and its direct `.soc` members. It
renders the entity chunks to XML, matches direct entities by physical slot and
compares all six getters, including absent attributes. Each container must
contribute entities and each field needs a readable example somewhere in the
selection. Malformed comparison inputs fail the check. The report gives the
installed Build change number, totals and present counts. Subtract each present
count from the entity total to obtain its absent count.

Read the offsets even when an attachment label is absent. On LIVE 13220821,
each offset was present on 128 of 148 sampled entities. Only 104 had a target.

## Harvestable child containers

Call `p4kx_export::catalog_queries::loot::read_harvest_placements` with a
physical root SOCPAK index. Reuse the method on `ParsedCatalogQueries`
when reading several containers against the same DataForge. The reader opens
the unique named descriptor and reads entity documents in that container.
A harvestable class or direct harvestable instance component selects a Child
even when it has no location type.

1. Identify the placement by the outer Entry, nested descriptor Entry and
   two physical Child ordinals. Keep descriptor transforms and entity
   transforms in their separate frames.
2. Follow `entity_indices` into `entities`. A resolved join requires a unique
   owner GUID on both sides and the same unique physical child container
   for both authored paths. Matching normalizes ASCII case, separators and
   the optional Data prefix. It never fills in a missing suffix or directory.
3. Match `HarvestPlacementLink::Resolved { record_index }` and pass
   `CatalogRecordSelection::RecordIndex(record_index)` to
   `with_loot_definitions` with `LootDefinitionKind::SubHarvestableMultiConfig`.
   Other link states report the first unresolved step. Candidate paths,
   duplicate Records and original selector strings remain available.

The descriptor, entity documents and DataForge retain their individual
encryption markers. Three additional markers describe the result of each join.

| Marker | Contributing inputs |
| --- | --- |
| `placement.entity_indices_encryption` | The descriptor and the matching entity documents. An empty list carries the descriptor marker. |
| `entity.configs[i].records_encryption` | The entity document and, for a valid GUID, the DataForge directory even when it returns zero Records. An invalid selector uses the entity marker alone. |
| `placement.link_encryption` | The descriptor up to owner validation, then the matched entities, then the Record lookup if resolution reaches it. A duplicate owner in the descriptor stops at the descriptor. |

For one hit in a mixed candidate list, use
`result.descriptor_encryption.combine(result.entities[&index].encryption)`.
An encrypted contribution wins. Otherwise an unknown contribution keeps
the result unknown. Unrelated scanned documents and unopened target payloads
do not contribute. The query makes no claim about world reachability, ground
contact or spawned contents. Unreadable required documents fail the query.

## Material surfaces

Check `asset.references.mineable_material.state()` and iterate the same
reference's `targets()`. For each present `target.value()`, pass
`usize::try_from(candidate.entry_index())?` to
`catalog_queries::terrain::read_material_surfaces` with the same Archive.
The result carries the document encryption marker, the root material and
each direct material under SubMaterials, including proxy slots. Slot ordinals
count all sibling elements in the section and in the slot list. For both names
and surface types, `[]` means absent, `[""]` means explicitly empty and
multiple entries preserve repeated attributes. A surface declaration cannot
predict an in-game effect.

## Particle textures

After `catalog_queries::particle_libraries::read_particle_libraries`, iterate
`texture_references()` on each library. Keep the library identity, node and
parent indices and original attribute when comparing repeated effects. The
iterator selects Texture and NormalTexture attributes directly on Params.

Build `p4kx_extraction::TextureMemberKeys::try_new_with` once per Archive,
borrow its `index` and call `candidates_with` on each reference with your
checkpoint callback. The canonical DDS header path is available through
`header_path()`. An unusable selector returns `None`. A valid selector with
no matches returns an empty list. Inspect each candidate's relation and
physical Entry, preserving duplicate headers, parts and uncertain raw paths.
Lookup reads no texture payload and chooses no preferred candidate.
