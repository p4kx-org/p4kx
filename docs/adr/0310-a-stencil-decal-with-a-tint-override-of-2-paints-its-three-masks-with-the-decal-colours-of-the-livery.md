# A stencil decal with a tint override of 2 paints its three masks with the decal colours of the livery

Decided for issue #979. It amends ADR-0298.

## Context

A stencil decal drawn by its stencil map takes the primary entry of the tint palette when its
`StencilTintOverride` is above 0 (ADR-0298). Every `TintPaletteTree` Record also states
`decalColorR`, `decalColorG` and `decalColorB`, and the stencil maps hold up to three masks, one in
each colour channel. The data alone does not say how they belong together; in-game observations
and measurements on a real Archive do, for part of the question.

## Findings

Measured on LIVE; the counts are a snapshot of that build, not invariants. The census tests assert
the shape of each finding, not the counts.

- **Palettes state decal colours.** All 2,423 `TintPaletteTree` Records state the three decal
  colours (sRGB bytes) and `decalTexture`. They are white unless a livery sets them: 907 palettes
  set a red, 587 a green and 536 a blue colour that is not white.
- **`StencilTintOverride` is 0, 1 or 2.** Of the 1,893 stencil decals it is 0 in 1,377, 1 in 326
  and 2 in 190; no other value occurs.
- **Stencil maps hold masks.** The stencil map of the RSI Ursa Medivac logos has different shapes
  in its red, green and blue channels: a thin strip, a line of text, and the cross and lettering.
  Of the 209 materials with a stencil map, 7 name a file the Archive lacks; in 102 of the others
  green and blue stay within 32 levels of red (one mask in three channels), and 73 of those set a
  second or third `StencilDiffuseColor` of their own.
- **The shader is not in the Archive.** It holds the compiled shader caches only.

## Observations in game

Screenshots and registered texture measurements cover one livery of one vehicle.

- **RSI Ursa Medivac, Respite livery** (palette `rsi_ursa_medivac_black_white_grey_vip`): the
  entries are greys (60, 106 and 22 of 255); `decalColorR` is a dark red (100, 15, 25),
  `decalColorG` near black (10, 10, 10) and `decalColorB` a grey (144, 144, 144). The logos are
  stencil decals with a `StencilTintOverride` of 2 and a white `StencilDiffuseColor`. In the game
  the cross and the large lettering are light grey, the small "RSI URSA" on the roof is near black,
  and the small "+MEDIVAC" box at the rear has a dark red edge. Red appears in no palette entry and
  not in the stencil colour; it can only be `decalColorR`.
- **Order of overlapping masks.** On PTU 13284307, the side marking maps to a region of the
  stencil where blue supplies the coverage. The rear marking uses the same source texture.
  Registering the screenshot to the rear UVs using only the blue "URSA" glyphs matched 99.16% of
  2,634 held-out samples there. In the separate rear "+MEDIVAC" band, 215 samples with strong
  red and blue masks and zero green showed the red palette colour. The blue-only control
  showed the grey palette colour. This establishes red above blue there. Across the entire
  512 × 512 source atlas, 13,432 texels have nonzero green coverage. Zero of these texels
  overlap red or blue. Both resolved Ursa stencil materials use this atlas with override 2.
  The order with mixed green coverage requires a different decal.
- **MISC Freelancer, standard livery** (consistent with `misc_freelancer_dur_default`): the emblem
  on the blue-grey panel of the rear outer wing flap is darker than the panel and neither rust nor
  white, where `decalColorR` is (10, 10, 10) and green and blue are white. This is the livery
  emblem slot (`$TintPaletteDecal`, `StencilTintOverride` 0), not the decal this ADR draws. Its
  three masks coincide, and red shows.

The Hammerhead GS base and Camo B exterior materials on LIVE `13220821` were
checked as a second candidate. Both `Custom_decal` materials use the `Illum`
shader and a diffuse image in `TexSlot1`. Both libraries lack `STENCIL_MAP`
and `StencilTintOverride = 2`. The checked exterior decals cannot supply
the mixed-green stencil reference.

On PTU 13284307, a separate Sticker atlas has 2,956 texels with red and
green coverage and zero blue. An exact-library check confirmed two native
LOD0 uses of the Sticker material. Their UV0 triangles sample none of
those overlap texels. The examined Sticker placements leave the order
with measured green coverage unresolved.

A targeted archive read on the same Build checked four additional ARC information-sign
models. Model Entries 467855, 468492 and 527885 resolve eleven used LOD0 material slots
across three libraries. None names the Sticker atlas directly. Model Entry 502686
has four used slots and its authored library,
`Data/Objects/VFX/Props/ArcCorps/holo_arccorp_infosign_large/holo_arccorp_infomap_mat.mtl`,
is missing at that path. These slots remain unresolved.

On PTU `13320575`, a targeted Archive read verified an override-1 reference candidate at
`Data/Objects/buildingsets/human/brand/arccorp/signs/arccorp_screen_sp_cmc_flight_a.cgf`.
Its LOD0 material slot 3 uses override 1 on six triangles. The model reader resolves the
base `.cgfm` and both `.cgfm` LOD companions to separate Archive entries. The material
library `arccorp_brand_a.mtl` names `arccorp_default_b` as its default palette. The
colour source selected by the renderer remains unverified.

The same Build's `stanton3.xml` in `stanton3.socpak` names the authored child
`Area18_City_objectContainer`. The path resolves to one physical Archive entry for
`Data/ObjectContainers/PU/loc/flagship/stanton/a18/a18_city.socpak`. Its directory
contains `a18_city.xml` and `a18_city.soc`. The city descriptor names
`Area18_Spaceport-001` in `a18_sp_ext.socpak`, whose verified descriptor names
`oc_a18_sp_int` in `a18_sp_int.socpak`. The literal model basename did not occur
in the verified city or exterior spaceport `.soc` bytes. Those lexical checks leave
placements through referenced classes or child containers unresolved.

A CRC-verified read of `a18_sp_int.soc` on that same Build found the exact model
path at IncludedObjects model slot 300. Placement row 1492 in chunk index 6
selects that slot and explicitly selects palette slot 4, whose path ends in
`TintPalettes/Brand/Arccorp/arccorp_default_b`. Its local translation is
`(0, -92.25, 2)`. The Interior SOC's authored commercial hallway is adjacent to
the atrium connector. The placement palette and the material default resolve the
same palette path. The private physical placement receipt SHA-256 was
`6b39f25d9929e624f331f95e6d3cbd926e7adf0572ff8c757fd076453becb10d`.

On the same PTU Build, an exact `TintPaletteTree` query for this path and
a separate path-only query for the `arccorp_default_b` suffix both returned
zero rows. A positive control using the full Respite palette path returned
one Record of the same type on that Build. The palette lookup folds ASCII
case and separators and strips a trailing `.xml`. The authored palette
selector supplies no resolved colour values for this comparison. The private
path-query receipt SHA-256 was
`599dc4510c7efe787c26cfae27b2ea8c9f4fd395b5b2da55e9b58f139d4bad75`.

A second placement in `a18_sp_int.soc`, row 8, selects
`lowtech_signage_1_1x2_a.cgf` and palette `arccorp_area18_signage_red_grey`.
Its LOD0 mesh 0, submesh 3 draws four stencil triangles with material slot 7
and override 1. In DataForge Record 68731, `entryA.tintColor` and `decalColorR`
are at separate original byte offsets and both equal `(200, 200, 200)`.
This placement yields the same red-mask colour under either selector hypothesis.
The private indexed readback receipt SHA-256 was
`2a8f1bc1e3e9d4179bc0f2a3cb86b9bbe201f7a509dac03f98bd0929839d13f1`.

A targeted model read on PTU `13320575` followed the chevron model nominated
by IncludedObjects rows 3169 and 3356. Both placement rows select the same
model and the `Lorville_Skyl_Root` palette. The standalone model resolves
`rayari_brand_a.mtl` as its default material library. Its only LOD0 draw uses
slot 4 for 39 triangles. The selected `Illum` material declares neither
a stencil override nor texture slot 7.

An offline read of the same SOC's retained entity XML joined 58 Geometry
resources to their owning entities. The 18 selected material paths belong
to screen entities. The material for the chevron placements therefore
remains unverified. These checks cover the model default and the retained
entity resource paths. They supply no discriminating stencil draw for
the two placement rows. The private model receipt SHA-256 was
`f9e20c657a786e95bd2d652f35f48a9f05cbd1e0253a0f745badaf8ab13fa0d3`.

## Decision

A stencil decal drawn by its stencil map with a `StencilTintOverride` that rounds to 2 paints its
masks with the livery's decal colours: the red mask with `decalColorR`, the green mask with
`decalColorG` and the blue mask with `decalColorB`. `StencilDiffuseColor` does not colour such a
decal. For a clear green mask, red layers above blue. With green coverage the blend still uses
blue above green above red as an approximation. The output is the weighted mean of the contributing
colours, and opacity takes the strongest mask. This approximates the coverage of the game shader.

- **Model.** `StencilTint` tells where the colour comes from; `PaletteSlot::Decal` is what the
  material takes (`Material::palette`); `TintPalette::decal` holds the colours, and
  `TintPalette::apply` gives the material `decal_colours` and a white diffuse colour, or no palette
  at all when the palette states none.
- **GLB.** The base colour image of the stencil map is painted with the colours of the livery; the
  base colour factor is white. Images with different decal colours are different images.
- **Package 1.7.** A palette states `decal`, the three colours; a material states the `palette`
  value `decal`. The add-on reads only that: it splits the stencil image into its channels,
  weights and sums the three colours by the masks and takes the maximum of the masks as the alpha.
  A palette without `decal` leaves the decal in its stencil colour and the red channel as its
  opacity.
- **Other positive overrides**, including the observed override of 1, keep the primary palette
  entry as the stand-in from ADR-0298.

## Open

The remaining observations must distinguish the candidate inputs for each point.

1. **What an override of 1 takes.** Candidates: the primary palette entry (the stand-in), or a
   decal colour. Observe the two materials `ident_a_primary_tint` (1) and `ident_a_secondary_stencil`
   (2), which share one stencil map, on a livery whose primary entry and `decalColorR` differ.
2. **The order with green coverage.** The rear Ursa marking establishes red above blue without
   meaningful green coverage. Use a different decal whose rendered UVs sample overlapping
   green and red or blue masks.
3. **A second ship.** The decision rests on one livery of one ship. A cheap confirmation is a
   second ship with a decal of an override of 2 in a livery whose three decal colours differ from
   each other and from its paint entries; the census finds them.
4. **The second and third stencil colour.** `StencilDiffuseColor2` and `StencilDiffuseColor3` stay
   custom properties. For an override of 0, whether green and blue select them is unknown: 73
   materials with one mask in three channels set colours of their own.
5. **The livery emblem** (`$TintPaletteDecal`) is not drawn. The Freelancer emblem suggests it
   takes `decalColorR` where the masks coincide; drawing it needs the order of item 2.

## Consequences

The census tests (`stencil_params.rs`, `real_palette_decals.rs`, `real_ursa_decals.rs`) are the
measurements and rerun on any Archive. The Blender package format is 1.7.


The synthetic overlap and fallback cases are checked in the GLB exporter and in isolated Blender
renders of the source-built package. Blender 5.2.5 LTS (5f2fd03c4701) matched the expected linear
colour and coverage at all eight sampled texels in each case. The real-Archive Ursa test passed
with 24 decal materials and 2,490 palettes on LIVE 13220821, and 24 decal materials and 2,562
palettes on PTU 13284307.

The [Respite palette source test](../../crates/p4kx-assembly/tests/real_archive/real_ursa_decals.rs)
reads all nine original `decalColorR/G/B` bytes from the same physical DataForge Record as
the palette decoder. It verifies the ordered mask colours after sRGB conversion. The test
passed on LIVE 13220821 and PTU 13329268, with 24 decal materials and respectively 2,490
and 2,567 palettes. The receipt SHA-256 values are `c01df56c16b3f5eac27ce3ea31267d1c3bbd07712faeaad2e08dd5940860bffc` for LIVE and
`4121dcf5bf2679f80036eb93b4e5ffbc2483752c1a3891ae5e78aaaa07b84b13` for PTU.
