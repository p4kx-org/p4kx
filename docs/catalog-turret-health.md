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
values at each level. Each sourced cell and source-arena value has its own
provenance and `containsEncryptedSource` marker.

The installed-Archive witness compares a selected component's complete SDK
and filtered Catalog rows after resolving every contributor to its physical
source. It also compares the independently selected definition's raw curve
points with the original DataForge values.

## Installed Full SDK cold measurements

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
