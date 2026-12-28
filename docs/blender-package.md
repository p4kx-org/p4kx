# Blender package

A Blender package is a folder that describes an Assembly in files any importer can read: a scene
description, shared GLB meshes and external textures. It does not depend on Blender's file format, so
new Blender versions do not break it; the [Blender add-on](../blender_addon/README.md) imports it
([ADR-0093](adr/0093-the-blender-add-on-is-an-extension-that-reads-and-validates-a-package-without-blender.md)),
and so can any other tool. `p4kx entity package` writes it ([ADR-0083](adr/0083-a-blender-package-is-a-versioned-manifest-with-shared-glb-meshes-and-png-textures.md)),
and `p4kx character package` writes a Character in the same format, see
[Characters](#characters), and `p4kx interior package` an Interior on its own.

The JSON Schema of `scene.json` is generated from the Rust types of `p4kx-blender` and checked in
as [schemas/blender-package.schema.json](../schemas/blender-package.schema.json); a test fails
when the two differ (`P4KX_BLESS=1 cargo test -p p4kx-blender --test schema` regenerates it).

A note on words: a **node** of the package is a placed Entity (a **Part** of the Assembly in the
glossary); a **mesh** of the package is a GLB file with the geometry of one model.

## Game shaders and system skies

The two export switches work independently on Entity, Interior and Character packages.
Both are off by default. In the desktop app select **Blender package**, then select
shader translation and the desired lighting. For example, from PowerShell with a
configured Archive key, write two separate packages under the current folder.

```powershell
p4kx entity package $archive AEGS_Idris_M --game-shaders --system-sky stanton --out ./idris-m
p4kx entity package $archive AEGS_Javelin --game-shaders --system-sky pyro --out ./javelin
```

Use **Presentation scene** in Blender for the system lighting. A regular import
leaves the current camera and world alone. Increasing `--texture-mip` reduces
texture size. The system environment keeps its resolution.

- `--game-shaders` reads the Archive's compiled Vulkan permutations and material
  flags. Rust resolves the vertex inputs, parameters, layers and image bindings,
  specialises the pixel shader and checks the resulting operations numerically.
  The optional `shader_graphs` field names `shader-graphs.json`. Its schema 1
  stores shared node graphs by variant, parameters and texture IDs by material,
  and a reason per untranslated material in `fallback`. The add-on builds Blender
  node groups from this data. It does not execute binary shader programs.
- Character packages with game shaders resolve CHF texture IDs through the
  Archive's character generation table. Skin materials use the two blemish
  maps, up to three makeup masks and the tattoo map selected for that face
  or body part. The shader receives per-channel colours, opacity, smoothness
  and metalness, signed tile offsets, freckle and sun spot controls, tattoo
  age and hue. A standalone GLB does not bake these layers into its base colour.
  A texture-only CHF without face DNA needs a matching character as its base.
- Height-enabled surfaces retain the shader's view-dependent height lookups.
  The **Parallax** control sets the displacement of the selected part's material.
  Zero disables the depth effect. The underlying triangles stay fixed.
- Scene lighting uses Blender's Principled model. Some lighting, camera derivatives
  and dynamic inputs differ from the engine. A runtime display has no live game
  feed. Replace its blank **P4KX Display** image to provide screen content.
  Hair uses the mesh's depth without the game's screen-space intersection fade.
  Unsupported shaders keep their ordinary materials. Skinned creature Entities
  retain their embedded GLB materials.
- `--system-sky` selects `stanton`, `pyro` or `nyx` from the installed Archive.
  The optional `system_sky` field records the system, the star's sRGB colour and
  `system-sky.exr`, a 4096 by 2048 linear equirectangular image. Rust uses the
  system placement, the placed sky meshes and their nebula materials. The world
  illuminates the subject and appears in reflections. The camera background,
  key light direction, fill, rim and exposure are adjustable presentation settings.
- The receipt binds the manifest, graphs, textures and environment by SHA-256.
  A changed graph falls back to ordinary materials. A failed verification of a
  declared environment prevents its import. A missing required Archive member
  prevents publication of the requested package.

## Vehicle attachment diagnostics

The Javelin can name separate front, middle and rear side turret classes even
when the Archive contains only the shared class. For these six mounts the
exporter checks the shared Record's model and ports, selects the model for
each station and applies the nested Loadout. For missing capital ship or test
variants of the S4 Gatling on those mounts it can use the standard S4 model.
An existing class or an explicit Loadout change takes precedence.

The package reports each substitution as `vehicle_class_fallback` with the
requested class, selected class and model. An `integrated_geometry` issue
identifies an interior already present in the turret at the requested level
of detail. Neither diagnostic counts as a skipped part. Unresolved classes
and missing models remain visible in the issue list. Use `entity loadout`
to inspect the original class references.

## Embedded GLB JSON budget

The package exporter, standalone validator and Blender importer share a 16 MiB budget
(16,777,216 bytes) for each GLB's padded JSON chunk. The exporter reports the required
padded size and the budget if it cannot finish a mesh. A refused export leaves the
previously published package in place. The validators report a budget refusal separately
from malformed GLB headers or JSON. The structural checks stream past the binary chunk.
Standalone GLB exports use the GLB format's own length bounds.

The Windows Blender 5.3 validator used about 152 MiB of peak working set for a synthetic
animation GLB whose JSON reached the budget. A package with about 66 MiB of binary data
and 77 KiB of JSON used about 26 MiB in the structural and receipt validator. Metadata
shape also affects memory use.

## Authored item classification

Assembly Entity nodes can include `entity.classification` with typed
`item_type` and `subtype` values from the original selected Entity Record's
`AttachDef.Type` and `AttachDef.SubType`. Text keeps its original spelling.
An authored empty string has state `present`; an absent declaration, null,
unreadable value or incompatible source shape has its own state.

Each field carries `sourceUsesRefs`, `sourceSetComplete` and
`containsEncryptedSource`. References resolve in the manifest's
`entity_provenance` inventory. The owning DataForge Record and selected
component field are tracked independently for every Entity, including nodes
without meshes. For unreadable strings, an invalid offset contributes only
when the DataForge decoder used the stored offset to produce the failure.
The unread target adds no contribution. Synthetic gear, bone attachments and
Interior groups do not carry an Entity classification. Shared mesh identities are unaffected.

Package version 1.16 adds these optional fields. Older manifests remain
readable, and Blender can import the scene independently of the metadata.

## Baked vehicle light placement

The optional v1.16 `light_placements` member contains one evidence row per supported
baked light in a directly declared vehicle container. Each row references the exact
light `node`, its `owner` entity node and the direct `container` node by ordinal in
`nodes`. Repeated source containers may have separate rows and different results.
Nested containers have no inherited vehicle owner.

The matrices in this member are three row-major affine rows in original CryEngine
Z-up coordinates and metres. `original_light` is the retained baked frame,
`original_group` is the authored group transform, and `effective_light` is the
frame used before the package's glTF basis and light-axis conversion.
`anchor` retains the matched interaction offset and corrected group frame, or a
specific unresolved status. `helper` retains the observed same-owner helper origin
and its rest frame when the helper could be bound. `preview_state` records the
selected state used by the existing static preview.

Resolve each sourced datum's `sourceUsesRefs` in this member's `sourceInventory`.
An encrypted contributing entry is reflected immediately in
`containsEncryptedSource`. An incomplete contribution set without affirmative
encryption evidence has an unknown marker. The rendering importer uses the
ordinary `nodes` hierarchy and transforms.

## Layout

```text
<package>/
  scene.json            the manifest
  receipt.json          SHA-256 inventory for the package
  meshes/m0001.glb      one GLB per distinct mesh
  meshes/m0002.glb
  textures/t0001.png    one PNG or DDS file per distinct texture
  material-sources/s0000.jsonl.gz    optional authored companion for each retained material library
```

- When an Entity package retains authored material libraries, the manifest links each library to
  its [material-source companion](#materials). The receipt covers the compressed companion files.
- The mesh and texture file names are ids made by the writer (`m` or `t` and
  at least four digits); a name from the Archive never becomes a file name, so no name can lead
  out of the package. Mesh ids number the meshes from 1 in the order of their first node. Texture
  ids number the textures in the order of their first use, and a texture that could not be
  written leaves a gap, so ids are not always consecutive.
- The writer records the manifest and receipt in staging before publishing the complete folder.
  An authored SOC scene, when requested, adds `authored/soc-scene.json`.

## Writing a package

`p4kx entity package <archive> <entity> --out <folder>`. The Loadout, the parts, `--lod`,
`--exclude` and `--replace` are those of `p4kx entity glb`; `--texture-mip <n>` picks the mip of
every texture and `--no-vertex-colours` leaves the vertex colours out of the meshes.
`--interior` adds the Entity's Interior as for `entity glb --interior` (ADR-0086), see
[Interiors and lights](#interiors-and-lights).

For a rigid hull, the Assembly can use finer geometry from the same model
where simplification exposes the lining through the paint. Both layers
can belong to one mesh or to a panel and its insert. The ARGO MPUV cargo
container also uses finer geometry when all four step supports are missing
and the complete supports are present at level 0. At level 3 the Assembly
can recover a complete group of landing covers on the Hyun or paired rear
engine mounts and nacelles on the MOLE and MOTH from level 2. This requires
matching model identity, hierarchy, materials and bones, valid meshes and
enough space for the whole group. In a vertex map,
`selectedLod` identifies the model level. Use `geometryLod` and `geometryChunk`
together with the source references to locate the mesh in the Archive. A chunk
number alone can refer to different data at different levels.

A creature Entity whose skeleton the Archive holds is written as one skinned rig mesh, see
[Creatures](#creatures); without its skeleton it is written as static meshes, without bones or
weights. The package holds no animations; `entity glb --animations` writes them (ADR-0307).

`p4kx interior package <archive> <container>... --out <folder>` writes the Interior of a socpak
container on its own, with `--lod`, `--texture-mip` and `--no-vertex-colours`: the same nodes,
props and lights as `entity package --interior`, see
[An Interior on its own](#an-interior-on-its-own).

The desktop window writes the same package: the export dialogs of an Entity, of an Interior
container and of the Character of the Characters tab offer "Blender package" next to "GLB file",
with the same choices, a folder instead of a file, progress and Cancel (ADR-0104, ADR-0139). The
Character package of the window carries the animations of the Character's animation folders unless
"None" is chosen; the window has no choice of single clips. The
rules below apply to it as well.

- The output is checked before the Archive is opened (`p4kx_blender::check_output`). The folder
  must not exist, or be empty, or hold a package an earlier run wrote: `scene.json` with the
  format name, a `meshes` folder holding only `m<digits>.glb` files and a `textures` folder
  holding `t<digits>.png` or declared `t<digits>.dds` files. A package may also contain its
  receipt and authored SOC companion. The earlier package is then replaced. Any other folder or
  file is refused with exit code 2 and left alone.
- A folder inside a Star Citizen installation is refused with exit code 2.
- Everything is written into a temporary folder `<name>.p4kx-<process id>.part` next to the
  target, which replaces the target once the package is complete; the check above is repeated
  just before. The earlier package is moved aside to `<name>.p4kx-<process id>.old` and removed
  after the new one is in place; if the move fails it is moved back, and if that fails too the
  error names the `.old` folder. Every file is flushed to disk before the move, and on Unix the
  folders too. A move that fails with access denied or a sharing violation, because a virus
  scanner, the indexer, an Explorer preview or a shell holds the folder, is tried again for about
  600 ms (on Windows only); the error then says that the folder is in use. After an error or a Ctrl+C the
  temporary folder is removed, so are the parent folders the run created, and an earlier package
  is still there. A second Ctrl+C ends the process at once and can leave the temporary folder
  behind.

Mesh and texture paths use forward slashes and match the case of every directory and file in
the package. The add-on reports the expected and actual spelling when an existing asset path
has different case, including on case-insensitive filesystems.

## Mesh validation before import

The Blender add-on checks each mesh referenced by a supported scene node before it creates
collections or objects. It checks the GLB version, file length, chunk order and bounds, embedded
buffer ranges, and references used by geometry, materials, rigs and animations. The check bounds
the JSON chunk to 16 MiB and seeks over the geometry payload. A GLB that refers to an external
buffer or image is refused.

A node may keep its transform and children when filtering removes all of its geometry.
Such a node needs no mesh or skin. The preflight rejects a skin without a mesh, a mesh
without primitives and a primitive without any attributes. It accepts custom attributes.

If a mesh is missing or fails validation, Blender reports the mesh ID and the reason. The
remaining valid meshes and scene nodes still import. The add-on checks any recorded nonzero
file size and requires manifest material indices to be unique and within the GLB material
array. It also compares reported geometry counts for triangle meshes. Shared position
accessors count once per emitted mesh, and each primitive contributes its triangle count.
Older packages may omit these counts. Blender's glTF importer still checks that it can read
the assets.

### Validate a package without Blender

From the repository's `blender_addon` directory, run the validator with Python 3.13.

```powershell
python -B -m p4kx_importer.validate_package 'D:/exports/ship-package'
```

The command checks all declared mesh files, manifest textures and the format and hierarchy of
any declared authored SOC companion. It prints
JSON to standard output and leaves the package folder untouched. `structure.status` is
`valid`, `partial` when the package has warnings or geometry counts could not be compared,
or `failed`. The command exits with status 1 for a structural or digest failure.

The validator discovers `receipt.json` at the package root. Pass
`--receipt 'D:/exports/package-receipt.json'` to use an external inventory. A schema-1
receipt has a `files` array of `path` and `sha256` pairs. Paths are relative to the
package folder. The writer records `scene.json`, every mesh and texture, and any authored
SOC companion in path order. An external receipt may list a subset of declared files.
`digests.status` reports `absent`, `partial`, `verified` or `failed` independently of
structural validation. A declared file that cannot be read is `unavailable`. A receipt
row that the manifest does not declare is `unknown`. Older packages can be checked with
an absent receipt.

The built-in receipt records the generator name and version and the archive Build when
available. A missing Build is `null`. Builds can supply an exact source revision through
the compile-time `P4KX_SOURCE_REVISION` input, a full lowercase Git object ID. Official
native builds take it from their checked-out source revision. The hash
inventory establishes consistency of the package bytes. Its source metadata describes the
exporting build and archive context. The source revision identifies the exporter code.
Native release fixtures bind the complete package
exchange separately to a workflow revision and the exporter binary digest.

## `scene.json`

All lengths are metres, all transforms are relative to the parent node. Writers add fields in
minor versions, so a reader ignores fields it does not know. Absent optional fields are not
written.

| Field | Meaning |
| --- | --- |
| `format` | Always `p4kx-blender-package`. |
| `version` | `<major>.<minor>` of the package format. Exports use 1.21 when no later versioned fields are present, 1.22 with fitted paint provenance, 1.23 with a palette decal texture, 1.24 with Character body-zone addresses, 1.25 with addressed scene provenance, 1.26 with verified import data or 1.27 with planar or ambient lights. |
| `generator` | `name` (`p4kx`) and `version` of the program that wrote the package. |
| `source` | `channel` (the Channel folder, e.g. `LIVE`), `build` (`branch`, `version`, `public_patch`, `change_number`, `build_id` of the Archive's build manifest) and `entity` (`class_name`, `guid`). `channel` and `build` are absent when unknown. A Character package (1.3) also has `character` (`name`, `body`, `chf`, `loadout`), see "Characters", and puts the Character's name in `entity.class_name` with an empty `guid`. |
| `coordinates` | `basis` is `gltf_y_up` and `unit` is `metre`. A reader refuses a `basis` or `unit` it does not know. |
| `options` | What the package was made with: `lod`, `texture_mip`, `vertex_colours`, `exclude` (ports) and `replace` (`port`, `entity`). |
| `nodes` | The scene hierarchy, see below. |
| `meshes` | The GLB meshes, see below. |
| `textures` | The external textures, see below. |
| `materials` | The material descriptions, see "Materials". Added in 1.1; absent in 1.0 packages. |
| `material_libraries` | Original authored library-root descriptions (1.9), once per distinct retained reader path/root; optional and default-empty for older manifests. |
| `default_material` | The optional physical Archive fallback lookup for material IDs that need one, see "Meshes". |
| `palettes` | The tint palettes, see "Palettes". Added in 1.1; absent in 1.0 packages. |
| `palette_provenance` | Optional source proof for palette fields and each node's selection. |
| `paint_provenance` | Optional root hull paint identities and their exact observed origins (1.22). |
| `scene_provenance` | Optional field-addressed scene evidence and its shared source inventory (1.25). |
| `import_cache` | Optional PNG statistics, slot colours and local collision vertices (1.26). |
| `issues` | What could not be resolved or written. |

`format`, `basis`, `unit`, `Texture.format`, `colour_space`, `alpha`, `Node.kind`,
`Issue.origin`, `usage`, `alpha_mode` and the `palette` of a material or layer are enumerations in
the schema.

### Coordinates and composition

The meshes are glTF files, so they are Y up. The writer converts the transforms of the nodes from
the game's Z-up axes to the same axes (`x` stays, `z` becomes `y`, `y` becomes `-z`), so
`basis` is `gltf_y_up` for everything in the package and an importer only maps glTF's axes to its
own (Blender's glTF importer does exactly that).

A node's local matrix is composed as in glTF: `M = T ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â· R ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â· S`, with the translation `T`, the
rotation `R` from the quaternion and the scale `S`. The matrix of a node in the scene is
`M(parent) ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â· M(node)`, from the root down. A mesh is placed by that matrix times the identity
transform of the root node of its GLB file; the mesh file's own nodes are in the space of that
root. A negative X scale is a mirror; a reader that cannot mirror flips the winding of the mesh.
A shear in the game's transform is not stored.

### Nodes

`nodes` is the scene tree in parent-before-child order.

| Field | Meaning |
| --- | --- |
| `kind` | What the node places: `entity`, or in an Interior (version 1.2) `container`, `object` or `light`, or (version 1.3) `character`. Later minor versions add kinds; a reader skips nodes of a kind it does not know, with their children. |
| `name` | `<port>/<entity>` (the class name for the root) for an `entity`, `landing_gear/<bone>` for a landing gear, the name from the Interior's files for the other kinds; use it as the object name. |
| `path` | The port names from the root joined by `/`, with `landing_gear/<bone>` for a landing gear of the Entity at that path, below `Interior` the names of the nodes joined by `/`; empty for the root. |
| `parent` | Index of the parent in `nodes`; absent for the root. |
| `entity` | `class_name` and `guid` of the Entity; present for the kind `entity`, absent for the others, a landing gear included. |
| `light` | The light, see below; present for the kind `light`. |
| `mesh` | Id of the mesh drawn at the node; absent when the node draws nothing. |
| `translation`, `rotation`, `scale` | The local transform in glTF axes: a vector, a unit quaternion `[x, y, z, w]` and a vector. |

### Interiors and lights

With `--interior` the root Entity gets one more child, the node `Interior` (kind `container`,
path `Interior`). Below it, in the order of the Entity's Record, hang the containers the Entity
names, placed at their bones as in ADR-0086, and below each container the nodes ADR-0081 and
ADR-0087 describe:

| Kind | What it is | `mesh` | `entity` |
| --- | --- | --- | --- |
| `container` | The group `Interior`, a container, or a `.soc` file a container streams. It draws nothing and only gives its children a place. | absent | absent |
| `object` | A model a `.soc` file places, or a prop; also, in any package, a landing gear of an Entity (ADR-0210), a child of that Entity's node. The mesh is absent when the model could not be read; the issue says why. | the mesh drawn | absent |
| `light` | A punctual light, rectangular emitter or local fill. | absent | absent |

Objects share meshes with each other and with the Entity's parts as everything else does (same
model, material library and palette). An Interior model or prop has a tint palette (ADR-0199) when
the `.soc` file or the class Record of a prop names one, or its material library names a default;
the package, which reads the Archive's DataForge for an Interior when it has one, then lists it
as for an Entity's part. Paths and names come from the Archive and are untrusted text.

### An Interior on its own

`p4kx interior package` (ADR-0126) writes a container without an Entity around it, in format 1.3
and without a new field. The root of the scene, a node with no `parent`, is the container's own
node (kind `container`, `path` its name), at the identity transform; below it hang the `.soc`
files, the nested containers, the objects and the lights exactly as below a container of an
Entity's Interior, with paths that start at the root's name instead of `Interior`. There is no node
of the kind `entity`. `source.entity.class_name` is the file name of the container's Entry without
its folder and extension, and `guid` is empty, as for a Character. Everything else, the meshes,
textures, material descriptions and issues, is as for an Entity, with one difference: layer materials and
textures are looked up in the Archive the container chain starts in, so a texture that exists only
inside a container is listed among the issues as a texture that could not be written.

A `light` node has a `light` object:

| Field | Meaning |
| --- | --- |
| `kind` | `point`, `spot`, `directional`, `planar` or `ambient`. Unsupported lights remain in the issues as `light_unsupported`. |
| `plane_size` | Full width and height in metres, both positive. Only present for `planar`. |
| `colour` | Linear red, green and blue, each in 0 to 1. The engine stores the colour linear and it is written as stored; with a colour temperature it is multiplied by the colour of a black body (ADR-0087, ADR-0199). |
| `intensity` | The engine's value, not converted: its unit is not documented, so it only compares lights of one package. Never negative. |
| `range` | Metres beyond which the light has no effect; absent when the engine gives none. |
| `inner_cone`, `outer_cone` | Radians from the axis, for the kind `spot` only: where the falloff begins (0 today) and where the light ends (half of the projector's opening angle, at most a quarter turn). |

Planar and ambient lights require a positive range. Inactive instances have zero intensity.
The add-on uses a rectangular area light for a panel and a shadowless point with zero
specular contribution and a soft radius of half the range for local ambient fill.
GLB uses a hemispherical spot and a ranged point respectively (ADR 0420).

**Direction.** The node's transform is already turned so that the light shines along the node's
local -Z axis, as glTF and Blender lights do (the engine's lights shine along +X; the writer
applies the same rotation as `entity glb`). An importer needs no correction beyond its axis
conversion.

**Mapping in the Blender add-on** (approximate, because the intensity has no unit): `point`,
`spot` and `directional` become a point, spot and sun light; the colour is carried over; a point
or spot light gets 10 W per unit of intensity and a sun 1 per unit, both times the import
option *Light strength*; a spot's size is `2 * outer_cone` between 1 and 180 degrees and its
blend `1 - inner_cone / outer_cone`; a `range` becomes the light's custom distance. The mapping is
`blender_addon/p4kx_importer/lights.py`.

### Characters

`p4kx character package <archive> --out <folder>` writes a Character: the head of a CHF file
(`--chf`), pieces of armour and clothing (`--piece`, `--loadout`) on the default body of the CHF's
or the chosen variant (`--body`), with expressions (`--expression`, `--no-expressions`) and
animations (`--anim`, `--anim-from`), all as `chf glb` and `armour glb` take them
([ADR-0107](adr/0107-a-character-is-written-as-one-rigged-glb-mesh-behind-a-character-node.md)).
`--materials textures` (the default) embeds the textures at `--texture-mip` in the GLB,
`--materials colours` writes plain colours. The output rules are those of `entity package`.
Rigid pieces use the same physical holder port and bone transform as `armour glb`.
A loadout overlay resolves the slot against its current holder before producing the rig.

A Character package has one rigged mesh. Its default form needs no external textures.

- `nodes` has one node of the kind `character`, named after the Character (`--name`, else the
  CHF's file name, else the body variant), at the identity transform, with `mesh` `m0001`. Its
  `source.entity` is the required placeholder with the same name as `class_name` and an empty
  `guid`. `source.character` says what the Character was made from: `name`, `body` (the code of
  the body variant), `chf` (the CHF's file name without its folder) and `loadout` (as the user
  named it), the last two absent without a CHF or a Loadout.
- `meshes/m0001.glb` is the Character as `armour glb` writes it: the bones as nodes, one glTF skin
  over them, a skinned mesh per part named after it, the sparse morph targets of the head named by
  `extras.targetNames` and the animations as glTF animations. Its materials are in the file; the
  mesh lists no `materials`. With `--game-shaders`, the top-level `textures`, `materials`
  and `palettes` also describe the external shader inputs. A GLB material's
  `extras.p4kx_surface` selects an entry of `rig.surfaces` by piece and library slot.
  The first component of the surface key is the zero-based index into `rig.parts`.
  Each part can reference its own `palette_id` in the top-level `palettes` array.
  A part without that field supplies no paint. A material's default palette path
  identifies a source record and cannot be used as a package palette ID.
  Ambiguous bindings keep the embedded GLB material.
  On textured eyes the diffuse alpha masks the iris tint. The sclera stays opaque.
  The add-on uses the red opacity channel for hair strands and inverse transmission
  for scalp and beard coverage. Glass retains its own transmission settings.
  A GLB material may carry `extras.p4kx_shader` when its source materials agree on
  `HumanSkin_V2`, `Eye` or `HairPBR`. The optional [presentation scene](../blender_addon/README.md#open-a-presentation-scene)
  uses this hint for shading and portrait framing. Readers can ignore it.
- The mesh has a `rig` that says what the file holds:

| Field | Meaning |
| --- | --- |
| `body` | The body variant, `male` or `female`; absent for a creature (1.8). |
| `skeleton` | The file the bones come from, below `Data`: the skeleton file of a Character, the geometry file of the root of a creature. |
| `bones`, `skinned_meshes`, `morph_targets` | How many bones, skinned meshes and morph targets the file has. |
| `embedded_textures` | How many PNG images the GLB embeds. |
| `parts` | The skins worn on the skeleton, the body first: `name` (the node's name in the file), `origin` (`body` or `piece`, and from 1.8 `skin`, a skin of a creature), `file` (the skin in the Archive) and `morph_targets`. |
| `animations` | The animations in the file: `name`, `duration_seconds`, `additive` (its keys are offsets to a pose, which glTF cannot say), `channels` and `keys`. |

Pieces that cannot be fitted to the body and animations that fit nothing are `issues` with the
kinds the `armour glb` report uses (`origin` `assembly`). Animations left out for the same reason
(no track fits, or the budget of values is used up) are one `animation_not_used` issue whose
`reason` gives their count and the names of the first three, so `scene.json` stays small however
many animations a command is given.

The add-on imports a `character` node's mesh once for that node, not as an instance, so that the
armature can be posed: the armature, the skinned meshes below it, the shape keys of the head and
the actions are objects and data of the scene, with the armature below the node's empty. The
library entry point is `p4kx_blender::write_character_package`.

### Creatures

`p4kx entity package` of a creature whose root geometry is a character file outside the human rigs
and whose skeleton the Archive holds, with a skin bound to it (`Assembly::creature_skins` yields a
part, ADR-0275), writes a package with one mesh, the rig form of a Character
([ADR-0316](adr/0316-a-creature-with-its-skeleton-is-packaged-as-one-skinned-rig-mesh.md)):

- `nodes` has one node of the kind `entity`, the root Entity at the identity transform, with its
  `entity` and `mesh` `m0001`; it is not a `character` node. `source.character` is absent.
- `meshes/m0001.glb` is the Assembly as `entity glb` writes it: the skeleton as bone nodes, one glTF
  skin over them, a skinned mesh per skin part, and the parts that hang on a bone or an item port
  below their nodes. Its materials are in the file, with the textures embedded at `--texture-mip`;
  the mesh lists no `materials`, `geometry` is the root's geometry file and `textures`,
  `materials` and `palettes` are empty. The file has no animations and `rig.animations` is empty.
- `rig` has no `body`; `skeleton` is the root's geometry file, `parts` lists the parts with a
  skinned mesh (`origin` is `skin`), `bones`, `skinned_meshes` and `morph_targets` count what the
  file holds.
- The `issues` are those of the Assembly, bones the skeleton lacks included, and the textures the
  file could not embed (`origin` `texture`, `kind` `texture`). The Interior of `--interior` is not
  written and is one issue, `interior_not_written`.
- The textures are embedded at `--texture-mip` (default 0), so the file is large: about 110 to
  120 MB for a creature of the LIVE Archive. `--texture-mip 1` makes it much smaller.

A creature without a skeleton file, whose skeleton has no bones, or that wears no skin (for
example after `--exclude` of its skin port) is written as before: static meshes, no `rig`, its
issues listing the skeleton as missing or unreadable. The add-on imports the
rig mesh once for the node, as for a Character; the armature, the skinned meshes and the other
parts come in below the node's empty.

### Meshes

A mesh is one GLB file with the geometry of one model. Nodes that draw the same model with the
same material library and the same tint palette draw the same mesh, so a gun that appears eight
times is one file with eight referencing nodes: an importer links one mesh data block to eight
objects. The sharing is that of the Assembly ([ADR-0077](adr/0077-scene-meshes-are-shared-by-model-level-and-material-library.md),
[ADR-0080](adr/0080-assembly-materials-take-the-palette-of-their-part-and-share-textures.md)).

| Field | Meaning |
| --- | --- |
| `id`, `file` | The id and the file relative to the package folder (`meshes/m0001.glb`). |
| `geometry` | The geometry file the model was read from, below `Data`. |
| `palette` | The name of the tint palette the mesh's colours were taken from; absent without one. |
| `palette_id` | The id of that palette in `palettes` (1.1); absent without one. |
| `instances` | How many nodes draw the mesh. |
| `bytes`, `vertices`, `triangles` | Size of the file and of its geometry. |
| `rig` | The skeleton, parts, morph targets and animations of a Character's mesh (1.3) or of a creature's (1.8), see "Characters" and "Creatures"; absent for a static mesh. |
| `materials` | The materials of the mesh in the order of the glTF materials in its file: `index` is the index in the file's `materials` array, `name` the glTF material's name, and `textures` the ids of the `diffuse`, `normal` and `specular` textures that were written for it, each absent when the material names none or it could not be written, and, from 1.1, `material`, the id of the material's description in `materials`, absent for a synthetic fallback. Match by `index`; names can repeat. |

The file is a plain GLB: one scene whose root node (named after the Entity's class name) has the
identity transform, the nodes of the model below it, plain-colour materials with the tint palette
applied and no embedded textures.

From 1.1 every glTF material in the file has `extras` `{"p4kx_index": <index>}`, its index in the
file's `materials` array, the `index` of the matching entry in the manifest's `materials` list of
the mesh. Blender can create separate materials for primitives with and without vertex colours
that use the same glTF slot. The add-on applies the slot's description to every material with
the matching index. `p4kx entity glb` files omit this package property.
For a [runtime screen](model-materials.md) without a
static image, a supported inactive glass display uses its darker `BackColour`
for both the material preview and Principled base colour. A static emission
image keeps its own mapping.

For a signal-only `Monitor` on dense glass, the importer approximates the
missing signal as a switched-off screen in Workbench and the material graph.
For a paired-noise `Ping` effect it uses the authored colour and emission
without the animated field. Both approximations produce an import warning.
The original texture bindings and parameters remain in the material description.

For a pulsing `UIMesh` button or scrolling `VFX_Transparent` strip, the
importer checks the shader inputs and available image channels. When the
source specifies zero reflection, it sets Principled Specular IOR Level
to zero. The image, opacity and static emission remain connected.

For a strip with constant U translation (oscillator type 2), the importer
approximates motion with a simple driver on the Mapping node. The image
and its opacity move together. The U offset starts at the authored value
on the first scene frame and advances by rate × amplitude × U tiling per
second. The driver uses the active scene's frame rate and frame rate base.
A button pulse or a strip with additional rotation, phase or V motion
keeps its static preview and emits a warning. The GLB stays static.

Mesh materials can also carry `extras.p4kx_static_overlay` set to `true`. This marks a
surface with zero static coverage, such as a runtime projection or a temporary camera
helper. The add-on keeps the primitive and gives it a transparent material even if the
slot has no material description.
A material with `extras.p4kx_inferred_colour` set to `true` uses its glTF base
colour for a [verified surface with a missing slot](model-materials.md#static-previews-of-unresolved-ship-surfaces).
The importer retains that graph and records the original description ID in
`p4kx_material` when available. Both flags leave the source material IDs and
fallback cause intact. Without either flag the ordinary slot mapping applies.
The package preflight rejects a static mesh whose explicit slot tag differs from its GLB
material array index. Older meshes with missing tags can still use the name fallback.

Each material assignment records `source_material_ids`, the raw geometry material IDs mapped to its dense
GLB index. A library with one authored material can serve several IDs. For defaulted IDs,
`fallback_slots` explains the original assignment and `authored_library` links to the authored
library root when it was readable. `archive_default` marks an
assignment that uses the physical fallback identified by `default_material`. The receipt records the
lookup state, original Entry path and ordinal, container chain, effective encryption marker,
and the decoded SHA-256 when the source could be verified. Ambiguous lookups keep two original
witnesses. A failed lookup keeps the receipt and uses the synthetic fallback where needed. An
authored library failure remains in `issues`. This selection is P4KX's policy.

### Textures

Each case-insensitive Archive texture path and selected rendition is written once. Different
renditions of the same path have separate texture IDs and files. The package writes the original
texture content without baking in a palette colour or merging maps.
From 1.1 these are the files of every texture slot of every described material, layer materials
included (diffuse, normal, specular, blend, mask, detail, wear and the rest); 1.0 packages hold
only the diffuse, normal and specular maps of the meshes' materials. The importer builds the
materials from them; the `textures` of a material description say which slot uses which file.

| Field | Meaning |
| --- | --- |
| `id`, `file` | The id and the file relative to the package folder (`textures/t0001.png`). |
| `source` | The texture's path in the Archive, below `Data`. |
| `source_rendition` | The selected use of the original texture: `colour`, `specular`, `data`, `normal`, `normal_smoothness` or `separate_smoothness`. It identifies the rendition independently of the resulting `encoding` and is absent in older packages. |
| `format`, `bit_depth` | `png` or `dds`. The supported package images use 8-bit decoded channels. |
| `colour_space` | Compatibility setting for readers of earlier 1.x packages. |
| `encoding` | Importer input for this image: `srgb`, `linear_colour` (Linear Rec.709) or `data` (Non-Color). The same source can supply different image files when its uses require different sampling or channel transforms. |
| `alpha` | What the alpha channel holds: `none` (opaque, ignore it), `opacity`, or `smoothness` (normal-map alpha from `_ddna` or a `_ddn` with a separate tail). |
| `width`, `height` | Pixels of the mip level that was written (`options.texture_mip`, or the smallest the texture has). |
| `source_metadata` | Optional same-read DDS header, actual `mip_level`, `field_origins` and source-use inventory. Origin paths are relative to this object. `/image` addresses the encoded PNG. |

**Normal maps** are written for glTF and OpenGL, Y up (the green channel points up the image):
the writer inverts the green channel of the engine's maps, exactly as the GLB writer does. The
red channel and the reconstructed blue channel are as the Archive has them. A reader that wants
the DirectX convention inverts green again.

#### Optional collision helpers

`p4kx entity package --collision-helpers` writes a package with an optional
collision companion for supported decomposed Entity models. In Blender, enable **Collision
helpers** when selecting `scene.json`. The add-on creates tagged wire objects in a separate
nonrendering collection, using the original node-local triangle vertices and measured NMC
affines. Identical physical source meshes share one helper definition across occurrences.
The manifest node indexes place the resulting objects below their existing owners.

`collision-helpers.json` records each source model and its original `StatObjPhysics` chunk
and slot ordinals. It keeps the packed key, placement and triangulation with individual
source contributions. `receipt.json` binds the companion bytes to the package. The CDF
placement exposes the authored `Model.File` and the selected rig Entry, skeleton chunk and
original bone. A verified helper placement requires a unique named bone that agrees with the
Assembly's selected ordinal and source fields for the complete bind-pose chain. CDF attachments
with an unavailable bind pose and whole-object collider keys remain documented without a preview
placement.
The helper preview currently draws indexed triangles. Analytic primitives and other
collision blob kinds retain their Media records and original bytes.

The standard add-on import reads the render
hierarchy. Render GLBs do not depend on the opt-in flag. The source companion has a
separate `schemas/blender-collision-helpers.schema.json` contract.

## Optional DDS textures

`entity package` and `interior package` accept `--texture-container dds`. This is intended for
the Blender 5.3 package importer. PNG is the default for package writers. GLB textures follow
the glTF format as before.

A DDS row identifies one 2D original mip in `dds_asset.mip_level`. The file is a standard
single-mip DDS with a normalized layout header and the original payload bytes. Its source
metadata preserves the original header, transfer declarations and normalized source topology.
The artifact binding measures the written file's length and SHA-256. Header and selected split
member checksums identify the verified archive entries. The source inventory records the exact
header and selected payload ranges, including encryption provenance. Per-role sampling continues
to use `encoding`.

The Blender DDS capability accepts legacy DXT1, DXT5, ATI1, ATI2 and BC5U, plus supported
legacy 32-bit RGBA/BGRA masks. It accepts DX10 RGBA8, BC1, BC3 and unsigned BC5 for 2D textures.
A DDN normal in slot 2 or 3 uses its separate smoothness only if the material or layer
has no explicit gloss map. Two materials can therefore request different renditions of
the same normal. A DDNA normal retains its declared smoothness.

Unsigned BC5 is emitted directly for data inputs. Signed BC5 uses PNG because Blender 5.3
does not decode it. DDS rows with BC1 use the selected blocks to distinguish transparent samples
from edge padding. Package format 1.17 supports a split `_ddna` or `_ddn` normal and smoothness pair
for 2D linear BC3 normals with a DXT5 or DX10 header and a DX10 BC4_UNORM tail. The files
retain the same common original mip as the composed PNG. Both payloads are copied without
re-encoding. A normal row's `ddna_pair` names the separate texture, the source normal's
`cryengine_y_down` convention and its companion's `red` channel. The importer inverts green
once and uses the companion's red value for the normal slot's existing smoothness calculation.
Both inputs use the same texture coordinates and scaling in direct and layered materials.

Each pair member has its own `dds_asset.copied_payload` digest, `normalized_header_bytes`
and input provenance. The pair's joint origin covers both selected inputs and the common mip. The
package receipt authenticates both complete files. Other normal conventions, separate alpha
encodings and unsupported topologies use the usual PNG conversion when available. The
row's `dds_fallback` records the reason.
The direct DDS path requires unique, fully verified header and selected mip members. A failure
to establish those inputs produces a texture issue and leaves the slot unbound.
DDS alpha declarations remain distinct from selected alpha samples. Premultiplied opacity
uses a straight PNG. The exporter divides RGB by alpha in linear light when the source
transfer is known and in stored sample values when it is unknown. A zero-alpha colour
becomes black. For split alpha, RGB uses the original embedded alpha and the output alpha
comes from the separate texture. Normal and packed data retain their original channel
processing. PNG fallback
uses the regular PNG decoder, with its normal texture selection and source receipts. The
[DDS alpha semantics investigation](https://github.com/p4kx-org/p4kx/issues/1137) covers legacy
premultiplied formats and alpha projection across consumers.

For a masked `HardSurface` without its own diffuse, mask, stencil or blend map, the
importer can take opacity from a single `Primary` layer. Its unique `TexSlot1` diffuse
image must declare `alpha` as `opacity`. The shader uses the colour tile's UV transform
and retains pixels at or above the material's alpha threshold.

The optional texture container does not change texture ids, reuse of material inputs, or the
selected mip policy. The standalone texture tools can export arrays, cubes and volumes. The
Blender material slot uses a single 2D image. Older add-ons can read PNG packages and warn on
the higher minor version. Use the matching add-on for DDS.

### Materials

`materials` (1.1) describes every material the meshes are drawn with, and every material their
layers name, as the game's `.mtl` files define it: the inputs of a renderer's material, not a
renderer's nodes. A description is written once, however many meshes use it; a mesh's
`materials[].material` and a layer's `material` reference it by id (`x0001`). Colours are linear
and exactly those of the file: **no palette is applied**; the description says which palette
entry the material takes and the mesh says which palette it has. A reader that cannot interpret a
shader still has every value the file holds.

For opaque `Cloth` with a diffuse image, a tangent normal map and the two
fibre parameters, the add-on approximates fibre reflection with Principled
Sheen. The maximum linear channel of `FiberReflectance` sets its weight.
Dividing the RGB channels by that weight gives the tint. A zero weight
disables the sheen. Roughness is `1 − FiberSmoothness`. This leaves the base
colour and the normal map's smoothness channel independent of the sheen.

| Field | Meaning |
| --- | --- |
| `id`, `name` | The id, and the name in the file (empty when it has none). |
| `library`, `index` | The material library (path below `Data`, no extension, `/` separators) and the position in its sub-material list, which is the material ID of the submeshes. `index` is absent when the file is one material that serves every ID (most layer files are). A library the model names with a bare name is looked for beside the model first, so two models in different folders do not share a description for it. |
| `shader` | The shader name, e.g. `Illum`, `HardSurface`, `Layer`, `MeshDecal`, `GlassPBR`. Unknown shaders are written as they are. |
| `gen_mask` | The shader generation mask split at `%` (`NORMAL_MAP`, `USE_TINT_PALETTE`, `SECOND_UVS`, ...): which features the shader uses. |
| `surface_type` | The physical surface, e.g. `metal_dense`. |
| `flags`, `two_sided`, `no_draw` | `MtlFlags` and the two flags the writer decodes. |
| `diffuse`, `specular`, `emissive` | Linear colours. `emissive` counts times `glow`. |
| `shininess`, `opacity`, `alpha_test`, `glow` | Scalars of the file (`shininess` from 0 to 255). |
| `alpha_mode` | `opaque`, `mask` (`alpha_test` above 0) or `blend` (`opacity` below 1, or a glass or decal shader): derived from the fields above. |
| `reads_vertex_colours` | (1.4) `true` when the material reads the vertex colours of its mesh: `GlassPBR` with `PER_VERTEX_TINT`, or a layered surface without a blend or opacity mask that has a layer to blend over its base ([ADR-0253](adr/0253-glass-with-per-vertex-tint-takes-its-colour-from-the-vertex-colours.md)). The GLB meshes of the package carry `COLOR_0` on the primitives of such materials only ([ADR-0318](adr/0318-the-glb-writes-vertex-colours-for-tinted-glass-only-and-the-package-also-for-layer-shares.md)); a plain GLB carries it for tinted glass only. Absent in 1.3 and older; the add-on then applies the rule it had before. |
| `layer_shares` | (1.5) One number per entry of `layers`: the share the layer has without a blend map or vertex colours, by position and `WearBlendBase` (the rule the GLB shades by, [ADR-0097](adr/0097-layered-materials-are-drawn-as-the-blend-of-their-layer-files.md)). The first layer weighs `1 - WearBlendBase`, the others `WearBlendBase` between them; a layer without a `material` has 0 and the rest are renormalised. When nothing has weight, the first layer takes everything if it has a `material`, else all shares are 0 and the material keeps its own colours. Absent without layers and in 1.4 and older; the add-on then applies the same rule itself. |
| `stencil` | (1.6) How a stencil decal, a `MeshDecal` with `STENCIL_MAP` in its `gen_mask`, is drawn: `drawn`, `colour` and `opacity`. The motif is the texture with the usage `stencil`, which exists only when no diffuse map is there. `drawn` is `false` when the decal has nothing to draw: its motif is a livery's emblem the game fills in at run time (`$TintPaletteDecal`), or its stencil and diffuse maps were not written; the GLB leaves the first kind out and the add-on draws nothing for both. `colour` (`StencilDiffuseColor`, linear; absent when the file gives none, and `diffuse` counts) and `opacity` (`StencilOpacity` from 0 to 1, 1 when absent), which multiplies the material's `opacity`, are stated for a decal drawn by its stencil map only; one with a diffuse map is drawn by that map, as any decal. Absent for any other material and in 1.5 and older, which draw a decal by its diffuse colour and map only. See [ADR-0100](adr/0100-the-add-on-builds-material-node-trees-from-the-package-descriptions-by-a-pure-mapping.md) and ADR-0298. |
| `palette` | `primary`, `secondary` or `tertiary` for the first layer with a `PaletteTint` from 1 to 3, or `glass` for tint-palette glass. For a file-backed stencil motif, `StencilTintOverride` strictly between 1.5 and 2.5 selects `decal` (1.7). All other positive values select `primary`. The field is absent when the material selects no palette entry. |
| `default_palette` | The Record path of the library's default palette. |
| `textures` | The texture slots in file order, see below. |
| `layers` | The layers in file order, see below. |
| `parameters` | The shader parameters (`PublicParams`) as `name` and `value`, in file order. Decal stencil colours and opacities, wear and dirt blends, damage tiling, parallax and every parameter this writer has never heard of are here, as text. |
| `attributes` | The attributes of the material element that no field above holds, as `name` and `value`. |
| `elements` | The child elements of the material that are none of textures, layers, parameters or sub-materials, as `name`, `attributes` and `children`, to a depth of 8. |

A **texture slot** has `slot` (`TexSlot1`, ...) and `file` (the name in the file, or an engine
placeholder such as `$TintPaletteDecal` or `$RenderToTexture`, which has no file), `usage`, and
`texture`, the id in `textures`, absent for a placeholder and for a texture that could not be
written. `usage` is derived from the suffix of the file name, the last `_` part that is not a plain
number (`aegs_ext_detail_01.tif` has `detail`, ADR-0222): `_ddna` and `_ddn` normal, `_spec`
specular, `_mask`/`_opac` mask, `_blend` blend (also `_blendmap` and `_blendmap_diff` for
[declared four-way masks](model-materials.md) on `LayerBlend_V2` in `TexSlot12`), `_detail` detail, `_wear` wear, `_ao` occlusion,
`_displ`/`_disp` displacement, `_gloss` gloss; `_id`, `_scalp`, `_dir`, `_dirm` and `_hal` are
`other`, even in `TexSlot1`, except that the `_scalp` map of a hair cap, a `HairPBR` material with
`HAIR_CAP` in its `gen_mask`, is a `mask`; its `file` is the map of the body folder of its library,
see ADR-0213; the file in `TexSlot7` of a stencil decal without a diffuse map (`MeshDecal` with
`STENCIL_MAP`, its name says nothing: `_stencil`, `_a`, `_diff`, ...) is the `stencil` map, whose
red channel is the opacity of the motif, ADR-0298, and whose red, green and blue channels are three
masks when the material's `palette` is `decal`, ADR-0310; for other files it is the slot: `TexSlot1` is
`diffuse`, anything else `other`. `attributes` (`TexType`, `Used`, ...) and `elements` (the `TexMod`
child with the tiling `TileU`/`TileV`, the offset `OffsetU`/`OffsetV` and the rotation of the
slot's UVs) are as in the file. Which UV set a slot samples is decided by the shader and its
`gen_mask`; the package does not guess it.

For an `Illum` material with `%BLENDLAYER` and no `MatLayers` entries, the `_diff` image
in `TexSlot9` supplies the second finish. It keeps `usage: other` so it cannot replace the
base image in `TexSlot1`. Both slots use the colour rendition and retain their own UV
settings even when they share an image. The package leaves the blend weight unspecified.

For opaque, fully metallic finishes with a dark diffuse colour and a neutral reflection,
the add-on can use the shared colour image multiplied by the reflection colour. Both
finishes must use the same static colour and normal samples. The Solid view averages
the tinted image only when the mesh supplies UVs and the GLB factors match the material.

A **layer** is another material blended into the surface: `name`, `path` (the layer file, with its
extension), `sub_material` (`Submtl`, the name of the sub-material in a layer file that has a
list; absent for none), `tint_colour` (`TintColor`), `wear_tint`, `uv_tiling`, `gloss_mult` (each
absent when the file gives none or it is malformed), `palette` (the entry of its `PaletteTint`),
`attributes` (all attributes of the layer in file order, the ones above included, with
`WearGloss`, `HeightBias`, `HeightScale` and the rest), and `material`, the id of the layer file's
description in `materials`. A layer file is a material like any other, so it has its own
textures, shader and parameters, and its own layers. Files that name each other, or themselves,
refer to each other's descriptions. A layer whose file is missing, unreadable (a path that leaves
`Data` included) or lacks the named sub-material has no `material` and is listed in `issues`.
Layers are followed through 8 files; the layers of the eighth stay without a `material` and one
issue says so.

For an unpainted Layer on a HardSurface with `USE_SPECULAR_MAPS`, the add-on can use
one unambiguous `TexSlot6` tile ending in `_spec_colored` or `_specular` for reflection
when no explicit specular binding exists. The slot keeps its original `other` usage.
Its specular rendition preserves the DDS transfer through `encoding`. The add-on resolves
the tile per binding so a painted use of the same layer keeps its own palette.

For layered `HardSurface` materials with `MACRO_NORMAL_MAP`, the add-on combines
the parent normal from `TexSlot3` with the layer normals. The parent uses
`MacroTiling`. The layers supply the roughness. If the parent map is unavailable,
the layer normals remain active.

A single unmasked, untinted primary layer can declare neutral white diffuse and
specular factors to multiply two source images. If both references are present
but resolve to no image, and the parent has no competing texture or palette,
the importer preserves the dielectric finish and opacity of the GLB.

The add-on can use the diffuse alpha of a HardSurface primary layer for an
alpha-tested cutout. The image must declare opacity and have no competing
mask. A second Wear layer is compatible when both layers resolve, the parent
has full opacity, `WEAR_LAYER` and `PARALLAX_OCCLUSION_MAPPING` are set,
`WearBlendBase` is explicitly zero and the layer shares are 1 and 0.
A parent macro occlusion map must load with no alpha of its own for this
case. The primary UV transform also applies to the alpha channel. Samples
at the cutoff survive. Active wear and competing masks retain their own
coverage rules.

In Solid view, the importer samples the parent macro occlusion image when
it multiplies a constant palette colour matching the GLB factor. The
Gladiator's grey hull panels use this finish. The importer keeps a custom
swatch and leaves the shader graph intact. A live colour input, active wear,
a stencil or an atlas rules out this approximation.

For nonmetallic paint with neutral specular colour, Solid view can sample
the primary diffuse tile when the shader multiplies it by the GLB colour
and wear is explicitly disabled. On the dark panel of the Aurora ES, both
layers select the same palette entry and the tile supplies all colour detail.

On the Hornet F7CM hull, the unbound wear layer shares the primary coat's
opaque `TexSlot1` image. For vertex-blended HardSurface paint with a wear
layer and an explicit `DetailDiffuse` parameter, the parent enables the
layer's `TexSlot7` detail overlay with `USE_DETAIL_MAPS`. Without that flag
the palette colour uses only the tinted image. This keeps the white detail
channel from brightening the F7CM. On a vertex wear blend with only macro
colour and normal maps, zero `DetailDiffuse` disables the overlay for that
layer while leaving wear and macro shading intact. For a shared image or a
dielectric palette coat with active detail, Solid samples the red overlay
using the layer's UV scale and each image's transform. Missing active colour inputs or conflicting
maps leave the GLB colour in place. Custom swatches are preserved.

Some intact hard-surface panels, including the Apollo's, have an opaque
colour tile and a packed detail image. Using a saturated red channel
as an overlay brightens the entire panel. For dielectric vertex paint with
no parent maps, zero wear and no second detail map, the importer checks
the primary tile's data image. If red reaches 255 and never falls below
254, while green and alpha both vary across their midpoint, the shader
and Solid view omit just the colour overlay. The paint can use a palette
entry or an explicit tint. A white colour tile, an ordinary white detail
image or a detail image with a red pattern retains its usual treatment.

For a coloured reflection below the metalness ramp, the importer checks
that both layers share one opaque diffuse image and that wear and detail
are inactive. On the Heartseeker Mk I, the red panel uses its tinted
image. On the Mk II, the reflection equals or exceeds the tint in all
three channels. The shader and Solid view use this reflection colour
directly. The shader retains the layer's normal and roughness.

A new PNG package can carry an optional `extras.p4kx_solid` object on
an indexed mesh material. Its `colour` is a linear RGB sample for Solid
view. The original `factor` (linear RGB) and `metallic` value must match
the material before the add-on can use the sample. Editing those values
or the viewport colour disables the substitution. Existing face sampling
takes precedence for finishes with known UV or vertex inputs.

The exporter samples decoded images while writing PNGs. It keeps up to
2,048 tiles of at most 128 by 128 RGBA pixels per package. The grids and
exact atlas samples share a single 128 MiB limit. No full cache is allocated up front.
Straight colour takes precedence over packed channels for a shared path.
Direct DDS output does not supply a tile. The importer requires an opaque
image-driven surface, matching material indices and complete UVs without
vertex colours. Missing samples leave the usual paint rules in effect.
Shader factors and texture files are independent of this extra colour.

On unlayered opaque metal, a single macro image can carry the base colour
when both tint and reflection are white. The shader keeps that image
connected at full metallic strength. For bare metal whose base colour comes
from a tinted reflection map, Solid samples the reflection directly at the
face centres.

A surface pattern can have its own UV set, a separate sticker or a neutral
stencil override. In these cases the exporter can sample the opaque
underlying paint without blending the pattern into the base image. A mask
that blends coats still prevents this substitution.

A dedicated `TexSlot1` occlusion map can shade two coats that share a
palette entry. With a matching height map it can also shade a single
active coat when wear is zero. Opaque dielectric panels with one palette
layer can use this map with or without a parallax texture. Solid and the
node graph apply the parent UV scale to the shading map. For these
single active coats, the importer reads a normalized `DetailDiffuse` as
the overlay strength on the primary tile. Zero leaves the tile unchanged.

An `Illum` cutout with an RGB-only diffuse image can have full coverage.
For a matching dielectric tint, cutoff and mapped detail layer, the importer
samples the tinted RGB image and the red detail channel at face centres.
An actual alpha input or incomplete texture binding disables this rule.

The GLB writer checks primary texture coordinates per primitive. If a
referenced vertex needed a repair, the primitive keeps its triangles and
omits `TEXCOORD_0`. Other primitives in the same mesh can still use their
own coordinates. A finite pair of zeros is valid.

Blender can fill missing coordinates when another primitive supplies a UV
layer. The importer checks the GLB bindings before sampling a Solid swatch.
If any primitive sharing a material slot lacks `TEXCOORD_0`, a finish that
requires an image keeps its GLB colour. A nonfinite face centre contributes
neither its texture sample nor its wear weight. Constant paint and other
material slots remain independent.

For black wear over a macro-shaded coat and wear over constant white metal,
Solid view follows the shader's inverse red vertex mask when the node graph
confirms the channel and strength. When neither finish uses an image,
vertex wear also works on meshes without UV layers. Missing vertex
colours retain the material's baseline.

On `Illum` surfaces with `BLENDLAYER` and no separate layer descriptions, the
shader and Solid view use `TexSlot4` for the primary reflection. If that map is
unavailable, the primary specular colour still applies. The secondary reflection
in `TexSlot10` stays in the material description. The primary normal map uses
`TexSlot2` when available and `TexSlot3` otherwise. File order does not select
between these slots.

For a dark, neutral `Illum` coating on metal with only a diffuse tile and a
normal map, a coloured reflection in the transition between dielectric and
metal leaves the diffuse tint in place. The shader and Solid view multiply
the tile by that tint. The plain material uses the same tint without the tile.

In Solid view, unpainted metal grilles with an `Illum` shader can derive
their display colour from the reflection map. This requires an opacity
channel, a unit specular multiplier, black diffuse and no vertex tint.
The material graph keeps its existing colour and alpha connections.

For mesh-sampled finishes, the importer averages linear colours by local
surface area across all meshes sharing a material. It samples every face
centre up to 128 faces per mesh and material slot. For larger sets it
chooses one centre per equal-area interval and varies the position within
each interval to avoid picking only one of two alternating UV regions.
Faces with zero or invalid area and samples below the diffuse alpha cutoff
do not contribute. The importer blends vertex wear before averaging.

On a two-layer surface with solid nonmetallic paint, a neutral wear layer can depend
on both a diffuse and a specular image. If the source names both images and neither
can be read, the importer keeps the primary finish. A mask, an explicit secondary
palette tint or either available image preserves the usual blend.

A `HardSurface` primitive with `STENCIL_MAP`, a positive `UseUV2ForStencil` and a file
in `TexSlot7` can carry `TEXCOORD_1` in the packaged GLB. The writer requires complete
UV streams and a second set that varies over the primitive's indices. A repaired vertex
in either set disqualifies only the primitives that use it. If only the second set
needs repair, the primary texture coordinates remain available. All values in a shared
accessor must be finite.
These coordinates let artists inspect the stencil placement in Blender. The importer
keeps the underlying paint because the mask's colour mixing rules are unknown.
This stencil is separate from the stencil decals described below.

For a separate UV2 pattern with all three stencil tints overridden to white,
Solid can sample the two underlying palette colours. The importer checks that
the shader blends the tinted diffuse images by inverse vertex red and that
the material is opaque. It averages the resulting colour over the material's
faces. Custom swatches and graphs with other colour inputs are left alone.

For opaque panels without a stencil, the plain mesh can use a coloured
metallic reflection when every contributing coat uses the same paint
and the preview needs no image sample. This includes a single brushed
metal coat with a black diffuse input and a normal map. A zero-weight
wear layer with no palette binding can sit over that coat. An active
layer with a different paint keeps its separate contribution.

For opaque iridescent paint, the plain mesh and the shader can use the
same coloured palette reflection as the textured preview. This requires
a primary coat and a wear or secondary coat with a known weight. Both
contributing coats must use the same paint. A layer with zero weight can
use a different binding when the damage map is enabled. The three stencil
colours must be white, or one uniform grey over black paint with only
the stencil image. A separate macro map can shade the reflected colour.
Stickers and multicoloured stencils retain their own material rules.

For Corbel's `LayerBlend_V2` shell, follow `material` to the child description.
Its `parameters` retain the raw `TintMode` tokens in order, including repeats.
The v0.5.0 importer uses the selected palette tint and specular colour for both
observed child modes. This approximation leaves the mapping to the game's two
independent flags unresolved. [Paired GLB and Blender measurements](media-fixture-selection.md#layerblend-palette-tint-modes)

The reader retains every admitted texture slot and layer declaration in source order, including
empty and repeated layers. Unknown raw fragments retain the independent 4096-element and
depth-8 budgets; cuts are listed in `issues` (`origin` `material`, `kind` `material`). The package's
material Entry reader keeps its existing 16 MiB input admission, while direct Model parsing uses
its caller's supplied bytes. Companion-file, retained-syntax and output budgets remain separate.

Decals and wear are not separate objects in the game's files; they are materials: a decal is a
material with the shader `MeshDecal` (its stencil colours in `parameters`, the placeholder
`$TintPaletteDecal` in a slot), wear is `wear` textures, `WearTint`/`WearGloss` on layers and
`Wear*` parameters.

Each `material_libraries[].authored_file` points to the matching library ordinal in
`material-sources/sNNNN.jsonl.gz`. The package receipt hashes these compressed bytes.
The version 1 stream retains the original library object, physical sources, source uses
and field origins. Field paths are relative to that library row and include
`/authored` and retained child declarations. Original positions are logical XML or
CryXml coordinates. Unbound source fields carry an unknown encryption marker.
Material selection, rendered values and emission evidence have their own relationships.
Earlier versions can include `authored` and `authored_origin` directly in the library row.
The [material source schema](../schemas/blender-material-source.schema.json) describes the stream.

### Palettes

`palettes` (1.1) lists each tint palette once. Meshes and worn parts reference it by
`palette_id`. The add-on divides glossiness by 255 once at the shader input. A palette has
`id` (`p0001`), `name`, and the entries `primary`, `secondary` and `tertiary`, each with `tint`,
`specular` (linear colours) and `glossiness` (0 to 255), and `glass`, the glass colour. An importer
applies a palette by taking the entry a material's or layer's `palette` names: the `tint` replaces
the diffuse colour (or multiplies a layer's, with its `tint_colour`) and so on, as the game does;
the package leaves the decision to the importer.

`decal` (1.7) holds the three decal colours of the livery (`decalColorR`, `decalColorG`,
`decalColorB`), each a linear colour, absent when the palette states none and in 1.6 and older. A
material whose `palette` is `decal` is a stencil decal whose stencil map holds up to three masks:
the red, green and blue channels. Where green is clear, red layers above blue. Where green has
coverage, the importer approximates the order as blue above green above red. The texel colour is
the weighted mean of the visible masks, and opacity is the strongest mask before `stencil.opacity`
and the material's `opacity`. Without a `decal` in the palette the decal uses `stencil.colour` and
the red channel as its opacity. [ADR-0310](adr/0310-a-stencil-decal-with-a-tint-override-of-2-paints-its-three-masks-with-the-decal-colours-of-the-livery.md#v050-acceptance-and-limits) records the observed mask order and the approximations accepted for v0.5.0.

`decal_texture` (1.23) is the original `TintPaletteTree.root.decalTexture` resource
string. An empty string records an explicitly empty value. The field is absent when the
source has no readable string. Its field origin addresses the actual palette Record.
The value describes the source and does not assign an image to a material.

The optional `palette_provenance` object in 1.20 separates the origin of a palette value from
the action of selecting it. Its `payloads` refer to `palettes` by ordinal. Each carries
`fieldOrigins` keyed by JSON Pointers into that palette, including separate entries for each
RGB channel and glossiness. The RGB uses point to the original DataForge fields converted from
8-bit sRGB to linear values, and glossiness is the original unsigned value represented as a
float. A missing coordinate stays incomplete. Equal rendered values may refer to different
physical Records without duplicating their rendered palette.

The `bindings` join an original `nodes` ordinal to `payloads` and `selections` by ordinal.
An inherited binding identifies its supplying node with `inheritedFrom`. A selection has its
own immediate origin and can identify a separate DataForge path lookup. The named geometry,
original material root declaration, and palette payload may come from distinct inputs.
The source-use references resolve in this object's shared `sourceInventory`. Readers can
use the payload origins to filter numeric values and the selection origins to filter which
palette was applied to a node.

### Issues

`issues` lists what was left out or fell back: the issues of the Assembly (`origin` is
`assembly`: parts that could not be resolved, missing geometry, palettes that could not be
resolved, as for `p4kx entity glb`), textures that could not be loaded or whose file name is
no safe path (`origin` is `texture`, `kind` is `texture` or `texture_path`) and, from 1.1, layers
whose material file is missing, unreadable or lacks the named sub-material (`origin` is
`material`, `kind` is `layer_material`, `path` the layer's `Path`, `name` the material that has
the layer). A number that is NaN or infinite in the source data, which JSON cannot hold, is
replaced (the non-finite part of a transform, i.e. its translation, rotation or scale, by the
identity; a colour or factor by 0, an opacity by 1; an optional value is left out) and
listed with `origin` `assembly` and `kind` `value_not_finite`. Each has `kind`, a
stable code, `path`, `name`, `skipped` (the node is left out of the scene) and `reason`, text for
people that comes partly from the Archive and is untrusted.

## Size

Textures dominate a package: at the default `--texture-mip 0` they are the full pixels the Archive
holds. Measured on the LIVE Archive at the time of writing, with the default options unless
stated:

| Package | Files | Size | Meshes for drawing nodes | Meshes' size against unshared |
| --- | --- | --- | --- | --- |
| AEGS_Gladius | 325 | 585 MiB | 35 for 56 | 0.80 |
| AEGS_Avenger_Titan | 347 | 750 MiB | 26 for 44 | 0.76 |
| RSI_Polaris | 488 | 1416 MiB | 88 for 297 | 0.65 |
| RSI_Constellation_Andromeda | 372 | 826 MiB | 45 for 150 | 0.67 |
| Constellation with `--interior` | 418 | 912 MiB | 63 for 233 | 0.70 |
| DRAK_Cutlass_Black with `--interior` | 413 | 866 MiB | 53 for 124 | 0.81 |
| AEGS_Gladius at `--texture-mip 2` | 325 | 83 MiB | 35 for 56 | 0.80 |
| Character (CHF, armour Loadout, two animations) | 2 | 198 MiB | 1 | 1 |

What writing every texture slot (1.1) costs against the three maps of 1.0, measured on AEGS_Gladius
at the default options: 289 textures of 541 MiB, of which the diffuse, normal and specular maps a
1.0 package held are 133 textures of 217 MiB. With the meshes (43 MiB) and `scene.json`
(1.3 MiB, about 0.5 MiB of it the material descriptions) the package is 585 MiB at 1.1 against
about 260 MiB at 1.0, 2.25 times as much, all of it in the blend, mask, detail and wear maps.
The 1.0 figure is derived from the 1.1 package by selecting the three 1.0 roles, not measured
from a 1.0 build; it is likely an upper bound for 1.0, so the factor is a lower bound.
`--texture-mip` bounds it: 83 MiB at mip 2.

The bounds a package keeps, asserted by the real-Archive tests
(`crates/p4kx/tests/real_archive/real_blender_packages.rs`):

- A ship package is at most 2 GiB at the default mip and 128 MiB at `--texture-mip 2`; a ship
  with its Interior is at most 1.5 GiB; a Character package is at most 256 MiB, see "What a
  Character package holds".
- The sharing, `1 - meshes / instances` (the sum of `instances` over all meshes is the number of
  drawing nodes), is at least 0.3, and the meshes take at most 85 % of the bytes they would take
  if every node had its own file. Every drawing node is an instance of exactly one mesh.
- A ship package holds at least 100 distinct Archive texture source paths. Each case-insensitive
  `source` and `source_rendition` pair has one output, all texture IDs and files are unique, and
  material and DDNA texture references resolve to emitted textures.

### Worn mount provenance

A Character's mesh can carry `rig.worn_mount_provenance` in package version 1.21.
`glb` names the same package-relative file as the owning mesh. `artifact` binds
its measured SHA-256 and byte length. `fieldOrigins` maps JSON Pointers in that GLB's
JSON chunk to immediate origin values. A joint's child-array element points to the
mounted rigid root. Other addresses name the translation, rotation and scale fields
actually written on that root.

Resolve `sourceUsesRefs` through this section's `sourceInventory`. Original port
fields and observed model placement fields contribute to the reported values.
An encrypted contributing value sets `containsEncryptedSource` to `true`.
The marker remains `null` when the contributing source set is incomplete and no
encrypted contribution is known. The package validator checks the artifact binding,
the joint-child links and the root transform addresses. Vertex maps and mount
provenance use the same GLB generation and can be present together.

### Modular Character outfits

Add `--body-zones` to `character package` to publish `meshes[0].rig.body_zones`
in a version 1.24 package. For example, export a shared base with
`--body female --default-chf --body-zones`. Export the items on the same base
with `--piece <entity>`, retaining the same Build, body, CHF and level of detail.

The map's `body` reports `verified` when the original zone layout and every
emitted body primitive were identified. Each `primitives` row gives the canonical
zone name, zero-based GLB mesh and primitive indices, and actual model LOD.
Verify `glb_sha256` against the rigged GLB before applying these addresses.
`omitted` lists the body zones already removed in the assembled export. An
`unavailable` body gives the layout or address failure and withholds the map.

Each `parts` row identifies one emitted part by its zero-based index in `rig.parts`
and the GLB meshes it supplies. `coverage` names the original Item Record and
its definite `covers` and unresolved `conditional` zones. A null coverage means
the part has no retained Item Record coverage. The `chunks_complete` flag
describes the original chunk list. Damaged chunk rows cannot make a zone definite.
Optional `primitives` entries within a worn part use the same GLB address fields
as the body rows. They identify the garment's own submeshes whose IVO table
word matches one unique readable `MeshChunk` name from that item's Record.
The table index comes from the physical submesh descriptor and the word matches
FNV-1a-32 over the uppercase ASCII name and the terminating zero byte.
Unmapped primitives remain in the GLB. The field origins retain the observed
descriptor, table word and clothing Record locations.

For a complete outfit with an intact body in one GLB, use
`--body-zones=intact`. This retains covered body primitives, so a verified
body has an empty `omitted` list. Garment geometry and authored coverage
stay the same. In the assembly SDK, select
`AssemblyOptions::with_covered_body_zones(CoveredBodyZones::Keep)`.

To prevent skin from showing through clothing, hide the union of the selected
parts' definite `covers` zones. Keep any remaining conditional zones visible.
Check the shared joint names and inverse bind matrices when
combining files. For direct viewing, `--body-zones` and `--body-zones=masked`
apply the definite mask during export. Without the option, the same mask
applies and the package omits the zone map.

### What a Character package holds

The Character of the real-Archive test (`masculinedefault.chf`, the armour Loadout
`Criminal_Gang_Guard_Heavy_Boss`, two animations, default options) is 207,264,705 bytes (197.7 MiB)
on LIVE, one GLB of 14 meshes, 403 bones, 15 parts and 1,327 morph targets. Its parts:

| Part of the GLB | Bytes | Share |
| --- | --- | --- |
| 116 embedded PNG images (mip 1; 102 of 1024 x 1024, 6 of 2048 x 2048, all different) | 165,641,114 | 79.9 % |
| Sparse morph targets (values 20.7 MB, indices 3.5 MB) | 24,186,386 | 11.7 % |
| Vertex attributes (tangent, normal, position, texture coordinate, joints, weights, colour) | 14,647,728 | 7.1 % |
| Triangle indices (167 primitives) | 1,810,866 | 0.9 % |
| Skin matrices and 221 animation samplers | 34,336 | 0.02 % |

The buffer views add up to 206,320,430 bytes; the JSON chunk and the header take the other
944,275. The images dominate because the Loadout wears many pieces and each brings its own diffuse, normal
and specular maps; no image is written twice. The morph targets are sparse, no target covers
every vertex of its mesh; the hair, brows, lashes and beard that follow the head's expressions
([ADR-0200](adr/0200-hair-brows-and-beard-follow-the-expressions-of-the-head-with-morph-targets-of-their-own.md)) take 21.0 MB of the
24.2 MB; without them the package is about 186 MB, as the head alone and the pieces make it.
There are no duplicated meshes and no unused levels of detail. The bound is 256 MiB: the measured
size plus a margin for a Loadout with more pieces; `--texture-mip 2` or `--materials colours`
makes the package much smaller.

## Verifying a package in Blender

`blender_addon/tests/import_real_package.py <package folder>...` imports packages in headless
Blender (the `bpy` 5.2.3 or 5.3.0 wheel in a virtual environment, or
`blender --background --factory-startup --python blender_addon/tests/import_real_package.py -- <package folder>...`)
and prints one JSON line per package: objects, collections, armatures, shape keys, actions,
materials, node groups, images, warnings and the time. The exit status is 1 when no folder is
given, a package fails to import, or the instances created differ from the drawing nodes of its
manifest. The warnings of the real ships are the notes of the material mapping: shaders without
a mapping get a basic material, and materials with more than 5 layers blend the first 5.

The real-Archive tests write the packages to `p4kx-package-verification` below `TMP` (about
5.5 GB for all of them) and remove them when the checks pass. Set `P4KX_KEEP_PACKAGES` to any
value to keep them, for example to import them with the script above; the packages of a test
are in the folder named after it (`ships`, `coarse`, `interiors`, `character`).

## Optional import data

**1.27** adds the `planar` and `ambient` light kinds and the `plane_size` pair.
Packages without either kind retain the version required by their other fields.

**1.26** adds `import_cache` with integer `schema` 1. The source files and ordinary fields
remain authoritative. A reader can ignore the entire object. A reader using it must still
validate the package, paths, GLBs and any requested helper geometry. The add-on requires
an exact, regular `receipt.json` of at most 64 MiB with valid unique SHA-256 rows. It
checks the exact bytes of `scene.json` against the receipt and each used asset against
both its receipt digest and the digest in the row. This detects edits to a package.
Receipts do not authenticate the author. Keys are manifest IDs, never paths to open.
Missing, changed, unsupported or unverifiable data uses the ordinary import calculations.

- `textures[tNNNN]` contains `sha256`, integer `min_alpha` in 0 through 255 and boolean
  `unused_red`. These refer to the final, quantized 8-bit PNG at the selected mip.
  The importer checks the file name, encoding and loaded dimensions and skips dirty,
  floating-point or previously loaded images. Scale the byte by the binary32 reciprocal
  of 255 and round to binary32. Packed detail requires data encoding, every red byte
  at least 254, one at 255, and **each** of green and alpha spanning 127 and 128.
  These facts enter the ordinary coverage and detail decisions. Direct DDS retains
  its own validation and sampling path.
- `meshes[mNNNN]` contains the exact GLB `sha256` and `slots`. Each unique zero-based
  `index` binds a material ID (`material`), its GLB `factor` (linear RGBA), the complete
  positive `primitives` count and the GLB bytes including positions, UVs, colours and
  indices. The result `rgba` has four finite components in [0, 1]. Only a single matching
  imported material may consume it. The existing `p4kx_solid` precedence and graph
  checks run first. A sample can replace the final mesh scan for the selected paint.
  It changes only the Solid display colour.
- A null `paint` encodes glass. Its RGB and film alpha include the GLB factors and
  full area-weighted vertex tint. Without film use the original factor alpha.
  Otherwise `paint` contains a `base` coat, optional `wear` coat and `strength`.
  Each coat binds linear `tint`, `specular`, maps `diffuse`, `reflection`, `detail`,
  `macro_map`, UV multipliers `repeat` and `macro_repeat`, `cutoff`, `weight`
  and `detail_strength`. Each map binds the verified texture ID, UV `tiling` and
  `offset`. The add-on checks these against the selected material recipe.
  Nearest texels use wrapped face centres in bottom-up UV space. The writer groups
  all primitives of each slot per mesh, discards degenerate triangles and uses up
  to 128 stratified samples weighted by local area in square metres. Wear uses
  inverse mean vertex red. Missing attributes, ambiguous assignments, unsupported
  graphs and exhausted budgets retain the existing fallback. The writer limits
  representative centres to 65,536 per GLB and retained image samples including
  the flat-colour grids to 128 MiB per package.
- Optional `collision` binds the original companion `sha256`. Each of at most 4,096
  `slots` identifies `model`, `chunk`, `slot`, `packed_key` and vertex `count`.
  `positions` is null for an identity frame, otherwise base64 of one zlib stream
  of little-endian binary32 triples in model-local Z-up metres. The writer allows
  up to 4 MiB raw and the smaller of 1 MiB or one eighth of the companion's length
  for encoded data. The reader bounds decoding, requires exactly 12 bytes per
  vertex and finite values, and rejects trailing data. The original affine is
  applied only in the fallback. Opt-in, CDF eligibility, parenting, helper sharing,
  topology, visibility and source evidence are unchanged.

See the [local benchmark and equivalence checks](blender-import-benchmark.md).

## Versions

`version` is `<major>.<minor>`. The major version changes when a field changes its meaning or
disappears, or a rule above changes; the minor version changes when fields or values are added
that a reader can ignore. A reader

- refuses a package with another `format`, `basis` or `unit` than it knows;
- refuses a package with a higher major version and says that it needs a newer reader;
- reads a package with a higher minor version and warns that parts of it may be ignored;
- reads every lower minor version of its major version.

Version history: **1.0** is the first format; **1.1** adds the material descriptions, the palettes
and the glTF material indices in the meshes; **1.2** adds the node kinds `container`, `object` and
`light` and the node field `light` (`entity package --interior`). A reader of 1.1 skips such nodes
with their children. **1.3** adds the node kind `character` and the mesh field `rig`
(`character package`); a reader of 1.2 skips the node and warns about the minor version. **1.4**
adds the material field `reads_vertex_colours`. **1.5** adds the material field `layer_shares`.
**1.6** adds the material field `stencil` and the texture usage `stencil`. **1.7** adds the palette
field `decal` and the material `palette` value `decal`.
**1.8** makes `rig.body` optional and adds the part origin `skin` (`entity package` of a creature
with its skeleton); a reader of 1.7 expects a `body`, so it treats such a package as a higher minor
version.

**1.9** adds `material_libraries` and the optional material `source_library` ordinal.
Original submaterial indices and existing rendering fields keep their meanings. The new
source descriptions preserve authored roots without inheriting root values into children;
they do not prove physical Archive identity. Media records provide that provenance.

**1.10** adds optional texture `source_metadata`. Its `dds` object uses the same raw and normalized
header contract as the CLI texture info and Media export. The loader binds the metadata to the
actual texture read. The package keeps separate origin receipts for authored header fields,
normalized topology, the selected mip and the PNG bytes.

**1.11** adds the optional DDS transfer declarations inside texture source metadata.
The original header words and existing texture colour-space field retain their meanings.

The schema file is the schema of the version in `FORMAT_VERSION`: a change of the Rust types that
changes the schema is a change of the format, and the checked-in schema changes with it. A schema
of a later minor version can contain values (a texture `format`, a node `kind`) that an older
schema rejects; readers follow the rules above, not the older schema.

## Reserved for later versions

These are the directions later issues take; they add fields and files in minor versions and keep
the rules above.

- **Skeletons and animations.** Version 1.3 carries them in the GLB of a Character and lists them
  in the mesh's `rig` ([ADR-0107](adr/0107-a-character-is-written-as-one-rigged-glb-mesh-behind-a-character-node.md)).
  Version 1.8 does the same for a creature Entity, with a `rig` on the mesh of an `entity` node
  ([ADR-0316](adr/0316-a-creature-with-its-skeleton-is-packaged-as-one-skinned-rig-mesh.md)).
  A manifest-level `skeletons` array, clips as sidecar files and rigs on the meshes of other
  Entities (a ship's moving parts) are not decided.
- **Node trees of the add-on (#160).** Nothing is reserved: the descriptions of 1.1 are the
  inputs it builds from ([ADR-0100](adr/0100-the-add-on-builds-material-node-trees-from-the-package-descriptions-by-a-pure-mapping.md)).

A reader of a 1.0 package finds no `materials` and `palettes` (read them as empty) and builds
from the glTF materials of the meshes and the `diffuse`, `normal` and `specular` textures.

**1.12** adds an optional texture input encoding and captures the actual PNG transfer and
channel transform in same-read source metadata. Older manifests use their authored
compatibility colour-space field. Missing or conflicting declarations retain their
role's compatibility sampling, with unknown actual transfer and an untagged PNG.
**1.13** adds the optional authored SOC reference. **1.14** adds the optional selected-mip DDS
asset and explicit PNG fallback reason. **1.15** adds selected BC1, BC2 and BC3 alpha
counts to supported DDS rows and records alpha unassociation when applied to PNG.
**1.16** adds optional entity classifications and light-placement evidence. **1.17** adds
separate DDS normal and smoothness pairs with linked source and per-file evidence.
**1.18** adds the optional collision-helper companion.
**1.19** adds the optional vertex-map companion.
**1.20** adds exact primitive bindings to that companion, identifies the texture rendition and
stores authored material libraries and their field provenance in independent gzip JSONL files.
**1.21** adds optional per-field provenance for the rigid worn mounts of a Character mesh.
**1.22** adds `paint_provenance` for a rendered root vehicle hull with an observed fitted paint.
Its `appearance` carries the same values as the entity GLB's `asset.extras.p4kxPaintAppearance`.
The keys in `fieldOrigins` are JSON Pointers relative to `appearance` and resolve in
`sourceInventory`. Earlier readers can still draw the scene through the existing mesh, material
and palette bindings.
**1.23** adds the optional `palettes[].decal_texture` source value. It can coexist with
fitted paint provenance.

**1.24** adds the optional Character body-zone and worn-part map, addressed in its rigged GLB.

**1.25** adds `scene_provenance`. Its `fieldOrigins` keys are JSON Pointers rooted at
`scene.json`. Resolve each field's `sourceUsesRefs` against the shared `sourceInventory`.
The `summary` counts addressed fields and their encryption and completeness states.
Before import, the add-on checks that every address resolves in the manifest, verifies each
field's marker against its contributing uses and reconciles the summary counts.
Those counts describe the addressed fields. An address can identify a finite renderer
transform of a directly owned baked vehicle Interior light. A vector replaced during
numeric sanitization can lack a source binding. The ordinary transform remains in `nodes`.
The Character package addresses written animation slots under `/meshes/0/rig/animations`.
A clip name identifies the original CAF or DBA entry. A key-track clip keeps the original
additive and duration evidence. Sampled additive flags are generated. Sampled duration, key
counts and channel counts retain known conversion inputs with incomplete field evidence.
Creature, static Entity and standalone Interior packages address each written mesh's
triangle count at /meshes/<slot>/triangles. They keep the original IVO index-count
words where the emitted index accessor and the original submesh row agree. The field's
evidence remains incomplete when original model, LOD or visibility selection is unavailable.
The existing package receipt binds the complete `scene.json` with its SHA-256 digest.

### Authored Entity Glow

Authored Glow links first appeared in format 1.18. The optional
`entity_glow` member contains declarations and owners. Each declaration names the original
DataForge record index and GUID. Its components retain their original array ordinals,
canonical material-effect values and field origins, including disabled effects, trigger or
tag references, and ordered modifiers. The component's field origins use paths relative to
its `authored` value and resolve in the declaration's provenance inventory.

Each owner names the package scene node and its declaration ordinal. An owner with authored
material effects and no recognised Glow links retains its declaration with `links: []` and an
empty owner provenance inventory. The original DataForge field origins stay with the
declaration. Each recognised link points to the original component, effect array, effect
ordinal and link ordinal. An exact authored name can
associate an observed model node and its original subsets. A repeated name remains ambiguous.
An empty selector or `*` associates all drawable subsets of the direct owner. Each subset
retains its model node, source node ID, LOD, subset ordinal and local triangle index range.
Material assignments retain the original slot and the package mesh material index when that
slot is represented. Source evidence for the observed model-node name and selected material
belongs to the owner's independent provenance inventory. Material evidence records the observed
library and source slots. Subset-byte and material-selection routes are partial when their
original coordinates were unavailable.

The declaration is available for inspection and tooling. The importer leaves trigger evaluation
and runtime modifier execution to the original game logic.

The local installed test
`real_entity_glow::installed_authored_glow_joins_the_original_owner_nodes_and_material_slots`
compares this join to an original Record, the verified primary model bytes and the decoded
source subsets. Set `P4KX_DATA_P4K` and `P4KX_PRIVATE_GLOW_SELECTOR` to the Archive and a local
file containing the exact Record path. Select a Record with an authored named Glow link
and a drawable subset in its primary model. The check reads the original source in memory
and produces a pass or a structural failure reason.

## Authored SOC scene

An interior package written with `--authored-soc` has an `authored_soc` reference in
`scene.json` (package format 1.13). It names the fixed file `authored/soc-scene.json` and its
independent schema version. The add-on loads its non-rendering hierarchy alongside the visible
scene. See [Authored SOC scene](soc-scene.md) for the sidecar contract.

### Static material emission

Materials with original emission declarations carry `emission_source`. Its original tokens
and typed values link through `source_library` and the original element and attribute ordinals.
That library retains the XML syntax, including original spelling, opaque parameters and source
coverage. Zero, malformed and nonfinite input values are preserved independently.

The emission description's `field_origins` map addresses individual output values through
JSON Pointers relative to `emission_source`. Original attribute coordinates use the
`materialXmlAttribute` namespace, whose indices hold the zero-based XML child ordinals followed
by the attribute ordinal. Derived controls also identify their actual attribute or element uses.
The references resolve in `material_libraries[source_library].emission_provenance`, which retains
the actual observed library or layer Entry and any container ancestry. A known encrypted payload
yields `containsEncryptedSource: true`. Complete unencrypted contributions yield `false`.
Unobserved provider inputs and other incomplete contributions without an encrypted witness yield
`null`. Equal XML from distinct physical Entries keeps its own material assignment and provenance.
The marks on static preview parameters describe their authored XML inputs; the image asset
retains its own independent origin.

The optional `preview` is evaluated only for a complete material with an explicit emittance
shader permutation, a unique named texture slot and finite authored colour and positive Glow.
Blender samples that slot with its own UV transforms, multiplies the scene-linear RGB by the
authored tint once, and supplies the Glow value to the shader's emission strength.
The surface retains its normal alpha coverage rules. For a HardSurface material with
`MACRO_EMISSIVE_MAP`, the unique `TexSlot14` image controls emission across all layers.
`EmissiveTiling` multiplies both UV scales independently of the surface's `MacroTiling`.
If the mask is unavailable, the surface stays unlit by this source. Other missing static preview
images use the ordinary flat material emission. Dynamic Entity links and shader-specific controls such as
`AlphaGlowCutoff` remain authored data.

### Source vertex maps

Use `--vertex-maps` with `entity package`, `interior package` or `character package` to include
`meshes/mNNNN.vertex-map.jsonl` alongside each emitted GLB. In Rust, enable this
option with `PackageWriteContext::with_vertex_maps`. The package declares each file
as `mesh.vertex_map`, and `receipt.json` records its SHA-256. The package uses minor
version 1.19 or later when it contains a map. A rigged GLB has one map with a row for each emitted mesh,
linked to the Character part, creature part, or attachment that supplied it.
When two instances share one GLB mesh, the source is the writer's first producer
instance.

Each JSONL file begins with the format and version. A `mesh` row identifies the actual GLB
mesh and POSITION accessor, its element count, the requested level, the selected model
level, and the original geometry level and chunk when observed. Map version 2 emits
one `primitive` row for each GLB draw in mesh and primitive order before its mesh's
vertex rows. The row gives the emitted index accessor and dense material index
when present, the renderer's material choice, and the decoded model submesh ordinal.
The renderer choice is a library slot, a supplied fallback, the built-in fallback,
or unassigned. `sourceSubmesh` holds the authored row ordinal, node or skin-zone ID,
and original material ID when the decoder can recover them. Each value identifies
its own decoded geometry byte range and encryption state. Material selection is a
renderer result. A `vertex` row links an output POSITION ordinal to its source-stream
vertex ordinal. It includes original source uses for the first little-endian index word, its page base and the original submesh
selectors. The GLB writer retains the POSITION order of the decoded mesh even when it
omits individual material primitives. DNA shaping can move Character vertices while keeping this
ordinal mapping. The map positions identify original index words and establish the mapping.
After clothing removes body zones, that mesh's first-use mapping is unknown. Its original
geometry identity and emitted accessor still appear in the mesh row.

A `mapping` of `unknown` records a GLB mesh without a proved IVO mapping. A mapping can be
present when the source file's physical Archive identity is unavailable. In that case
the values carry an unknown encryption marker and incomplete source set. Batches of
`sourceUse` rows resolve their immediately preceding field references. The original
`source` rows follow, then the measured artifact binding and an `end` count row with
a decimal `primitives` count in version 2. Version 1 maps contain vertex correspondence
and have their own shorter count row. The [mesh vertex map schema](../schemas/blender-mesh-vertex-map.schema.json) describes each row.

The package validator checks the mesh, POSITION accessor and vertex counts, primitive
ordinals and their actual GLB index accessor and material index, source-use closure,
GLB SHA-256 and receipt. Blender imports the same render geometry independently of the
companion. The source-byte ranges for the selected geometry can be joined to the
[Media model export](media-export.md) by physical Archive identity and chunk.
