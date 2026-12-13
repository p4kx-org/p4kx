# Item definitions

Catalog v3 exports selected Item Records in `definitions.items`. The selection
uses the existing Item paths and exclusions, and an archive filter keeps its
usual meaning. Each row carries the common eight-field Record header. Within
one source DataForge, `recordIndex` identifies a physical row. Equal GUIDs remain
separate rows in original Record order. GUID remains the authored identity
for matching across builds, where a match can be ambiguous.

`components` reports the authored component occurrences that own the fields
below. Its entries carry the original zero-based `Components` slot and concrete
source type. Other component tables can reference the same Record and slot.
The list retains the original order and reports incomplete source evidence if
a component could not be decoded.

| Kind | Original source | Data and joins |
| --- | --- | --- |
| `attachment` | `SAttachableComponentParams.AttachDef` | Immediately sourced `itemType`, `itemSubtype`, exact numeric `size` and `grade`, unsplit `tags` and `requiredTags`, original `manufacturer`, and `localization`. Name and ShortName refer to `texts.publicNames` and Description to `texts.gameTexts`. String and Enum labels retain their original value. Valid foreign AttachDef structures retain these source facts without entering the separate SItemDefinition constraint family. Join admitted constraints by physical owner Record and the same component ordinal for restriction and alignment meaning. |
| `physics` | `SEntityPhysicsControllerParams.PhysType` | Exact stored `Mass` in kilograms as a Single with IEEE bits. Repeated controllers retain separate slots. |
| `purchasable` | `SCItemPurchasableParams` | Original `displayName` refers to `texts.publicNames` and `displayType` to `texts.gameTexts`. |

A stored Manufacturer Reference retains its authored GUID and independently
observed physical target metadata. Other stored shapes retain their original
value representation. A readable manufacturer target outside the export filter
remains a reference while `definitions.manufacturers` follows its own selection.
See `exportHealth` for the separately measured target materialization.

## Item presentation

Join `items[].recordIndex.value` to `definitions.items.rows[].recordIndex.value` within the same
Build/DataForge source. The root and definition share the original eight-field header cells.
GUID and Record path can both repeat. Follow `items[].selection.attachmentComponentOrdinal.value`,
`physicsComponentOrdinal.value` or `purchasableComponentOrdinal.value` to the original component's
`componentOrdinal.value`. Inspect selection state and completeness before using the target.

Attachment payload paths are `value.value.itemType`, `itemSubtype`, `size`, `grade`, `manufacturer`,
`tags`, `requiredTags` and `localization`; every named field retains its own immediate source
carrier or typed original branch. `localization.value.name`, `shortName` and `description` are text references.
The canonical and reduced v3 exports put `shortName` next to `name` on each attachment.
In the reduced catalogue, join by physical Record index and inspect the ordered
`kind: "attachment"` components in `definitions.items.rows[].components.value`.
For the projected item name, use the first physical attachment. Read the short name
from that same component even when a later attachment has its own short name.
Match localized text within the selected language. A key or display string shared
by several item Records leaves the item identity ambiguous.
The SDK exposes the same cell through `ItemLocalization::short_name()`.
Resolve a present short name through `texts.publicNames` using the same join as the full name.
A missing field, empty Locale or recognized no-text key such as `@LOC_EMPTY` has state `absent` for the short name. Each populated field keeps its own key
and translations, including when a language has no translation.
Physics `value.value.mass` preserves exact Single bits. Purchasable `value.displayName` and
`displayType` remain independent authored references. Tags are the stored label, including
whitespace, case and repeated words; split whitespace only when a consumer needs tokens.

The root's selected ordinal stays on the first physical component even if its definition or
Localization is null or unreadable. A valid Class or StrongPointer Localization uses the same
original reader. A later component retains its own original values and never fills the earlier
selection. Unknown prefix slots make that choice incomplete. The constraint table continues to
admit only its own SItemDefinition source family, so a missing constraint row cannot erase
a valid foreign original Attachment payload.

Read `value.displayName` from each `purchasable` entry for the independently authored purchase
name of that component. The reference records the source of the authored key. Purchase names
convey no information about current shop stock.

Resolve each reference through its text table above. The original key is `key.value` in that row.
For a given language use `translations.value[language].displayText.value`; the exact decoded
text is in `sourceText.value`. A language map entry can be absent. An authored empty key or
translation remains distinguishable from a missing value. The three inline `key/en/de` objects
of the released v2 Item shape are replaced by these references in schema v3.

The Item projection carries `itemClass`, `playability`, `variantOf` and `defaultMountEditability`. Item class is
a projection of the English description. Variant grouping uses private comparison
inputs. [Item stats](catalog.md#item-stats) describes the canonical component tables.

## Default mount editability

The canonical v3 catalogue publishes `items[].defaultMountEditability`. For
the canonical markers document and the reduced `p4kx-basetool-catalog` v1
envelope, start at `catalog.items[]`. An earlier v3 document can omit the
field. Treat that case as unknown.

A present cell counts observed default placements of the physical item across
the selected physical vehicle loadouts, including nested equipment. Multiple
ports on one vehicle count separately. A resolved sibling of an unresolved
branch still contributes. An unresolved attachment has no proven physical
target. Docked vehicles are separate roots. The item's own child ports
describe equipment installed on the item.

| Value field | Meaning |
| --- | --- |
| `editable`, `uneditable` | Occurrences carrying exactly one of these two flag words |
| `presentUnmarked` | The flags were read and contained neither word |
| `absentFlags`, `nullFlags` | The effective flag field was absent or explicitly null, respectively |
| `conflicting`, `unreadableFlags` | Both words occur, or the effective field could not be interpreted, respectively |
| `swapOnly` | Additional condition counted independently of the categories above |
| `vehicleRecordCount` | Number of distinct physical vehicles with an observed mount |
| `byVehicle[]` | The same flag counts per `vehicleGuid` and `vehicleRecordIndex` |

A present cell with zero counts and an empty `byVehicle` means no mount was
observed within the survey. A fixed-only item has a positive `uneditable`
count. On a filtered catalogue the counts describe the vehicles in that
selection. If an archive has vehicle sources and the selected item has no
surveyed vehicle scope, the cell reads `unreadable`. The item-only SDK query
`with_items` also uses this state and avoids opening every vehicle. Consumers
that need the canonical per-Item counts, vehicle breakdown and individual
placements can use `visit_items_with_default_mounts`. It surveys every vehicle
even for a single selected Item. Check the returned fleet and mount coverage.
For a vehicle-oriented traversal use `visit_loadout_owners` with
`LoadoutOwnerSelection::Ships`.

In each canonical value, `mounts[].position.loadoutRecordIndex` selects the
physical vehicle loadout. Its `portOrdinals` descend through `ports[]` in
original order, including repeated port names. The selected port carries the
effective attachment and its source. `mounts[].flags` carries normalized flag
words and their state. `mounts[].rawFlags` preserves the original field or attribute
text, including dollar signs, case and spacing. The Full source-use references identify the
original DataForge field or vehicle XML entry, including the selected override.
Marker mode keeps the states and encryption markers. The reduced value keeps
the counts and per-vehicle breakdown and omits the occurrence list.

An importer with an ownership list can admit an item if *the same*
`byVehicle[]` row has an eligible `vehicleGuid` and `editable > 0`. Use the
physical index to distinguish duplicate GUIDs within a build. P4KX playability
classifies vehicle structure. Player ownership, removal into a personal
inventory and current shop stock each need independent evidence.

On LIVE 4.10.201.48085 (13220821), the survey covered 1,033 vehicle loadouts.
Of these, 1,026 contained the 130,983 mounts observed across 6,272 of the
23,685 catalogue items. The 67 owners with
diagnostics still contributed 12,000 mounts, including 274 from the four
owners missing vehicle files. Across the 274 catalogue turret and utility
turret records, the 7,060 verified mounts comprised 2,332 editable, 4,401
fixed, 325 present without an editability word and two without a flag source.
Seven carried the additional swap-only condition.

The reduced CLI at `7188e6605` matched an independent reconstruction of all
67,504 physical Item and vehicle pairs. Each of the 23,685 Item cells also
matched the encryption marker reconstructed from its contributing source
cells. The compressed frame was 5,903,873 bytes and decoded to 545,323,609
bytes. The scan took 372.359 seconds and peaked at 3,365,146,624 bytes of
private process memory. For the canonical Full and MarkersOnly profiles, a
separate direct CLI check on the same Build matched 336 mount positions over
nine Origin 600i variants and recovered the original XML flag on all nine
top remote turrets.
[Issue #1188 verification](https://github.com/p4kx-org/p4kx/issues/1188#issuecomment-7354110188)

## Installed Item text check

Set `P4KX_DATA_P4K` to the installed LIVE Archive and use the configured Archive
key. Set `P4KX_CATALOG_ITEM_TEXT_RECORD` to the exact original Record path of an
Item with authored name and description Locale fields and at least one nonempty
German translation. The check runs the Catalog writer with that Record Filter
and keeps the output in memory. It compares the physical Record and component
slots, the original Locale keys and the source and display forms with the
English and German localization files. The full
`installed_live_catalog_texts_match_the_independent_source_oracle` check covers
the LIVE per-kind baselines.

```text
cargo test --release --locked -p p4kx-export --test real_archive -- --ignored --exact --nocapture real_archive_canonical_texts::extras::installed_items::installed_live_item_texts_match_original_record_and_languages
```

For the all-language check, repeat the following command with `P4KX_DATA_P4K` set to
each installed LIVE and PTU Archive. The test selects a unique Item Record with
the required original Locale fields in that Build. Set `P4KX_CATALOG_ITEM_TEXT_RECORD`
to check a specific Record. The test compares the catalog to the actual language Entry
inventory, checks source and display forms in both text domains, and resolves each
translation's origin back to the corresponding Entry. The result reports counts per language.

```text
cargo test --release --locked -p p4kx-export --test real_archive -- --ignored --exact --nocapture real_archive_canonical_texts::extras::installed_items::all_languages::installed_item_texts_match_every_available_archive_language
```
