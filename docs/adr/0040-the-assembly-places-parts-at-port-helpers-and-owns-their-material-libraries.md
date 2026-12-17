# The Assembly places parts at port helpers and chooses their material libraries

Decided for issue #124. Evidence: `p4kx entity glb` over AEGS_Gladius, AEGS_Avenger_Titan,
ANVL_Hornet_F7C, RSI_Constellation_Andromeda and TMBL_Cyclone of LIVE
(`crates/p4kx-assembly/tests/real_archive/real_assembly.rs`), where 96% to 99% of the parts found their
helper or a node named like their port and 0 to 5 parts were skipped.

Amended by ADR-0321 for the rotation convention and by ADR-0150: it names ADR-0028 for the level-of-detail fallback, reads character
definitions, and corrects the sentences on equal materials, the Loadout's libraries, the waves and
the `.cdf` limit below.

## Layers

`p4kx-assembly` builds the Assembly and depends on `p4kx-extraction` (the Archive and model
readers) and `p4kx-gltf`. `p4kx-gltf` does not know the Assembly: it writes a `Scene`, a tree of
named nodes with a transform, each optionally holding a model and the material library to draw it
with. The Assembly turns its parts into such a scene. The name is glTF's; the glossary's
**Assembly** stays the Entity with its parts. Scenes are what #126 (shared meshes and textures)
and #127 (textures, palettes) extend; the writer already writes equal materials once, comparing
the glTF material including its name, so two libraries with the same colours cost one material
only when their materials carry the same name.

## Placement

A part sits in the space of its parent part. Its transform is the world transform of the node of
the parent's model that the port's helper names (`SItemPortDef` helper, matched ignoring case),
followed by the port's offset: the position in metres and the rotation in degrees, applied about X
first, then Y, then Z. Without a helper, or when the parent's model lacks it, the node named like
the port is used (the vehicle XML ports of #289 have no definition, and the names of their parts
are the node names); failing that the part sits at the parent's origin, and a helper that was
named but not found is an issue. An offset helper in the part's own model is undone.

A docked vehicle on a bare `itemport_vehicle_attach` Entity port can supply the mating
frame itself. This requires origin placement, no named helpers and zero port translation
and rotation. The parent socket selects the `hardpoint_docking_collar` or
`hardpoint_docking_port` family. For a unique matching node on the child, compose
the parent socket frame with a half turn about local Z and the inverse of the child's
full docking frame. Local Y then faces the other port and both Z axes agree.
The Constellation's independent `hardpoint_merlin_snap` frame checks the resulting
pose where present.

When a named helper is missing, a port-named node can repeat the declared offset. On the
Constellation Phoenix GS the fallback node has the same rotation as the offset and its
translation is one hundredth of the offset in parent model space. Composing the two would
turn the part twice and move it from the tail to above the cockpit. The Assembly uses the
declared pose once when both the rotation and the scaled translation match within `1e-5`
and a translation component exceeds that tolerance after scaling.

When no helper is named, the port node and offset can instead describe the same full-scale
pose, as on the Hyun. The declared pose is used once if the translation is nonzero and the
two bases agree within 0.002 per component. Translation components must agree within 0.1%
of the largest absolute declared component, capped at 0.02 m. A resolved helper, a rotation
alone or a distinct offset keeps the ordinary composition rule.

A missing named Entity helper can fall back to a translation-only socket. Two nonzero
coordinates must agree within 1 mm and any axial clearance must fit within 1% of the
largest absolute declared coordinate, capped at 0.2 m. The socket then identifies the
same mount and the declared pose supplies both position and rotation.

ADR-0321 validates the Ang3 convention above against the ports of the LIVE ships and pins it with
multi-axis tests; a real ship whose weapons sit wrongly is the signal to revisit it, in
`placement.rs` only.

The glTF node of a part is a child of the node of its parent part, not of the helper node inside
the parent's model: the helper's transform is folded into the part's own, so that the hierarchy
is the Loadout tree (`<port>/<entity>` below the parent) and a part can be hidden or replaced
(#128) without touching the parent's model.

## Material libraries

The Entity's `SGeometryResourceParams` names the model and can select its material library.
The main geometry uses the nonempty path in the component's Material node, then the path in
the geometry data. The Assembly can use a character definition binding or the model's
`MtlName` when the Entity supplies no library. A named library that is missing is an issue and the part is
drawn with the default material; the model's own library does not take over. Models are read
without their library (`Model::read_without_materials`, `MaterialStatus::Skipped`), and each
distinct library is read once per Assembly, a bare name relative to the model's folder, and shared
by every part that uses it. A `Part` holds its own `MaterialStatus`. A Loadout entry has no field
that names a library (ADR-0150).

## Painted shells and inner geometry

Simplifying a rigid shell can put its lining in front of the paint. The Assembly
can take complete meshes from a finer level of the same root CGA. It retains the
selected level, node transforms and material library. Each mesh keeps its own
geometry level, chunk and Archive source. The viewer, GLB writer and Blender
package use the same Assembly.

The comparison uses opaque paint and internal damage materials in six orthographic
views. It requires a fourfold reduction in exposed samples on comparable rays and
fewer exposed samples overall, counting gaps in the shell. Two layouts qualify.

- For separate parts, the Assembly takes the unambiguous parent and its direct
  `DMG_` child together and measures both in the parent's frame.
- For two layers in one mesh, only nearby, outward-facing layers on aligned
  panels establish a reversal. At least three quarters of the projected paint
  area must remain. At least half the larger footprint must overlap within one
  grid cell in depth. The comparison also checks the combined exposure of the
  lining and any separate inserts that stay at the selected level.

Both layouts preserve the original material slots. All finer meshes must use
populated slots, have valid primary UVs and fit the remaining Assembly vertex
budget. Level zero is unchanged.

The Golem OX cargo bed and its markings form one group. In level three both
meshes use an opaque internal tile. Level two replaces that slot with a masked
grate on the bed and a masked light on its markings. All other slots must
survive. The Assembly compares the opaque support frame in plan because the
thin sides would otherwise have the same weight as the load surface. At least
three quarters of the projected area must remain and at least half the larger
footprint must overlap within one cell in depth. The frame must close more
two-by-two patches than it opens. The group uses the budget left after the
covers and keeps both coarse meshes if either replacement fails.

The 600i front roof keeps the selected outer shell. Levels one through three
can omit the inner surface that is visible through the bay from below. The
Assembly takes only the missing child from level zero when all four opaque
material roles remain distinct and the child fits the vertex budget. The
same depth comparison used for a lined deck checks the child against the
retained shell in its parent frame. The garage and its lift remain separate.

## Limits and failures

Everything comes from the Archive and is untrusted. An Assembly holds at most 16,384 parts, at most
2^25 vertices counted per part, and is built no deeper than 2 × 32 + 2 levels. The Loadout's
32-level depth limit applies before flattening. Models are read in file order in waves of distinct
files in parallel, and no further wave is started once the models read so far hold the vertex
budget (ADR-0150); the parts are then taken in order, so the same Archive always gives the same
Assembly. A part over the
limit is left without a model and listed. An Archive key that is missing or wrong is not a part's
problem: it stops the build (exit code 7) instead of listing every part as unreadable.

A model that lacks the requested level of detail is read at the nearest lower level, and the
export counts those models. This is an exception to ADR-0028, which rejects a fallback from a
missing level; a model with no level at or below the request is read at its lowest (ADR-0150).

## Not decided here

Docked vehicles (#305), the vehicle implementation XML (#289) and exclusions and replacements
(#128) are not read or applied. Character definitions (`.cdf`) are read as ADR-0150 says.
