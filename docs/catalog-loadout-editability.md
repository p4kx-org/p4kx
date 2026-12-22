# Reading a Loadout port in an editor

A port can declare both `editable` and `invisible`. **Whether the player can
exchange that part in the game is undecided.** The game files examined
supply flags, visibility and default installations. They do not establish
the runtime refit rules. Keep the port in the tree. Present the declaration
and visibility separately, and check the candidate part's fit independently.
A factory installation alone establishes neither player access nor ownership.

## Reading the cells

At every depth of a ship or standalone Item Loadout, including empty and
unresolved ports, read these cells together. The canonical v3 and reduced
Basetool v1 catalogs share the values. Older exports can omit `mountFlags`
and older reduced exports can omit `visibility`. Treat missing evidence as
unknown.

- `flags` preserves the effective words in order, including case and repeats,
  after splitting on whitespace and removing leading `$` markers. A Record
  port definition takes precedence over vehicle XML for this list.
- `mountFlags` has the same state and origin as `flags`. For a present list,
  read `value.editability`, `value.swapOnly` and `value.unknownWords`.
  Comparisons ignore ASCII case. A separate `swapOnly` boolean records the
  word even when the editability words disagree.
- `visibility` comes from the first matching vehicle part with an ItemPort,
  after applying the Modification. Its `invisible` flag gives `invisible`,
  otherwise the result is `visible`. Without that part, the Record flag
  gives `invisible` or the result is `unspecified`. Visibility has its own
  source evidence.

| Effective flags | Port result | Contribution to [Item counts](catalog-item-definitions.md) |
| --- | --- | --- |
| Only `editable` of the two words | `editable` | `editable` |
| Only `uneditable` | `uneditable` | `uneditable` |
| Both words | `conflicting` | `conflicting` |
| Neither word, including an empty list | `presentUnmarked` | `presentUnmarked` |
| Absent or null | Same state, null value | `absentFlags` or `nullFlags` |
| Unreadable, unsupported or invalid | Same state, null value | `unreadableFlags` |

Count each resolved Item placement under a selected physical vehicle once,
including nested placements. Add `swapOnly` independently. Empty slots,
unresolved targets, docked vehicles and separate Item roots contribute no
Item placements. Use the actual nested vehicle tree for installed parts,
which can have overrides. For a replacement, start from that Item's own
Loadout. Join physical Records by index within the same Build. Repeated
sibling names require an occurrence path to distinguish slots.

For example, the LIVE 5.0.205.33738 MPUV 1T has two root ports named
`hardpoint_lifesupport`. One has a default occupant and the other is empty.
Both have present empty flags. Use the root Record and zero-based
`portOrdinals` to address one occurrence within that catalog. When a parent
changes, resolve the new child constraints before reapplying any saved
choices. Across Builds, recheck the owner, path and fit. Retain unmatched
or ambiguous choices for review.

`unknownWords` reports each word outside the four-word vocabulary
(`editable`, `uneditable`, `swaponly`, `invisible`) in source order. Other
words can serve unrelated purposes. Each entry keeps `word` and a nullable
`suggestedEditability`. Suggestions are hypotheses and never affect the
declaration or totals. An unrecognised word alone leaves a present list
`presentUnmarked`.

## Installed Build checks

The comparison used filtered diagnostic catalogs for `entities/spaceships`
and `entities/groundvehicles`. Join `ships[].recordIndex` to
`loadouts[].sourceRecordIndex` for `playability.value == "player"` and walk
all port occurrences. Count each accepted type once per port. The exact
column requires lowercase `invisible` without lowercase `uneditable`.
The folded column applies the same test ignoring ASCII case. Each pair is
ports / distinct vehicles. The last two columns count folded matches with
the `editable` word and with a default Item GUID, respectively.

| Build | Accepted type | All ports | Exact | Folded | Editable | With GUID |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 4.10.201.48085 | Shield | 570 | 221 / 126 | 235 / 128 | 221 | 231 |
| | Cooler | 546 | 212 / 119 | 212 / 119 | 208 | 212 |
| | PowerPlant | 414 | 138 / 120 | 140 / 122 | 139 | 140 |
| | Radar | 332 | 140 / 140 | 140 / 140 | 134 | 138 |
| | QuantumDrive | 260 | 98 / 98 | 98 / 98 | 96 | 98 |
| 5.0.205.33738 | Shield | 582 | 220 / 123 | 234 / 125 | 217 | 231 |
| | Cooler | 554 | 208 / 116 | 208 / 116 | 204 | 208 |
| | PowerPlant | 421 | 131 / 112 | 133 / 114 | 132 | 133 |
| | Radar | 336 | 135 / 135 | 135 / 135 | 129 | 133 |
| | QuantumDrive | 262 | 98 / 98 | 98 / 98 | 96 | 98 |

Across the five types, exact matching finds 157 of 313 vehicles on 4.10
and 151 of 318 on 5.0. Case folding finds 159 and 153 respectively.

Across all port types, 8,329 of 8,333 lowercase `invisible` occurrences on
4.10 and 8,413 of 8,417 on 5.0 resolve to `invisible`. In each Build the
four exceptions are life-support ports. Their Record flags include both
`invisible` and `editable`. The matching vehicle XML omits `invisible`,
so visibility is `visible`. The 100i XML even declares `uneditable` where
the Record says `editable`. All 17 additional invisible ports carry
`Invisible` with a capital I (14 shields, two power plants and one Misc).

| Word | 4.10 | 5.0 | Interpretation |
| --- | ---: | ---: | --- |
| `Uneditable` | 6 | 6 | Recognised as `uneditable` |
| `£uneditable` | 1 | 1 | Suggest `uneditable` |
| `4uneditable` | 1 | 1 | Suggest `uneditable` |
| `£editable` | 3 | 3 | Suggest `editable` |
| `eneditable` | 2 | 0 | Suggest `editable` |

The five spellings occur on 13 and 11 ports respectively. On 4.10 the
Ironclad and Ironclad Assault declare `editable` on power plant A and
`eneditable` on B. Both slots say `editable` on 5.0. This supports a
spelling suggestion while leaving the intent of the earlier data open.

## Scope and cross-checks

The two folder filters above exclude nine ATLS exosuits on each Build.
Including these player vehicles brings the denominators to 322 and 327.
Their 389 ports include eight more radar slots and 28 invisible ports.
None adds a match to the five-type selection or the spelling table.

A recursive check of both complete reduced exports classified the flag
words independently. All port cells and all eight counts per Item and
per Item/vehicle pair agreed.

| Build | Vehicles | Standalone Item Loadouts | Ports | Items | Item/vehicle pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| 4.10.201.48085 | 1,033 | 9,779 | 284,890 | 23,685 | 67,504 |
| 5.0.205.33738 | 1,049 | 9,344 | 292,594 | 24,606 | 68,703 |

On 5.0, of 8,421 resolved placements with child ports on player vehicles, 3,557
had a different ordered list of immediate child names or default occupant
GUIDs from the corresponding standalone Item. Another 15 had no standalone
Item tree to compare. Keep the installed subtree until the user replaces its
parent. Rebuilding it from the standalone defaults can change the loadout
before the first edit.
