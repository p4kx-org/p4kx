# Material libraries and plain-colour materials

What the reader of `p4kx-model` assumes about `.mtl` files, and how `p4kx-gltf` turns them into
plain colours. Surveyed on 2026-10-20 over all 26,083 `.mtl` Entries of LIVE. The tests are
`crates/p4kx-extraction/tests/real_archive/materials.rs` (`#[ignore]`d, run with `P4KX_DATA_P4K`;
they pass on LIVE) and the API tests of `p4kx-model` and `p4kx-gltf`.

## The file

A `.mtl` Entry is CryXml (the converted XML is 2 KB to 133 KB; the reader caps a file at
16 MiB). The root is `<Material>`. 19,126 files have a `<SubMaterials>` list (up to 116
sub-materials; the engine's limit is 128, the reader's 1,024), and 6,957 are one material that
serves every material ID. The material ID of a submesh is the position in the list. No file nests
a `SubMaterials` list in a sub-material or refers to another `.mtl` file by `File`, so there is no
sub-material cycle to follow; nested lists are not read, which also bounds the recursion.

Attributes per material: `Name`, `MtlFlags`, `Shader`, `StringGenMask`, `SurfaceType`, `Diffuse`,
`Specular`, `Emissive` (three comma-separated floats), `Opacity`, `Shininess` (0 to 255), `Glow`,
`AlphaTest`, and in the root `DefaultPalette`. A material may also have `Textures/Texture`
(`Map="TexSlot<n>"`, `File`), `PublicParams` and `MatLayers`; the reader keeps the texture slots
(placeholders such as `$TintPaletteDecal` and `$RenderToTexture` included, empty files left out)
and also keeps the layers, the shader parameters, the other attributes and elements and the
texture slots' attributes and modifiers as the file has them, for the Blender package
([ADR-0092](adr/0092-package-materials-are-written-as-the-games-raw-inputs-in-format-1-1.md)).
The layers' `Path` names another `.mtl` file (a single material with its own textures and
parameters), which the package resolves.

- `MtlFlags` is a signed 32-bit number in the file (negative values occur); the reader keeps its
  32 bits. Bit `0x400` is the engine's no-draw flag: it is set on 24,626 materials, exactly the
  24,626 whose shader is `NoDraw` (one material each way differs). Bit `0x2` (two-sided) is set
  on 18,854 materials, mostly `HardSurface` and `Illum`.
- The colours are linear: `0.0097212186` is sRGB 0.1 linearised. glTF's factors are linear too,
  so they are written as they are.
- `Emissive` of `1,1,1` without `Glow` is common on `Illum` (8,243 of 13,625 materials with a
  non-zero emissive colour have no `Glow`), so the emissive colour counts only times `Glow`.
- Missing attributes read as white diffuse, a dim dielectric specular (0.04), no emission,
  opacity 1 and shininess 10. Malformed or non-finite numbers read like missing ones.

## Finding the library

The `MtlName` chunk names the library. The name is

- a path below `Data` without extension (`Objects/Spaceships/Ships/AEGS/Gladius/AEGS_Gladius`),
  the common case, resolved ignoring case and the kind of separator;
- a bare name (`f_facial_hair_021`), which the engine takes relative to the model: it is looked
  for as `<name>.mtl` beside the model first, then below `Data`;
- rarely with a `Data/` prefix and `.mtl` extension (`Data/Objects/.../m_qrt_combat_..._01.mtl`),
  which are stripped.

Of 150 sampled `.skin` files per Archive, 104 find their library; character skins often name a
library that lives in another folder and is chosen by the item's Entity, not by the skin (for
example `m_cds_legacy_medium_helmet_01_01_hd_sec`). Of the static models with a library name,
66 of 69 (LIVE) find it; the rest name libraries the Archive does not hold
(`Objects_default_grid_blue`, `kbar_s1-3_bas_1`). A library that is missing is a status of the
model, not an error: the model reads and exports with the default material.

For an Entity's main geometry, a nonempty `SGeometryResourceParams.Material.Material.path`
selects the material library. If that path is absent or empty, the reader uses
`SGeometryResourceParams.Geometry.Geometry.Material.path`. When the Entity supplies no library,
the Assembly can use the character definition's binding or the model's embedded library.
Explicit Assembly and fitted appearance choices follow their own precedence. The Assembly
records the source field of the selected path. `Geometry::material_field()` returns the same Entity
selector. See ADR-0040.

The Archive adapter also accepts one leading forward slash as the virtual `Data` root:
`/Objects/Test/paint.mtl` maps to `Data/Objects/Test/paint.mtl`. An optional
`Data/` immediately below that root is stripped once. Exactly two leading forward slashes
introduce the supported authoring form `//host/prefix[/prefix...]/Data/<relative-library>`.
It requires at least a host and one prefix component before exactly one case-insensitive
`Data` component, plus a non-empty relative library. For example,
`//authoring-host/branch/Data/Objects/Test/paint.mtl` maps to the same Entry.
The host and prefix are labels only; no network or host filesystem lookup occurs. A rooted
reference with a bare final name searches below Data directly, without the sibling fallback.

Every component is validated before lookup, including the discarded authoring prefix.
Empty, `.`, `..`, colon/drive/stream syntax and control characters are rejected. Three or
more leading slashes, a backslash-rooted path, a UNC path without the admitted forward-slash
authoring form, no `Data` component, multiple `Data` components in an authoring reference,
and a missing relative suffix are `Unreadable`. Mixed separators after the admitted leading
forward slashes and ASCII case-insensitive Entry matching remain supported. More than one
matching physical Entry is ambiguous and is refused, even when the bytes match.

Only the Archive adapter applies these mappings. The default companion adapter and the disk
adapter retain the relative-path contract; rooted/authoring references never cause a disk read.
The disk adapter reads an admitted `<last component>.mtl` beside the model.

The original source spelling stays in `Model.material_library`, `MaterialLibrary.path` and
`MaterialStatus` diagnostics. The optional `MaterialLibrary.target` /
`MaterialStatus::target()` is the matched physical Entry spelling, or the canonical attempted
`Data/...` path when no Entry exists. It is absent when admission fails, a mapping is ambiguous,
the resolver does not report a destination, or a library is parsed directly. Model JSON adds
`library.target` with the same nullable contract. A missing or unreadable mapped library names
both the original reference and the target; missing libraries still export the default material.
The shared layer cache retains its separate relative layer-path contract.

Synthetic and optional local consumer verification is documented in
[material-reference-verification.md](material-reference-verification.md).

## Static previews of unresolved ship surfaces

A missing slot still appears as a missing slot in the material report. Three cases
have enough independent evidence for a static preview. The check requires the
expected library, one unresolved range, no empty referenced slots and an exact
match of the indexed positions and first UV set. A supplied material takes
precedence. Changing the geometry or UVs disables the inference.

- The Hammerhead GS and Tiburon share a lift. At detail levels 0 and 1 its screen
  matches a render-to-texture projection with zero static opacity in the library
  that supplies slot 39. The viewer omits the projection. The GLB preserves the
  triangles with zero coverage. The frame remains visible.
- The four San’tok.yāi landing gear rings at level 0 lack slot 96. Corresponding
  panels and adjacent rings share a base colour across the other detail levels.
  The preview uses that linear colour only if all four opaque finishes agree in
  the loaded library. It does not infer a source slot, texture or gloss value.

- The Caterpillar's camera inserts at levels 0 through 3 lack slot 54. On the
  matching geometry, four active glow materials use two maps with the same RGB
  values in the insert's UV region. When images are available, the preview
  averages linear RGB across the texels touched by the bilinear filter. Each
  texel must agree on both maps. The viewer reads mip 2 and the sampled GLB,
  textured GLB and package read the requested mip. Missing or substituted
  images, a transformed map, mip levels beyond 5 or any colour mismatch leave
  the archive default in place. The preview does not infer opacity or emission.
  For plain colour GLBs the exporter checks the directory SHA-256 digests
  of both DDS headers and their numbered parts. Only the matching pair
  on the verified geometry permits the shared mip-2 colour (sRGB 187, 13, 8).
  This check reads no image bytes and cannot detect damaged payloads under
  unchanged directory entries. Other sources keep the archive default.

These previews skip the default image in the GLB. The package keeps the
archive reference and [marks the preview](blender-package.md) separately.

## Entity tint palettes

The selected Entity geometry component can name a tint palette on its Material node or
its main geometry. Assembly, armour and interior class exports try the Material node
first. When the Material node omits the reference or that palette cannot be read, the
same component's geometry palette can supply it. Source evidence identifies the winning
`RootRecord` field and the palette Record. An unreadable reference produces a diagnostic.

The installed LIVE Build 13220821 and PTU Build 13248297 each supplied two Executive
Entity Records with distinct material-node and geometry palette references. The Assembly
resolver selected the material-node palette in all four cases. Each case matched the
original `RootRecord` field and target Record. The source-resolution test read one original
DataForge Entry per Build and measured a peak private allocation below 1.12 GB.

## GLB texture coordinates

GLB materials use the primitive's `TEXCOORD_0` attribute for their texture bindings.
Primitives without that attribute use the same material factors without bindings.
When two primitives use the same source material slot with different UV availability,
the exported material variants keep their own texture bindings and source evidence.

The synthetic mixed-UV fixture validates with zero errors and zero warnings in the pinned
Khronos validator. Blender 5.3.0 imports two meshes and four materials. Only the UV mesh
has Base Color, Metallic, Roughness and Normal texture connections. A Cycles render of
that imported fixture draws both meshes.

## Fitted vehicle paints

Entity GLB and Blender package exports resolve the root vehicle's fitted item on its effective
`Paints` port. An explicit replacement must satisfy the shared vehicle and paint tag requirements,
including values from the applied vehicle XML modification.

The fitted item's `@Tag` can select a physical entry in `Geometry.SubGeometry` or
`Material.materialVariants`. A variant can supply just material or palette. It then uses the
base model and keeps the selected material or palette coordinates. A matching material variant
descendant takes precedence over its ancestor. Competing matches within SubGeometry or the
material tree, or across the two families, produce a
`paint_appearance` diagnostic and use the base appearance.

A fitted `SubGeometry` with its own palette can name the same direct model as the base, or reuse
that model implicitly. Its explicit material takes precedence. Otherwise the model's embedded
`MtlName` selects the library when present, and the inherited base material supplies the library
when the model names none. A named library that is missing or invalid keeps its ordinary material
diagnostic. A palette-only `Material.materialVariants` entry continues to use the base material.

A fitted variant can select a distinct character definition. Its explicit DataForge material
takes precedence. When that field is absent and the CDF's selected primary binding specifies a
material, the binding overrides the inherited base material. Missing material files retain
the standard material-library diagnostic. The material and its default palette can cite the
original CDF attribute.

For a selected paint used by the rendered hull, the entity GLB records the observed paint GUID,
tag, variant kind, model, material library and palette Record GUID in `asset.extras.p4kxPaintAppearance`.
The digest-bound companion addresses those exact fields. Package `scene.json` keeps the same
observation in `paint_provenance`. Missing proof leaves the corresponding identity absent.
The selection sources observed while resolving the paint also contribute to dependent fields.
These include a factory loadout's selected Include and item class attributes, effective vehicle XML
port attributes and the explicit route to a contributing patch. An embedded model material name
also contributes when it selects the material library and its default palette.
A field records incomplete source coverage when part of its selection was unobserved.

SDK callers preparing a vehicle model can request the same selection with
`LoadoutResolver::with_vehicle_appearance()` before building the Assembly.

## Plain colours in glTF

| glTF | from |
| --- | --- |
| base colour | `Diffuse`; for metals `Specular` |
| alpha | `Opacity` multiplied by the declared factor for plain Illum decals, 1 for binary masks, at most 0.3 for `GlassPBR`, otherwise `Opacity` |
| alpha mode | `BLEND` for diffuse-only Illum decals with explicit coverage as described below, `MASK` with cutoff `AlphaTest` for other positive thresholds, `BLEND` for `GlassPBR`, the decal shaders `MeshDecal` and `Decal`, and `Opacity` below 1; else `OPAQUE` |
| double sided | `MtlFlags` two-sided, and the decal shaders |
| metallic | 1 when `Specular` is bright (luminance at least 0.5) and the `SurfaceType` starts with `metal` or `Diffuse` is dark (luminance under 0.2); else 0 |
| roughness | 1 - `Shininess` / 255; 0.5 for `HardSurface`, `LayerBlend_V2` and `Layer`, whose gloss comes from textures and layers |
| emissive | `Emissive` times `Glow`, divided by its brightest channel when that exceeds 1 |

An opaque, untinted `Illum` metal blend with black primary diffuse and no specular
map uses the primary reflection when both finishes share one diffuse tile and one
normal map. This requires a single `_blnd` mask and no stencil or emission. For
neutral specular values strictly between 0.15 and 0.5, the metallic factor is
`(specular - 0.15) / 0.35`. The linear base colour is the specular colour times that
factor. Multiplying it by the diffuse texture would darken the reflection. The
viewer selects metallic lighting at a factor of 0.5 or greater. The GLB preserves
the fractional factor, normal map and smoothness. This approximation covers the
primary finish only.

These are heuristics for a file without textures, after the findings of the StarBreaker review
(#104). A material that draws nothing (the no-draw flag, the `NoDraw` shader or opacity 0) gets no
glTF material and its submeshes are not written; the summary counts them as hidden. A material ID
beyond the sub-materials or any ID when the library is missing gets one shared fallback surface.
Archive-backed model, Entity, Interior and rigged Character GLB exports and their Blender packages
use a verified, drawable single material from the unique
`Data/Materials/material_default.mtl` Entry when that source is available. An explicit
non-material position in an authored list keeps its slot and can use the same physical
fallback. A hidden authored material remains suppressed. Disk models and unreadable or
unsupported archive fallbacks use the synthetic light-grey surface. Interior models
inside SOCPAKs use the same fallback policy as the enclosing game's Archive. The observed CHF
export attributes the emitted material and affected images to the fallback Entry, including
selected material layers and image sources.

`HardSurface` and `LayerBlend_V2` (23,770 and 46,806 materials) take their colour from `MatLayers`
and the tint palette, so their plain colour is the white `Diffuse`; tints are #127.

## Textured materials

Surveyed on 2026-10-20 over LIVE: 36,786 distinct texture files in the `.mtl` files, none of them
encrypted (like the models, the `.mtl` files and every `.dds` Entry), so no Archive key is needed
to read them. The tests are `crates/p4kx-extraction/tests/real_archive/textured_materials.rs`
(`#[ignore]`d) and the API tests of `p4kx-gltf` and the CLI tests `model_textures.rs`.

### Which file is which

A texture's `File` is a source image (`Objects/./plate_diff.tif`); the Archive holds the `.dds`
of that name, split into parts and with an alpha tail. The loader is given `Objects/./plate_diff.dds` below `Data`, found ignoring case and the kind of
separator through the path index. A path that is empty, absolute, drive-qualified or has an empty,
`.` or `..` component, or a control character, never reaches the loader and is listed; the engine
placeholders (`$RenderToTexture`, `$TintPaletteDecal`) are no files and are skipped silently.

The slot says little by itself (`TexSlot1` is the diffuse map of `Illum`, `HardSurface`, `Layer`,
`MeshDecal` and `Decal`, but the blend mask of `Organic`; `TexSlot2` and `TexSlot3` hold the
normal map of the shader families that use layers), so the role comes from the slot and the last
`_` part of the file name together:

| role | slot | name ends in | LIVE (largest classes) |
| --- | --- | --- | --- |
| diffuse | `TexSlot1` | anything but `ao`, `blend`, `mask`, `opac`, `id`, `scalp`, `dir`, `dirm`, `hal`, `wear`, `displ`, `disp`, `detail`, `gloss`, `ddna`, `ddn` | `_diff` 49,803 `Illum`, 4,073 `HardSurface`, 3,764 `MeshDecal` |
| normal | `TexSlot2`, else `TexSlot3` | `_ddna` (smoothness in the alpha tail) or `_ddn` | 39,267 + 16,021 `Illum`, 17,626 + 13,907 `LayerBlend_V2` |
| specular | `TexSlot4` | `_spec` | 18,499 `Illum`, 997 `LayerBlend_V2` |
| explicit gloss | authored gloss role | `_gloss` on unlayered `HardSurface` | |

A textured HardSurface material with `USE_SPECULAR_MAPS` can use a static `TexSlot6`
reflection tile ending in `_spec`, `_specular` or `_spec_colored` on an unpainted Layer.
A fully opaque Layer with no palette, explicit `PaletteTint=0`, black tint and unit
diffuse and specular multipliers also uses its reflection tile. The black tint removes
the diffuse contribution even if the shared Layer file supplies a diffuse map.
The shared layer bake uses sampled RGB reflectance for base colour and GLB metalness.
Palette finish and LayerBlend_V2 keep their own texture selection.

The textured viewer and GLB preserve the primary diffuse tile's opacity for a
`HardSurface` with a positive alpha test, one `Primary` layer and no parent diffuse,
mask, stencil or blend map. The alpha samples use the same tiling as RGB, with linear
filtering. A texture without opacity stays opaque. The two colour-only GLB modes
cannot reproduce a per-pixel mask.

For a single unpainted metal layer with a dark diffuse colour, diffuse and reflection
tiles and a white specular multiplier, the plain GLB uses the tinted diffuse colour.
It keeps the material's metalness and roughness. The default library options and CLI
`--materials colours` require no image reads.

The Entities viewer's Colours export and the `entity glb` default (`--materials sampled`)
can derive a flat base colour from DDS images. They average RGB in linear light at mip 8 for
ordinary maps. Sampling requires UVs and preserves metalness and roughness. If a
sample is unavailable, the material keeps its plain colour. The GLB contains no images.

For `HardSurface` materials the exporter uses the viewer's layer bake. It skips
masked blends and handles atlas tiles separately. Each active layer needs a usable colour map. A reflection
tile needs a unit specular factor. A diffuse tile on its own qualifies with unit diffuse
and a dielectric finish or a neutral palette. Palette entries with both tint and specular
set to white pass the map colours through. A coloured entry protects the material's paint.
The bake retains the diffuse tint. A bare metal can qualify without a diffuse map.

On opaque vertex-blended paint with no parent maps, a nonmetallic tint can
multiply one primary diffuse tile. The primary must have white diffuse and
the Wear layer must declare zero weight. Wear can use the same palette
slot as the primary, as on the Aurora ES, or have no palette binding and
reference the same diffuse image, as on the F7CM hull. The viewer and
sampled GLB average the tinted result once. An atlas, a reflection tile
or an ambiguous wear weight prevents this shortcut.

A coloured reflection below the metalness ramp requires the same diffuse
image on both layers, even with matching palette slots. If every channel of
the reflection reaches or exceeds the corresponding tint channel, the viewer
and sampled GLB use the metallic reflection directly. Otherwise they sample
the tinted image. This distinguishes the red paints on the two F7CM
Heartseeker generations without changing their textured GLBs.

For unpainted `Illum` without layers, the preview must select the `TexSlot1`
`_diff` map and a white base colour factor. On metal this factor can come from the
reflectance even when the diffuse tint is coloured. A dielectric can qualify without
a specular map. A `TexSlot4` `_spec` map requires `%SPECULAR_MAP`. A non-white specular
factor with luminance at least 0.5 protects the metal colour. A lower reflectance
can leave the diffuse map in control. The Glaive and Scythe use the dark colour of
`vs_panels_b_blend_diff.dds` for their `vs_panels_b` hull panels.

The viewer and exporter recognise the separate word `atlas` in an opaque diffuse path.
This applies to `Illum` and to a `HardSurface` whose only active layer is an untinted
`Primary` with unit UV scale, a white base and no selected reflection map. A separate
map on the parent, a stencil or a blend mask prevents direct access to the layer atlas.
An inactive wear layer does not affect the selection.

The exporter requests mip 4 and computes one colour per glTF primitive. It reads the nearest texel
at each triangle's UV centroid with repeating coordinates and weights the linear RGB
by model-space triangle area. Primitives sharing one material slot can therefore show
different colours. Several UV islands within one primitive still share a flat colour.
A primitive with missing or repaired primary UVs keeps the plain colour. Other
primitives in the same mesh can still sample the atlas. Secondary UVs cannot
select an atlas region.

For an alpha-tested surface the exporter requests mip 4 and averages only texels
whose opacity meets or exceeds the cutoff. Each passing texel contributes equally.
A cutoff of 1 accepts only fully opaque texels. Two materials using the same map
can therefore have different flat colours at different cutoffs.

This requires full material opacity, a cutoff above 0 and at most 1, and a declared
opacity channel on the selected diffuse map. The map can belong to unlayered `Illum`
or to a single `Primary` layer on `HardSurface` as described above. For a cutout with
unit diffuse and specular multipliers and no matching reflection map, the baked diffuse
image supplies the colour. The viewer applies the same cutoff to primary layer images.
Transparent effects, alpha-tested atlases and maps without passing texels keep the plain
colour in the export.
The sample changes the base colour only. A textured GLB is needed to show the holes.

A selected `_ddn` normal in slot 2 or 3 can supply smoothness from a readable
`.dds.a` companion when no explicit gloss source is selected. Embedded alpha alone
does not identify smoothness on a `_ddn` normal.

For unlayered `HardSurface` materials, smoothness comes from usable `_ddna` alpha, then
from the first readable authored `_gloss` texture. The explicit map uses Linear Rec.709
luminance of the decoded RGB data. When a specular map is present, explicit gloss is sampled
at the specular map's dimensions and leaves the blue channel intact. A gloss-only image
uses the gloss map's dimensions. [Material verification](media-fixture-selection.md#palette-gloss-and-packed-normal-alpha)

A hair cap (`HairPBR` with `%HAIR_CAP` in its generation mask) has its `_scalp` density map in
`TexSlot1`. Standalone GLBs use white RGB and the red channel as coverage. Character
packages prefer the map's declared opacity channel if it contains any non-opaque
pixels and fall back to red otherwise. The material uses
`BLEND` and is transparent without the map. The map of the other body is swapped for the one of the
body folder (`male` / `female`) of the material library (ADR-0213).

Everything else is not read as a material's own map: the second layer (`TexSlot9` `_diff`,
`TexSlot11` `_wear`, `TexSlot13` `_hal`), detail maps (`TexSlot6`) and displacement (`TexSlot8`).
The layers of `HardSurface` and `LayerBlend_V2` are drawn from the `TexSlot1` diffuse and `TexSlot2`
normal maps of their layer files, blended by the `_blend` map of the material (`TexSlot12`), with
the tiling of `UVTiling` and `TexMod` baked into the image; a material without layer maps keeps the
flat colour of its layers (ADR-0097, ADR-0147). `KHR_texture_transform` is not written.
For `LayerBlend_V2` with `BLEND_MAP` and `BaseLayer1` through `BaseLayer4` in the first
four positions, `TexSlot12` also accepts `_blendmap` and `_blendmap_diff`. Red, green,
blue and the remaining coverage select those four layers in order.

For opaque `HardSurface` materials with `MACRO_AO_MAP` and a resolved layer colour
or metal reflection map,
the textured GLB multiplies the blended paint by the parent map in linear colour space.
`MacroTiling` controls the repetition of this map. The exported colour image includes both
contributions, with the original layer and texture references in the read report. If the
parent map cannot be read or would exceed the joint decode limit, the export retains
the plate colour and reports the skipped map. A layer's colour and reflectance maps
take priority over macro occlusion. The interactive preview samples the layered paint.
For a flat layer colour with only the parent map, the GLB retains the material factor
and bakes the UV repeats at the map's own resolution. The Blender material graph
applies the parent image with its `MacroTiling` factor.

For a solid palette coat such as the Gladiator hull, the viewer's Colours mode
and sampled GLB multiply the paint by the mean linear RGB of its parent macro
map. Each paint keeps its own multiplier when several coats share the image.
An inactive wear layer is allowed. Alpha tests, stencils, atlases and competing
colour tiles exclude this shortcut. An unreadable map leaves the paint intact.

For two-layer, unmasked paint with vertex wear, a red value of 255 at every indexed
vertex can exclude the secondary layer. If the primary is solid dielectric paint
and the secondary uses neutral map multipliers, the viewer and standard GLB
export use the primary paint. The textured GLB requests only the primary
layer's images for these primitives, even when both wear maps are readable.
Disabling vertex colours or exporting raw layer weights for the Blender
package keeps the shared material.
Ranges that share one material slot can have different wear weights. A mixed
range retains the blended finish. Missing vertex colours or a parent diffuse
map, including macro occlusion, prevent the solid-paint shortcut.

The viewer's Colours mode and `--materials sampled` also use vertex red on
eligible opaque `Primary` and `Wear` pairs with intact UVs. They sample two
colours from the same decoded tiles, one with the authored wear blend and one
with only the primary coat. Each draw range gets a single linear RGB value.
The red channel selects the primary coat with a weight equal to the mean of
the triangle corner values, weighted by triangle area in mesh space. A red
value of zero keeps the authored blend. Missing colours, an unusable range or
an incomplete image set leave the ordinary sample in place.

Two palette-bound colour tiles can share a detail image beneath a separate
pattern in `TexSlot7`. With a neutral tint override and the second UV set
selected for that pattern, vertex red still controls wear. A coloured
pattern or a slot identified as a blend mask cannot qualify this way.

This approximation cannot show wear varying inside one primitive. A textured
GLB keeps its baked maps. The Blender package retains the raw layer shares
for interpolation on the surface.

On the 890 Jump airlock, the LOD1 surround uses an empty white trim.
Its indexed positions and UVs identify the panel that covers the same area
at LOD0. Display and export use the panel from the same material library.
The Blender package records source slot 23 and binds display slot 29.
For this panel the untinted plastic tile has a unit image multiplier.
Without a base image or a sampled colour, the GLB uses the panel's own
diffuse value when the wear layer has zero weight.

The Railen's LOD3 hull lacks the windshield and part of its frame.
When the hull has no glass and its materials match, the assembly can
use the original LOD2 body with the frame and glass together. The wing
panels have priority within the vertex budget.

At LOD2 and LOD3 the Shiv's two-sided lining can protrude through the
paint on the right shoulder. The assembly compares depths across the
painted area from three axes. It can use the LOD1 shoulder when the
lining recedes behind the paint, the material slots agree and the
remaining vertex budget covers the change.

On the base Freelancer the trailing strip on the left flap shares the
adjacent paint at LOD3. Three triangles on the right wing's inner fairing
also use a different finish from their mirrored counterparts. The assembly
checks the flap and wing pairs separately against the painted UV regions in
LOD2 and LOD3. Each pair can use both original LOD2 nodes when the material
layouts match and the remaining vertex budget covers the pair.

An unconfigured white material can still represent solid geometry. On the Hornet
F7CM and Heartseeker, an empty wing projection has zero alpha only when the material
library, opaque backing materials and indexed positions and UVs of all three ranges
match the same detail level. The GLB retains the projection's triangles.

A white layer diffuse and a neutral full-strength specular multiplier can scale maps.
In the GLB colour mode a resolved layer with a diffuse map keeps its authored tint.
For a palette entry with a chromatic tint, that tint supplies the paint colour.

In the Blender add-on, a white tint preserves the dark diffuse colour of an unmasked
`HardSurface` layer without a palette, diffuse map or specular map. This applies when
linear diffuse luminance is above zero and below 0.2 and specular luminance is at most
0.15. Other tints on these layers supply the colour directly.

A luminous `MeshDecal` with `PARALLAX_OCCLUSION_MAPPING`, a positive alpha test, a
diffuse map and a single `TexSlot6` mask uses linear RGB luminance from that mask as
coverage. The GLB uses alpha blending. Without the mask image the decal has zero
coverage. Stencil decals follow their own coverage rule.

Plain `Illum` decals can carry lettering in the alpha channel of a single diffuse
image. This applies to `DECAL` and `DECAL_OPACITY_MAP` with optional `VERTCOLORS`
and `USE_DAMAGE_MAP`, no layers, and both `AlphaTest` and `DecalDiffuseOpacity`
in (0, 1]. Texels below the cutoff are transparent. The viewer, textured GLB
and Blender material multiply surviving coverage by `DecalDiffuseOpacity`
and the clamped material opacity. The GLB stores the clipped alpha in the image
and the multiplier in the material. The viewer, GLB and Blender suppress the
rectangle when the image cannot supply a cutout.

A full-strength, untinted white `Illum` decal with `NORMAL_MAP` can describe a
recess. P4KX checks for a pair of `_diff` and `_ddna` maps in slots 1 and 2
with the same path stem containing a `pom` token. With both
`PARALLAX_OCCLUSION_MAPPING` and `SPECULAR_MAP`, the shader must also set a
positive `PomDisplacement`. Slot 4 then supplies the matching `_spec` map.
A diffuse file ending directly in `_pom` shares its stem with the normal
map and can use a separate substrate `_spec` map in slot 4. This rule requires
`DecalAlphaMult` and `DecalDiffuseOpacity` of 1, a positive alpha test, the
two decal flags above and no additional layers or maps. Only a confirmed
neutral diffuse image makes the pair a static overlay. The viewer skips its
colour pass, the GLB gives it zero opacity, and the Blender package marks it
with `p4kx_static_overlay`. Static previews omit the relief depth.

For Corbel's `LayerBlend_V2` shell, v0.5.0 approximates both child `TintMode` values
(`1` and `2`) with the tint and specular colour of the selected palette entry.
The GLB bake uses the child's `Diffuse` factor. The Blender importer uses the wrapper's
`TintColor` factor, so masked blends can differ. The mapping to the game's independent
diffuse and specular flags remains unverified.
[Corbel evidence](adr/0207-layer-blend-masks-take-channels-by-precedence-and-a-palette-entry-with-a-bright-specular-colour-is-a-metal.md#corbel-worn-geometry-reference)

### How the textures look

Of 5,255 sampled files (every seventh), 192 are not in the Archive under the `.dds` name. The
formats: normal maps `BC5_SNORM` with a `BC4_UNORM` alpha tail (the smoothness, 1,047 of 1,066
sampled `_ddna`; the others have no tail and give no roughness), diffuse maps `BC1_UNORM`, `BC3_UNORM` or `BC7_UNORM_SRGB`,
specular maps `BC1_UNORM`. The `UNORM` ones are not flagged as sRGB although they are authored as
sRGB, so every diffuse and specular byte is taken as sRGB, as glTF wants a base colour texture. A
cubemap, array or volume is no surface texture and is listed as unreadable.

### Mapping to glTF

| glTF | made of |
| --- | --- |
| base colour texture | the diffuse map; alpha only for `MASK` and `BLEND` materials, else opaque (an opaque material ignores the alpha channel, and an opaque image compresses better) |
| normal texture | the `_ddna`/`_ddn` map: X and the reconstructed Z (BC5 stores X and Y only, Z is `V(1-x�-y�)`) as decoded, **green inverted**, opaque |
| metallic-roughness texture | green = 1 - smoothness, blue = metalness from the specular map, red full |
| factors | with a metallic-roughness texture that carries the channel 1, else the plain value of the table above; with a diffuse map the `Diffuse` colour is the base colour factor |

With valid UVs, an intact primitive can use its primary normal map and
the smoothness stored in its alpha channel. Without usable smoothness it
keeps the primary roughness. Mixed primitives sharing the slot still request
their wear images and report any failures.

*Roughness.* Smoothness inputs are linear data. An explicitly selected P4KX HardSurface
palette finish uses `roughness = clamp(1 - sampledSmoothness × GlossMult × paletteGlossiness / 255,
0, 1)` (ADR-0400). A layer without a selected entry uses a palette factor of one for sampled
finish. The layer bake blends the finished roughness by its existing mask/positional shares;
a layer without readable smoothness keeps its scalar fallback. Selected explicit Gloss uses its red channel; the generic unselected projection
keeps RGB luminance. The normal-alpha source wins over the first readable explicit Gloss slot. The ordinary Blender importer applies the same per-surface finish calculation.
A material without a selected palette retains its existing sampled mapping. An ordinary
material's `Shininess` is not a multiplier of its texture.

This selected authored projection preserves each consumed material, palette and pixel source;
it does not identify an active runtime shader permutation or infer detail activation from a
texture. Game lighting, GPU palette packing, detail gloss and engine-specific clamps remain
separate from the documented export approximation. The new scalar alpha sampler preserves alpha
when minifying, while existing RGB/normal minification stays unchanged.

*Metalness.* There is no metalness map in the engine. The specular map and `Specular` colour give
it: a texel is metal in proportion to the linear luminance of its tinted specular colour, from
0.15 (a dielectric's reflectance, at most) to 0.5 (a metal's, at least). The base colour of a
metal is its specular colour and its diffuse colour is dark (`Diffuse` 0, `Specular` 1 is common:
the `chipped_paint` and `Metal_*` materials of the Gladius), so with a specular map the image
holds `Diffuse` times the diffuse map moved towards `Specular` times the specular map by the
texel's metalness, in linear light, and the base colour factor is white. The key of that image
holds both colours, so materials that differ only in them do not share it. A diffuse map without
a specular map (or whose specular map failed to load) is a dielectric when the metal heuristic of
the plain colours does not take the material for a metal: the `Diffuse` colour stays a factor and
the image is shared. A metal keeps the plain metal instead: the `Specular` colour is the base
colour factor, the metalness 1, and the diffuse map multiplies the factor untouched. A specular map is only used with a diffuse
map to blend with. Different sizes are sampled to the larger (nearest texel).

*Alpha.* A masked material uses the alpha channel of its diffuse map with the cutoff
`AlphaTest`, which closes the open note of #104 that `MASK` needs the texture alpha; the factor
stays 1. A `GlassPBR` material normally blends with an alpha factor of at most 0.3 multiplied
by the alpha of its diffuse map. Its glass layers and dirt maps are layered materials (#127).

For clear one-sided `glass_thin` panes with `REFRACTION` and
`RefractionGloss` of 1, the viewer draws only the front face, including on
mirrored instances. This keeps the interior pane out of the exterior view.
The GLB sets the optional `KHR_materials_transmission.transmissionFactor`
to 1. This mapping excludes layered, emissive, masked, vertex-tinted and
diffuse-mapped surfaces.

For a fully covered pane with a bound, nonwhite glass palette, full
`GlassTintStrength` and no mask, the viewer filters the light behind the
pane by the palette colour. The strongest specular channel sets the reflected
fraction. The GLB records full coverage with `OPAQUE` and alpha 1. Readers
without transmission support will display these panes as opaque. Other clear
panes retain the blended fallback.

### Green channel of the normal map

glTF's normal textures point green up the image (+Y, OpenGL), and viewers that do not take the
`TANGENT` attribute derive a bitangent that points up the image. The engine's point down. Two
independent measurements on LIVE:

- The stored tangent frame (docs/model-lods-and-vertex-attributes.md): over 600 sampled models
  (4.06 million triangles) `cross(normal, tangent) * w` points along +V, down the image, in
  99.2 % of the triangles, and the tangent along +U in 99.7 %.
- The curl of the normal maps: a normal map of a height field `h` has `(-?h/?x, �?h/?y)`, so the
  change of its red channel down the rows and the change of its green channel along the columns
  are opposite when green points up and agree when it points down, whatever the height. Of
  2,905 sampled `_ddna` and `_ddn` maps, 1,450 with a clear correlation (above 0.2 in magnitude)
  agree in 1,337 cases (92 %): green points down. Per use in a shader family (a second sample of
  every second map): `Illum` slot 2 `_ddna` 92 % (6,397 of 6,928), `LayerBlend_V2` slot 3 `_ddn`
  and `_ddna` 94 % and 98 %, `MeshDecal` 99.8 %. The measurement was checked on synthetic
  height fields of both conventions. A minority of `_ddn` maps of `Hair` (82 % up) and `GlassPBR`
  (71 % up) and a few grilles (`rsi_bengal_grating`, `anvl_rubber_padding`) have green up; they
  stay as the engine has them, and render inverted in the engine too if they are authored wrong.

So the writer flips the green channel of every normal map (`G' = 255 - G`) and negates the
handedness `w` of the tangents, which makes the frame `(T, cross(N, T) * w')` point up the image
as glTF's does; a viewer that uses the `TANGENT` attribute and one that derives its own agree.
`TANGENT.w` is written for every export, with or without textures.

### Images in the file

The PNGs are embedded in the binary chunk of the GLB, one buffer view per image, so the file is
one piece; writing them next to it would break a GLB moved on its own. An image is identified by
what it is made of (its source files, with the colours that go into it): materials that share it
share it in the file, and the summary counts it once. The most common sharing is the normal map
across the materials of one ship. At most 1024 images and 2^29 pixels (a 4k texture is 2^24) are
embedded; the images beyond are listed as over budget and their materials keep their colours. A
single texture of more than 2^26 pixels is refused. Base colours take priority over detail
maps. Textures are decoded a few at a time and encoded
in parallel. `--texture-mip n` selects mip `n`, 0 the largest; a texture with fewer mips gives its
last. The Gladius interior (17 images) takes 6.1 s and 19.2 MB at mip 0 and 0.64 s and 4.4 MB at
mip 2.

A `HardSurface` with `MACRO_EMISSIVE_MAP` uses its single `TexSlot14` image as an
emission mask, including on layered surfaces. The textured GLB multiplies the mask
by the authored light colour and strength. `KHR_texture_transform` carries non-default
UV scales and offsets. `EmissiveTiling` applies to both axes independently of the
surface colour. A colour-only export or missing mask leaves this contribution off.

A `DisplayScreen` without its own diffuse map can supply a `BackColour` background.
For a white, untinted display with no layers and the `EMISSIVE_MAP` flag, a single static
`TexSlot9` image supplies the sRGB emission pattern. The textured GLB uses
`emissiveTexture` with the authored light strength. Runtime targets have no static image.
For a runtime `TexSlot9` target, the viewer, GLB and Blender importer can use a
background darker than all diffuse channels. This also applies to a coloured
`glass_thin` screen when `EMISSIVE_MAP` is set, `EmissiveOpacity` is explicitly
zero and the emissive colour is black. The screen must be opaque, with no alpha
test, palette, tint, layers or diffuse map. Normal maps remain active.

Inactive, one-sided `plastic_thin` displays can use their diffuse colour with
the material's dielectric reflectance. A coloured panel with a single
`TexSlot9` emission map and zero specular colour receives zero reflectance.
A dark neutral panel with only a `TexSlot2` normal map and
`EMISSIVE_REFLECTION` retains its neutral reflectance up to 4%. Both require
zero emission and explicit zero `EmissiveOpacity`. The GLB uses
`KHR_materials_specular` and Blender sets the Principled BSDF specular IOR level.

A one-sided, opaque `Monitor` named `RTT_Screen` with dense glass, a white
multiplier and no maps or background can depend entirely on the runtime signal.
For an unlit panel with resolution, grain, pixel visibility and viewing angle
controls, the static preview keeps the geometry and assumes a switched-off
signal (black). This is an approximation. Other monitor materials keep their
own pictures and colours.

Pulsing `UIMesh` buttons with zero specular intensity and scrolling
`VFX_Transparent` strips with black specular colour can declare a
non-reflecting surface. For matching shader inputs the GLB sets
`KHR_materials_specular.specularFactor` to zero. A mapped specular colour
takes precedence. The preview retains opacity and any static emission.

For opaque `Ping` effects with two matching animated noise inputs and two
black-to-white ramps, the four images drive an animation. The static preview
uses the authored diffuse colour and emission. The ramps and noise stay out
of the base colour, normal and metalness maps.

On `Illum` with `%BLENDLAYER`, the `TexSlot9` diffuse image belongs to the second layer.

Other emission and occlusion mappings, other glass effects (#127) and
`KHR_texture_transform` remain outside this mapping.

## Texture transfer in GLB

The glTF material slot determines how a consumer reads the texture. Base colour RGB is
sRGB and its opacity remains linear. Normal and packed roughness or metalness channels
carry linear shader data. Proven linear DDS colour is converted to sRGB for base colour,
including layer and specular mixing in linear light. Unknown colour declarations retain
the existing sRGB interpretation and remain unknown in the source metadata.

Embedded image extras record the output transfer and each original declaration. A
decoded colour encoding is present only when the corresponding image conversion
consults it. Rigged GLB receipts address these individual values and their original
DDS header words. See the [glTF material specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#materials).
