# Turret health in P4KX catalog v3

`configurations.turretHealth` exports every physical `SCItemTurretParams`
component. Use `(ownerRecordIndex.value, componentOrdinal.value)` to identify
the component within its build. `ownerGuid` retains the authored Entity GUID.

`healthModifierRecord` carries the component's scalar Reference declared for
`STurretHealthModifierDef`. When its status is `present`,
`healthModifierRecord.value.targetRecordIndex.value` identifies the matching
`source.recordIndex.value` in `definitions.turretHealthModifiers`. A null
Reference leaves the turret unlinked. A dangling Reference retains the
authored GUID and its target status. A declaration or resolved type mismatch
retains its own disposition and diagnostic.

`allowVehiclePilot` carries the original Bool selected by the component's
scalar `remoteTurret` StrongPointer. An explicit `false` is a present value.
A missing pointer declaration or a selected remote turret without the Bool
produces `absent`. A null pointer stays `null`. Unreadable and incompatible
pointer or field data keep their own states. Full provenance includes the
original pointer selection and the Bool where present. A readable variant
outside the supported pointer family has an informational diagnostic. The complete original
`remoteTurret` subtree, including its siblings, stays in `additionalFields`.

The definitions table includes independently selected modifier Records and
the resolved physical Records required by selected components. Physical
Records with duplicate GUIDs stay distinct. The Reference follows the
DataForge resolution order.

Use `equipment::durability::with_turret_health` to query the turret components
by physical Entity Record index or GUID. A resolved modifier index can be
passed separately to `equipment::component_definitions::with_turret_health_modifiers`.
The component query returns the original Reference, target identity, and the
`allow_vehicle_pilot()` cell.
Definition bodies and curves are read by the definition query.

Each definition's `damageMovementModifier.value` contains the inline
`BezierCurve` with `useLUT` and the ordered `points.value` array of `Vec2`
cells. Each coordinate keeps the original Single's `rawBits` and nullable
`finite` value. This is the authored curve. The catalog supplies no evaluated
movement, aiming or damage value. `additionalFields` carries other authored
values at each level. SDK cells and source-arena values carry their own
`containsEncryptedSource` marker. The public snapshot's source inventory is empty.

The installed-Archive witness compares the selected component's SDK markers with
the filtered Full Catalog and resolves the Catalog contributors to their physical sources. It also compares the independently selected definition's raw curve
points with the original DataForge values.

## Pilot access and control groups

On LIVE 5.0.205.33738 (change 13468618), an all-Entity query for
`Components[SCItemTurretParams].remoteTurret.allowVehiclePilot` returned
13 true values under `scitem/vehicles` and 158 false values under
`scitem/ships`. A ship-only query misses all 13 true values.

Both `mount_gimbal_s3_315p` and `anvl_hornet_f7c_ball_turret` have an
explicit false value. Their remote declarations also set
`turretOnlyUsableInRemoteCamera` to false. The one-seat examples show why
the flag by itself is insufficient to identify who fires a weapon. The
files inspected do not settle whether false excludes the pilot in other
control modes or is an unused default for these mounts.

The remote component supplies no controlling seat identifier. Some ship
ports do supply a link to a controller. In `anvl_paladin`, inspect
`hardpoint_seat_copilot` under `SItemPortDef.control.SCItemControlSeatParams`.
Its `userControl` priority group for `WeaponController` lists
`Remote_Turret_Middle` at 253 with default priority 255. This matches the
`controllableTag` on `hardpoint_controller_remoteturret_middle`. In
`rsi_polaris`, `hardpoint_copilot_weapon_controller` and
`hardpoint_copilot_turret_hangar` both carry `copilotSeat`. The latter
is a shared tag. It does not by itself resolve a seat or establish priority.

Across the 1,073 spaceship Records, 11,823 of 13,797 `SItemPortDef` entries
have an empty `controllableTag`. This count includes non-weapon ports.
`DefaultWeaponGroup` is `UNDEFINED` on 13,782 entries, `Gun1` on 14 and
`Gun2` on one. Those group names do not identify a seat. Keep explicit
controller associations where available. Neither the final arbitration
between controllers nor a general seat-to-mount mapping follows from these
fields.
The [control preset](catalog-combat-quality.md#control-group-preset)
is a user-editable scenario input. No rule establishes actual firing rights.

## Historical Full SDK cold measurements

A signed Windows AMD64 Release verifier from
`2f96f9714df44c2e7d27eacc5872292dc5a4fd8f` ran `with_turret_health(All)`
once per Build in separate fresh processes. The measurements include opening
the Archive and loading DataForge. Each snapshot retained Full source
references, with complete selected read coverage.

| Build | Rows | Pilot true | Pilot false | Null | Absent | Seconds | Peak private bytes | Peak working-set bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| LIVE 13220821 | 474 | 0 | 0 | 305 | 169 | 2.360 | 1,091,768,320 | 1,038,704,640 |
| PTU 13320575 | 478 | 12 | 158 | 308 | 0 | 2.107 | 1,115,058,176 | 1,031,335,936 |

The queries captured 334,907 and 338,195 source uses respectively. Each query
used one physical source. The counters stayed below 2,000,000,000 B. The
summary SHA-256 is
`a866874d138463dcc8fab07ae4391b9ac3d89781ef90829244d9aee2a6a63c85`.
The complete same-Build Catalog comparisons are tracked separately.


## Historical same-Build Turret Health parity on PTU 13320575

The signed `2f96f9714df44c2e7d27eacc5872292dc5a4fd8f` verifier
compared the installed PTU DataForge, the Full SDK query and the retained
Normal Full Catalog produced by merge `ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a`.
All 478 rows agreed. The installed census found 12 `true`, 158 `false` and
308 null pilot flags. The retained table used 338,188 source uses from one
physical source. The encoded frame and installed Build identity were
verified before and after the comparison.

The complete witness took 683.529 s and peaked at 3,062,652,928 B of private
commit and 3,001,769,984 B of working set. Its process includes the raw
DataForge census, the SDK query, and decoding and validating the retained
Full Catalog. The isolated SDK measurements are above.

Witness receipt SHA-256
`0d38c12bf46586d2e8f3514de803120015653526a50ae2b1db9ecd004b4ee782`.
