# P4KX Blender add-on

Imports a [Blender package](../docs/blender-package.md) written by `p4kx entity package`,
`interior package` or `character package` into Blender with one action: **File > Import > P4KX Package (scene.json)**. Decisions:
[ADR-0093](../docs/adr/0093-the-blender-add-on-is-an-extension-that-reads-and-validates-a-package-without-blender.md).

**Supported Blender: 5.2 LTS and 5.3** (Python 3.13). The glTF 2.0
importer that ships with Blender must be enabled. Optional DDS textures written with
`--texture-container dds` are verified with Blender 5.3. [Package texture formats](../docs/blender-package.md#optional-dds-textures).

## Open a presentation scene

Install and enable the extension from this build. Export a Blender package in the desktop app
and click **Open in Blender** in the export summary. For a custom installation, set
`P4KX_BLENDER` to the absolute path of the Blender executable before starting P4KX.
The button opens a separate process with automatic script execution disabled. The exported
folder must remain available while Blender reads its files.

For manual imports, enable **Presentation scene** in the file browser. With this option off,
the importer uses the current scene as usual. With it on, the importer creates a scene with a
camera, three adjustable lights and a separate world. It switches the 3D views in the current
window to Material Preview with overlays hidden. Press **N** in the 3D View and select **P4KX**.

- Use **Parts** to search meshes and instances. The monitor and camera switches control
  viewport and render visibility separately. Hide a part in both before reframing.
  Geometry omitted from the export cannot be revealed by hiding equipment.
- **Frame ship** fits visible geometry including instances. Choose **Front**, **Side** or
  **Top** for an alternate angle. **Frame selected part** keeps the camera direction and
  zooms in on one instance or mesh. **Full body** frames a character.
  **Portrait** uses the eye material in a newly exported character package. Tagged skin, eyes
  and hair use scattering, a reflective eye coat and strand coverage in the presentation scene.
  Select a tagged part and adjust **Tint** to multiply the colour of its material. White
  restores the original colour. This changes every use of that material in the presentation
  without writing to the source textures or CHF.
- Select the head in **Parts** to adjust its **Expressions**. For packages with animation
  tracks, **Pose and animation** switches rig and face actions together and sets the timeline
  range. Selecting another clip or **Rest pose** resets manual pose edits on animated targets.
- Adjust the star direction, fill, rim and exposure. Choose an equirectangular environment
  image and raise **Environment mix** for lighting and reflections. **Visible sky** controls
  the camera background independently. **Transparent film** removes it from the render.
- **Meter exposure** replaces the Render Result with a low-resolution preview and estimates
  exposure from lit surfaces. It writes a temporary EXR and removes it after measuring.
  Use **F12** for the final Cycles render. Lighting and materials approximate the game.

## Game shading and fog

Select **Translate game shaders including parallax** for a desktop package export
or pass [`--game-shaders`](../docs/blender-package.md#game-shaders-and-system-skies).
In the P4KX sidebar, select a part to edit **Parallax** on materials with a height
input. This affects every instance of that material. The Shader Editor exposes the
individual stages. Unsupported materials use the ordinary package shading.

For character packages, this option also renders CHF skin details, makeup
and tattoos. The face and each body part use their own masks and tile
coordinates. Import the package through its `scene.json` to see these layers.
The embedded GLB carries the base material.

For an exported system sky choose **Presentation scene**. **Environment mix**
controls the environment lighting. **Visible sky** and **Backdrop strength** control
the camera background separately. **Fog volumes** is opt-in and builds local
volumes from authored boxes and ellipsoids with valid sizes and density.

## What the import does

- Builds the scene hierarchy as empties with the names and transforms of `scene.json`.
- Imports every shared mesh once and places it as a linked collection instance.
- Loads the textures with the colour space the package states and builds the materials from the
  package's descriptions ([ADR-0100](../docs/adr/0100-the-add-on-builds-material-node-trees-from-the-package-descriptions-by-a-pure-mapping.md)):
  layers blended by their masks (by position and `WearBlendBase` when the material has no blend
  map, mask map or vertex colours), palette tints, wear, glass that stays see-through in EEVEE and
  tints what lies behind it, decals (stencil decals cut out by their stencil map, in the livery's
  primary decal colour), holograms and alpha modes, with the node groups `P4KX Layer Blend v1`
  and `P4KX Wear v1` shared by all materials. The glTF materials are matched by their `p4kx_index` custom
  property. The add-on multiplies a HardSurface macro occlusion map into the resolved paint once.
  It keeps surfaces marked `p4kx_static_overlay` transparent, including runtime displays without
  a static image. Unknown shaders and 1.0 packages get a basic setup (diffuse, normal map,
  specular, alpha). Unknown shaders also produce a warning.
  In Workbench, select Material as the colour source to preview solid paint.
  The importer uses the shader base colour or the indexed GLB paint factor.
  For texture-driven finishes it samples up to 128 face centres per mesh
  slot and weighs them by the local surface area they represent. It combines
  diffuse colour, reflection and supported detail or macro shading in linear
  light. Samples below the alpha cutoff are excluded. A constant metal base
  can also use its vertex wear weights.
  For other opaque paints, the importer can use a linear colour sampled
  from the package images and stored in the indexed GLB material's
  `p4kx_solid` extras. This requires matching paint factors, available
  images and primary UVs on every primitive using the slot.
  Glass uses the area-weighted vertex tint and the GLB alpha factor.
  Active thin films also use the vertex alpha. These solid-view settings
  leave the shader inputs unchanged.
  One solid colour cannot show wear patterns, cutouts or decals.
  Use Material Preview or a rendered view to see the shader nodes in action.
- Builds the Interior of a package written with `--interior`, or of one written by
  `p4kx interior package` on its own: containers and models as empties
  and instances, lights as Blender point, spot and sun lights (mapping in
  [docs/blender-package.md](../docs/blender-package.md#interiors-and-lights)). The import option
  *Light strength* multiplies their energy, because the engine's intensity has no known unit.
- Imports a Character written by `p4kx character package` (format 1.3) once, not as an instance:
  the armature with the bones of the body, the skinned meshes below it, the morph targets of the
  head as shape keys and the animations as actions, all below the empty of the `character` node
  ([ADR-0107](../docs/adr/0107-a-character-is-written-as-one-rigged-glb-mesh-behind-a-character-node.md)).
  The materials are those of Blender's glTF importer, with the textures embedded in the GLB.
- Imports a creature with its skeleton, written by `p4kx entity package` (format 1.8), the same
  way: its `entity` node draws a mesh with a `rig` that has no body variant, so the armature, the
  skinned meshes and the parts on its bones come in once below the node's empty
  ([ADR-0316](../docs/adr/0316-a-creature-with-its-skeleton-is-packaged-as-one-skinned-rig-mesh.md)).
- Refuses a package with a newer major version and says to update the add-on; warns about a
  newer minor version.

Package 1.9 source-library descriptions remain available as metadata. Supported material
graphs continue to use their established interpreted inputs; the new source metadata
does not introduce shader execution or inferred appearance.

## Build and install

```powershell
python blender_addon/build_zip.py out
```

writes `out/p4kx_importer-<version>.zip`. In Blender: Edit > Preferences > Get Extensions >
Install from Disk. The release workflow attaches the extension ZIP to each release.
Windows, macOS and Linux use the same member order, timestamps and Unix permission
metadata. Byte comparisons also require matching source bytes and compression behavior.

Extract the exported package into a folder, keep the exact mesh and texture filename case, and open its
`scene.json` through the import menu. The manifest `version` must equal the workspace (Release)
version. CI checks this with `cargo xtask addon`.

## Tests

```powershell
cd blender_addon
python -m pip install -r requirements-ci.txt bpy==5.3.0
python -m pytest
python tests/blender_smoke.py
```

`pytest` runs without Blender. On Windows the directory junction test uses PowerShell 7
(`pwsh`). The two file symlink tests skip only when Windows reports a missing privilege
(WinError 1314). The junction test still runs in that case.

`blender_smoke.py` imports a synthetic package in headless Blender
(the `bpy` module, or `blender --background --factory-startup --python tests/blender_smoke.py`).

`python tests/import_real_package.py <package folder>...` imports packages written from a real
Archive and prints what each import created, see
[docs/blender-package.md](../docs/blender-package.md#verifying-a-package-in-blender).

Packages with format 1.26 can include precomputed PNG statistics, mesh-specific Solid colours
and local collision vertices. The importer checks the receipt and the files it uses. Editing
a package or omitting the receipt restores the ordinary calculations. No exporter process is
required during import. See the [benchmark and verification steps](../docs/blender-import-benchmark.md).

`tests/verify_exported_package.py` checks synthetic packages generated by the Rust exporter in a
separate native Blender process, including authored transforms, evaluated bounds, mesh sharing,
texture mip size and connected palette inputs. The Character check compares the GLB inverse
bind matrices, joint origins, vertex weights and evaluated geometry against the fixture. It
samples seven animation times and turns the head independently. The report includes maximum
position errors in metres. The standalone check also writes two CPU renders.
Native CI exchanges actual packages between Windows, Linux and macOS and checks them with pure
Python and the available Blender runtimes. The source-fixture generation, isolation, runtime
coverage and commands are documented in
[media fixture selection](../docs/media-fixture-selection.md#rust-exported-synthetic-packages-in-blender).

The native model LOD check uses GLBs from one synthetic Archive with two geometry and skeleton
companions. From the repository root, replace the path with an existing scratch directory:

```powershell
$env:P4KX_SYNTHETIC_MODEL_GLB_DIR = '<scratch directory>'
cargo test --locked -p p4kx-media --test it model_glb_levels
blender --background --factory-startup --disable-autoexec --threads 2 --python-exit-code 1 --python blender_addon/tests/verify_model_lod_export.py -- $env:P4KX_SYNTHETIC_MODEL_GLB_DIR
Remove-Item Env:P4KX_SYNTHETIC_MODEL_GLB_DIR
```

The test verifies the Media ranges and source vertex order in each GLB before Blender imports it.
Blender checks the helper, skeleton, bound mesh and material assignments for LODs 0 and 1 and the
fallback from LOD 3 to the physical geometry of LOD 0.
