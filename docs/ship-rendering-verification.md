# Ship rendering verification

Base `f5370279c`. The fleet sample is the 286 distinct class names returned by the
LIVE 5.0.205.33738 (`d3a8a3b1`) ship catalogue with playability **Player** and vehicle
kind **Spaceship**. It includes variants. The Javelin is an additional case.
All runs used default loadouts and vehicle appearance. Resolution stopped at docked vehicles.

## Coverage

| Path | Settings | Checks |
| --- | --- | --- |
| P4KX viewer | LOD 0–3, Interior off and on, Colours and Textures, two matching angles | 9,152 non-empty 800 × 500 solid frames through the offscreen Vulkan renderer |
| Entity GLB | LOD 1, Interior off and on, plain colours, sampled colours and textures | 1,716 writes to memory with a GLB header, triangles and materials |
| Blender package | LOD 1, exterior, PNG and native DDS | 572 imports in Blender 5.3 with finite placements, faces and valid material indices |
| Blender Workbench | Native DDS imports, material colours | 286 non-empty 640 × 400 renders |
| Javelin | All eight LOD and Interior combinations | Both viewer modes and all three GLB modes, plus separate LOD 0 Blender imports |

The viewer runs used the scene builder and draw path directly. The fleet sweep spans
the investigation and the fixes. The final renderer repeated LOD 1 exteriors and
all LODs for 30 variants selected by material properties.
Of those 960 frames, 22 PNGs differed from the initial sweep, all in Textures
mode on the Liberator (14) and Paladin (8).
The PNG package audit checked 10,969 mesh GLBs and
255,000 primitives for container structure, material indices and non-empty position
and triangle accessors. External image references were checked separately.
Workbench checks coverage and material assignments. Cycles spot checks covered the
Javelin and Polaris exteriors and the Hammerhead and Idris-M with Interior.

These checks sample camera positions and use mip 3 for texture exports. They do
not establish pixel equivalence to the running game, validate every hidden face,
or cover every paint, animation, mip and camera combination. Static exports cannot
reproduce live camera, mirror or display feeds.

## Reported cases

- **Javelin bridge.** In `base_int_bridge_main.socpak`, the port upper deck was
  15.625 m forward and 4.125 m below the matching deck. The matching halves now
  share a transform only when the port deck protrudes and the mesh edges fit.
  The four LODs pass the glazing and seam checks. All three LOD 0 GLBs with Interior also
  imported directly into Blender with 50,979 objects and 4,281 meshes each. Both
  floor halves have matching world positions in all three imports. In the
  13,557-instance Blender import both land
  at approximately (29.25, −59, 30.125) m. The lower deck remains separate.
- **Javelin exterior.** The strips above `093` traced to the empty Illum overlay
  `free_slot04` in slot 29. The hull and lettering remain visible. At the stern,
  `mid_trim` has black diffuse tint and a reflection tile. The sampled GLB uses
  about 0.168 linear RGB per channel and the textured GLB embeds the tile-derived
  base colour. The plain GLB reads no images and retains the unit metallic factor
  and white reflectance scale. Use sampled colours or textures for the tile colour.
- **Other ships.** The 18 reported classes and comparison cases ran in both viewer
  modes on HOTFIX 4.10.201.48085 and LIVE, 25 configurations per build. Comparisons
  included Gladius and Valiant at matching angles, Hammerhead with and without
  Interior, and the Idris-M cockpit deck. The Phoenix GS aft PDC follows its port
  near (0, −30.14, 4.75) m. The roof turret is a separate mount. No detached roof
  mount appeared at LOD 0 or 1 with either Interior setting. The Railen at LOD 1
  with Interior off did not reproduce the protruding purple faces on this base.

## Fleet baseline and representation limits

- Javelin textured GLBs with Interior used 701, 687, 660 and 598 images at LODs
  0 through 3. All eight textured cases had zero texture fallbacks. At LOD 0 the
  previous image count limit caused 243 fallbacks. Across the fleet, 20 interiors
  required more than 512 images. The maximum was 941 on the Carrack Expedition.
  The pixel budget still applies at finer mips.
- Missing source maps affect `GAMA_Tyilui` (damage trim), `GLSN_Basher` and
  `GLSN_Shiv` (coil glow and wear, plus a damage map on Basher). Each exterior
  package format reports 4, 5 and 4 missing references respectively. Textured
  GLBs report 3, 1 and 1 fallbacks with either Interior setting. The Javelin
  interior package also reported a missing `gen_metal_engineering_panel_plain_shiny_a_spec`
  map. In each package format, 24 exterior imports had warnings, including
  static effects, unavailable display signals and missing files.
- A valid material index can point to a default material. At LOD 1 the GLB summary
  reported default material IDs on nine exteriors and 30 ships with Interior.
  Exterior cases include camera and lift surfaces and a temporary box. The Javelin
  with Interior at LOD 0 had 3,073 default material IDs despite fitting the image
  budget. Missing libraries are separate from unreadable images.

## Javelin material and geometry audit

The follow-up used the same LIVE build with Interior on. Per-object assembly
notices fell from 573 to 119 at LOD 0. At this stage all four LODs reported 119 notices
including 66 omissions. The screenshot's 555 came from a different run.
The counts group repeated reports by container, object name and cause.

### Materials

The original libraries and layer were absent in LIVE, HOTFIX, PTU, EPTU and
TECH-PREVIEW. The mesh keeps its requested library name. The selected material
library records the archive entry actually read. An unreadable original still
reports a failure.

| LOD 0 notices before | Source and handling |
| ---: | --- |
| 260 | `aegs_cor_pipes_steel` references `archon_gen_internal_greeble_c.mtl` in slot 14. None of the 1,470 pipe placements used that slot. It was unused at LODs 1–3 too. The library still reports one unresolved layer. A room placement only reports layer failure when it draws an affected slot. |
| 96 + 86 | The two missing hangar libraries affect 574 placements. Use `aegs_javelin` and `aegs_javelin_gauntlet` respectively in the matching rooms. Check the named panel and trim slots and the availability of every referenced slot in the shared range 1–27. |
| 2 | The two torpedo room walls requesting `Javelin_blockout1` use only slot 4. The ship library provides `dark_grey_panels` there. |

These mappings approximate missing finishes using the ship's own materials.
The archive does not establish an exact match to the absent files. The engineering
panel's specular image is available with the same `ms_` prefix as the normal map.
Both PNG and native DDS paths prefer the exact file when present.

### Geometry and lights

- Sixteen missing interior placements had usable static counterparts. Three signs
  share the engine room sign mount and one screen uses the shared corridor kit.
  Twelve floor placements use intact panels. Their 4 m width, thickness and
  lengths match the stored bounds. A half turn around local Z puts their extent on
  the correct side of the mount. They do not reproduce the missing damage details.
- The exterior rig `javelin_ext_lights.socpak` supplies 394 lights for the absent
  `base_ext_lights.socpak`. The copilot HUD uses the numbered helper at the pilot
  display offset.
- The 66 omission reports at this stage comprised 26 unknown attachment classes
  (14 engine covers, six missile racks, five seat access helpers and one life
  support item), 23 missing geometry references and 17 groups of lights.
  The three missing engine paths account for eight side, eight top and six
  support thrusters. The remaining floor junction needs about 11.12 × 13 × 0.25 m.
  The closest intact junction measures 12.99 × 14 × 1.72 m and would overlap
  other geometry. No matching entity or mesh was verified for these omissions.
  The light groups cover 181 planar lights, 148 ambient lights and one uninitialised
  entry. They have no direct punctual light representation (ADR 0087).
- The remaining 53 notices cover 25 objects without geometry, 18 vehicle class
  fallbacks, six integrated geometries and four missing subgeometries whose
  primary engines remain in the scene.

### Export checks

At mip 3 the four textured GLBs embed 700, 686, 659 and 597 images, respectively.
Each contains 3,080 punctual lights and reports zero texture fallbacks and zero
default material IDs. The LOD 0 baseline had 3,073 default material IDs.
Blender 5.3 imported the LOD 0 GLB with 18,538 mesh objects, 4,294 distinct
meshes, 452 materials, 700 images and 3,080 lights. No assigned material slot
was empty and every imported image had positive dimensions. This is a structural
check of the imported scene. It cannot certify the appearance of every face.

Each LOD 0 package contains 2,585 mesh files and 692 images. The DDS package
contains 335 DDS images and 357 PNGs. Both passed file, material index and
non-empty primitive checks with no texture issues. Three additional package
notices preserve distinct sources sharing material names. The fleet figures
above describe the earlier sweep, before this targeted Javelin check.

## Javelin engine grilles and room lights

On the same LIVE build with Interior enabled, all four detail levels yielded
103 assembly notices including 34 omissions in both Colours and Textures.
Two separate changes account for the difference from 66.

- Sixteen references name missing side and top files. The main engine already
  contains the twin grilles at eight side and eight upper or lower helpers.
  The `integrated_thruster` notice retains the missing path. It requires the
  expected parent, class, helper, visible material and indexed vertices near
  the centre and both ends of the grille in the selected mesh. No extra mesh
  is placed.
- Sixteen grouped light reports covered 181 panels and 148 ambient lights.
  All 329 are present in the exports, including 34 disabled sources with
  zero intensity. The viewer previews a panel and fill per interior instance
  (ADR 0420). A GPU test checks front and back emission and local fill.

At this stage the 34 omissions were 26 absent attachment classes listed above,
six references to `AEGS_Javelin_Support_Engine_MAV.cga`, the floor junction
and one uninitialised light in `base_int_hab_main.soc`. The support engine
mesh lacks matching grilles. A separate manoeuvring thruster has a different
mount and dimensions. Substituting it would place unrelated geometry.

The viewer's separate render failure count included 41 meshless models at
LOD 0, comprising 17 seat access helpers and 24 door navigation links. Their
nodes keep their place in the hierarchy. A model with an empty mesh list at
every available level has no triangles to submit. Across 26 offscreen GPU
views of the Javelin covering both material modes and all four levels, the
renderer reported zero additional skipped models and zero dropped textures.
These counters are independent of the 34 assembly omissions.

### Blender 5.3.1 checks at LOD 0, texture mip 3

The full GLB import produced 18,538 mesh objects, 4,294 distinct meshes,
452 materials, 700 images, 1,979 spots and 1,430 points. All assigned material
slots were populated and all images had positive dimensions. The export
reported zero texture fallbacks and zero default material IDs. The unused
library layer described above still appears once.

The PNG package used version 1.27 with 106 notices, 34 omissions and zero
texture failures. The Blender add-on created all 3,409 light objects with
their parent hierarchy in a separate light-only check. The checks covered
panel dimensions, local fill settings and disabled lights. Neither check
measures photometric agreement with the game.

## Javelin support engines and bridge access

On LIVE 5.0.205.33738 with Interior enabled, LODs 0–3 each produced 105
assembly notices including 31 omissions. Five of the 34 earlier omissions
have a verified helper model. Two more placements proved invalid.

### Search for engine covers and auxiliary thrusters

- LIVE, PTU, EPTU, HOTFIX and TECH-PREVIEW contained the same 122 Javelin
  exterior model paths. The two cover classes and the support engine MAV
  file were absent. Checking nested Javelin containers and searching 3,070
  LIVE model candidates, including other Aegis engines, yielded no verified
  replacement. Matching path lists alone do not establish mesh identity.
- On each side of the support engine the hatch and thruster helpers coincide.
  The loadout selects one per side. A grid of 93 rays per opening sampled
  a 15 × 1 m area within 1.5 m of each mount. At the eight mounted engines,
  the exterior had no hits at LODs 0–2 and only isolated rim hits at LOD 3.
  Neither the parent mesh nor its neighbours fill the openings.
- `AEGS_Javelin_MAV.cga` matches the size class and thrust rating. Its joint
  mount puts its 10.29 m long axis across the hull at these fixed ports.
  The support engine panels A–C are damage pieces. The derelict thruster
  model contains a whole engine. None supplies a matching insert.
- Both nose engines fell back to the same origin inside the habitation deck.
  The hull lacks their helpers and the records provide no offsets. All four
  front thruster mounts are occupied. The loadout keeps both entries with an
  `engine_mount_missing` omission while the eight tail engines remain visible.

The 31 omissions count 14 covers, six auxiliary thrusters, two nose mounts,
six missile racks, one invisible life support item, the floor junction and
one uninitialised light. Two covers and two auxiliary thrusters belong to
the unplaced engines. The count includes dependent parts and metadata.
The three-slot launcher model exists but lacks six verified hull placements.

### Bridge access and export checks

The pilot and both rear access records use the same meshless interaction
model. Vehicle appearance uses that model for the copilot, captain, captain's
dashboard and both middle stations at their own helpers. Each fallback
identifies the requested and selected classes. This recovers the appearance
hierarchy only. The original interaction records remain unavailable.

At LOD 0 with Interior disabled, the GLB and Blender package each retained
five distinct access transforms. The package references a shared model
with zero triangles. Blender 5.3.1 imported the GLB with eight populated
support engine nodes and two empty nose nodes. The add-on package reader
loaded 279 nodes.

## Regression checks

With the archive and key configured for the real-archive tests, run the following
from the repository root.

```powershell
cargo test --locked -p p4kx-assembly --lib bridge_floor
cargo test --locked -p p4kx-assembly --test it interior::paths
cargo test --locked -p p4kx-extraction --test it model_textures
cargo test --locked -p p4kx-assembly --test real_archive javelin -- --ignored --test-threads=1
cargo test --locked -p p4kx-render --test real_archive -- --ignored --test-threads=1
cargo test --locked -p p4kx-gltf --test it layer_specular
cargo test --locked -p p4kx-render --lib
cargo test --locked -p p4kx-gui --test it interior_view_bar
cargo test --locked -p p4kx-blender --lib --test it --test schema
```
