# Original loadout assortment definitions

`definitions.loadoutAssortments` contains every selected physical `SLoadoutAssortment`
Record. Selection uses the concrete Record type across all paths and the ordinary Catalog
Filter. It does not depend on admitting an Entity as a Ship, Item or NPC.
The SDK lists `loadoutAssortments` immediately after `radarAudio` in `Kind::ALL` at zero-based index 110.

Each row carries the canonical physical Record header, the sourced assortment-level
`requirement`, ordered `groupedLoadouts` and `authoredFields` for remaining original members.
Each group retains its sourced original `ELoadoutGroup` Enum label as `group`, `requirement`,
ordered `loadouts` and remaining
`authoredFields`. Group labels may repeat. Group and alternative positions are their zero-based
array indices within that physical Record. Readers preserve every slot and its original order.

Requirements use the declared `SLoadoutRequirementBase` StrongPointer family. Alternatives use
the declared `SItemPortLoadoutBaseParams` StrongPointer family. Each readable target is a
`UnitSource`, containing its sourced concrete `sourceType` and the complete `additionalFields`
arena. The arena preserves nested manual entries, References, XML locators, generated
assortment links, requirement operands and additional original members. Compatible concrete
subtypes retain their authored type and contents. References stay links to physical target
identities. They do not cause the export to follow a referenced Record body.

Source states remain explicit. An undeclared field is `absent`. A stored null pointer is `null`.
Empty authored arrays remain present and empty. Invalid storage, an incompatible concrete
pointer target and an unreadable pointer retain their distinct invalid, unsupported or
unreadable states. Additional original members retain their own value and error states.
Corrupt retained values affect scoped completeness even when the typed outer pointer is
readable. A complete unresolved Reference identity keeps the common Reference semantics.

The dataset preserves authored choices and conditions. It does not evaluate Requirements,
choose an alternative, merge groups or calculate spawn probabilities. The resolved equipment
API supplies an equipped Loadout for callers that request resolution.

## SDK

`catalog_queries::equipment::with_loadout_assortments` and
`with_loadout_assortments_from` read the same rows as the Catalog. Sessions and parsed queries
provide `with_loadout_assortments` as well. Choose all Records, every occurrence of a GUID or
one physical Record index with `CatalogRecordSelection`.

The callback borrows `LoadoutAssortmentSnapshot`, containing Build, source-family availability,
ordered rows, an empty source inventory and scoped coverage. Rows order by GUID then physical Record
index. An absent source declaration and an available family with no selected rows remain
distinct. Unreadable selected bodies remain in coverage. Publish consumer-owned output after
the query succeeds and its coverage meets the consumer's requirements.

Every sourced datum returned by the public SDK has its immediate encryption marker.
Generate a Full Catalog to inspect exact source-use references, completeness and source inventory.
Nested values use the same common source arena and text contract as other original definitions.

## Wire contract

This dataset is additive in schema version 3. It introduces `LoadoutAssortmentDefinition`,
`LoadoutAssortmentGroup`, their sourced carriers and the `loadoutAssortments` Kind. It reuses
`UnitSource`, the source arena, canonical headers and existing unavailable-value states.
The Catalog root publishes the dataset alongside the other original `definitions` tables.

## Installed declaration evidence

Direct original DataForge inspection of LIVE change 13220821 and PTU change 13329268
found 321 and 600 `SLoadoutAssortment` Record headers respectively. Both owning Structs,
`SLoadoutAssortment` and `SGroupedLoadouts`, have no nominal parent. ArchiveWatch and
manifest identity remained stable during each inspection.

| Original field | Storage | Declared target |
| --- | --- | --- |
| `SLoadoutAssortment.Requirement` | scalar StrongPointer | `SLoadoutRequirementBase` |
| `SLoadoutAssortment.GroupedLoadouts` | Class array | `SGroupedLoadouts` |
| `SGroupedLoadouts.Group` | scalar Enum | `ELoadoutGroup` |
| `SGroupedLoadouts.Requirement` | scalar StrongPointer | `SLoadoutRequirementBase` |
| `SGroupedLoadouts.Loadouts` | StrongPointer array | `SItemPortLoadoutBaseParams` |

The `installed_loadout_assortments_match_original_groups_and_alternatives` test also
matched the SDK rows for all 321 LIVE and 600 PTU Records to the original fields and ordered
nested arenas from those Builds. This witness used the installed Archives and the selected
SDK reader. Complete Catalog-frame parity and cold SDK resource measurements have dedicated
checks.
