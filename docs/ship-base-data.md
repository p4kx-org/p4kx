# Ship base data

`p4kx ships <archive> --out <file>` writes the base data of every ship of an Archive: hull mass,
hull hit points with the destruction and detach thresholds of its parts, cargo capacity, size and
the default Loadout as class names per port path. Every value carries the file and field it was
read from. The decisions are in ADR-0061; the library API is `p4kx_export::build_ship_base` (all
ships) and `p4kx_export::ShipReader` (one ship).

The data is facts only: identifiers, class names and numbers. It holds no name, description or
other game text. Archives of the test Channels carry the notice of ADR-0038 on stderr, as with every
command.

## Command

```powershell
p4kx ships <archive> --out <file> [--format json|ndjson] [--filter <filter>] [--exported-at <seconds>]
```

- `--format json` (default) writes one document, `--format ndjson` one ship per line.
- `--filter` reads only the ships whose record path matches (the rules of `p4kx search`); the JSON
  document then states the filter.
- `--exported-at` (or `SOURCE_DATE_EPOCH`) fixes the export time, so equal input gives equal bytes.
- Exit code 0, or 1 when a ship could not be read: it is left out and listed on stderr with its
  GUID and reason. `--json` prints a one-line summary (shape in [cli-json.md](cli-json.md)).

## Selection and order

The command uses the same vehicle selection as the Catalog, including supported ATLS exosuits.
It counts development leftovers as skipped based on the whole words `test`, `template`, `dummy`,
`debug`, `deprecated`, `dev`, `temp`, `display` and `hijacked` (ADR-0167).
Ships are ordered by the text of their GUID.

## JSON document

```json
{"schemaVersion": 2, "source": {…}, "filter": null, "ships": [ … ]}
```

`source` is the `source` object of the P4KX catalog (Channel, Build, Archive size and time,
whether the Archive key was there and how many encrypted Entries stayed unread, tool version,
export time).

JSON puts the shared `provenance` inventory at the document root. Each NDJSON line carries
its own `provenance` inventory of the source uses and their physical ancestry for that row.
The row has the same vehicle fields in both formats. `recordIndex` identifies the physical
Record within its Build, including when two rows share a GUID and original path.

`fieldOrigins` addresses values with JSON Pointers relative to one vehicle row. The row
evidence covers `/guid`, `/className`, `/recordPath`, `/recordIndex`, `/vehicleKind`,
`/vehicleKindState`, `/size/value`, `/mass/kg`, `/mass/basis`, `/hull/health`, `/cargo/scu`,
`/cargo/gridsWithIssue` and `/cargo/grids/{index}/scu`. A null size, mass or hull is addressed as
`/size`, `/mass` or `/hull`. Size retains the selected attachment component and its original
`AttachDef.Size` input. Each grid capacity retains the installed mount choice, the storage selector
and the capacity operands of its own InventoryContainer. Unobserved mount ancestry or capacity
operands leave the contributor set incomplete.
`/cargo/grids/{index}/guid` retains the physical grid Record and its mounting selectors.
`/cargo/grids/{index}/container` retains the selected grid's original container reference,
including the original GUID of a dangling reference. For a missing declaration, the null
value retains the available selection evidence.
Each grid's class name and port retain the sources of its exact Loadout occurrence.
The grid's identity, storage reference and capacity also retain known mount selectors and
the original CargoGrid admission inputs. Unobserved mount choices keep the origin incomplete.
`fieldReadAttempts` maps affected JSON Pointers to nonempty arrays of distinct original
read-attempt references in stable reference order. It retains failed CargoGrid selection,
storage and capacity reads separately from the successful contributors in `fieldOrigins`.
A failed InventoryContainer body read can affect shape, SCU, dimensions and cells. When
several open dimensions cannot be read, the null dimensions path retains all failed operands.
A closed grid's null dimensions and cells follow from its kind independently of its capacity
unit. Cargo totals retain failed attempts that affected grid membership or capacity validity.
The grid's shape retains the original inventory type and the operands that validated it.
An open grid retains each original dimension at its own array index. Its cell count reads
all three dimensions, including when a cell count overflows and becomes null. A grid with
null dimensions retains the corresponding selection at the dimensions field itself.
The total at /cargo/cells retains the grid admissions and capacity validity inputs.
Dimension conversions come from the open grids that the checked sum reaches, including
the grid at which a missing cell count or sum overflow ends the calculation.
`/implementation/file` retains the successful normalized request and the Archive Entry that was
read. A fallback retains the rejected requests and the available Archive directory evidence for
their absence. A cached read retains the original request and the current Record's cache selectors.
The contributor set remains incomplete if the original cache key was only partly observed.
`/implementation/modification` retains the current Record's authored Modification and its trim
operation. A null result retains the available evidence for the blank, null or absent input.
For an explicitly selected XML patch that was applied, `/implementation/patchFile` retains
the authored attribute, the current Record's Modification selector and the applied patch
Entry. Unobserved base and Modification choices leave this contributor set incomplete.
Default Loadout origins retain the actual ordered source name operands at `/loadout/{index}/port`.
Available ancestor port names and selected attachment targets also contribute as selectors to the
GUID and class name. A resolved name retains the selected Record header. A failed target lookup
retains available selectors for its null result, including any observed XML Include chain. An
emitted `dockedVehicle` retains the selected Entity's `AttachDef.Type` input. Unobserved precedence
decisions leave these contributor sets incomplete.
When the selected supplier is bound, `suppliedBy.file` retains the original Record path or
XML request. A cached XML file with the same spelling retains the current caller's
path or the last selected Include. If an alias differs in case, the original read
supplies the spelling of the emitted file name. The current caller and selected
Includes still contribute as selectors.
The `kind` and `field` origins retain the selected declaration, including available
XML Include selectors. The `origin` field uses that occurrence's selected declaration. The
`unresolved` field retains available original operands for a resolved target, a dangling
Reference, a Reference to a Record of a rejected type, or an unknown class. A selected Record
whose root instance could not be read retains the caller's GUID operand. The optional
`fieldReadAttempts` map ties `/loadout/{index}/unresolved` to the original failed body read
in `provenance.uses`. The array contains one reference with role `attempted`. Unobserved alternatives,
lookup absences and failed body reads leave the contributor set incomplete.
Each entry has `containsEncryptedSource`, `sourceSetComplete` and exact `sourceUsesRefs`.
The new `playability` cell carries its own state and origin. `vehicleKindState` distinguishes
a proved omission from unavailable original evidence while `vehicleKind` keeps its nullable
string representation. A present `size` has entries for its numeric value and for each member
of `size.source`. The source description retains the original `AttachDef.Size` selection. Its
`file` also retains the owning Record path. `/mass/parts` and `/hull/parts` retain the selected
document and the original conditions that admit a part to each count. The mass count also retains the decision
to use the physics fallback when no admissible part sum supplies the mass. The fields `part`,
`health`, `damage` and `origin` of each
`/hull/destruction/{index}` and `/hull/detach/{index}` threshold have their own
entries in `fieldOrigins`. They retain the current physical Record and the effective
part's original XML selectors. Destruction uses the first matching `Destroy` group
and the selected ratio or its documented default. Detach uses the original absence
of a matching group and the effective detach ratio. Each damage value retains the
numeric operands it uses. Unavailable document decisions keep the contributor set
incomplete.

Each emitted `/mass/sources/{index}` and `/hull/sources/{index}` has origins for `kind`,
`file`, `field`, and `values`. The `values` origin retains the actual summed fields and the
admission selectors for that source group. Physics mass retains the selected mass field and its
physical Record path. Each emitted `unreadable` or `partial` row has origins for `part`,
`attribute`, and `raw`. A `partial` row also has a `read` origin for the numeric conversion.
`raw` retains the authored text as a payload, including text that could not be parsed as a
number. A positive `cleaned` count retains the parsed inputs whose format characters were
removed. Measurement values, row order and addressed origins agree between JSON and NDJSON.

## Ship

| Field | Meaning |
| --- | --- |
| `guid`, `className`, `recordPath` | Identity of the ship's Record |
| `implementation` | `file`, `modification`, `patchFile` of the vehicle implementation read; `null` when the ship names none or it cannot be read |
| `vehicleKind` | `spaceship`, `groundVehicle` or `exosuit`, see below; `null` when the kind cannot be determined |
| `runningGear` | [Effective wheel settings](catalog.md#wheel-settings), or `null`. The origin at `/runningGear` covers the complete value. Descendant pointers such as `/runningGear/wheels/0/settings/0/axle` identify individual inputs. |
| `runningGearState` | Source state of the grouped wheel settings. Its origin is at `/runningGearState`. |
| `size` | `{value, source}` from `AttachDef.Size`; `null` without one |
| `mass` | hull mass, see below; `null` when neither parts nor physics controller state one |
| `hull` | hull hit points, see below; `null` without a vehicle implementation or when no part states a `damageMax` |
| `cargoByUse` | Sourced `freightScu`, `craftingScu` and `miningScu`. Only ordinary freight is eligible for autoload. Check `complete` before planning. Amounts can describe only observed mounts. |
| `cargo` | Installed `{scu, cells, gridsWithIssue, grids}`, see below; `scu` is 0 for a ship without grids and `null` when it has grids and none is readable |
| `loadoutSource` | where the default Loadout is read from: the Record field, or the XML Loadout file (`kind` `loadoutXml`) the Record names |
| `loadout` | one entry per port that holds something |
| `issues` | why data is missing, e.g. a vehicle implementation or patch file that cannot be read |

### Source

`{kind, file, field}`. `kind` is `record` (`file` is a record path), `vehicleXml` (the vehicle
implementation file), `patchXml` (the Modification's patch file) or `modification` (an `Elem` of the
Modification, which sits in the vehicle implementation file; `field` names the Modification).
`loadoutXml` is an XML Loadout file (`file` is its path, `field` is `Loadout/Items`). Sums list the
sources as `sources: [{kind, file, field, values}]`, with the number of values each supplied; only
the origins that supplied a value appear.

### Vehicle kind

`groundVehicle` for a Record under `entities/groundvehicles`, `spaceship` for one under
`entities/spaceships` whose vehicle implementation has no wheel (`class="SubPartWheel"`) or tread
(`class="Tread"`) part. A missing or unreadable vehicle implementation counts as no wheels, so such
a Record under `entities/spaceships` is a `spaceship`. A wheeled or tracked Record under `entities/spaceships` gives `null`: the
folder and the implementation disagree, and the kind is not guessed. The P4KX catalog carries
the value as `vehicleKind` (`catalog.md`, "Ship base data"). Supported ATLS owners with
verified Actor and driver-seat evidence have `exosuit` (ADR-0417).

### Mass

The sum of the `mass` of every part of the vehicle implementation after the Modification is applied
(`basis: parts`), in kilograms, rounded to four decimals. Landing gear and Loadout items are not
part of it. When the parts state no mass the ship's rigid physics controller mass is used
(`basis: physics`, a `record` source). Numbers are read as ADR-0050 describes, after dropping
invisible Unicode format characters (U+202C and the like) inside them; `cleaned` counts the numbers
that needed it. A `mass` that holds text but no number is listed in `unreadable` with its raw text
and is not in the sum, never counted as 0. A number followed by anything but white space, `d`,
`f` or `kg` (`12,5x`, `1,5`) is read as its numeric prefix (12, 1) and, when the value enters the
sum, is listed in `partial` as `{part, attribute, raw, read}`. The format characters dropped are all of the
Unicode category Cf (Unicode 16).

### Hull

`health` is the sum of `damageMax` of the parts with a positive one, except parts holding an item
port flagged `uneditable` or `invisible` (thrusters, intakes), `parts` the number summed. The
vehicle implementation states hit points per part and no total, hence the sum over the parts; the
exclusion keeps the replaceable hardware out of the hull. Both rules are read from the game data
and reproduce no reference tool (ADR-0128). `damage` and `health` of a threshold are rounded to
four decimals. `partial` lists the `damageMax` and `detachRatio` values read as their prefix that enter the
hull sum or a threshold; a left-out part, a non-positive `damageMax` or an unused `detachRatio`
is not listed.
`destruction` lists the parts that destroy the ship at `damageRatioMin` (1 when absent) of their
`damageMax` (their first damage behaviour in the group `Destroy`); `detach` lists the parts with a
`detachRatio` and no destroying behaviour, which detach at that share. Each entry has `part`,
`health`, `damage` and the `origin` of the part's `damageMax`. `unreadable` lists `damageMax` and
`detachRatio` values with text but no number. `cleaned` counts parsed `damageMax` and
`detachRatio` values whose format characters were removed, including values excluded from the
hull sum and thresholds.

### Cargo

A cargo grid is an Entity of the default Loadout (docked vehicles are not entered) whose
`AttachDef.Type` is `CargoGrid`, not a template (class name ending in `_template`, or a record
path ending in `_cargogrid_template`, both matched ignoring case). Its capacity
is read from the `InventoryContainer` Record its `SCItemInventoryContainerComponentParams` name in
`containerParams`:

- an open container (`InventoryOpenContainerType` or `InventoryOpenAlwaysContainerType`) from its `interiorDimensions` in metres:
  `scu` is x · y · z / 1.953125 (1.25 m cubed), `cells` the product of `floor(side / 1.25 + 0.0001)` per
  side;
- a closed container (`InventoryClosedContainerType`) from its `capacity`:
  `SStandardCargoUnit` as it is, `SCentiCargoUnit` divided by 100, `SMicroCargoUnit` divided by
  1,000,000; it has no cells.

Each grid lists `port` path, `className`, `guid`, `container`, `shape` (`open` or `closed`), `scu`,
`cells`, `dimensions`, its `source` (the container Record and field) and an `issue` when its
capacity cannot be read. Open dimensions must be finite and positive. Closed capacity must be
finite and nonnegative. The ship's `scu` sums the readable grid capacities and rounds the
result to four decimals. `gridsWithIssue` counts the unreadable capacities, making the
reported SCU a lower bound when this count is positive. The open-grid and ship `cells`
counts are `null` if the count exceeds the `u64` range. Readable SCU stays available
independently of the cell count. The sum includes readable grids flagged `miningOnly` or
`invisible`. The v3 catalog exposes their capacity and both flags per grid.
See [Cargo grid facilities](catalog-ship-facilities.md#cargo-grid-facilities).
On LIVE, 76 grids carry an `issue`, in two kinds that are facts of the game data, not of the
reading: the Javelin's and the Hornet F7C's grids refer to `InventoryContainer` Records that do not
exist (dangling References, so no capacity), and `MISC_Hull_A_CargoPlate` is a `CargoGrid` item
without an inventory container component. Both are listed with their reason and add nothing to the
sum. About half of the ships have no grid in their Loadout and so `scu` 0.

Cargo that the Loadout does not reach (other containers, interior storage) is not counted.

In the catalog and SDK, `cargo.scuComplete` checks the reached grid capacities,
the uniqueness of their inventory Records and
resolution of occupied ports that declare `CargoGrid` or `Cargo`. When no grid is
reached, an unresolved attachment or undecided Loadout branch prevents a
confirmed zero if it could hide a grid. A cycle without nested entries can
repeat a fully resolved ancestor without adding a grid. A vehicle
implementation error alone leaves the empty total complete because the
implementation supplies no installed items.
`cargo.unresolvedLoadout` retains the broader diagnostics in either case. A complete SCU
measurement can still have unknown freight eligibility when a grid lacks a
mining classification.

### Loadout

`loadout` lists every port of the default Loadout that holds an Entity or an attachment that cannot
be resolved, depth first in port order: `port` (names joined by `/`), `className`, `guid`,
`origin` (`loadout`, `override` or `port_default`, ADR-0012), `suppliedBy` (a source: the Record
or XML Loadout file whose entry supplied the attachment, the Record that defines the port for
`port_default` (field `Components/SItemPortContainerComponentParams/Ports`), an included XML file as its own file), `unresolved` (the reason, or
`null`) and `dockedVehicle` (present and `true` for a docked vehicle: its `AttachDef.Type` starts
with `NOITEM_Vehicle`, ignoring case; it stays in its port and its own ports are not listed or counted). The walk
is `EntityNode::loadout` of `p4kx-assembly`, which the P4KX catalog's loadout kind shares.
