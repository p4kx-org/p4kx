# Authored inventory interactions

`configurations.interactions` contains one row for each selected physical
`SEntityInteractableParams`, `SInteractionStateMachineParams` or
`KioskInteractionEntityComponentParams` or `SEntityComponentCarryableParams` component.
Its owner is identified by Record GUID,
physical Record index and component ordinal. Repeated declarations keep their original positions.

An `interactable` row retains its ordered shared declarations, interaction points, three task
families and menu title. Shared interaction identities, flags, display enums, tag links and the
two predicate lists retain their individual origin cells. An interaction point keeps its
WeakPointer to the authored shared object, alongside its helper, geometry and presentation fields.
Localized `DisplayName` values use the catalog game-text domain. Authored `Name` identifiers
remain source strings. Task selectors retain the authored strings and enum values. Concrete and inherited parameters remain in their original value arena.

A `stateMachine` row keeps state types, states, modifiers and transitions in source order. The
default, next-state, automatic transition, point and sequence links retain their actual WeakPointer
target. Record targets and owned-instance targets carry their original identities and locations.
The same target can appear in multiple independently sourced slots. Null pointers, missing members
and stored empty arrays have distinct states. Cargo occupancy modifiers retain their authored
vacant and occupied state links. Hacking modifiers retain the authored error, reset and success
state links in the same order and physical state category. [Hacking devices](catalog-hacking-chips.md#hackable-devices)

A `kiosk` row carries the original `supportWalkToAlignInVR` Bool from its component. The
sourced cell distinguishes a stored `false` from a missing field or invalid storage.
The SDK's `with_interactions` exposes the same row and the
`support_walk_to_align_in_vr()` accessor. Other authored kiosk members remain in
`additionalFields`. The flag describes the stored declaration.

On PTU 13260598, an independent read of one selected Item Record matched the
stored `false`, original Components position and payload provenance returned
by the SDK. Peak private commit was 1,115,238,400 bytes, and peak working set
was 1,034,334,208 bytes. Generic DataForge inspection covers Kiosk components
outside the Catalog's normal Entity selection.

A `carryable` row keeps the original `gripData` class and the ordered `grips` array. Each
grip preserves its `carryStyleID`, `handGrip` and optional `offHandGrip` helper, and
`carryParameters` width, height and depth as sourced Single values with original bits.
Each hand grip retains its local `offset` (`QuatT`). Its `rotation` (`Ang3`) and
`position` (`Vec3`) carry independently sourced `x`, `y` and `z` Singles.
The SDK exposes the same fields through `with_interactions`, `grip_data()` and
the hand grip's `offset()` accessor. Stored empty arrays, null pointers, and absent
or unsupported declarations have separate source states. These components keep their
original coordinate representation.

On PTU `13284307`, an independent read of one backpack's original Carryable
component matched all 24 coordinate values across its two grips and four hands.
Full and MarkersOnly returned the same stored bits and encryption markers. Full
also matched the original physical coordinates of each Single. The selective
comparison ran in 12.35 seconds and peaked at 1,114,005,504 private bytes.

Polymorphic predicates, dispatchers, animated parameters and other modifiers retain their
concrete source types and raw original members. Additional fields also preserve point
presentation and unmodeled source extensions. The inventory configuration's interaction link
can join to the same physical owned instance as a point or state link. These declarations
describe authoring data and carry the per-value encryption marker.

## Installed interaction source check

On LIVE 13220821 and PTU 13329268, the [scoped source check](../crates/p4kx-export/tests/real_archive/real_archive_inventory_interactions.rs)
matched three original components across two physical owners. It checked one authored
condition member, one ordered action slot, two modifier payloads and 35 WeakPointer
instance targets. The selected original action has no extra parameter members. The synthetic
mutation check exercises stored additional action parameters and rejects omitted or reordered
source slots. The LIVE check ran in 6.87 s at 1,091,928,064 bytes of peak private commit.
The LIVE receipt SHA-256 is `3697af3aae65c31d6c6a7ea5f40b7752ba2e0f7b98ed445a277b9fb62b25c54d`.

The PTU check ran in 1.215 s. Private commit peaked at 1,114,877,952 bytes and
the working set at 1,047,748,608 bytes. The PTU receipt SHA-256 is
`ee9163e10cbfd018bfe120e712b92e6a8232e4b8e9e99dd89da6360477f6cee4`.
