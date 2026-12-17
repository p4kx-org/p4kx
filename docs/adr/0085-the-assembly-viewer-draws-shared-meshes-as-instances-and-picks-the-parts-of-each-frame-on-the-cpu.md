# The Assembly viewer draws shared meshes as instances and picks the parts of each frame on the CPU

Decided for issue #131 (M9.8). It builds on ADR-0031 (the offscreen viewer), ADR-0040 (the
Assembly), ADR-0077 (shared meshes), ADR-0078 (the Model tab's viewer) and ADR-0080 (palettes and
textures of Assemblies).

## Decisions

- **The view is the Assembly.** `AssemblyScene` is built from the same `p4kx_assembly::Assembly`
  the GLB export writes: the same parts, placement (`Part::world`), level of detail, material
  library, tint palette and node transforms. A view option that changes the Assembly (level of
  detail, left-out ports, replaced Entities) builds it again; the view never has data the export
  lacks. The Export dialog starts with the detail and materials of the view.
- **Shared meshes are flattened and uploaded once.** The viewer groups parts by their shared
  `Arc<Model>` (ADR-0077). Interior containers can load separate copies of the same model. For
  these the viewer reuses one reference per physical model Entry at the selected level of
  detail. The Entry binding includes its containing Archives, so a container-local model can
  shadow a file at the same path. Each instance keeps its transform, materials and palette.
  The Model tab's code flattens the meshes in parallel, applying node transforms and keeping
  skinned meshes in the skeleton's space. It merges them into one vertex and one index buffer.
  Each instance holds three rows of its world transform and a colour in 64 bytes. The GPU holds
  these three buffers and one texture per image for the whole ship. A scene using mesh
  paint also uploads four bytes per vertex in mesh order. Neutral Illum wear maps with
  `VERTCOLORS` and no competing masks use the vertex RGB as the paint colour.
- **Draw groups.** A mesh range with its texture and surface pass is a group. The parts that show the same group are one contiguous run of the instance buffer and one
  `draw_indexed` with that many instances. The colour is per instance, so liveries of one mesh
  share a group. Opaque groups are drawn first with depth writes, translucent ones (glass,
  materials with opacity below 1) after them with alpha blending and without depth writes,
  ordered far to near by part since ADR-0196.
- **The frame is picked on the CPU, bounded by the parts.** `DrawList::of` makes one pass over the
  placed parts: hidden ones are skipped, then those whose bounding sphere is outside the six planes
  of the view-projection matrix, then those whose projected radius is below 0.75 pixels. The
  rest are counted into their groups and written into the instance buffer, whose capacity is the
  number of draw items of the scene, so a frame never writes more. The cost follows the parts of
  the view, never the triangles; a repaint with the same camera, size, hidden set and scene
  draws nothing (`Drawn` carries the list's serial). The pick is cached by the UI until the
  camera, the size or the hidden set changes.
- **Rigid mesh placement.** At reduced detail, a unique left/right sibling pair can have
  opposite quarter turns about X and mirrored pivots within 1 mm. For unskinned meshes
  with matching index counts and material sequences, only one of which lies clear of its
  pivot by more than twice its radius, the viewer tests undoing the turn on that mesh.
  The other mesh must meet its pivot within 1 cm. The corrected bounds must mirror its
  bounds within 1 cm. This affects the preview mesh only. Helper frames, children,
  level 0 and exported transforms keep the authored pose.
- **Materials.** The assembly viewer selects the sub-material by material ID or the single
  library slot, falls back to the engine default and applies the part's palette. Paint with
  zero diffuse tint and coloured reflectance gets its hue from that reflectance.
  Untinted Illum blends with a common specular map can use it when its coloured
  factor exceeds the neutral diffuse factor in every channel. This requires identical
  diffuse maps or a masked blend on dark metal. A bare metal with dark diffuse
  and an explicit specular map can also take its colour from that map. A layer with unit diffuse and specular paint
  multipliers keeps the colour from its maps. An ambient occlusion map on the parent
  does not replace the layer's colour. A layer with only a specular colour map can
  supply a dark finish. Secondary layers keep their own maps even over painted base
  layers. A dark bare metal layer reflects a broad sky highlight. For coated paint
  the shader mixes diffuse light with the reflected sky using the neutral reflectance
  at normal incidence. For neutral Illum wear maps with a vertex colour source,
  the mesh supplies the base RGB and the map modulates it.
  On an untinted grey DisplayScreen, a runtime-only image in TexSlot9
  can expose a neutral placeholder. When BackColour is darker in all
  channels, it supplies the static background in the viewer, GLB and
  Blender. Preserve authored paint, palettes and static images.
  In Colours mode, untinted maps and layers with white multipliers can supply a flat
  colour from a small mip (level 8). The viewer averages straight RGB in linear light
  without uploading an image. For an atlas the viewer samples mip 4 at the UV centroid
  of each triangle in the mesh range, weighting the samples by triangle area. Unrelated
  atlas regions do not contribute. In Textures mode it uploads each selected image once at
  mip 2. A plain map multiplies the material colour. A blended image includes its tints
  and selected reflectance maps. Missing reflectance leaves the underlying diffuse colour.
  A missing image or one beyond the 256 MiB texture budget leaves the plain material colour
  except for masked decals.
- **Static visibility.** The preview skips hidden materials, neutral Illum relief
  masks, empty livery decals, runtime UI projections and geometry from the transparent
  particle mesh library. It retains the attachment hierarchy of untextured, material-free
  twelve-triangle `TempBox` proxies without drawing the box. A display without a
  static image can use its authored background. A clear white refractive pane
  with no diffuse map limits its coverage to its nonzero specular reflectance.
  Colours mode omits decal overlays. Textures mode draws masked Illum decals and
  non-glowing, single-surface MeshDecal labels with a diffuse map and exactly the
  flags `DIFFUSE_MAP`, `VERTDATA` and `USE_DAMAGE_MAP`. Both require a positive
  alpha cutoff and an uploaded image with alpha below that cutoff. The shader
  discards uncovered fragments. The preview omits other decal overlays.
  A transparent effect below its alpha cutoff has no visible coverage. Other transparent
  effects retain their opacity. In Textures mode translucent `UIMesh` and
  `VFX_Transparent` surfaces without layers or an alpha cutoff multiply their
  material opacity by the diffuse image's opacity. This needs primary UVs and
  a channel that supplies opacity. The sorted pass uses straight colours.
  In Textures mode a primary layer can supply a
  cutout even with an explicitly disabled wear layer. A macro occlusion map
  must load without its own alpha to allow that combination.
  Tinted glass films blend vertex RGBA with the bound palette and glass
  opacity in the sorted translucent pass. Ordinary glass uses the material
  opacity alone. Lighting is
  normalised to a maximum of 1 and instance normals use the cofactor of the transform.
- **Rigid LOD parts.** The shared model decoder checks a detached mesh against the local
  bounds of its NMC node. It applies the companion transform to the mesh only if it restores
  all six faces within 1 cm. This leaves helper frames and skinned meshes unchanged.
- **Interior bounds.** Freeze the exterior bounds before placing room contents. For
  containers anchored inside that box, measure only the indices of visible material
  ranges on protruding models. Explicit exterior anchors can extend the assembly. Exclude a range
  entirely outside the hull box. When a hull plane separates part of a range from the
  rest and no triangle crosses that plane, draw the surviving spans from the original
  shared buffer. Keep geometry crossing the plane. The preview leaves the source model
  and exported triangles intact.
- **Limits.** The assembly and its interior share a budget of 8 million vertices and 16 million
  triangles. This allows twice the single-model budget while keeping each buffer within the
  256 MiB default of wgpu (32 bytes per vertex and 12 bytes per triangle). The scene holds at
  most 524,288 draw items. A model or part that exceeds these limits is left out and counted
  in `Left`. A device that cannot take the buffers rejects the scene like the Model tab (ADR-0031).
- **Off the UI thread, cancellable, with progress.** `AssemblyView` builds on a background thread:
  it reads the models (counted as they arrive), flattens them in waves of 64, reads textures in
  waves of 16 and reports each step; every wave checks a `CancelToken`. Dropping the build or
  pressing "Stop" cancels it; the view built before stays on screen until the new one is
  installed. The Loadout resolves to an `EntityNode` that the session keeps for the view, so the
  tree is not resolved twice (#506 is about sharing the index between sessions).
- **GPU memory.** The Assembly buffers are freed when a model is drawn instead and when the window
  stops showing an Assembly (another tab, another selection); the CPU pixels of a texture are
  handed over at the upload and not kept.
- **Hiding is a view state.** "Hide" and "Show" in the Loadout tree add or remove a port path in a
  set; a part is hidden when its path or its parent's is. Nothing is built again and the export is
  not changed. Leaving a port out and replacing an Entity are changes of the Loadout and rebuild.
- **Layout.** The view panel sits on top of the Loadout tree in the Entities tab, resizable at its
  lower edge; new metrics and the decision are in the desktop spec (D.47).

## Measured

Release build, the LIVE Archive of 4.10, `RSI_Polaris` at level 1: 388 parts (279 with a model,
96 not resolved) are built in 2.0 s including the Archive reads, and share 74 meshes: 1.56 million
triangles are stored for 2.74 million placed. Picking the parts of a frame took 0.2 ms at the
worst of 200 camera positions (235 visible parts in 2,445 draw calls). `AEGS_Idris_P`: 1.1 s,
44 shared meshes, 0.77 million stored for 2.28 million placed triangles, 0.14 ms. The picture
of the Polaris at level 3 (2,746 instances in 1,633 draw calls, 28 textures with the textures
mode) is rendered by `a_capital_ship_is_drawn_in_the_window` of the real-Archive suite; the
software adapter of the test machine needs 0.4 s a frame, which says nothing about a GPU.

The LIVE Idris-M at level 0 with Interior enabled requires 7,635,557 shared vertices and
8,200,796 shared triangles. Its bridge floor sits at the pilot seat height of 19.749 m. The
real-Archive test checks that the viewer draws that floor from inside the cockpit only when
the Interior is visible.

## Considered Options

- One scene with every part's vertices transformed on the CPU, like the Model tab: millions of
  duplicated vertices and a rebuild on every hide.
- GPU-driven culling with indirect draws: not available on every device the viewer supports
  (ADR-0031) and no gain at the part counts of a ship, where the CPU pass takes a fraction of a
  millisecond.
- A bind group per material with a uniform colour: a draw per material and part instead of a
  draw per group; the per-instance colour keeps the draws at the number of groups.
- Texture arrays or an atlas: fixed sizes or repacking, for a few dozen textures per ship.
- Keeping the models of the last build to rebuild faster after a change: a third copy of the
  geometry in memory; left to a follow-up together with #506.
