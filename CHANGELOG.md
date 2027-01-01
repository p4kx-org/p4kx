# Changelog

Notable changes of P4KX, one section per Release. The section of a version becomes the
notes of its GitHub Release; the workspace version names the next Release, and `cargo xtask`
fails while its section is missing.

New changes are not written here but as fragments in `changelog.d/` (see its `README.md`), which
`cargo xtask changelog --release <version>` folds into the section of the Release together with
the entries under `## [Unreleased]`.

## [Unreleased]

## [0.5.11] - 2027-01-01

### Added

- Media exports include loose AIM timing, controller samples and named or wildcard
  registrations. The Entity clip catalogue includes loose AIM sources.
- Choose a directional AIM pose on a model or Character, adjust yaw and pitch and include
  the displayed pose in a GLB. Standalone skeletons open with their bones visible.
  The model, armour and CHF GLB commands accept `--aim`, `--aim-yaw` and `--aim-pitch`.
- Layer an AIM pose over a playing clip in Model and Characters. Track a fixed point
  or move it between two positions, then export the combined movement as a GLB
  animation. The model, armour and CHF GLB commands accept `--aim-overlay`,
  `--aim-target` and `--aim-target-end`.
- Enable AIM IK for spine and hand adjustments on compatible rigs and smooth
  target tracking during a clip. Model and Character previews and GLB exports
  share the settings. The GLB commands accept `--aim-ik` and `--aim-smooth-ms`.
- Choose light, dark or high-contrast colours in Help → Appearance. Follow the
  desktop or reduce motion. The window remembers the choices.
- The desktop uses Noto Sans in both languages and all display modes. Focus
  rings remain visible without glows. Archive changes and failed exports are
  announced to assistive technology.

### Changed

- The desktop uses Flieder UI 0.11.3. Primary actions are lime in dark mode
  and violet in light mode. The P4KX logo has white brackets and a lime X.
  App icons and light headers show it on an aubergine tile.
- New profiles and Reset follow the system, with Dark as the fallback.
  Choose KRT in Help → Appearance for the dark orange desktop, or use
  Personal colours for a preset or custom accent. P4KX respects Windows
  contrast colours and reduced motion.
- Choose Automatic, Compact, Comfortable or Touch under Help → Appearance.
  P4KX remembers the size independently of the colour profile. Compact works
  on Windows desktops with both a mouse and a touchscreen. Touch sizing requires
  detected touch input. The saved preference survives a change of device.
- Each workspace has a distinct icon. Wide windows can show tabs beside the
  P4KX mark at every density, with a consistent gap between the mark and name.
  The tabs and the narrow Workspace menu align with the content and leave
  room for focus. The sidebar toggle keeps its own space.
- The active workspace tab stays visible. Partly visible tabs show a whole
  icon or the start of the title. Hover over a tab to read its full name.
  Screen readers receive the same name.
- Narrow lists open a separate detail view. Returning restores keyboard focus
  to the row or button that opened the view when available. Opening an Entity
  places the return button at the top with the model visible below it.
  You can scroll freely afterwards.
- Short windows place Character controls beside the model. The model toolbar
  keeps Reset view clear of the drawing area. Export options use two columns
  when there is room.
- Detail levels are centred in equal squares. Use the arrow keys to focus a
  level and Space or Enter to select it.
- Saved Queries and Entities have keyboard context menus. Info shows the
  sources of individual fields. Text, Hex, XML and comparison columns support
  independent horizontal keyboard navigation.
- Query suggestions show types separately and mark the replacement or error in
  the editor. Suggestions, progress percentages and scrollable result lists
  share the desktop's keyboard and accessibility controls. Playback sliders
  expose their keyboard steps to assistive technology.
- The bilingual quick guide comes in screen and print editions with shared
  heading colours and spacing.

### Fixed

- Concurrent catalog lookups can build the shared Archive path index without blocking one
  another indefinitely during starmap processing. Cancel and window shutdown stop waiting for
  a catalog that is still being prepared. A cancelled build cannot replace the chosen file.
- Blender and textured GLB exports use separate smoothness data on eligible `_ddn` normals.
- Screen layouts respect styled size limits, size proportional widgets from bounded
  dimensions and reserve the height of text wrapped at the available width.
- In narrow windows, **Back to list** restores keyboard focus to the selected
  Entity and keeps its row in place, even after scrolling through the preview.
- AIM IK in the preview and GLB export follows targets through wider turns.
  The spine shares a limited correction across the active bones and follows
  the smoothed direction when damping is enabled.
- The Entities, Characters and UI tabs show a single divider between adjacent panes.
  Toolbars and separate preview panels keep their rounded outlines clear of extra lines.

## [0.5.10] - 2026-12-28

### Fixed

- A nested Loadout replaces every default entry on the ports it names, even when a port
  occurs with several spellings. Explicitly cleared ports stay empty.

## [0.5.9] - 2026-12-27

### Fixed

- The full and reduced catalogs report 0 SCU for the GRIN ROC when its mining laser
  refers back to itself without adding any Loadout entries. The cycle remains visible
  in the Loadout diagnostics.

## [0.5.8] - 2026-12-26

### Changed

- Building P4KX or an application that uses the Rust Catalog SDK requires Rust 1.101.0 or later.

### Fixed

- Ship cargo reports zero for an empty hold when only the vehicle implementation
  is unavailable. An unresolved attachment that could hide a grid leaves the
  capacity split unknown.

## [0.5.7] - 2026-12-25

### Added

- The reduced Basetool catalog includes the arming and explosion settings of every bomb
  Item as `configurations.bombs`, in the shape missiles have in `configurations.explosives`.
- The reduced Basetool catalog includes the jurisdictions that starmap objects name as
  `definitions.jurisdictions`, with their GUID and public name.
- The reduced Basetool catalog includes the authored navigation icon of every starmap
  object at `definitions.starmapObjects.rows[].navIcon`, with the same value and state
  as the full catalog.
- `p4kx catalog part-index` prints localized Item names, fit fields and read coverage in physical
  Record order.
- Texture readers can opt into streaming all surfaces of a single sibling part in one pass.
  Archive-backed merges use this for split cubemaps and arrays with one external mip.
- `Chf::read_character` validates a CHF file and returns the character without keeping a copy
  of the compressed frame or its padding. `Chf::inspect` also retains the header flags for
  comparisons, including observed field coordinates.
- Reduced catalogs retain the delay, unit and repetition count of each weapon sequence
  step. Combat formula version 3 describes how to estimate damage per second for the
  whole sequence while preserving the nominal rate of each action.
- `ParsedCatalogQueries::with_contract_summaries_and_ship_spawns` returns the Ship
  encounters linked to each Contract summary and a shared table of referenced pools.
- Parsed SDK queries can opt into bounded parallel inspection of Item port
  declarations. Existing Loadout visitors keep serial inspection and preserve
  owner order.
- `ParsedCatalogQueries::with_ship_sources_and_store_slugs` resolves Store mappings from
  the same Ship sources that provide insurance, mass and hull evidence.
- `ArchiveValuesOnly::read_jump_inventory` reads jump endpoints, gate candidates
  and operating configurations with unassessed evidence. Use the checked SDK
  query to establish whether authored jump connections are absent.
- Use `ArchiveValuesOnly::with_language_sources` to read localization metadata
  and observed decoding issues without assessing origins or coverage. (#1329)
- Read or visit Shops directly through `ArchiveValuesOnly`. DataForge is only
  required when a selected Shop has a registry location. (#1329)
- SDK callers can read climate assets, geology assets, creatures and planet
  resources through `ArchiveValuesOnly`. Only selected definitions that refer
  to DataForge records require `Game2.dcb`.
- The SDK can read soil, terrain and particle definitions through
  `ArchiveValuesOnly::new(&archive)` without opening DataForge. The view reports
  unassessed evidence and retains physical read failures. Existing calls stay checked.
- The SDK can read individual and batched Starmap object placements through
  `ArchiveValuesOnly::new(&archive)`. These reads retain terrain radii, placement
  statuses and physical failures, mark evidence as unassessed and withhold rows
  when the system traversal is incomplete.
- The SDK archive values-only view reads physical system roots, container and location
  placements, and location physics descriptors. Both placement visitors retain traversal
  order and report observed failures without certifying coverage.
- Read General and VR client profiles through `ArchiveValuesOnly` without
  optional evidence. Both methods retain physical candidates and document
  failures. (#1329)
- SDK callers can use `ArchiveValuesOnly` to read offline shop documents,
  declarations and physical targets without assessing their sources or
  dependencies. The existing queries remain checked.
- Read material surfaces, flare libraries, radar audio and Subsumption events
  through `ArchiveValuesOnly` without requesting source or coverage evidence.
  Event-ID selection retains every matching document. Only checked reads
  certify the lookup outcome. (#1329)
- `EntityMaterialEffects::read_values` and `Assembly::entity_glow_values` return
  authored declarations and geometry selections with unassessed evidence.
  `ArchiveAnimationValues::from_folders` and `creature_animation_values` offer the
  same choice for clips. Identity checks, unresolved selectors and read failures
  remain visible. Package and GLB exports keep their checked reads. (#1329)
- Read standalone DataForge crafting data with `read_crafting_values_only`.
  It keeps selected recipes, reward chances, warnings and read failures
  while leaving source evidence unassessed. (#1329)
- SDK callers can read full ship base values from an Archive or its decoded
  DataForge Entry through `ArchiveValuesOnly`. Rows keep physical Record indices,
  measurements, Loadouts and technical source labels without assessing field
  origins or dependencies. The checked ship base exports remain available.
- The SDK values-only view supports Blueprint categories, category lists,
  definitions, pools with or without localization and reward sources. The
  queries keep physical aliases, target links, original weights, presentation
  choices and read failures.
- SDK callers can opt into `parsed.values_only()` for board candidates,
  contract scenarios, Template contexts and Broker contexts. These queries
  keep original values, links and observed failures. Template and Broker
  context reads decode one owner at a time in both modes.
- The SDK values-only view supports crafting stations, ship mounts, global
  crafting settings, dismantle processes and harvestable provider presets.
  It preserves physical selections, nested mount positions and original
  field states without assessing field origins or dependency completeness.
- `FieldOrigin::iter_source_use_refs` lets Rust callers read contributor references
  in output order without allocating a contiguous copy.
- Rust callers can use `FieldPathPool::compact` to share equal paths across
  completed `FieldOrigins` maps. Checked standalone ship builds share these
  paths across the fleet while retaining each field's own evidence.
- The SDK values-only view supports original loadout assortments and
  installed flight configurations for one ship or a fleet. It preserves
  physical selections, attachment positions and readable siblings of
  damaged components.
- Six Loot SDK queries support `parsed.values_only()`. They preserve physical
  selection, weighted views, preset warnings, container tag counts and reached
  documents while leaving field origins and dependency coverage unassessed.
- SDK callers can read climate assets, geology assets, creatures and planet
  resources through `parsed.values_only()`. The queries retain physical matches,
  linked candidates and observed read failures without assessing field origins
  or selection completeness.
- Rust callers can count and visit selected source uses with
  `SourceInventorySelection::use_count` and `SourceInventorySelection::visit_uses`.
  Full and selected origin companions stream packed rows without caching their
  restored descriptions. On full inventories and selections, `iter_uses` restores
  packed rows in pages as callers read them. Checking the iterator length
  restores no rows.
- Rust callers can reuse field contributions across related values with
  `SourceUses::shared_origin_with_origins` and `SourceUses::origin_with_shared_origins`.
  These methods preserve the original source references and completeness checks.
- Rust callers can select field contributors and read attempts with
  `SourceInventory::select_field_uses`. Standalone ship exports reuse checks
  for shared contributors while preserving the ordered JSON and NDJSON evidence.
- The SDK values-only view supports gameplay properties, law and security
  definitions and NPC spawn definitions. It preserves physical selections,
  referenced texts and unresolved links without assessing field origins.
- The SDK values-only view supports location vocabulary, entity declarations
  and inventories. It retains physical links, repeated slots, protected
  delivery descriptions and observed read failures.
- Values-only SDK queries read Ship facility placements and room coverage.
  Fleet visits preserve physical Loadout links, streamed occurrences and
  traversal findings without assessing field origins or dependencies.
- The SDK values-only view supports localized Starmap definitions, navigation
  targets, harvestable child placements and Ship resource topology. It
  preserves physical candidates, unresolved links and observed failures.
- The SDK values-only view supports physical Shop lookups and ordered visits.
  A selected Shop batch shares its declaration scan and reads each needed
  inventory once while preserving duplicate and missing positions.
- The SDK values-only view supports exact Paint compatibility and visits
  by owner, vehicle, logo or palette. Results preserve physical Ship links,
  repeated palette slots and the indices of unreadable Paint inputs and
  failed vehicle reads.
- Values-only SDK queries preserve physical Contract Generator definitions,
  typed interpretation failures, local settings and scenario references.
- The values-only SDK view supports factions, faction identities and
  contract scopes with their selected localizations.
- Values-only SDK reads support mission types, definitions, properties and
  flows. Both owner visitors preserve physical order for equal GUIDs,
  source arenas and declaration links.
- The SDK supports canonical Ship values with the same physical variant
  targets for full and filtered queries.
- Values-only weapon source reads and visits retain authored action slots,
  ammunition bindings and mounted containers without assessing field origins
  or attachment coverage.
- Values-only SDK visits support canonical Items, fleet-wide default mounts
  and Item storage with container links and Tag ancestry. They retain
  physical read failures and mark derived measurements as unassessed.
- The SDK values-only view supports resource groups and parents, commodities,
  quality distributions, quantizations and their resource memberships.
- The SDK values-only view supports Entity tags, Tag definitions, root arrays
  and canonical tag paths. It preserves graph winners, authored references
  and physical read failures without assessing field origins.
- The SDK values-only view supports Loadout reads and owner visits, including
  parallel resolution and survey. It retains nested ports, physical configuration
  links and observed failures.
- Mining location queries on `parsed.values_only()` retain localized rows,
  logical locations and physical harvest routes. The preview reports observed
  failures without certifying placement coverage.
- Values-only SDK queries for mission location declarations preserve
  normalized content, repeated occurrences and observed owner and tag errors.
  Both single-owner and batch reads support this option.
- Values-only weapon queries and visits retain magazine routes, ammunition
  and combat modes with physical read failures and unassessed field origins.
- The SDK's values-only view supports Player weapon animation graphs,
  candidate queries and candidate visits. It retains verified XML reads,
  ordered matches and failed Entry operations.
- SDK callers can visit Item definitions, bounds, ports, attachment constraints,
  interactions and declared equipment without optional evidence. Visits retain
  physical order, empty owners and failures observed during selection.
- The SDK values-only view supports `with_item_sources` and `with_items`.
  Both preserve physical aliases and English classification. Canonical Items
  retain variant decisions even when the base lies outside the selection.
- Values-only SDK queries read Item definitions, attachment constraints, bounds,
  ports, interactions, ammunition definitions and the selected recovery policy
  with its notification texts.
- Seven mining and resource queries support `parsed.values_only()`. They
  retain scan signatures, observed group memberships, break overrides,
  refining labels and exact mining parameters.
- Values-only mission location templates preserve Tag paths, protected
  translations and physical selection failures without assessing field origins.
- Values-only SDK reads support reputation definitions, triggers, reward
  amounts, mission localities, medical item tiers and cargo manifests.
  Reputation lookups retain physical standing links and rank matches.
- Manufacturer names and definitions support the SDK values-only view.
- The SDK supports values-only reads for weapon action recoil, procedural
  animations and clips, and actor recoil configurations and modifiers.
  These queries preserve physical aliases and links without assessing field origins.
- The SDK offers an explicit values-only view for resolved slots, standalone
  Store slugs, the Ship index and Ship sources with or without Store slugs,
  the part index, 19 component queries, 23 definition queries, 29 equipment
  queries including facilities and physical cargo grids, and five Contract
  queries. Contract details and summaries retain global winners and observed
  failures, including summaries with Ship encounters. Ship sources
  retain insurance and individual cargo grids. Both Ship views flag
  unresolved Loadout branches.
  It skips optional field origins and dependency assessment for that visit.
  Existing calls keep their coverage checks.
- Values-only slot visits can opt into a bounded parallel survey of Item
  declarations. The existing visitor keeps its serial survey.
- Use `--provenance values-only` with `catalog item-storage`, `catalog board-candidates`,
  `catalog spawn-loadout-presets` and `catalog ship-facilities` for version 2
  reports with unassessed evidence and physical read diagnostics. The default
  remains the version 1 marker response. (#1331)
- Use `actionmap settings --provenance values-only` to read general and VR
  profile settings without source attribution. The unassessed report keeps
  XML positions, physical candidates and read failures. (#1331)
- Use `--provenance values-only` on CLI queries to skip optional source attribution
  and dependency evidence. Existing defaults stay checked. Outputs with a required
  receipt reject the option. (#1331)
- Each MCP tool accepts a per-call evidence choice. Checked results remain
  the default. Values-only reads skip optional source attribution and mark
  game data as unassessed.
- Values-only slot visits report unresolved attachments and loadout or
  vehicle read issues per owner. The summary counts affected owners
  separately from failed roots. These counts cannot certify completeness.
- SDK callers can use `CatalogQuerySession::with_localized_queries` to share a
  language index across compact queries in one callback. Each query retains its
  own coverage and warnings. The default session still reads text on demand.
- `catalog part-index --provenance values-only` returns unassessed part values
  and physical selection diagnostics. The default checked output stays at version 1.
- SDK field readers can opt out of source assessment per request. Unassessed
  fields carry an explicit status and cannot certify a source inventory.

### Changed

- The reduced Basetool v1 catalog covers 90 paths and 79 completeness entries.
  Update pinned strict validators before importing the expanded profile.
- Compact catalog queries reuse part metadata, reserve slot storage per owner and track
  the places needed to publish contract summaries. Mining surveys avoid reopening
  containers for repeated missing entries.
- MCP query pages copy only the requested range of record positions. Archive searches,
  movie browsing and localization filters avoid repeated work on candidate matches.
- Animation playback binds tracks through their ordered bone indices. The Blender
  importer measures exposure without slicing each pixel.
- Contract queries skip completed entries while resolving missing dependencies and publish
  the full generator in source order.
- Loadout queries release Item trees on the survey workers once the cache
  stops accepting seeds. Owner order and coverage stay the same.
- Parallel Loadout reads release the first evicted Record tree after unlocking
  the shared cache. The cache keeps the same limits and eviction order.
- Compact source references reuse a bounded formatting buffer for repeated catalog
  reads. Source identifiers and their ordering are unchanged.
- The archive index uses less memory per entry. The GUI can retain
  more container entries within the same memory budget.
- Large archives use less memory for directory records while retaining
  source positions, installation counters and checksum verification.
- Large SDK results retain one pointer per field origin. Fields with identical
  markers share storage within the same source inventory. Full evidence keeps
  its exact contributor references.
- Full interaction snapshots reuse identical source fields and values within
  one query. Repeated entries, original positions and encryption markers
  remain present in each returned row.
- Full Item and Item source queries decode at most 32 owner trees at a time
  on the standard SDK path. Results retain their original ordering, aliases,
  localization and selection diagnostics.
- Multilingual SDK queries aggregate the encryption markers of completed
  translations without retaining every temporary lookup across languages.
  Full evidence still carries the individual contributor references.
- Checked SDK queries share equivalent encryption markers for repeated
  localisation keys while counting every lookup. Full evidence retains
  each original contribution.
- `SourceInventory::select_uses` checks each captured source use once per
  selection, even when many fields reference it. IDs from independent
  captures still fail validation when their text matches.
- SDK snapshots reserve space for the actual source fields and array
  entries they retain. This reduces unused memory in nested equipment
  and interaction records.
- The SDK uses less memory when a large set of fields references
  the same sources. Selected observations retain their coordinates
  directly when a caller requests stable references.

### Fixed

- `ShipReader::read` and `read_tree` ignore fallback mass from an unrelated
  `PhysType` structure. Derived types in the declared family remain eligible.
  (#1329)
- Values-only SDK reads flag slot owners, parts and Store mappings as
  unassessed on each row and on the result, including empty selections.
  Part and Store rows retain this marker when serialized to JSON.
- A ship reusing a cached XML loadout attributes the supplier file to
  the current request when the path spelling matches. Other ships
  requesting the same path no longer change that field's evidence.
- `p4kx compare <old> <new> --diff <entry> --provenance values-only` skips the
  second CryXml rendering pass for source attribution and preserves the text diff. (#1331)
- Separate regular freight from workbench, fabricator and mining storage in
  ship data. Only regular freight qualifies for autoload. The installed SCU
  total remains available.
- Keep freight, crafting and mining capacities in the reduced catalog when
  an identified workbench or fabricator has no separate CargoGrid placement.

## [0.5.6] - 2026-12-22

### Added

- Catalogs report declared editability, swap-only status and unknown flag words for every
  Loadout port, including empty slots. The reduced Basetool catalog also includes visibility.
- The catalog and its reduced Basetool profile include the terrain radius of placed
  planets and moons in metres as `placements.starmapPlacements.planetRadius`.
  Objects without a declared radius keep an absent value.
- The reduced Basetool catalog preserves ordered power pools, global power parameters
  and each resource state's electromagnetic and infrared signature settings.
- The reduced Basetool catalog includes flight limits, both afterburner blocks,
  thruster roles and both thrust capacities with their component identities.
- The reduced Basetool catalog includes projectile penetration, damage falloff,
  weapon heat, spin settings and turret pilot access.
- Full and reduced catalogs include weapon regeneration settings and the ship radar
  cross-section variant with its manual vector where present.

### Changed

- Combat formula version 2 defines installed missile, cargo, power and cooling sums,
  damage per burst and an overridable control-group preset.
- The catalog guides document LIVE evidence and open questions about shield slots,
  weapon crafting, turret control and quantum fuel units.

## [0.5.5] - 2026-12-21

### Added

- Open exported packages in a separate Blender presentation scene with camera framing,
  adjustable lighting, exposure metering and part visibility. Character controls provide
  portrait framing, expressions and playback of exported clips.
- Translate supported game shaders into editable Blender node groups, including
  parallax occlusion mapping. Export system skies and star colours from the
  Archive and import authored fog volumes.
- Apply CHF blemishes, make-up and tattoos to supported skin materials in
  Character packages with game shaders.
- The Basetool catalog guide explains how to compare quantum travel radii
  with starmap positions in metres and gives the evidence for that convention.

### Changed

- Export verified PNG statistics, mesh-specific Solid colours and optional local collision
  positions for faster Blender imports. Older packages and edited assets keep the existing
  import calculations.
- Sample large atlases at the required UV coordinates during export and share
  a 128 MiB limit between sparse samples and preview grids.

### Fixed

- Preserve the paint of each worn part and convert palette gloss to unit
  smoothness for clothing and ship liveries.
- Restrict eye colour to the iris and preserve the coverage of hair, eyebrows,
  eyelashes and beards in Blender.
- Keep the free hand and wrist visible on characters wearing a one-sided hand
  replacement with a two-sided clothing mask.
- Restore Javelin side turrets and their weapons when the Loadout names
  missing station classes. Report model substitutions and built-in interiors.
- Rigid equipment follows its attachment bone in the character preview. Blender Character
  packages use the density mask in the scalp texture's alpha channel when present.
- Report an Archive change even when it cancels Extraction during setup.
- The Javelin's upper bridge floor meets at the centre seam in the viewer and exports.
  Empty livery slots leave the hull visible, and unpainted metal trim uses its reflection map.
- Textured GLBs can embed up to 1024 images within the same pixel budget, leaving room
  for ship interiors. The viewer separates assembly notices, omissions and repeated
  material reports.
- The Javelin uses compatible ship materials for missing hangar and torpedo room
  libraries, restores the exterior lights and copilot HUD mount, and fills missing
  interior placements with matching static parts. Unused room material slots no
  longer repeat missing layer notices. The engineering panel's specular image
  resolves in both PNG and DDS packages.
- Interior previews include rectangular lights and local ambient fill. Blender
  packages retain the panel sizes and GLBs use spot and point approximations.
  The Javelin's integrated manoeuvring thrusters count as present when the
  main engine mesh contains their grilles at the selected detail level.
- Five Javelin bridge access points use the shared seat helper at their own
  mounts. Two unanchored nose engines stay in the loadout and report missing
  mounts. Their meshes no longer overlap inside the habitation deck.

## [0.5.4] - 2026-12-18

### Added

- Window: **Export › Basetool catalog…** writes the reduced Basetool catalog
  (`p4kx-basetool-catalog` format v1), the same file as `p4kx catalog basetool`. It runs in the
  background with **Cancel**, reuses DataForge already read, and reports the format, version and
  sizes. A refused, failed or cancelled export keeps an existing file unchanged and names the
  reason.

## [0.5.3] - 2026-12-17

### Added

- The catalog and Rust SDK expose shared interaction conditions, cockpit display lists
  and views, UI loading distances and canvas operations. Location inventory registrations
  and explicit redirects are also available in the standard catalog.
- The catalog and Rust SDK expose ship wakes, thruster water effects, wind reactions,
  movement modifiers, actor status effects and canvas style tags. Ordered slots keep their
  original positions, including repeated wakes and explicit null references.
- The Rust SDK can read compact ship, manufacturer and part indices and visit
  nested equipment slots on the same parsed Archive. The ship index can include
  Store slugs in the same pass. These calls skip interior placements and Catalog
  JSON generation.
- The SDK location visitor can select Catalog Contract Templates without
  loading the full Template context or scanning Generator and Broker bodies.
- The Rust SDK can visit compatible vehicles, logos and ordered palette slots
  with `visit_paint_links`. Use `visit_slot_owners_parallel` for batches of
  resolved equipment slots with a bounded number of owners in flight.
- Filtered UI canvas queries include referenced styles, external colours and
  ordered conditions. The standard catalog includes `uiStyles` and `uiExternalColors`.
- The full and reduced catalogs identify the declared primary container, secondary slot
  or absence of a match for each resolved default magazine attachment.
- Incomplete default attachment lists in both catalogs include the authored port and target
  when available, with separate reasons for source conflicts and gaps in export coverage.
- The reduced Basetool catalog includes both authored range fields on beam actions,
  each with its source state and unit in metres.
- The reduced Basetool catalog includes standalone Items with resolved ports in
  `loadouts`, including their default occupants. Cargo placements and base facts
  remain scoped to ships and ground vehicles.
- The reduced Basetool catalog keeps the three sourced counts of each Item
  ammunition container, with the original owner and component keys.
- The reduced Basetool catalog pairs missile configuration rows with their
  corresponding explosive settings by physical Item and component slot.
- The reduced Basetool catalog lists each resource container on a fuel tank
  with its original capacity unit and links to allowed resources and groups.
  Resolved ports include the physical target Record index for exact matches.
- The reduced Basetool catalog includes each mission locality referenced by selected
  contracts, with its original name and ordered links to starmap objects.
- The reduced Basetool catalog reports the vehicle's own item port tags and
  required item tags on each ship, separately from individual port constraints.
- The reduced Basetool catalog reports each Cargo attachment's occupancy volume in its
  original unit and its physical dimensions in metres. Consumers can compare these
  measurements with cargo grid limits without hard-coding container sizes.
- The reduced Basetool catalog includes throttle settings, laser modifiers and filter
  modifiers for ship and personal mining lasers. Join each component to its item by owner GUID.

### Changed

- `entity glb` samples material images by default to match the viewer's Colours
  export. This keeps the Hyun's dark hull finish without embedding images.
  Use `--materials colours` to skip reading material images.
- The reduced Basetool v1 catalog covers 83 paths and 72 completeness entries.
  Update pinned strict validators before importing the expanded profile.
- The GUI uses egui 0.38.1.

### Fixed

- Archive caches distinguish hotfixes with matching version numbers.
  Comparisons show a short build identifier in the GUI and CLI. Direct catalog
  builds stop if their input Archive changes during export.
- A missing contract template can leave the title readable. The Basetool export keeps the
  title and its translations and identifies the missing template on each affected sharing
  or legality field. Unreadable values and their source layers stay unreadable.
- At detail level 3, the Pisces keeps its painted sides and the MOLE retains
  the paint on its aft thruster housings. The Carrack keeps its right wing
  and rear trim finishes. The Freelancer DUR retains its recessed hull panels.
- The Blender importer animates warning strips with constant horizontal
  texture motion and reports texture export issues when opening a package.
  GLB exports keep these strips static.
- GLB exports and Blender packages apply emission masks to layered surfaces.
- Blender Solid view can use paint colours sampled during PNG package
  export. Export a fresh package and update the add-on to use these colours.
  The Pulse LX retains its macro texture on metallic panels and the Shiv
  uses the full reflection colour on bare metal.
- Blender applies the Carrack’s shared shading map to both paint layers.
  Solid view preserves paint under separate patterns and samples tinted
  Dragonfly panels with RGB-only diffuse images.
- Blender uses the authored detail strength and panel shading on
  Caterpillar, Ironclad Assault and Crusader exterior paint. Inactive
  detail maps no longer brighten ARGO and Star Runner paint.
- Blender Solid view weights sampled paint and wear by surface area.
  Small, densely triangulated patches no longer dominate the material
  colour, and alternating UV islands contribute to the preview.
- Blender keeps the tint of intact hull paint on the Apollo and F8C when a
  packed detail image has a saturated red channel. Patterned detail remains visible.
- Hull colours such as the F7CM's keep their diffuse image when the
  inactive wear layer shares the image without a palette binding.
- The Heartseeker's red hull panels use the tinted image on the Mk I
  and the metallic reflection colour on the Mk II in sampled GLBs and Blender.
- The viewer, sampled GLBs and Blender's Solid view shade flat palette
  paint with its macro map on panels such as the Gladiator's grey hull.
- The Aurora's tinted hull panels retain their diffuse texture in colour
  previews when the primary layer supplies the only active paint.
- The viewer, GLBs and Blender packages use the nearest complete landing gear
  when a joint is missing on models such as the Gladiator, Cutter and Hull B.
  At detail level 3, the MPUV's feet and side arms stay together and the
  cabin steps keep their brackets on the cargo, transport and 1T variants.
- GLB and Blender exports respect each decal's alpha cutoff when materials
  share an image. Blender keeps texels exactly at the cutoff.
- The base Freelancer keeps matching paint on its flaps and inner wing fairings
  at detail level 3. The 890 Jump uses its panel finish around the airlock at level 1.
- Blender's Solid view samples the exposed metal on MOLE and MOTH grilles.

- The viewer, entity GLBs and Blender packages keep the MPUV cargo step
  supports at detail levels 1 to 3. At level 3 they also recover the Hyun's
  landing covers and the rear engine supports of the MOLE and MOTH.
- The Hornet F7CM and Heartseeker keep the painted stripe under an empty
  wing decal. At detail level 3 the Railen retains its wing panels,
  windshield and frame. The Shiv keeps its nacelle paint at detail level 3
  and its right shoulder paint at levels 2 and 3. The lining stays inside.
- The Blender importer combines macro normals with layer normals and
  respects the dielectric finish of the Tyilui's translucent edge layer.
- The viewer skips inactive wear textures on intact paint, including the
  Basher and Shiv. Worn panels can still share the same material slot.
- Colour GLBs preserve the intact base paint and roughness on the Basher and Shiv.
  On grey runtime displays such as the Shiv's, the viewer, GLBs and
  Blender importer use the darker authored background when available.
  This also applies to the Hull C's inactive glass displays.
- In Textures mode the viewer uses the image opacity of translucent
  buttons and warning strips. This preserves gaps in the artwork on
  ships such as the Railen, 400i and Perseus.
- The viewer applies vertex tint and opacity to the wing films of the
  Talon and Talon Shrike. Grilles on the Pitbull and Liberator have their
  openings in the textured viewer, texture GLBs and Blender renders.
- Blender's Workbench material view uses the package paint and samples
  mapped base colours on indexed opaque parts such as the Hyun's hull.
  It also retains the F8's dark paint and samples macro shading on the
  890 Jump, Ironclad and Perseus. It uses glass tints and vertex wear
  for metallic finishes. The importer keeps dark metal under reflection maps and reads
  static button images with their opacity on the 400i and Starlancer.
- The Sabre Firebird and Peregrine ladder decals use their matching texture
  at detail level 1 in the viewer, GLB exports and Blender packages.
  The textured viewer also preserves cutouts on masked damage decals.
- Layered ship components use four-way blend masks named `_blendmap` and
  `_blendmap_diff` in the textured viewer, GLBs and Blender packages. The
  Blender add-on keeps static monitor pictures on the Prospector and Starlifter.
- The Caterpillar camera inserts use the colour shared by both glow maps
  in the viewer, GLBs and Blender packages. Plain colour GLBs use the
  shared colour only for matching geometry and archive digests.
- The GLB exporter and Blender importer preserve zero reflection on supported
  Gatac dashboard buttons and RSI warning strips.
- Textured GLBs preserve the intact metal finish on the Basher and Shiv
  where both wear maps are missing and no wear contributes.
- The viewer, GLB exports and Blender importer keep the empty lift projection
  transparent on the Hammerhead GS and Tiburon. At detail level 0 the four
  San’tok.yāi landing gear rings use the matching panels’ shared base colour
  when their own material is missing.

- The 3D viewer uses material layers, paint and texture colours for ship hulls and fittings
  that appeared white or black. It skips empty decals on the Origin 300 series and
  respects the transparency of the Gatac Railen’s shield. The Hull C landing gear uses
  the colours of its own texture region, and Origin 100 series doors match the hull paint.
- The Idris-M bridge floor appears with the interior enabled. The Constellation Phoenix GS
  and the Gatac Hyun show attachments at the positions defined by their models.
  Docked snubs align with their carriers on the Constellation series, including the Mk V.
- The viewer keeps detached interior geometry from shifting the camera away from the ship.
  It also skips the temporary box at the Scorpius Antares camera mount.
- The viewer and exports align rigid parts on the Asgard and Alpha Wolf at detail level 1
  and lights on the Alpha Wolf at level 2. Mirrored parts on the Origin 300 series,
  Fury, Scorpius and Perseus stay in position at reduced detail levels.
- The viewer, GLB exports and Blender packages keep the lining behind the paint
  on affected hull panels at reduced detail levels, including the Golem and Polaris.
- GLB exports and the Blender add-on keep empty projections and camera helpers invisible.
  Textured GLBs prioritise colour maps and can hold 512 images within the same pixel budget.
  The add-on applies hull paint under ambient occlusion and respects vertex colours
  and opacity masks. Stencil patterns no longer appear as bare metal.
- GLB exports and Blender packages preserve display emission maps. Textured GLBs
  combine panel colour with ambient occlusion, including the map's own tiling.
  The Blender add-on preserves the glass tint on the Talon, the matte finish
  on the Golem and the dark carbon fibre on the Merlin and Archimedes.
  The Blender importer reads the reflection tiles on Drake trims and Gatac internal panels.
  It uses the fabric's authored fibre reflectance and smoothness for the sheen
  on Pulse, Razor and 85X upholstery.
  Blender packages preserve the second UV set for camouflage stencils that request it
  when the source provides varying coordinates. The add-on keeps solid paint beneath
  neutral wear when both its diffuse and reflection images are unavailable.
  The textured viewer, GLB and Blender importer preserve cutouts from a single
  primary layer on grilles and structural panels.
- The viewer, GLB and Blender keep unlit signal-only radar screens as
  switched-off panels. Animated Ping effects use their own colour and light
  strength without the noise pattern. Blender reports both static approximations.
- Entity GLB colour exports in the viewer and CLI `--materials sampled` use the dark
  panel colours of the Glaive and Scythe. Parts that share a diffuse atlas can take
  different colours from their own regions of the image. These exports also sample
  mapped metal layers and diffuse tiles without embedding images. On grilles and
  structural panels with a cutout, only texels passing the alpha test contribute
  to the flat colour. Textured exports retain the openings.
- Textured GLBs keep the primary paint on unworn surfaces even when wear
  images load for adjacent surfaces sharing the same material. With valid
  UVs, intact paint keeps its normal and smoothness maps. Missing or repaired
  UVs leave the primary colour and roughness in place. Where wear contributes
  and its maps lack usable UVs, the viewer uses the same layer mix as the GLB.
- The Colours preview and sampled GLB exports use the wear painted on each
  hull panel. Areas sharing a material can now have different amounts of
  wear. The Blender package keeps the per-vertex mask.
- Panels with a separate neutral stencil can show both paint layers in
  the Colours preview, sampled GLB exports and Blender's Solid view.
- At detail level 3, the Tyilui keeps its four wings connected to the hull
  in the viewer and exports when the matching finer geometry is available.
- The viewer and exports keep engine attachment points on the Prospector,
  Tiburon and Hammerhead GS without drawing the floating marker boxes.
- Mantis wings with gaps in their outer rails use the connected original
  pair when both wings fit the vertex budget.
- At detail level 1, the C8X Pisces Expedition uses the dark hull tile on
  both side panels in the viewer, GLB exports and Blender packages. Other
  areas using the same secondary paint keep their original finish.
- The 85X keeps its cockpit lining behind the canopy at detail level 3
  when the original panel and trim fit the vertex budget.
- At detail level 2 the Prowler uses the matching pair of front landing
  covers and grilles when the finer panels cover the exposed grilles.
- The reduced Basetool catalog includes available English and German game texts
  for display keys on ship and item Loadout ports, including nested and unoccupied ports.

## [0.5.2] - 2026-12-13

### Added

- The reduced Basetool Catalog identifies default tool attachments and conflicting alternatives.
  Burst, charge and conditional modes retain their inputs and links to individual action nodes.
- Both jump tables list verified missing container paths in order, including repeated occurrences,
  when every path is safe to report.

### Changed

- Package names now use the operating system and CPU, for example
  `P4KX-0.5.2-windows-x86_64.msi`. The update checker also recognises previous filenames.

### Fixed

- Standard ZIP members inside Containers can prove unencrypted origin through matching
  local and central header evidence. This includes Starmap and shop data. Encrypted
  ancestors still take precedence.
- Cargo origin markers follow observed selections, including nested mounts and empty inventories.
  Starmap placements include the Record used for the GUID match. Shop classifications retain
  the Registry attribute used for the selection. Incomplete evidence stays unknown unless a
  contributor is proven encrypted.
- The Windows installer runs its PATH helper without opening console windows. A desktop
  notification failure is logged separately and cannot undo a successful installation.
  PATH changes, ownership and transaction checks remain mandatory.

## [0.5.1] - 2026-12-13

### Added

- Character packages can retain covered body geometry with `--body-zones=intact`.
  The coverage map still records which zones each garment covers.
- The reduced catalog includes location inventory registrations and directed redirects.
  Repeated locations retain their separate flags.
- The reduced catalog includes contract generator GUIDs and paths, faction lawfulness
  and available descriptions for factions and reputation records.
- The reduced catalog includes a landing pad size code for verified jump gate links.
  Missing containers and unresolved connections keep their diagnostics.
- The reduced catalog includes shield reserve, absorption and stun parameters,
  quantum drive profiles, heat and boost data, and resource packaging metadata.

### Fixed

- The reduced catalog reports a selection outcome for each action component, keeps
  nested mode links and exposes salvage modifiers inside item-port traversal.
- Ship cargo distinguishes complete SCU totals from unrelated loadout issues. The
  reduced catalog identifies freight grids, mining-only grids and item size limits.
- The Windows MSI uses the basic installer interface so opening it directly
  runs the same PATH setup as a silent install. This addresses the error
  `P4KX PATH invocation binding was not captured.` in v0.5.0.

## [0.5.0] - 2026-12-13

### Added

- [Migrating a catalog importer from v2](docs/catalog-v2-migration.md) covers the v3 field
  paths and intentional removals. In the default marker document, start each catalog path
  below at `catalog`. For detailed source references, export with `--provenance full` and
  start at the document root. Regenerate caches against the [matching schema](docs/catalog.md).
- Add a verification-only, source-owned standalone facial rotation comparison with per-controller
  CAF byte evidence for modeled neutral defaults. Preserve strict comparison and normal character
  animation behavior; runtime initialization and convention selection remain separate checks.
- Character packages with `--body-zones` map garment primitives to clothing zones when the original skin table and item Record agree.
- Export resolved Starchitect container occurrences with distinct instance keys, original local transforms, composed world transforms and per-field source evidence.
- Export field-level XML provenance for selected starmap world placements and their ancestor transforms.
- Retain authored Child labels and entity names on physical Starmap container instances with independent source markers.
- Catalog: export authored location Child instances with local and world transforms, tags and original component declarations.
- Catalog: resolve uniquely declared location context companions within their physical container and retain their authored Context Preset references.
- Catalog: export original EntXML harvestable configurations and separate area entity declarations for typed locations.
- Export authored loot constraints, ordered themes and secondary choices from every selected physical Entity loot component in catalog schema v3.
- Export physical Loot V3 secondary choice layers and loot themes as canonical catalog v3 definitions with field-level source provenance and independent health.
- Export complete physical loot-generation parameters, contextual presets and single- and multi-harvestable configurations in catalog v3.
- Catalog v3 exports planet resource definitions, authored tint palette paths and observed target states with field-level provenance.
- Export schema v3 climate and geology asset definitions with ordered source values, declared Entity and harvestable links, and original mineable geometry and material paths.
- Catalog v3 exports original PlanetTech fauna definitions and declared Entity GUID links with per-value source provenance.
- Identify Screen containers where layout requires an unverified rule for fixed-item stretch, single-line alignment, reverse wrapping or automatic stack children.
- Blender packages preserve each tint palette's authored decal texture reference and its
  field-level source evidence, including explicit empty references.
- Render the default state of Secondary screen buttons from the authored proxy and ordered template
  parts. The instance supplies its label, visibility and positioning. Shared brand styles can supply
  the frame SVG and its scaling and nine-slice settings.
- Render the default frame and label of General screen buttons through their standard template, preserving authored label visibility.
- Render GeneralLarge buttons from their original scene root and ordered frame, icon and label
  parts. Empty automatic leaves take zero space before margins during flex measurement, so
  their containers leave room for neighbouring buttons.
- Apply fixed minimum and maximum child sizes when measuring an automatic container so
  adjacent widgets get the intended space.
- Identify missing runtime Screen content by its original widget and source field. Report supplied text and numeric input separately from unavailable game data.
- The GUI shows each content omission with its source Record and widget slot. Scroll through the
  original rows and hover to read long details.
- `entity loadout --json` includes the authored rotation constraint, its source evidence and the
  unresolved animation semantics.
- Linux: the settings and the stored Archive key live in `$XDG_CONFIG_HOME/P4KX` (`~/.config/P4KX` by
  default); caches and data use `$XDG_CACHE_HOME/P4KX` and `$XDG_DATA_HOME/P4KX`. The key file is
  readable by its owner alone. The Windows location is unchanged.
- Linux: the channels are found inside a Wine or Proton prefix, in `~/Games/star-citizen` and in the
  prefix `WINEPREFIX` names, together with the RSI Launcher log of that prefix. A Channel folder or
  Archive can still be added by hand. Windows detection is unchanged.
- Linux: the running-game warning now finds `StarCitizen.exe` under Wine and Proton from the
  process name and the Windows image path, and shows the warning when the process list cannot be
  read.
- Linux: the window runs on X11 and Wayland with Vulkan and a GL fallback, takes its file dialogs
  from the desktop portal and copies to the system clipboard. The repository carries a desktop
  file and an icon set in `packaging/linux`. `P4KX_SMOKE_FRAMES=<n>` makes `p4kx-gui` draw `n`
  frames and exit, to check an installation without a user.
- Audio preview: on Linux the sound is expected to play through ALSA, which PipeWire and
  PulseAudio serve. A system without a sound device shows the reason in the Audio tab instead of
  playing.
- Native AMD64 and ARM64 Linux tar.gz, AppImage, deb and Flatpak packaging for the GUI, CLI and
  MCP server, with Ubuntu 24.04 / glibc 2.39 host baseline and Freedesktop Platform 25.08 Flatpak.
- Source-bound package/ELF evidence, actual installed-launcher and Documents-portal CI checks,
  target SBOM enrichment and complete AppImage runtime/library source, licences and relink files.
- Exercise Linux Wine-prefix discovery and X11 and HiDPI Wayland software
  rendering on native AMD64 and ARM64 CI.
- Find Proton prefixes across Steam/external libraries, Bottles and immediate Games folders, with bounded case-aware discovery, explicit partial diagnostics and manual Channel fallback.
- P4KX catalog: `resourceTypes` exports resource definitions independently of commodities,
  including resources with no commodity. Commodity GUIDs remain the primary identity;
  `subtypeGuid` is a nullable many-to-one resource link. Resource groups preserve descriptions,
  thumbnail paths and all authored membership links. Filtered diagnostic reads cannot change
  the selected groups used by legacy `typeGuid` and `parentGuid`.
- Catalog schema 3: export authored blueprint category lists with their own filtered Kind,
  physical headers, ordered stateful references and per-value source origins. Category links
  remain independent of unrelated failed sources sharing a GUID.
- The catalog and SDK retain electrical behaviour, lightning effects and authored target-mode
  parameters with their original typed values, ranges, order and source information.
- Catalog v3: preserve all gameplay-property source fields, ordered name overrides and exact
  transformation parameters in one canonical definition table. Owner-local flat transformation
  trees retain the full supported source depth, explicit source states and direct per-datum
  encryption origins; public UI format texts keep both original and display forms without
  executing transformations or format templates.
- Added physically keyed Item definitions with exact authored attachment grade, manufacturer, presentation and mass, and links by source slot to existing attachment constraints.
- Authored item ports retain their original detach-direction vector in Catalog v3 and
  the Catalog SDK, with exact IEEE coordinate bits, per-coordinate source markers and
  explicit unavailable states.
- Catalog and SDK interaction rows retain the authored kiosk walk-to-align VR flag with its physical component origin.
- Catalog v3 and its selective SDK retain original loadout assortments with ordered groups,
  every alternative and requirement, complete nested source values and per-datum origins.
- Export physical mining lasers, ordered attachable effects, and linked mining laser global parameters in schema v3 with per-value provenance.
- Include authored entity-link groups and their original XML or CryXml source coordinates in the Prefab JSON dump.
- Expose authored Carryable grips, hand helpers, local hand offsets and carry dimensions through Catalog interactions and the SDK.
- Export exact tractor beam action inputs with per-value provenance in the Catalog v3 weapon action tree.
- Export worn armor, clothing, item radar configurations, and linked shared damage resistance macros in schema v3 with exact source values and per-value provenance.
- Development field inventories distinguish declared, populated and exported catalog facts,
  detect silent nested omissions and typed variant failures, and compare opt-in offline
  scunpacked raw fields only against an established matching publication Build.

- Independent field audits preserve mapped-kind health gates and physical alias failures while
  retaining unrelated diagnostic data; a separate opt-in resource schema survey emits declarations
  without Record values or identities.

- The offline comparison reads canonical v3 shield components and authored fire-action slots.

- A focused installed-archive check reconciles both Quantum drive profiles and tracks
  reviewed declaration absences against the exact Build.
- Export physical ammunition definitions with typed projectile, physics, damage falloff and
  conversion inputs and per-value source origin in catalog schema v3.
- Catalog v3 exports physical ammo containers and their distinct primary and secondary slots.
- Catalog v3 exports ammunition geometry and material resources with ordered local node
  indices, authored paths, palette and tag links, and original simulation values.
- Catalog v3 exports ammunition display names, geometry transforms and pooled-light settings
  with original field and translation origins.
- Catalog v3 exports the original ammunition radar configuration, with ordered References,
  signature parameters and typed scan values carrying per-value provenance.
- Catalog v3 exports the primary and ordered secondary weapon magazine slots, their unevaluated
  conditions and the original ignore-primary flag with per-value provenance.
- Catalog v3 reports the primary magazine path consulted by the legacy weapon view, including
  original physical target indices and distinct target-read outcomes.
- Catalog v3 resolves direct projectile ammunition through a uniquely established original primary magazine, with physical links and distinct unresolved outcomes.
- Catalog v3 links eligible projectile actions to their original primary or secondary ammunition
  on an unambiguous physical container and reports competing, missing or unreadable sources.
- Weapon actions expose authored beam hit types, full-damage and zero-damage ranges, and sourced damage inputs from the original DamageBase pointer.
- Catalog v3 exports ordered weapon action trees and launcher selectors with physical owner
  identities and original field provenance. It retains sequence timing, charge settings,
  unevaluated conditions, separate heat inputs and remaining authored members.
- Catalog v3 exports weapon recoil and animation references, aim and degradation modifiers,
  and the authored power and temperature modifier blocks with per-value source provenance.
  Action nodes link to shared original recoil definitions with hand, aim, body and head settings.
  Physical Entity animation-controller components retain their authored Mannequin file locators.

- Catalog v3 exports the original Player Mannequin branch and option evidence,
  including scoped fragment selectors, authoring attributes and candidate links
  back to physical personal weapon attachments.
- Schema v3 exports physical shield generator configurations, including reserve ratios, stun parameters and all authored resistance and absorption slots.
- Export original missile guidance phases, targeting and shake with independent source provenance, joining inherited ordnance settings by physical component slot.
- Export authored Interactable and StateMachine configuration, physical interaction links, and
  original polymorphic conditions and action parameters with per-value provenance.
- Export original inventory storage definitions, physical item and vehicle selectors, and authored
  occupancy and bounds values with per-datum provenance.
- Export item Health, damage resistance, repair, salvage, Distortion and ordered Degradation configurations in schema v3 with per-value source provenance.
- Preserve initial damage, hit handling, health states, destruction explosions, gas, interaction locks, Maelstrom events and sequencer tasks with original Record links and array order.
- Export independently selected ExplosionRecord definitions through the shared typed explosion reader.
- Export each resource component with its network settings, ordered states, paired conversions,
  original unit amounts, composition and per-value source origin. Power plants, coolers and
  resource-only items use the shared configuration table.

- Export distinct power and heat connection settings, including the protected original misfire
  keys and authored external resource-port declarations.
- Export each game mode's authored resource-network, repair, misfire, armour and ship-destruction
  settings with its physical owner, exact raw numbers and per-value source origin.
- Export authored flight controllers, IFCS and thruster configurations with exact provenance and their resolved vehicle Loadout placements.
- Export fuel tank and intake parameters, resource restrictions and typed stored capacities with
  their physical owner and per-field source evidence. Link Commodity authoring and resolved
  loadouts to their canonical configuration records.
- Export physical vehicle armour configurations with stored signature, damage, penetration and
  deflection data, inline health curves, and per-field source origin.
- Catalog v3 exports the original cargo grid configuration and groups co-located facility
  and inventory links in component order on each resolved Loadout placement.
- Catalog v3 links ship Loadout placements to their original facility and inventory configurations.
  Repeated attachments retain their separate port paths and source evidence.
- Catalog v3 links authored facility and storage definitions to original entity
  positions in direct ship room SOC streams and reports incomplete room coverage.
- Export item room declarations and the facilities inside their resolved ship attachments.
- Export authored logout and outfit-hanger facilities with their original interactions and
  storage restrictions in Catalog v3.
- Catalog v3 exports authored MedBed components, their shared tier and resource consumption
  Records, and their physical Loadout placement links.
- Retain nested ship-room occurrences, their original Child declarations, and facility transforms in root-room coordinates.
- Resolve direct ship interior placement through uniquely selected model helpers and record the
  original model and node inputs in Catalog v3.
- Export original seat and ejection configurations with physical component identities,
  exact authored values, interaction references and per-value source origin.
- Export sourced ship-frame facility matrices for direct rooms with complete authored offsets and no named helper.
- Export the two original resource-network link families and vehicle room association
  declarations with physical ownership, stored order and per-field source origin.
- Bind declared resource-network links and room associations to contextual ship loadout
  positions, retaining original port restrictions and stored relay evidence.
- Catalog v3: global Tag definitions, original TagDatabase roots and Entity GUID-tag declarations,
  separate from AttachDef word tags. Original order, repeated/multiple-parent/cycle/dangling edges,
  physical duplicate identities and raw legacy IDs remain available alongside separately named
  convenience paths, exact per-value encryption origins and shared export-health diagnostics.
  Entity filters leave the global taxonomy complete; CLI and desktop summaries include the kind.
- Export authored Faction behaviour, policing, relationships and reputation links in the schema-v3 catalog with per-value source provenance.
- Export physical starmap types, presets and amenities with their original navigation, display and radar settings and sourced references.
- Export authored starmap objects and their original jurisdiction, affiliation, tag and amenity links. Put their selected world positions in a separate placement table.
- Export original global jump-point and tunnel-host settings as independent Catalog v3 Records with their field provenance and references.
- The P4KX catalog links jump endpoints to their original operating Entity components where the archive provides a unique match. Ambiguous physical candidates and unresolved partner links stay visible.
- Export original jump-point component settings and distinct physical endpoint occurrences with their SOCPAK gate evidence in Catalog v3.
- P4KX catalog: resources retain density in its original unit, molar mass, thumbnail and RTT
  links, the validation flag, every named cargo slot, ordered volatility properties and inline or
  linked crafting-quality sources. Shared quality curves preserve original numeric storage and
  IEEE bits, with declared field violations reported separately. Reference health checks actual
  physical targets against emitted rows and reports filtered, failed, omitted and ambiguous
  targets without silently substituting aliases.
- Export all physical offline shop inventory files in catalog v3, including orphan and placeholder
  files, with ordered authored lines, exact number tokens, rental data and per-value source markers.
- Export each shop's offline inventory resolution with the original candidate declarations,
  physical target identities and independent source markers.
- Export original consumable composition, volume, flags and ordered effects in the P4KX catalog, with shared source-typed subtype definitions and per-value origins.
- Export sourced infraction definitions, ordered infraction sets and jurisdiction law configuration in catalog schema v3.
- Catalog v3 exports physical faction reputation owners with their original presentation, relationship markers, blackboard values and perk-list references.
- Export authored reputation contexts, ordered scope references and dynamic display properties in
  schema v3 with per-value source provenance.
- Catalog schema v3 exports physical reputation perk lists, ordered standing and scope bindings, typed reward and category fields, and original per-value source evidence.
- The v3 catalog exports authored reputation scope definitions with protected descriptions,
  icon paths, exact standing-map limits, ordered references and per-value source origins.
- Export ordered faction sandbox triggers, reusable trigger definitions and signed reputation
  reward amounts with their original References and per-value source provenance.
- Catalog v3: retain location-owned NPC auto-spawn settings, ordered tags, inventory, faction
  overrides and exact authored delay values.
- Catalog v3: mission location templates retain authored mission limits and the default
  security-manifest Reference with per-value source provenance.
- Catalog v3: retain location mission modules, their typed initialization inputs and original
  module property payloads with per-value provenance.
- Catalog v3: export security network manifests with room protocols, clearance token
  references, hostility rules, variables and effects. Each sourced datum retains its origin.
- Catalog schema v3 exports physical mission item definitions with exact entity and tag links,
  authored weights, ordered localization variants and per-value source provenance.

- Mission titles and descriptions expose source-traced item token outcomes and render a static preview when the authored item and localization variant are unambiguous.
- Export authored EMP configuration, state and effect links per physical item component in catalog schema v3.
- Export stored jump-drive item configuration, travel effects, and separately sourced flight-tuning and tunnel-force Records in catalog v3 (#1077).
- Catalog v3 exports item-side quantum interdiction generators with jammer, pulse, visual graph and interaction links. Each authored value retains its source origin, and unrecognized transition variants retain their original fields.
- Export source-backed countermeasure emitter routes to the canonical ammunition and capacity records in P4KX Catalog Schema V3.
- Export original sensor mine triggers and ordnance configurations with shared typed damage, explosion parameters and field-level source provenance.
- Export original hackable-device timing, error checks, audio settings and interaction state links in Catalog v3 with per-value source provenance.
- Export original hacking chip charge counts and ordered removable-chip modifier values with
  per-value source origin in catalog schema v3.
- Export authored triggerable devices and priming components in P4KX catalog schema v3.
- Item-port definitions now reference canonical public display names in every available language.
- Catalog diagnostics: report canonical translation outcomes by owning dataset and language.
- Catalog: report the available-language policy and each supported language's source, encoding,
  lossy decoding and skipped malformed lines independently of the exported text rows.
- Export the original geology sets, soil sets, texture sets, shading classes and ecosystem definitions with authored links and per-value origins.
- Catalog v3: export physical AutoSpawn, spawn set and encounter index definitions with
  exact class selectors, ordered References, assignment tags, inventory and source values.
- Catalog v3: independent NPC archetype and class-pool definitions retain ordered identity
  branches, repeated pool links, exact source weights and per-value provenance.
- Catalog v3: physical faction identities retain protected text, faction, Tag and security
  References, and exact ordered encounter weights.
- The catalog retains authored mission-scenario Reference arrays at their original
  Generator, Handler and Contract positions with per-value source evidence.
- Export authored global contract scope labels and icons as physical definitions in catalog schema v3.
- Export authored local contract-generator settings and the mission-board availability enum with their original Handler identities and field provenance.
- Mission location templates link to their authored class, function and size with per-value
  source evidence.
- Export authored mission location classes, functions, sizes and their registries in catalog v3, with ordered scopes, physical target identities and per-value source evidence.
- Mission board providers retain their original Entity component slots, concrete board types
  and ordered faction reputation links with per-value source evidence.
- The catalog exports physical MissionScenario Records with their original variables,
  cycles, schedules, flags and per-value source evidence.
- Export original item-port and attached-item alignment declarations in catalog schema v3,
  including their independent origins and the physical definitions selected by each loadout.
- `p4kx character package --body-zones` records addresses for body primitives and worn meshes
  with definite and conditional clothing coverage, so separately exported pieces can share a base.
- Character packages can select the Archive's default head for an explicit body with `--default-chf`.
  Clothing and armour still follow the explicit piece and loadout selections.
- Media: the Audio Control export reads CIG audio graphs and preserves authored objects,
  parameters, links, unknown declarations, and the physical origin of each value.
- Authored SOC scenes expose fog-volume parameters and sizes with their source positions and
  the selectors that identify the original component.
- Prefab JSON dumps and the Assembly SDK expose authored GUID remapping blocks for each nested
  instance, preserving their order and original values. The dump includes field-level origins.
- Add version 1.0 streaming media export with physical source identities, bounded exact payload
  retention, provider capabilities and separate accounting, finite/raw-bit float handling, typed
  chunks and protected atomic generation publication.
- Blender packages identify each texture rendition so consumers can distinguish files produced from the same Archive path.
- Character packages can include per-mesh source vertex maps with the physical model and geometry used for each rigged part.
- The entity package vertex-map option also records source vertices for skinned creature meshes and their rigid parts.
- GLB export writers can report the source model chunk, selected level of detail and original
  stream vertex ordinals for each written mesh's POSITION accessor.
- Media Model exports retain original IVO node and helper data, including packed parent and geometry identifiers, transform words, names, property lines and material index words with byte-specific source provenance.
- Model chunk inventories include the level-specific model files actually read for skin skeletons.
  The model API distinguishes absent, empty, equivalent and distinct level skeleton sources
  without changing the effective skeleton or geometry.
- Resolve original CDF attachment Material declarations against the bound model folder and retain per-field source evidence for selected and unselected targets.
- Preserve original positioned model LodDistances words and their finite binary32 interpretations in Media export.
- Media model exports preserve IVO Skin and Skin2 mesh bounds, original stream coordinates,
  submesh declarations, and source vertex index ranges with field-level source provenance.
- Export model geometry and LOD sibling references with original path spelling, physical candidates and selection coverage.
- Export original model and geometry chunk directories with retained byte ranges and field-level source origins.
- Export original model material-library declarations, byte ranges and exact same-Archive identities for selected and unselected material targets.
- Model Media chunk rows link to the exact typed layout disposition where available.
- Blender package: the opt-in mesh map includes each emitted primitive, its glTF
  accessor and material, and the original submesh row, node, and material ID with
  per-value source ranges and encryption markers when available.
- Blender Entity and Interior packages can include per-vertex source identities and index-word
  locations for the actual selected GLB geometry with --vertex-maps.
- Preserve parsed model chunk-table versions, IDs, byte order and byte spans, with a separate versioned source DTO that distinguishes declared CrCh lengths from inferred Ivo spans.
- Optional Media Animation skeleton binding through an explicit Entry in each owning Archive.
  Supplementary rows retain original controller and bone choices without changing decoded samples.
- Export original CAF, DBA and AIM animation sources through the shared media contract, with physical clip and controller identities, typed decoded samples and field origins.
- Add an optional root Entity clip catalogue to media animation exports. Retain ordered rig
  contributors, explicit file selection outcomes, exact physical clip references and source
  origins for each observed value.
- Link Entity CAF aliases to every exact full-path clip in databases declared by the same
  `AnimationList`. Retain bank and clip ordinals, byte ranges, metadata coverage and per-value
  origins alongside the independent loose CAF lookup.
- Media animation definitions can follow the character parameters and authored event databases of
  a selected Entity or exact model Entry. Scoped exports also report exact CAF candidates in their
  authored tracks databases.
- Export original animation definition XML, ordered source syntax and file links through Media.
- Media export preserves ordered animation-event timelines, original event attributes and exact CAF references.
- Scoped Media animation definitions report each resolved rig occurrence and its physical parameter
  Entry, excluded input or companion availability.
- Animation definition scope receipts include resolved Entity attachment routes and original
  landing-gear positions, with field origins that identify gaps in source evidence.
- Scoped Entity animation definitions follow verified external XML Loadouts and authored
  Includes, with exact field origins for observed port names and the DataForge field that
  supplies the active XML Loadout path.
- Media animation definitions pair concrete CAF selectors with exact authored timelines in their
  selected event database and preserve repeated declarations and timelines as separate bindings.
- Media animation definitions link concrete named CAF declarations to exact Archive paths and retain the authored `#filepath` scope and per-field source evidence.
- Animation Media export matches concrete character animation paths against selected tracks database metadata and retains original database and clip ordinals with exact source evidence.
- Media animation definitions export unexpanded character wildcard selectors with their exact
  declarations and preceding folder scope.
- Scoped animation definitions link positioned clip references to physically observed CAF,
  DBA and blend-space candidates for their rig placement, with per-value source provenance.
- Animation definitions retain positioned clip references from Mannequin fragments and
  blend-space examples, including repeated names, their owners and unresolved target status.
- Media export identifies original Mannequin fragment, transition and blend-space declarations with ordered source attributes.
- Animation definitions report physical Archive matches for documented CAF, BSPACE and COMB
  wildcard aliases. Scoped exports follow authored character parameter includes and combined
  blend-space definitions.
- CLI creature animation reports retain original Entity and skeleton selectors, scoped ADB names
  and the physical CAF or DBA clip contributors, with per-value source encryption evidence.
- Entity-scoped animation definition exports retain authored Mannequin database bindings and
  their transitive SubADB graph with original placement and field provenance.
- Media exports local blend-space face and pseudo point candidates, including distinct numeric and authored alias interpretations.
- Media export resolves Mannequin tag and fragment definition paths to physical Archive Entries.
- Authored SOC streams expose exact root-archive CGA controller candidates with positioned DataForge geometry and controller fields, ambiguity and per-value source evidence.
- Media exports physical Mannequin SubADB edges, reports observed cycles and describes unresolved source projection boundaries.
- Media exports positioned Mannequin SubADB tags and FragmentID names, retaining all candidate declarations from the owning ADB's definition scope and their per-field origins.
- Bulk texture conversion reports the byte binding and original P4K encryption of each written
  PNG or OpenEXR image, including its exact colour and alpha DDS byte spans.
- Extraction exposes a shared image plan with selected mip, array layer, cube face,
  volume slice, output format, dimensions and existing filename suffixes.
- `p4kx model info --json` includes field origins for retained authored material XML, including ordered
  declarations, mixed content, child positions and submaterial slots.
- Blender package material libraries include field origins for their retained authored XML.
- `p4kx model info --json` records encryption origin per material value and raw layer attribute, with
  references to the selected library and the model chunk that named it.
- Include per-channel tint palette origins and node-specific palette selections in Blender packages.
- Media: export standalone material libraries, original material-set roots, ordered source syntax,
  namespaces/text, shader parameters, layers and texture modifiers through `--kind material`.
  Exact decoded input retention remains independent of structured projection; truncation and actual
  encoding repairs are explicit. Model-info and Blender package 1.9 share source descriptions while
  preserving existing interpreted surface and rendering fields.
- Material layer/texture references preserve physical targets, duplicates, filtered/missing states
  and cyclic declaration edges; palette and runtime bindings remain explicitly unavailable.
- Media export can convert a chosen DDS mip to PNG or OpenEXR with exact per-image source spans, layer, cube face, volume slice and artifact digests.
- Export the original DDS split-family graph, including physical duplicates, filtered members and the disposition of each expected mip part.
- Export original DDS headers, normalized topology and split-count observations through the Media texture provider, with exact field-level source origins.
- Texture info JSON includes separate alpha DDS metadata and per-field receipts for the actual Archive Entry or standalone file.
- Blender packages can carry the DDS source header, actual selected mip and original field and PNG source receipts alongside each archive-backed texture.
- The Extraction SDK exposes complete DDS-family candidates with original physical identities,
  duplicates, orphan parts and explicit raw-path uncertainty. Media callers can stream that local
  directory inventory through the shared lookup work and selection checks without reading targets.
- Media providers can read uniquely proved required inputs through a shared bounded callback, with
  explicit evidence for excluded texture parts and independent selected-source raw retention.
- Media providers can stream unknown-length encoded artifacts through one protected, budgeted writer with verified content-addressed placement and preserved typed failures.
- Texture metadata consumers can obtain a captured DDS header's projection and normalized
  layout together, and use the shared typed source-face JSON and JSON Schema representation.
- Texture info JSON includes versioned authored DDS header metadata: legacy flags, pitch, masks,
  caps and reserved words, plus all DX10 fields including `miscFlags2`. Raw source values remain
  separate from reader-normalized topology and header-source lengths use lossless decimal text.
- Media records physical local Wwise Play and PlayEvent candidates with original Action selectors, duplicate targets and explicit foreign lookup availability.
- Media Audio exports the original language folder of Wwise banks and loose WEMs, with
  directory source evidence and an explicit neutral value for recognized neutral placements.
- Export original HIRC Action and PlayBank fields with per-value source ranges and layout diagnostics.
- Media Audio exports authored HIRC container parents, modes, child counts and ordered child IDs with their original byte ranges.
- Media Audio exports original HIRC Sound source and node-parent fields, including unknown storage codes and exact raw byte ranges.
- Media Audio exports physical soundbank sections, original DIDX and HIRC occurrences, and verified embedded media ranges with per-field origins.
  Repeated media IDs carry a diagnostic with source receipts for both declarations.
- Media Audio exports original MusicPlaylist item fields, children and stingers with source
  ranges. The retained bank supplies the checked original transition-rule bytes.
- Media Audio exports original MusicSegment meters, track references, stingers and markers with exact byte ranges.
- Media Audio exports original MusicTrack type, sources, clips and switch members with physical
  identities, ordered occurrences and field-level source ranges.
- Media Audio exports original STID name occurrences, exact bytes, UTF-8 results and source ranges.
- Media exports physical foreign Play and PlayEvent candidates within the owning archive, preserving duplicate targets and reporting incomplete searches.
- The Media Audio provider exports every physical candidate and the bank-local resolution status for Wwise Event-to-Action references, including duplicate IDs and same-ID objects of other types.
- The Media Audio provider exports Wwise HIRC Event count fields, ordered Action references and exact remaining body ranges from the original soundbank.
- The Media Audio provider exports numeric loose WEM candidates in physical order for each opened Archive directory, with duplicate identities, language placement, selection and inventory completeness.
- The Media Audio provider resolves embedded and prefetched Wwise Sound references against the original bank-local DIDX triplets and retains every duplicate physical candidate.
- Media Audio retains original BNK sections, DIDX media and HIRC objects, with typed Action,
  Event, Sound, container and music fields, ordered occurrences, and per-value source evidence.
- Media Audio includes the nesting depth of each MusicPlaylist item and its original child
  count provenance.
- Media Audio exports standalone WEM metadata, ordered RIFF chunk ranges and per-field source origins alongside verified original bytes.
- Media links streamed and prefetch-streamed Wwise Sound sources to exact loose WEM candidates in the owning Archive, preserving duplicate IDs and per-field source evidence.
- Media Audio writes 16-bit PCM WAV from IMA ADPCM and PTADPCM WEMs, including complete
  WEMs inside soundbanks, with the exact coded byte range and verified artifact origin.
- Media Audio exports original RIFF cue points, LIST entries, label and note text observations, and declared region code pages with exact source ranges.
- Complete embedded WEMs use the same projection and preserve bank-relative byte ranges.
- Media Audio streams Wwise, Switch and embedded Ogg Opus WEMs to Ogg Opus with checked source
  framing, emitted packet ranges and verified artifact origins. Source uses distinguish
  inferred Switch pre-skip and the original embedded identification and comment pages.
- Media Audio can decode Opus WEMs to PCM WAV, preserving the original checked and consumed
  packet ranges alongside the verified WAV artifact.
- Media Audio can write WAV artifacts from complete 16-bit PCM WEMs, including WEMs inside
  soundbanks. Conversion records identify the original frames and derived artifact.
- The Assembly audio API exposes the WEM selection rule, the language policy and the physical
  ATL and soundbank Entry positions used to resolve a trigger.
- Media Audio can stream Wwise Vorbis WEMs to deterministic Ogg Vorbis and record verified
  artifacts with original configuration, setup and audio packet ranges.
- Media exports Wwise Vorbis WEMs as 16-bit PCM WAV, with separate checked and decoded original packet ranges and per-value origin evidence.
- Export original Wwise ActorMixer node and child metadata, including ordered State and RTPC observations with exact byte spans and per-field provenance.
- Read version-154 Wwise ActorMixer parent and child fields, with original ranges and checked State and RTPC prefixes.
- Export shared Wwise-v154 node fields and exact provenance for Random/Sequence, Switch and Blend containers.
- Media exports authored standalone and inline Wwise State properties and groups with raw values, original byte ranges and per-field source receipts.
- Export original shared Wwise node properties, effects, routing, positioning, State and RTPC fields for music segments, playlists, switches and tracks.
- Export version-154 Sound and ActorMixer effect slots, metadata slots and auxiliary bus declarations with exact source ranges, including readable fields in truncated nodes.
- Export version-154 Sound and ActorMixer positioning, automation paths and advanced playback settings with per-field source evidence.
- Export version-154 Wwise Sound and ActorMixer properties, ranged modifier words, routing IDs and original priority flags with exact source spans and provenance.
- Read original version-154 Wwise node properties, ranged modifier words and override bus IDs with exact source spans.
- Export version-154 Play action flags, planar properties and ranged modifiers with original values and exact field provenance.
- Expose original version-154 shared Wwise node fields with per-value encryption and byte-range receipts in soundbank JSON and MCP, including routing, positioning, inline State and RTPC curves.
- Media exports version 154 Sound RTPC bindings and curve points in source order with original words, byte ranges, and per-field origin. A truncated curve preserves the checked prefix and independent State rows.
- The shared audio reader exposes version 154 Sound RTPC bindings and curves with original flag and point words, exact ranges and explicit incomplete-prefix status.
- Soundbank inspection exposes the original standalone State properties in Wwise versions 128–145, with exact value bits and byte ranges.
- Include original standalone State and Play Action properties with per-value source receipts in soundbank JSON and MCP.
- Include qualified volume, pitch and filter values in Wwise shared-node exports while preserving every original property word and its provenance.
- Export version-154 Wwise Blend layers, per-layer RTPC data, child associations and ordered crossfade points with exact per-field source provenance.
- Expose original Wwise Blend children, Layers, initial RTPC curves and crossfade words with per-value receipts in CLI and MCP object views.
- Expose version-154 DialogueEvent child windows, possible targets and default-key candidates with precise source receipts in Media, CLI JSON and MCP.
- Export version-154 Wwise DialogueEvent argument groups, physical decision node words and property bundles with exact source ranges and independent coverage.
- Expose checked Wwise DialogueEvent source fields and exact per-value origin in the shared CLI and MCP soundbank object view.
- Export version-154 Wwise stinger sync, cue, signed repeat-time and segment look-ahead fields with exact per-field source provenance.
- CLI and MCP soundbank object listings expose original Wwise MusicSegment, MusicSwitch and MusicPlaylist stinger schedules with per-value provenance.
- BNK JSON inspection and MCP expose original MusicSwitch groups, physical decision nodes and target routes with per-field source evidence.
- Export version-154 Wwise MusicTrack clip automation, switch fade and sync words, flags, subtrack counts and look-ahead with exact field provenance.
- Expose original Wwise MusicTrack controls, clips, automation and Switch transitions with per-value receipts in CLI and MCP object views.
- Export version-154 Wwise music transition rules, ordered source and destination IDs, signed fades and allocated transition objects with exact field provenance.
- BNK JSON inspection and MCP expose original MusicSwitch and MusicPlaylist transition rules with ordered IDs and per-field source evidence.
- Export version-154 Wwise Random/Sequence timing, mode and flag words and ordered playlist IDs with signed weights and exact per-field source provenance.
- Expose original Wwise Random/Sequence controls and playlist weights with per-value receipts in the shared CLI and MCP soundbank object view.
- Export version-154 Wwise Switch group defaults, ordered memberships and per-child flags and signed fades with exact per-field source provenance.
- Expose original Wwise Switch memberships, defaults and signed fade words with exact per-value receipts in the shared CLI and MCP object view.
- Report omitted authored MusicTrack clip timing, posted Events and nonfinite timing in TXTP headers and JSON.
- TXTP reports omitted container loops, authored switch conditions, and MusicTrack automation in JSON and file headers.
- Report the generated first-alternative TXTP selection in the file header and Wwise JSON output.
- TXTP reports omitted Random/Sequence transitions, Blend curves, and Switch MusicTrack fades in the header and JSON report.
- Report omitted authored MusicPlaylist and MusicSwitch transition fades and segments in TXTP headers and JSON.
- The Assembly library offers an ATL definitions index for trigger and localisation lookups without opening soundbanks.
- Media exports original ATL XML and CryXml controls, typed declaration fields, physical reference candidates and per-field source origins.
- Preserve typed Wwise RTPC limits and defaults, authored external audio language and localisation, duration fields and filename links.
- The Archive reader retains exact directory DOS date/time words for v1, v2 and ZIP
  Entries, including zero and invalid encodings, with a separate validated calendar
  view that implies no timezone or payload-integrity result.
- Archive media records include the shared physical-owner and raw DOS timestamp
  metadata object, with explicit calendar validity and a precise built-in schema.
- The Archive reader exposes the original directory position, raw compression
  method, ZIP version/flag/disk/attribute words and v2 encryption word. Positions
  survive folder admission; recovery-scanned records keep an unknown position.
- CLI/MCP Entry listings and Archive media records share these fixed source facts,
  with exact decimal-string ordinals, explicit format absence and physical base
  ownership for grouped textures. Their schema rejects narrowed or mismatched fields.
- The Archive reader provides bounded, source-owned access to ZIP/ZIP64 and v2 layout
  declarations, ordered directory extras, raw signature slots and installation/free
  records, preserving malformed declarations and explicitly unknown recovered layouts.
- Media exports retain these root and nested declarations with ordered raw metadata
  sidecars, independent structural health, source identities and shared byte/work budgets.
  CLI and MCP Archive summaries expose the same cached header facts and their per-field
  source evidence without extra reads.
- Retained Entry payloads use a validated portable output leaf while preserving original
  source names and identities, including directory-like and invalid UTF-8 names.
- Media: export nested shader extension declarations and ordered Property fields with exact raw
  source ranges, lossless mask words and explicit unsupported-expression states through `--kind shader`.
  Compiled `.cfib`, `.cfxb` and `.shcb` caches have separate inventories with unsupported decoding;
  shader execution is not inferred. The record schema validates built-in payloads
  within their own namespaces while preserving custom-provider contracts.
- Media: retain original material shader/flag tokens with bounded physical definition/Property
  links, ambiguity and selection states, and actual verified input receipts. Source inventory uses
  the existing nested traversal; rendering and shader execution remain unchanged.
- Export version-154 Wwise AudioBus and AuxiliaryBus routing, settings, ducking and shared declarations with original field provenance and byte ranges.
- Media export and soundbank object inspection include original Wwise v154 attenuation flags, cones, conversion curves and initial RTPCs with byte-level provenance.
- Export original v154 Wwise effect, modulator and audio-device metadata with per-field provenance. Opaque plug-in parameters retain exact byte ranges in the verified source bank.
- Saved Wine prefixes and CrossOver bottle roots in the P4KX profile feed Channel discovery,
  launcher patch lookup and installation protection.
- Windows release packaging builds native AMD64 and ARM64 MSI and portable ZIP files with
  explicit target identities, per-target SBOMs and runtime dependency inventories. Native package
  checks exercise the shipped CLI, MCP server and window, transactional installer rollback and
  deliberate CPU replacement while preserving settings and the stored Archive key.
  The [Windows package rehearsal](docs/windows-packages.md#native-verification-and-supported-windows-evidence)
  passed on Windows Server 2025 build 26100 (AMD64) and Windows 11 build 26200 (ARM64).
  The hosted GUI checks use software rendering. Physical desktop checks are separate.
- CryXML element views expose their original node position and actual borrowed document identity
  so source attribution can distinguish equal-looking nodes from separate parses.
- Loadout SDK: class-name targets retain their original Record or XML getter and the actual
  selected Record through cached resolution and typed target failures, independently of
  authored Record References and copied text or GUID values.
- DataForge library callers can set an explicit per-read allowance for canonical Value
  materialization. Exhaustion refuses the read before output reservation, while ordinary
  tree builds remain without a fixed Value-count quota.
- Catalog and SDK turret rows expose `allowVehiclePilot` from the authored remote turret
  component. Earlier Builds without the Bool report absence and stored `false` stays present.
- Strict CSV export validates the RFC 4180 field grammar before writing each field. Select
  `--format csv-strict` in the CLI or the RFC 4180 choice in the desktop export dialogs.
- Archive key: a command that asked for encrypted Entries it could not read, because no key was
  given or the key does not fit, prints one note on stderr that says how many and how to give the
  key. The `source` block of the catalog and of the ship base states `archiveKey` (`given`,
  `missing` or `wrong`) and `encryptedEntriesUnread`, and `p4kx catalog --json` reports both.
  `Archive::key_demand` counts the Entries for library callers.
- Archive key: an MCP tool result whose call left encrypted Entries unread, because the server
  has no key or one that does not fit, carries a text block that says how many and how to give
  the key, and `_meta.archive_key` and `_meta.encrypted_entries_unread`; with a key the `_meta`
  says `given`. `p4kx ships --json` reports `archive_key` and `encrypted_entries_unread`.
- `p4kx actionmap export` writes per-field profile and language source evidence in a digest-bound companion for JSON and CSV file or stdout exports.
- MCP Archive summaries retain per-field origin for listed Issue paths and cached directory
  diagnostics.
- Archive summaries in CLI JSON and MCP expose per-field origins for admitted Entry totals and
  Build manifest values.
- Armour GLB exports include the source of emitted geometry in their origin receipt.
- Report the selected Loadout Record, observed rig and worn-model selectors in `p4kx armour glb --json`.
- Character packages retain exact source evidence for written animation names, authored key-track durations and additive flags. Computed duration and channel counts identify known conversion inputs where available.
- Creature, static Entity and standalone Interior packages retain source evidence for original index counts that contributed to the triangle count in the written GLB.
- Blender package version 1.25 includes field-addressed source evidence for the rendered transforms of directly owned baked Interior lights. The scene manifest records the use references, encryption marks and contributor completeness.
- `p4kx bnk list --json` reports field origins for the selected soundbank, the WEM list
  and embedded media details. Standalone files retain their observed byte positions and
  unknown original Archive encryption.
- Media exports retain field origins for launcher Build declarations in Archive-root records
  and the Index, with original manifest byte counts and verified projection receipts.
  Missing or unreadable manifests remain unknown; malformed completed reads retain their
  actual source without inventing a stored-null value.
- Archive extraction and loose folder conversion publish byte-bound origin companions for
  merged colour and alpha DDS outputs. Loose inputs without verified P4K lineage carry an
  unknown encryption marker.
- Catalog v3 and its compact schema identify explicit game-media references with
  `x-gameMedia`. The annotation classifies those schema fields independently of each
  value's encryption marker.
- Trace CHF JSON comparison fields to the actual before and after file values and selected Archive names.
- Provide an optional byte-addressed source-origin companion for the CHF text comparison.
- Publish per-field source origins for CHF JSON and a digest-bound companion for converted CHF files.
- Chunk dumps include a SHA-256-bound source origin companion. Converted CryXml fields retain
  their original chunk and field locations.
- Entity audio JSON includes the original DataForge trigger occurrences, matching physical
  soundbank entries and evidence for resolved sounds in a shared provenance inventory.
- Entity loadout JSON traces attachments to the selected original Reference or class and reports
  the actual port selectors matched by exclude and replace options.
- Entity loadout JSON reports original Record identities and selected port names, with field-level
  encryption markers for DataForge, text XML and CryXml sources.
- Entity loadout JSON traces port definitions and DataForge visibility to the original selected
  declarations, including nested types, attachment helpers and transform coordinates.
- Loadout JSON traces selected vehicle base and patch paths, modification requests and reused
  vehicle selections to the original DataForge, XML and archive directory inputs.
- Loadout visibility JSON traces effective vehicle flags to their original base, patch or applied
  Elem XML attribute, including the original element scope for defaults.
- Include original primary skeleton field origins in CLI Model JSON and reuse the evidence writer in MCP bone pages.
- Include original model node field origins in CLI JSON and share the evidence writer with the MCP node pages.
- Include the original DataForge definitions behind the `exported` count reported by `p4kx dcb export --json`.
- CLI Tag JSON now includes immediate field origins and a shared physical source inventory for row values, selected relationships and counts, including unknown standalone lineage.
- CLI Wwise resolution JSON: include original field evidence for ATL declarations, HIRC routes,
  failed targets and selected WEM metadata.
- Include provenance for the reported Entry path, the change decision, and each available comparison side's size and checksum. Report origins for Entry counts and directory groups.
- Record comparison JSON includes source and encryption evidence for changed field paths, types and values. Exact original positions distinguish duplicate field names and nested array elements.
- Retain the exact stored GUID or weak pointer and the selected target metadata separately for each resolved reference member.
- Report per-value origin for Record GUIDs, header fields, change decisions, counts, and read diagnostics in archive comparisons.
- Bulk extraction and folder conversion report the original DataForge definitions of the Records they committed in CLI JSON and the GUI summary.
- Add per-field source origins to CryXml conversion, with a digest-bound companion for file or stdout output.
- Reference JSON includes field origins and a shared source inventory for links, file edges and counts. File edges retain every supporting reference occurrence.
- CLI Channel and key JSON and MCP Channel discovery report when Archive payload origin does not apply.
- Archive metadata keeps CIG/v2 encryption declarations in source order, including malformed
  and short fields. Decoder policy and bounded issue samples remain separate.
- Retain original Entity trigger fields, ATL declarations and HIRC Event coordinates in the Assembly audio API.
- CLI entity GLB exports without a paint receipt publish the observed geometry origins.
- Report the original DataForge Record and encryption marker for the entity identity in `p4kx entity glb --json`.
- Report the selected DataForge Record and its encryption marker in `p4kx entity package --json`.
- Field-statistics JSON links each displayed metric and summary counter to its observed original
  sources, with per-value encryption markers and separate failed-read evidence.
- The JSON report for standalone GLB exports identifies the original name, additive flag and duration of each selected animation, with observed evidence for unread clips.
- Add field-level source origin to JSON grep results for Record, localization and text Entry matches.
- GUI Entity and Interior GLB exports publish source receipts that bind the committed
  bytes to observed container and geometry inputs. The finished export shows
  the original-source encryption marker from that receipt.
- Character-window GLB exports write a digest-bound geometry and worn attachment origin companion.
- The DataForge summary shows original encryption provenance for its header facts and Record cells.
- GUI comparisons can resolve the original inputs of the displayed Entry counts, directory spellings, and incomparable pairs on demand.
- GUI Entity and Interior GLB receipts retain the original IVO index count
  and selected material slot words for emitted mesh primitives.
- The Image tab exposes the encryption origin of its texture facts and rendered mip. The
  preview model retains the exact DDS header words and selected color and alpha mip spans
  after the pixels are uploaded.
- Show source encryption for animations counted in the model Info tab.
- Show whether the model Info tab's node count, bone count, total chunk count and visible chunk fields use encrypted source data.
- Show separate source markers for read, skipped known and unknown chunk counts in model Info.
- Export as GLB in the GUI model window writes a digest-bound geometry origin companion.
- Show whether the model Info tab's material library name, read status and displayed material detail use encrypted source data.
- Show source markers for listed material IDs and LOD vertex and triangle counts in the model Info tab.
- Show source encryption for the model Info tab's geometry, LOD count and mesh counts.
- The Record export summary shows the encryption provenance of the Records it actually wrote.
- The Sounds tab shows original encryption provenance for the selected sound and broken links.
- Sound playback uses the exact physical Archive Entry selected during resolution, including when
  different soundbanks share one path.
- The UI tab writes the same source-origin companions as the CLI when exporting
  a screen as PNG or SVG.
- The Soundbank preview shows original encryption provenance for the bank summary, embedded WEM
  rows and the metadata of the selected WEM.
- The UI tab shows the origin companion path and encryption marker for exported Movie and Screen images. Its export result provides the original dimension and artifact evidence.
- Movie and Screen previews show the encryption marker of the rendered image in its tooltip and accessibility label.
- The Audio preview shows original encryption provenance for each WEM header fact.
- Hologram receipts identify the original main or LOD skeleton fields used by parent model bone placement.
- `ui hologram --json` reports the source of each camera setting and the selected Entity identity.
- Hologram receipts bind consumed CDF bone attachment fields to their original text or CryXml positions.
- Hologram receipts identify the CDF attributes that selected the main model and its effective material override.
- Hologram receipts identify the deployed landing gear keys and authored clip selectors that contribute to the rendered output.
- Hologram receipts retain the original DataForge selectors for landing gear geometry and placement.
- Hologram PNGs retain the original DataForge selectors for the chosen model and material library,
  including sub-geometry and inherited material choices.
- Hologram PNG origins retain the original material slots that suppress visible ranges or
  leave an entire piece out of the scene.
- Hologram source receipts retain model node transforms used by mesh bounds and visible draw ranges.
- Hologram PNG source receipts identify the original model nodes used for part placement.
- `ui hologram` publishes a byte-bound PNG origin companion with the selected model, material,
  placement and camera inputs. JSON reports the same artifact origin and the companion name.
- Hologram receipts identify the character-root skeleton when it positions equipment on skin ports.
- Interior GLB exports publish a digest-bound source receipt for the written geometry and
  admitted child containers. Their JSON reports identify the
  original paths of the opened containers and mark unproved derived values as unknown.
- Report the original container directory paths and their encryption markers in `p4kx interior package --json`.
- CLI and MCP Archive summaries explicitly mark the diagnostic total's source origin as unknown
  when the complete directory-validation receipt is unavailable.
- Report field and line origins in Entry text comparison JSON, including original raw and UTF-16 byte ranges.
- Cite the original CryXml byte ranges that supply emitted comparison lines, including separate ranges for each line of node text.
- Cite the original CryXml parent words used for indentation, including at the display cap.
- Cite the compact original node-directory and parent-word evidence for CryXml leaf rendering.
- Catalog and SDK loadouts mark encryption for each docking flag. Paint rows carry markers for
  the item GUID and each compatible Ship link in the Catalog, SDK and reduced Basetool export.
  The SDK can borrow these markers. Full Catalogs also retain the contributors.
- Catalog v3 Loadout ports carry source markers for attached item identifiers, visibility, and accepted types and subtypes. The SDK exposes these markers alongside its existing value getters.
- `p4kx loc languages --json` and `p4kx loc get --json` expose per-field source encryption and source references. A fallback translation distinguishes the winning language value from the selectors that chose it.
- Localisation JSON and CSV exports publish digest-bound per-value origins with exact translation lookup and source evidence.
- Media Material fields retain actual MTL defaults and selected palette branches, metadata-only
  reference candidates and original shader-cache inputs in per-value encryption origins.
  Optional coordinate cuts preserve known encrypted contributors without changing payload
  bytes, projection status or export budgets.
- Material origin capture observes cancellation between parsed fields and preserves the last
  complete export generation when cancelled.
- MCP animation listings include per-field source and encryption markers for CAF and DBA names, timing, tracks, skeleton binding and pagination.
- Report the origin of MCP audio excerpt fields and of the returned WAV, including the actual Archive Entry and selected WEM within a soundbank.
- MCP audio resolution: retain original field origins for authored routes, broken links and selected WEM metadata.
- MCP audio search: report exact original ATL, soundbank and optional Entity-match field origins.
  The response budget includes provenance.
- MCP bone listings include per-field source and encryption markers for the selected primary skeleton.
- MCP chunk listings include per-field source and encryption markers with physical table coordinates.
- MCP Struct and Enum listings report per-field origin and encryption markers for declarations, targets and options.
- MCP Entity audio: report original field sources and encryption markers, and account for the evidence
  when sizing responses.
- MCP `search_entries` reports the original directory record behind each value, including
  inherited encryption for nested container searches and separate evidence for navigation.
- MCP get_record reports per-field origin and encryption markers for canonical Record JSON.
- MCP image previews report per-field encryption origin for their metadata and PNG. References
  locate the exact DDS header words and selected color and alpha mip spans, including split
  siblings and encrypted containing Entries.
- MCP `list_entries` reports the original folder spelling, directory paths behind counts
  and cursors, and physical Entry origins for each returned file.
- MCP Entity Loadout pages expose the original DataForge identity of the root and each attached Entity.
- The MCP Entity Loadout reports each port name's original Record field or XML attribute,
  including the winning override, on the page that contains the port.
- MCP material summaries include per-field source and encryption markers with original XML positions.
- MCP material pages report field-level source and encryption evidence for the selected model's
  material library, retaining original material positions across pages.
- MCP mesh pages report the original sources used by each vertex count at its page-local path.
- MCP node listings include per-field source and encryption markers for transforms, hierarchy and properties.
- MCP run_query reports per-field origins for Query cells, selected routes and evaluated selection inputs.
- Report the exact source of each MCP `read_entry_bytes` field and the decoded byte range.
- Report the original Archive inputs of each field returned by read_entry_text, including the selected UTF-8 bytes and CryXml field coordinates.
- MCP Record search reports source and encryption markers for each Record field and the search pagination.
- MCP referencing queries report original selected target Records and indexed incoming Reference occurrences.
- MCP: report original soundbank header, HIRC object and Event action origins in paged object listings.
- MCP soundbank WEM listings report per-field encryption and original BKHD, DIDX and WEM
  coordinates. Paging accounts for the complete provenance response.
- MCP WEM descriptions report per-field encryption origins for the selected audio metadata and
  the individual indexed locations. The location page budget includes the provenance response.
- Media exports commit shared source/use inventories and occurrence-scoped field origins as
  separate hashed streams, preserving existing payload bytes and budgets. Archive and Shader
  fields retain their actual metadata, payload and containing-Entry encryption domains;
  unmigrated profiles and historical missing origins remain explicit.
  Generation reuse validates the original byte domains and every addressed payload occurrence,
  keeping absent, malformed and unreadable source facts distinct.
- The Media Index binds `source.installation_flags` to the original Archive trailer byte
  independently of provider selection. Detached inputs keep unknown origin.
- Model JSON and MCP chunk pages trace the derived type name and file-local ordinal to the original chunk table and header.
- Report physical file-role inputs and the observed reader-use selectors for model chunks in CLI JSON and MCP.
- Model information in CLI JSON and MCP chunk pages includes the original table word and Archive
  Entry for each numeric chunk type ID. Unbound files have unknown source and encryption markers.
- `p4kx model glb` writes a byte-bound origin companion. For supported IVO geometry, it
  traces emitted index counts and observed sub-material selectors to their original words in
  the selected model file.

- `p4kx model info --json` identifies the original words for supported submesh material and index counts.
- The Model material reader can report original field sites and the inputs actually used for
  defaults, palette and stencil decisions during its existing parse. Borrowed observations retain
  original child positions without changing material values, limits or interruption behaviour;
  they carry no Archive or encryption authority.
- Automatic OpenEXR export from `p4kx texture png` writes a byte-bound source-origin companion
  for each image. JSON reports include the original DDS evidence for dimensions and output layout.
- Retain actual Archive and standalone-file input origins through nested Containers, DataForge reads
  and shared workers/caches. Source evidence survives Archive lifetime and cannot be rebound by equal
  paths or Entry indices; external file P4K history stays unknown. This supplies the context for the
  required per-data-value markers, whose complete output propagation remains in progress.
- Painted entity GLBs publish geometry and paint origins in the same receipt.
- Include per-field archive and XML provenance in Prefab JSON dumps, including instance selectors and composed transformations.
- Report original directory and per-field XML payload provenance in both JSON prefab lists.
- Raw BNK extraction writes a source-origin companion for each copied WEM or MIDI file,
  including prefetched media. JSON reports the digest of each published companion.
- Extraction and folder conversion publish digest-bound source companions for unchanged files,
  including original soundbanks, embedded media and audio fallbacks. Reports identify copied
  files and the companions published for them.
- Record exports can retain field-level source evidence for written JSON, NDJSON, XML and flat values. The evidence follows the original record, reference, localization and tag reads where available.
- DataForge queries can write a field-origin receipt for their published rows with `--origin-receipt` or send the evidence to a separate output for stdout queries.
- The Record preview and XML tab retain exact translation ranges and report incomplete evidence for missing keys in partially read language files.
- Screen listings trace each default loadout port name and target back to its original Entity Record.
- Screen listings trace direct nested canvas selection to the actual widget Reference.
- Export API: share exact field-addressed origin descriptions, explicit bounded metadata readers,
  original containing-source scopes and observed path-index inputs. Whole-Archive-file observations
  retain their own identity without tainting independently proved Entry origins.

- JSON output: preserve the full unsigned 64-bit range of source-subresource ordinals as
  canonical decimal strings without changing runtime coordinates or logical source-use identities.
- Shop kind and brand retain their original path and entity selectors, including per-value encryption evidence and explicit absence, conflict, and unreadable states.
- Export exact source evidence and encryption markers for the selected shop inventory and each
  item GUID, including repeated original JSON alternatives and verified empty lists.
- Shop Starmap GUID links carry the matching original Record, name, registry location and per-value encryption provenance.
- The standalone model GLB JSON report identifies original model and material library fields and records failed library attempts.
- The standalone model GLB JSON report includes the original source evidence for its unknown chunk fields.
- `texture merge` records the actual source and encryption state of the emitted DDS header and
  each mip surface in a digest-bound companion.
- TXTP selection provenance includes original child-list links on the rendered paths, including collapsed choices, sequences, blends, music segments and playlists.
- TXTP publishes byte-bound origin companions and reports per-code encryption provenance for original container transition modes and Blend curve counts.
- TXTP selection provenance records the original Event and Action fields on the rendered variants, with exact physical action positions and cross-bank sources.
- TXTP origin companions identify the original BNK fields for omitted loops, switch conditions, clip events and timing, automation, and music transitions.
- TXTP records the original choice type and each rendered child word for `select-first-alternative`, retaining distinct occurrences of duplicate IDs.
- TXTP reports separate byte-bound origins for WEM loop start and end, including the physical bank positions for embedded WEMs.
- The JSON output of `p4kx ui assets` reports per-field encryption origin from the original
  movie, with physical tag occurrences, winning declarations and actual decompression input.
- `p4kx ui extract` writes per-field source origins for its summary, PNGs, and shape JSON in
  a companion that binds the actual committed files and records the movie and used DDS inputs.
- Movie PNG and SVG renders publish a byte-bound origin companion and immediate source
  markers in their JSON summary.
- `ui screens --json` reports original DataForge sources for screen references,
  dimensions, authored asset paths and widget counts.
- Screen PNG and SVG renders include an origin companion for the actual inputs used.
  Their JSON summaries identify the separate sources of canvas dimensions and other fields.
- Shared source-use inventories retain the original byte-domain encryption classification as
  required `effectiveEncryption`, alongside each value's direct origin marker. Runtime handles
  and descriptions share that immutable fact; the `encryption` handle getter is an ordinary method.
- Standalone PCM and ADPCM WAV writes include a digest-bound companion with
  header, loop and sample origins.
- Wwise resolver JSON reports direct encryption markers and original bank byte ranges for resolved HIRC path steps.
- Add optional Blender collision helper meshes with physical NMC and CDF placement provenance.
- Export source-backed CDF bone attachment placements in rig space, with physical rig and bone identifiers and explicit unresolved states.
- Export original CDF skeleton and attachment declarations with physical target references, bone-relative offsets and exact field origins.
- Export physical NMC node words and model collision placement frames with exact parent chains, explicit unresolved frames and per-field origins.
- Export ordered model collision slots and source-frame geometry with exact original ranges, field origins and raw-byte retention.
- Export the original IVO skeleton chunks and bind poses with physical bone indices and per-field provenance.
- Media vehicle physics-grid paths link a uniquely selected model to its original collision
  tables, slots and model-space affine frames, with field-level source origins.
- Export original DataForge vehicle physics-grid references with physical Record and Components positions, target outcomes and per-field source provenance.
- Interior source export: retain authored SOC room geometry, scoped door and sensor links,
  class defaults, and positioned Mannequin fragment and loadout selectors. Blender packages
  can include the authored scene as an optional companion.
- Export original SOC light class defaults, `offState` and field-level inheritance with archive provenance.
- Player source reports preserve the selected ADB's ordered root options and link them to
  controller fragments and scopes when both authored inputs share one physical definition.
- Player source bundle: link positioned ADB animation declarations to candidate CAF and DBA
  clips through shared alias groups, with exact source origins and all physical alternatives.
- Export original Player animation flags and blend declarations with their timing values
  and same-layer XML order.
- Export Player rig clip candidates with original CAF image and DBA positions,
  including repeated matches and per-value archive provenance.
- Player source: `character source --bundle` writes one schema-backed source bundle
  for explicitly selected bodies, with shared motion, field origins and verified XML originals.
- Publish physical player weapon AttachDef records, ordered Loadout candidate links and exact tag occurrences in the owning ADB TagDef scopes.
- Character source export: inspect original default CHF ports, ordered player loadouts, and
  the Player actor's controller and third-person animation database declarations.
- Player source reports follow explicit nested animation databases and retain physical branch
  links, repeated tag selectors, and unresolved or cyclic edges.
- Apply original DDS transfer evidence to bulk texture PNGs and record per-value transfer origins beside image receipts.
- Record and apply exact source and output transfer for Media texture conversion while preserving linear alpha and data channels.
- Preserve known source transfer in standalone PNGs and previews, including exact origin receipts for CLI PNG files.
- Retain source DDS transfer declarations and their exact header origins in texture info, Media and Blender package metadata.
- Blender entity packages retain original material-effect declarations with their DataForge field
  origins even when there are no recognised Glow links. Recognised links expose the owner-bound
  model subsets and separate source evidence for model node names and material controls.
- Export authored emission and alpha coverage controls and render an explicit static emittance texture in supported Blender materials.
- Add opt-in Blender package DDS textures with verified original mip bytes, output digests and explicit PNG fallback reasons.
- Resolve a verified physical fallback for archive-backed model, Entity, Interior and Character GLB exports and their Blender packages, and report its original source separately from the authored library.
- Report authored DDS alpha association with exact source provenance in texture info, Media and Blender package metadata.
- Write a deterministic SHA-256 receipt with every Blender package and use it when validating a package without Blender.
- Blender Assembly packages retain authored Entity item types and subtypes with per-value DataForge provenance.
- Blender packages optionally retain verified BC3 DDNA normals and their separate BC4 smoothness as paired DDS assets with individual source and output evidence.
- Animation Media export retains both global animation images and projects the original CAF index records and loose Entry references with per-field origins.
- Animation Media export exposes the original CAF and DBA path CRC32 words in each global animation header.
- Animation Media export includes reconciled directional AIM path fields with their original positions and loose Entry lookups.
- Address the original directional orientation and polar-grid data from each proved pose index.
- Export positioned DirectionalBlends pose counts and exact packed array spans, including
  the original bytes of opaque trailing units.
- Export verified `DirectionalBlends.img` record lengths, physical path fields, stored path
  CRCs and exact ranges for opaque pose payloads through Animation Media.
- Global CAF index exports resolve the original DBA hash to physical archive candidates and corroborate exact clip references with actual metadata.
- Include the original binary SOC placement tables and per-field source provenance
  in the interior source export and the optional authored Blender companion.
- Publish the versioned Crafting quality formula and parity fixtures for catalog consumers.
- Export original Blueprint tier and recipe slot positions and per-mode weapon factory alpha, theoretical DPS and nominal projectile flight distance in catalog schema v3.
- Export authored global resource-network definitions, including power distribution defaults and
  ordered modifiers, with original field provenance in catalog schema v3.
- The catalog exports each turret's original health modifier reference and the linked or standalone damage movement curves.
- Catalog v3 and the typed location vocabulary query expose the authored resource-slot consumption flag with its original source and an explicit absent state for older layouts.
- Catalog definitions for mission location resource slots, including authored slot counts and Tag
  references with individual source markers.
- Export sourced GameMode radar options in Catalog v3, including the PTU field `allowFPSPingWave`.
- Catalog: expose the authored party-split flag on each original contract completion-tag result.
- Catalog: expose original procedural planet audio records, their individual RTPC controls and authored audio collections.
- Catalog v3 exports original particle libraries with field provenance and typed RainOcclusion states.
- Catalog progress separates DataForge validation, language reads and indexing, and provenance
  input initialization.
- Catalog exports can report preparation and writing phases on stderr with `--progress-phases`, including during redirected runs.
- Report the simultaneous logical size of catalog staging files and temporary publication after a successful export.
- On refusal, report technical field examples and group failed Entry operations on stderr.
- Catalog CLI: `--zstd-level` selects compression levels 1 to 22 for `.zst` output. The default
  remains 19.
- Catalog v3 exports the original manufacturer logos, references, short names and display features with per-value provenance.
- Stage complete interaction configuration rows as each Record is processed to reduce catalog export memory use.
- Catalog v3 retains each reached unresolved external container link with its original descriptor, Child position, ordered attributes, local and world pose, physical instance identity and source-backed target-candidate state.
- Query authored cargo loading times and commodity loading fees through the selective SDK with per-value encryption markers.
- Query jump drives, their flight-tuning Records, and quantum interdiction generators through the SDK with the same authored values and encryption markers as the Catalog.
- Catalog: export global cargo loading and unloading timings, cargo deck timing per SCU and
  automatic loading fees, including individual box-size values and source provenance.
- Catalog v3: expose sourced SCU capacity and its resolution status per Cargo Grid alongside
  its mining-only and visibility flags.
- CLI and Catalog: report authored general and VR client profile attributes with per-value
  source origins. ActionMap JSON also retains the authored UI description.
- Catalog: contract item rewards retain authored outcome flags, quantities, item and location
  references, and source evidence. Contract rows link to their original reward occurrences.
- Authored SOC scenes include physical RoomMapping and room connector sources, with ordered raw
  declarations, connector transforms and exact same-container entity links.
- Item definitions now export each authored purchase name with its own original source and available language forms.
- Export authored AutoSpawn override companions from SOCPAKs in the standalone SOC scene and optional package sidecar, with exact XML positions and per-value origins.
- Export authored Starmap parents alongside physical placement ancestry in the mining SDK.
- Include referenced ore and refined ResourceType names with the selective mining-location snapshot.
- The mining-location Rust SDK reads linked mining data from an Archive without building the
  complete Catalog. Mining elements and compositions retain their stored numeric representations
  and encryption markers in the SDK and Catalog v3. Full Catalogs include source references.
- Read canonical harvestable provider presets and their source-backed mining dependency
  selectors independently through the Catalog SDK.
- The SDK can return canonical contract summaries with blueprint and reputation rewards, giver,
  offer locations, sharing, authored location-query links and localized titles without building
  the original Generator arenas or publishing the property and NPC spawn text tables.
- Contract summaries also carry the canonical debug name, fixed payouts, cooldowns, buy-in,
  reacceptance, standing bounds, authored scoped reputation requirements and protected descriptions.
  The `notForRelease` and `workInProgress` flags use the same parent values as full contracts.
- Both summary queries have direct SDK entry points for an Archive or its decoded DataForge Entry.
- Visit authored Ship and Item ports and attachment constraints in one SDK traversal with their physical Record identities.
- The resolved loadout visitor accepts Ship roots and explicit batches of physical Record indices.
  Ship roots still include their mounted default equipment and nested ports.
- A selective mining SDK example measures cold and changed-build refreshes, warm cache
  reuse and retention after cancellation or a failed read.
- Add a synthetic selective-SDK consumer example covering Build and locale cache invalidation,
  joined mining references, and last-good state across cancellation or refused publication.
- Query original actor recoil configurations and modifiers through the Rust SDK by physical
  Record index, GUID or family, including their ordered setups, fields and encryption markers.
- The Equipment SDK can read canonical ammunition definitions by physical Record or GUID with
  localized names and field encryption markers.
- SDK: read local contract-generator settings and authored scenario requirements by physical Generator.
- Read canonical blueprint categories by GUID or physical Record index directly from the Rust SDK.
- Read canonical Blueprint reward occurrences through a separate typed SDK survey with explicit
  source-owner or physical-target selection, per-value encryption markers, exact chance storage and separate
  source/dependency coverage. Preserve physical aliases and occurrence order without preparing
  a complete Catalog or retaining every source tree.
- Query complete physical Blueprint definitions, tiers and presentation through the typed SDK, including original arenas, stable recipe positions, modifiers, research, texts and per-value encryption markers.
- Preserve physical GUID duplicates and report owner/global/category/demanded-dismantle coverage separately, without a complete Catalog or crafting scan.
- Stream original item bounds, attachment constraints, and item ports through owner-scoped SDK callbacks.
- The SDK retrieves canonical Mission Broker Entry definitions by physical Record
  with their authored source arena, encryption markers and flow and property links.
- The Equipment SDK can query one physical owner's Cargo Grid, item storage and reached inventory
  configuration with canonical capacity and encryption markers.
- Query canonical cargo manifest definitions and encryption markers through the SDK by physical
  Record index, GUID or the full manifest family.
- The SDK provides the Catalog's language selection and translation fallback policy without
  opening an Archive.
- Read canonical blueprint category lists through the Rust SDK by GUID, physical Record index
  or the complete category-list dataset. The result includes per-field encryption markers.
- Query typed client-profile defaults by profile role with original XML positions and encryption markers.
- Query original climate assets and their declared dependencies through the SDK.
- Added selective Commodity definitions and presentations to the Catalog SDK, with physical Record selection and per-value encryption markers.
- The Rust SDK can visit all Shop rows in canonical key order. The visitor
  shares registry, inventory and location reads and reports scoped coverage.
- Selectively query damage resistance macros, global mining-laser parameters, turret health
  modifiers and consumable types and subtypes from the Rust SDK, with typed original fields and
  per-value encryption markers.
- Query selected canonical Contract Generator source definitions through the SDK and traverse their complete typed source arenas with per-value encryption markers and explicit projection coverage.
- Look up authored contract location queries by physical mission owner and canonical content GUID, with original occurrence positions, source markers and scoped diagnostics.
- Query physical contract scenario progressions through the SDK with original reward slots,
  faction reputation links, completion settings and per-value encryption markers.
- Query authored contract scope labels and icon locators through the SDK with per-value
  encryption markers and read coverage.
- Query canonical Contract Template context and its encryption markers by physical Record, with reached Tag ancestry, protected text links, and read coverage.
- The SDK returns canonical Contract Template definitions by physical Record
  with their original source arena and links to mission flows and properties.
- SDK: query canonical contracts by Generator GUID or physical Record without building a complete
  Catalog. Queries retain outside-root intro, reward, property-set and duplicate-selection
  dependencies, per-value encryption markers, explicit coverage gaps and all nested dependency values.
- SDK: query one logical parent or sub-contract by its exact identity, preserving global duplicate and
  whole-owner failure rules without building the complete Catalog.
- The selective projectile ammunition SDK query includes the original countermeasure emitter
  rows, their physical container and ammunition links, and per-value encryption markers.
- Query individual generic dismantle processes with their original efficiency, duration parts, conversion evidence and authored members through the catalog SDK.
- The Catalog SDK can query authored Entity animation controllers and Mannequin database locators by physical owner, including per-value encryption markers.
- Query original Entity tag declarations through the Catalog SDK by GUID or
  physical Record index, with encryption markers.
- SDK: query complete canonical Item definitions, attachment constraints and bounds by family,
  GUID or physical Record without building a Catalog or resolving loadouts. Typed original values,
  exact numbers, repeated component positions, text domains and per-value encryption markers remain available.
- Query all authored facilities on a physical Entity Record through the SDK, including Cargo Grid capacities with their original storage, inventory links and encryption markers.
- Read canonical room coverage for one physical Ship through the SDK, including original attached paths, class dependencies and encryption markers.
- Select original Faction rules, legal flags and ordered relationship slots through the SDK,
  including their public names, protected descriptions and per-value encryption markers.
- SDK: query original sandbox triggers by their physical faction reputation record.
- Query flight controller, IFCS and thruster configuration from the Rust SDK by physical
  Record or GUID. Preserve repeated original slots, typed values and per-value encryption markers.
- Catalog SDK: query original fuel tanks, fuel intakes and resource containers by physical
  owner, with original units, links and encryption markers.
- Read canonical gameplay properties through the Rust SDK by GUID or physical Record index,
  with selectable localization and encryption markers.
- Query original geology assets and creatures with their declared source references through the SDK.
- Query original geology sets and texture-set definitions through the SDK.
- SDK: query authored hacking chips and hackable-device configurations by physical Record.
  The typed results preserve ordered chip modifiers, device audio settings and per-value encryption markers.
- The SDK can query installed Flight Controller, IFCS and Thruster configurations for one physical vehicle loadout, with physical attachment and Record identities and encryption markers.
- Visit installed flight configurations for every physical Ship through the Rust SDK.
  Each callback retains ordered placements, encryption markers and Loadout coverage.
- Visit authored interaction components in physical Record order with one owner and its encryption markers per SDK callback.
- The SDK reads canonical interaction components by physical Entity Record,
  including authored Tag references and localized display names.
- Query interior Facility placements for one physical Ship through the SDK,
  with original SOC positions, configuration links and model transforms.
- Visit interior Facility placements and room coverage for all Ships with one
  borrowed Ship snapshot per callback.
- Interior room coverage retains the original sourced filename and physical room occurrence even when no readable Archive locator was declared.
- Read canonical Item and Vehicle inventory configurations by physical owner through the SDK, with original container References and their encryption markers.
- Catalog SDK: Query original inventory containers by GUID or physical Record index, with
  authored dimensions, compatible item filters, storage policies and encryption markers.
- The Catalog SDK can now query original item Health, degradation and distortion components with their physical positions and per-value encryption markers.
- Query authored item ports through the Catalog SDK with physical positions and encryption markers.
- Query item recovery economy, overrides and policies through the SDK.
- Query the canonical Item header, first physical component positions, class
  and playability through the Equipment SDK with per-value encryption markers and scoped coverage.
- The Catalog SDK can now query original jump-point components, global jump configurations and jump-drive tunnel-force definitions with physical identities and encryption markers.
- Catalog SDK: Query original infractions, infraction sets, jurisdictions and security network
  manifests by GUID or physical Record index, with referenced text and per-value encryption markers.
- The Catalog SDK can visit resolved Loadouts one physical owner at a time with physical owner identity, encryption markers and dependency diagnostics.
- Catalog and Equipment SDK Loadouts carry the original physical Record index with its immediate
  source and encryption marker.
- Query resolved Ship and Item Loadouts through the Equipment SDK, with physical root selection,
  ordered port occurrences, original configuration links and explicit dependency coverage.
- The Catalog SDK reads localization Entry metadata and field origins directly from the Archive.
- Catalog SDK: read typed location occurrences by physical system root or exact Child route, including
  authored class names and same-container context and entity references.
- Add selective SDK reads for canonical location classes, functions, sizes, resource slots and their authored registries.
- Read one canonical Loot container row by its original system Entry and row key, with its physical EntXML author and encryption markers.
- Query original Loot entity-container documents by physical Archive and nested Entry indices, with scoped reachability and encryption markers.
- Query authored loot-generation components by physical owner from the SDK, with original values and per-value encryption markers.
- SDK: query the canonical ammunition container and binding reached through a weapon's primary magazine.
- The Catalog SDK can visit primary weapon magazine resolutions by admitted physical Item,
  GUID or Record index. Each callback retains the canonical route, encryption markers
  and scoped coverage, with cancellation and caller-error propagation.
- Query canonical manufacturer definitions and their public names and protected game texts from the SDK by GUID or physical Record.
- Query original medical item tier definitions through the Catalog SDK by GUID or
  physical Record index, with encryption markers.
- Query original mining lasers, attachable modifiers and consumables from the Catalog SDK by physical owner or GUID.
- Select mineable elements, mineable compositions and full resource definitions by All, GUID or
  physical Record. The SDK returns result-local text tables and per-value encryption markers.
- Immutable views of all existing resource density, cargo, property and crafting-quality values; demanded ResourceTypeGroup membership coverage remains separate from selected-owner coverage.
- The Catalog SDK can query authored mission board providers individually, including career faction slots and encryption markers.
- Query canonical mission Broker context and original source values, including the exact physical reputation Reward and its encryption marker, without preparing a full Catalog.
- Catalog SDK: query authored mission scenarios, module declarations and mission items by physical
  Record identity, with original fields, references and item text variants.
- The SDK returns canonical mission flows and their trigger and field links with
  each selected Contract Template or Mission Broker Entry.
- Query individual mission locality definitions and their original location slots through the catalog SDK.
- Query mission location templates, tag terms and their protected names through the SDK.
- Expose complete immutable typed access to the existing Catalog v3 mission-location configuration,
  classification, module inputs, spawn inventories and encryption markers through the selective SDK.
- The Catalog SDK visits typed contract templates and mission broker definitions one original
  Record at a time, with physical identity, encryption markers, selection coverage and cancellation.
- Add SDK queries for original mission property declarations and their owning source arenas.
- The Catalog SDK can now query authored NPC archetypes, class pools, automatic spawns, spawn sets and encounter indices with per-value encryption markers and physical Record selection.
- The Catalog SDK can now query original EMP, explosive and missile components and standalone explosion definitions with per-value encryption markers.
- Query the catalog's ship compatibility for one Paint directly from the Archive. Select an exact physical Record or request a GUID with explicit ambiguity and source coverage. Fitting Ship Record indices preserve the order of the catalog Ship GUIDs.
- Query original particle libraries through the Rust SDK by physical Archive Entry, with typed
  rain occlusion, ordered XML fields, encryption markers and scoped read coverage.
- Select original procedural planet audio settings and authored real-time controls through
  the SDK with per-value encryption markers.
- The Equipment SDK can resolve the canonical projectile ammunition routes of one physical
  Item and read the exact Ammo definitions selected by those routes.
- Added a selective quality quantization resource membership query with canonical alias selection, physical Record selection and per-value encryption markers.
- SDK: query complete canonical quality distribution, location-override and quantization
  definitions by family, GUID or physical Record index without creating a Catalog or reading
  inverse ResourceType dependencies. Immutable values retain original numeric precision,
  nullable slots, reference states and per-value encryption markers.
- Reuse one decoded and parsed DataForge across independent Catalog SDK queries with a stable
  Build, selected language policy and per-value encryption markers.
- SDK: query authored GameMode radar options by physical Record, with typed flags, original
  states, and per-value encryption markers.
- Export original shared device radar parameters and provide a scoped SDK query for their physical definitions.
- SDK: look up authored reputation contexts, perk lists and standalone triggers individually.
- Query original reputation reward amounts by GUID or physical Record index using the SDK.
- Query faction reputation, reputation scopes and standings with original links and protected text through the SDK.
- Read complete original reputation presentation, relations, standing maps, progression,
  Blackboard values and retained field arenas through immutable typed Catalog SDK views.
- Query canonical physical resource group definitions and every original membership slot through the typed SDK without building a Catalog.
- Query parent projections separately through the shared canonical first-parent interpreter, preserving physical aliases, source knowledge and explicit group-family dependency coverage without resource, world or locale payload reads.
- SDK: query original global power and resource-network definitions by physical Record, with
  ordered modifiers, distribution defaults and per-value encryption markers.
- Query authored game-mode resource-network flags and ship destruction parameters through the SDK
  with per-value encryption markers and scoped read coverage.
- Catalog SDK: query original resource components and power and heat connections by physical
  owner, with encryption markers for individual values.
- The SDK can query original resource-network links, vehicle room declarations, and item room
  declarations with per-value encryption markers.
- The Equipment SDK reads three canonical resource topology placement tables for a physical Ship
  Record, with its resolved Loadout, typed dependency coverage and encryption markers.
- Query canonical Ship source fields and resolved mass, mass basis and hull health directly
  through the Equipment SDK, with physical selection, encryption markers, text resolvers
  and separate dependency coverage.
- SDK: query curated ship store mappings and the facility placements in one
  physical ship loadout, with selection coverage and encryption markers
  for each placement.
- Query original shield generator and quantum drive configurations by physical Item through the selective SDK.
- Query physical shop registry nodes through the SDK with catalog fields, classification,
  inventory and Starmap location evidence. A batch shares one location survey.
  Each row retains its encryption markers.
- The SDK retrieves offline shop inventory resolution by shop key or for all
  admitted shops, with physical candidates, ambiguity and per-value encryption markers.
- Read offline shop inventory definitions and their encryption markers through the Catalog SDK.
- The Catalog SDK can now select original soil and soil texture-set definitions with encryption markers and separate owner and target coverage.
- Inspect original physical-source kinds, ancestry, encryption declarations and retained file
  facts directly through immutable Rust SDK views without a JSON conversion.
- The Starmap SDK reads container instances and unresolved container links for a selected system
  root or exact occurrence, with encryption markers and scoped coverage.
- The Catalog SDK can now query authored Starmap types, presets, and amenities individually with encryption markers and selected localization.
- The Catalog SDK can now query original PU starmap object definitions, including per-field encryption markers, protected name references and authored settings.
- Query one physical Starmap Record for its canonical placement and encryption markers.
- Visit canonical Item rows in GUID and physical Record order with scoped coverage, variant choices and per-value encryption markers. The reader releases projected Items as they are consumed.
- Full Catalog source inventories support visiting each original use while keeping packed
  observations compact in memory.
- Visit matching Player weapon-animation candidates in canonical order across a selected group of physical Items without retaining the resulting table.
- The SDK retrieves the canonical slot-preset view of selected
  sub-harvestable configurations and reports unavailable dependencies.
- SDK: query original Tag definitions and TagDatabase root arrays by physical Record identity.
- SDK: query selected canonical Tag paths with graph coverage and encryption markers.
- Expose canonical ship, NPC and entity spawn pools and location queries through the selective contract-template and mission-broker SDK queries, including their result-local texts and encryption markers.
- The Catalog SDK can now query original ecosystems and terrain shading classes with per-field encryption markers and texture directory links.
- SDK: query original turret health References by physical Entity and Components ordinal.
  The original Reference states and physical definition targets retain per-value encryption markers.
- Assembly API: opted-in vehicle reads retain original XML membership and selection evidence for
  aggregate calculations, with separate coordinate availability and read or application status.
- Query original vehicle armor by physical owner through the Catalog SDK.
- Query one physical Item's original Player weapon animation candidates with typed option evidence,
  encryption markers and explicit weapon and Player graph coverage.
- Query the original Player Mannequin graph through the Rust SDK, including physical controller,
  database, tag, branch and fragment references with per-value encryption markers.
- The Equipment SDK can project the canonical combat modes of one physical Item with their
  nominal values, encryption markers and reached Ammo dependencies.
- The Equipment SDK can read the Catalog's primary weapon magazine resolution for one physical Item,
  with physical container and linked target identities and encryption markers.
- The Rust Catalog SDK streams authored weapon and ammunition sources by all owners,
  GUID or physical Record index with encryption markers and aggregate coverage.
- The SDK reads original weapon procedural animation setups and clip definitions
  by physical Record or GUID, with canonical source fields and encryption markers.
- The Catalog SDK can visit projectile ammunition, countermeasure emitters and weapon combat
  bases incrementally by admitted physical Item, GUID or Record index. Each callback
  retains the canonical projected values, dependency coverage and selected source detail.
- The Equipment SDK exposes original weapon recoil links and reads their canonical definitions by
  physical Record or GUID with exact fields and encryption markers.
- The Equipment SDK can read the authored weapon actions, ammunition containers and magazine slot
  bindings of one physical Item with their encryption markers.
- Query suit armor, clothing and item radar from the Catalog SDK with original physical positions and per-value encryption markers.
- Catalog SDK: query original planet resource definitions by physical Entry, Archive path
  or authored GUID with tint palette links and per-value encryption markers.
- Catalog v3 and the Rust SDK expose location entity declarations with ordered tags,
  resource-slot links, delivery descriptions, and source bindings for hauling targets.
- Catalog v3 and the Rust SDK expose authored lens flare libraries with finite typed
  parameters, retained original markup, and source-bound texture directory links.
- Audio-control export: typed radar zoom, category and sound-event declarations
  with original syntax, physical order and field-level source evidence.
- Export radar audio configuration and sound-event slot encryption markers in Catalog v3 and the selective SDK. Full Catalogs retain source references.
- Character packages record the per-field source uses for rigid worn mounts and bind those uses
  to the exact GLB. The importer validates the attachment and transform addresses.
- Armour GLB exports record the authored port fields and observed model inputs for rigid worn
  mounts in a digest-bound provenance companion.
- Added `p4kx catalog basetool <archive> --out <file.json.zst>` and the Rust SDK's
  `write_basetool_catalog_file` for the fixed Basetool selection. Format v1 keeps
  canonical v3 record identities, English and German text and per-value encryption
  markers. Publication verifies the selected dependencies and enforces separate
  compressed and decoded size limits. Affected Ship cells and Loadout port lists
  identify verified absent vehicle implementation and modification files. Ship
  cells retain their canonical state, value and encryption marker. Loadout
  ports retain verified unknown-class, dangling-reference and cycle diagnostics
  with the original target data. Verified empty Shop inventory files retain
  their original absent document state. A complete Shop survey retains
  canonical unscanned resolutions with a diagnostic when it observes no
  matching inventory declaration. Jump tables retain unavailable coverage and
  verified rows when the only gap is a proven missing container target. Both
  tables report the number of those missing target occurrences.
  Blueprint presentation rows retain a verified missing product target as a
  diagnostic with the original GUID and encryption marker.
  Contract and mission title rows retain a verified missing Template target
  with its original GUID and encryption marker when it is the only failed
  title selector. Unreadable sharing and legality choices retain the same
  diagnostic when that original Template target is their sole failed selector.
- Retain original Loot Table and Archetype weights, duplicate limits, and source positions in Catalog v3 and scoped SDK queries.
- Add source-backed Subsumption event declarations to Catalog v3 and a direct SDK query by archive path, physical entry index, or authored event ID.
- Catalog v3 and the scoped Starmap SDK expose authored location physics grids,
  their original descriptor coordinates and voxel archive references.
- Include ATLS, ATLS GEO, ATLS IKTI, ATLS IKTI GEO, ATLS IKTI Akuma, ATLS IKTI Rad and
  the three ATLS GEO Collector owners in the vehicle Catalog, CLI and Rust SDK with
  original Actor and driver-seat evidence.
- Retain the exosuits' original attachment names and manufacturer references in the Catalog
  and Rust SDK.
- Include the dated, reviewed RSI Store pledges in Catalog v3 and the Rust SDK with
  their public production status and source scope.
- The SDK visits canonical Item definitions one physical Record at a time and can
  limit one visit to the Item Records selected by resolved Loadouts.
- The item catalogue and SDK expose a localized short name alongside the full name.
  Both v3 exports use the public-name registry for the key and available translations.
- Both v3 item exports report default mount editability, including missing flags,
  swap-only conditions and counts for each physical vehicle.
- Read required and excluded completion tags together in detailed and compact
  contracts. Follow hauling alternatives and their localized display names.
- Inspect ordered power pools, navigation volumes, harvest placements,
  material surfaces and particle textures through selective readers.
- Read shared screen rules with `ui style` and see which broken brand
  references affect a rendered screen.
- Rust callers can reuse a localization index across keys and inspect the requested
  language, fallback and source markers with the same lookup rules as `loc get`.
- Query potential contracts for each mission board. Inspect the handler's release flags,
  rank and sharing conditions, template preview, calculated rewards and location overrides.
- Follow placed locations to navigation points. Read item mass, capacity, storage
  constraints and tag ancestry together. Find installed and room-mounted ship facilities.
- Inspect vehicle suspension, damping and gears by variant. Read screen bindings and
  styles without applying display thresholds to the underlying values.
- Read ordered mineable break overrides and replacement references with
  `with_mineable_breakables`. Inspect carryable state and interaction links,
  headwear hair tags and facial hair masks through the existing equipment rows.
- Read SOC radius, attachment type and target, and local parent offsets on
  `SocEntity`. These attributes preserve the source placement.
- Catalog queries expose Arena Commander spawn loadout rules and ordered presets through the SDK
  and `p4kx catalog spawn-loadout-presets`, including localized labels and icon references.
- The VerseKit integration guide in `docs/versekit-integration.md` maps companion features to
  selective SDK queries, explains shared storage evidence and lists cache migration checks.
- The Starmap SDK reads location inventory registrations, their flags, container settings
  references and explicit inventory redirects without building a catalog. Ordered slots retain
  duplicate places, reference resolution and encryption markers.
- The SDK exposes `LoadoutPort::mount_flags()` for per-slot editability and the separate
  swap-only condition. It uses the catalog counting rules and preserves the original flag
  state and encryption marker. Use `visit_items_with_default_mounts` to include counts,
  vehicle breakdowns and individual placements from a fleet survey. The ordinary
  `visit_items` query keeps its narrower scope.
- The SDK can visit all physical mission location queries or a sequence of
  selected owners, sharing tag ancestry while retaining each owner's original
  occurrences, markers, coverage and failures.
- Use `read_loot_containers` on an Archive, Catalog session or parsed view to
  list the complete Loot container scope in one traversal. Check
  `coverage.is_complete()` before treating a missing key as absent. The
  existing single-container lookup remains available.
- Read placements for several Starmap objects in one traversal with
  `read_starmap_object_placements`. Use `visit_location_placements` to process
  repeated location occurrences in order and collect their distinct physics
  grids. Both queries expose coverage and preserve physical identities.
- Single-root location and container queries count verified missing targets.
  The `traversal` status distinguishes complete coverage, proven absences
  and uncertain outcomes. Use `is_complete()` for the strict absence check.
- The Rust SDK reports `LoadoutVisitSummary::owners_with_incomplete_dependencies`
  after serial and parallel visits. It counts each affected physical owner once,
  including owners without a Loadout row.
- The Rust SDK can match contract prerequisites against one reusable reputation index.
  The lookup preserves every selected physical match and the original layer and exclusion.
- The Rust SDK can prepare Loadouts in parallel with `visit_loadout_owners_parallel`.
  Callers bound the number of owners in flight and receive ordered callbacks on their own thread.
- Catalog and SDK expose authored augmented-reality marker grouping and the mission
  board display limit. Compact contract summaries resolve authored item rewards
  in their own snapshot.
- Blueprint pools expose authored name keys and the name-selection flag. SDK callers
  can request translations in the session's configured languages.

### Changed

- P4KX catalog: a contract location query with a condition of a struct the catalog does not
  know now fails its Record, as the organisation and mission item values already did. The condition
  `other` stays in the schema as deprecated and is never written (ADR-0326).
- Flatpak: require host Documents-portal API 5 with authenticated host-path lookup before normal
  CLI, GUI or MCP startup. Help and version remain available when the prerequisite is missing.
- Explain Wine, Proton and other Linux channel discovery in the CLI help and installation guide.
- Link the Linux package, upgrade and profile guides directly from the installation help.
- Builds, test archive producers and consumers, packages and SBOM jobs use the repository's exact
  Rust and cargo-nextest pins and verify their reported versions.
- Read magazine and ammunition declarations directly during Catalog generation without building legacy item stat blocks.
- Catalog v3 Item and Ship variant decisions identify the exact original base Record and keep
  their comparison sources. Output filtering preserves the full Build's grouping. The canonical
  Item and Ship SDK queries return the same variant decisions and encryption markers.
- Publish item equipment facts through the canonical catalog v3 tables. The compact private inputs for variant grouping retain their original meaning.
- The catalog uses schema version 3 and its generated schema describes serialized nullable fields
  consistently, including tagged payloads. Consumers must support version 3 before importing it.
- Catalog schema v3 exports each physical quantum drive with separate standard, spline, thermal
  and boost configurations, exact source values and field-level provenance.
- Export complete Blueprint Records in schema v3 with separate tier and first-tier ingredient links,
  per-datum provenance, and explicit Research states and declared bases. Deep recipes retain their
  full selection chains. The Rust crafting reader exposes flat per-tier cost indexes.
- Contract faction and giver names use protected references with the original faction display-name
  evidence. A missing name retains the selected faction link.
- Contract pickup and offered locations use the protected name and provenance of their canonical
  starmap object. An unresolved offered location retains its original reference.
- Contract mission types reuse the protected reference and original field evidence of the selected
  MissionType Record, including when that definition is outside the Filter.
- Contract giver labels use protected text references and carry the original Contractor parameter
  and the selection evidence from the contract layers.
- Generator `aiName` mission properties expose authored names as protected text references with original field provenance.
- Investigation clue objectives and cause-of-death text use protected references with their exact
  original Locale tokens and source field provenance.
- Investigation suspect and corpse names include protected game-text references with field provenance and retain the original name tokens and target reference.
- Catalog v3 Item projections join their physical definitions by sourced Record index. Item names,
  descriptions and display types use canonical text references with the original slot, available
  languages and per-value source evidence.
- Read and index complete localisation files by default. Library callers can set per-file
  source-byte, decoded-byte and distinct-key budgets.
- Mission location template names use protected text references for each original string variant, including all available source and display forms.
- Catalog v3 mining composition and refining process labels reference protected canonical text.
  The references retain the authored key, available language forms and per-value source evidence.
- Generator mission-property options use protected display text references for every available catalog
  language. They retain their original `textId` tokens and exact display-reference source evidence.

- Several ambiguous mission-property sets from the same Generator are reported as distinct failed
  projections. A diagnostic export retains its unambiguous sets.
- Mission type names use protected text references with independent source and display forms in all available languages.
- Publish embedded NPC spawn name slots as protected Catalog v3 text references with exact field provenance and all installed translations.
- Reuse the prepared language forms when an authored text key recurs while counting and sourcing each use.
- Ship and ground-vehicle names, roles and careers use sourced public text references. Their descriptions use protected game-text references. Each shared text row carries the source and display forms in all available languages.
- Model export verification checks one synthetic model across Media and native Blender 5.3,
  including its distinct level-of-detail skeletons, bind poses, material assignments,
  source vertex order and fallback to base geometry.
- TXTP reports omitted music transition scheduling flags in JSON and file headers with exact original field evidence.
- Resolve Wwise triggers iteratively without fixed path, action-chain, child or visit quotas. CLI and MCP offer an explicit per-trigger visit budget, and cancelled resolution stops before audio publication.
- Media export reuses each ATL target declaration's origin across repeated matches.
- Media export batches provenance JSONL writes per line, using bounded blocks
  for longer lines.
- Media export releases mutable source indexes before writing the final provenance inventories.
- Media source locations reuse text already stored in their full source-use references.
- Media exports store repeated ATL directory source evidence once and retain each field’s encryption and completeness markers.
- Native Windows/Linux AMD64/ARM64 builds, tests and package names share one target contract;
  test archives carry validated source, tool and binary identities, and release assembly requires
  the complete package, SBOM and native runtime matrix.
- Optional update hints select a compatible package for the running binary and distribution
  format, retaining the Release page when identity or asset metadata cannot establish a match.
- Third-party licence notices include dependencies for every native release target.
- An explicit absolute `P4KX_FOLDERS_ROOT` isolates profile, cache and data folders on every
  platform; native window and package verification uses it to protect the user's real profile.
- The native platform contract includes Apple Silicon on macOS 26 and later. The ARM64 DMG
  contains the CLI, GUI and MCP, with native bundle, Metal and signed-package checks.
- The CLI and MCP offer an explicit update check alongside the GUI setting.
- The Archive menu and Query editor show Command shortcuts on macOS.
- Preserve native MSI preparation and parent-control evidence before installer work, and add a separate native dynamic parent/Portal cancellation experiment with independently verified partial feedback. Diagnostic probes do not replace MSI lifecycle acceptance.
- Native Windows MSI release checks retain bounded, streamed phase diagnostics and preserve
  original errors and required cleanup when diagnostic persistence fails. An unconfirmed
  worker completion remains a failed release check.

- Windows release runs retain separate Cargo build diagnostics and installer client
  process samples. The release summary links observations by native target and attempt.
- Windows package verification: bound the installer step by the existing job deadline and
  retain its prepared allowance separately from worker diagnostics. Check native AMD64/ARM64
  timeout feedback with downloaded, source-bound artifacts and strict UTF-8 validation.
- Wwise event and trigger resolution queries and BNK WEM and object listings use encryption
  markers by default. Use `--provenance full` to include detailed source evidence.
- Catalog: mission brokers retain all original fields in one physical source arena. Flow,
  property and contextual rows use typed links, and diagnostic output keeps readable Broker
  facts when a required interpretation fails.
- Catalog v3 separates component facts, preserves exact numbers and records encryption
  markers per value. Public names and protected texts have separate translation tables.
- Catalog v3 uses one shared typed original-value contract and dataforgeValue coordinates for
  physical owned occurrences. Field names retain their own payload provenance.
- Catalog exports default to the versioned marker document. Public Catalog SDK queries return
  source states, values and `containsEncryptedSource` with an empty source inventory. Protected
  game text and schema-marked game media keep their classifications. A Full Catalog export
  supplies `sourceUsesRefs`, `sourceSetComplete` and detailed v3 source evidence.
- Comparison JSON and saved comparison reports use encryption markers by default. Use
  `--provenance full` for detailed contributors. The version 1 comparison and schema drift
  report schemas accept both profiles. The comparison schema also accepts Records without an
  authored tag.
- DataForge info, field statistics, reference and tag queries show encryption markers by
  default. Use `--provenance full` for exact sources and field references. Raw DataForge
  Query results still publish a detailed companion when explicitly requested.
- The desktop theme gives panels, tiles and controls distinct surfaces and corner radii. Table hover, selection and keyboard focus use dedicated visual states.
- Update the desktop UI to egui 0.38.0 and preserve the compact spacing of its tables.
- Resolve every admitted Loadout port in authored order. The Rust API removes
  `MAX_LOADOUT_PORTS` and `LoadoutError::TooManyPorts`, and Loadout results no longer emit
  `too_many_ports`.
- Catalog schema v3 stores Contract Template source occurrences once in a flat physical owner
  inventory, with direct per-datum provenance and separate typed Flow, property and context
  links. Readable unsupported Flow data remains available in diagnostic exports while
  required interpretation failures still refuse normal publication.
- Linux release verification checks in-place deb and Flatpak upgrades, removal, and profile preservation on native AMD64 and ARM64.
- Tagged releases require completed VirusTotal reports for the exact bytes of all twelve native packages.
- Catalog schema v3 moves ResourceGroups into canonical definition, authored membership and
  first-parent projection tables. Every direct, nested, localized and derived value carries its
  exact source origin; duplicate physical definitions and original ordered graph occurrences
  remain available without a parallel flat group payload.
- Replace the legacy mining-global and refining root arrays with canonical v3 tables under
  `configurations.miningGlobal` and `definitions.refiningProcesses`, preserving complete original
  owner arenas, every existing numeric field, exact numeric widths/bits, text domains and per-datum
  provenance. Missing, null and unsupported values keep distinct states. For example, check
  `state` before reading `value` in `configurations.miningGlobal.rows[].compositionMassMultiplier`.
- Add direct typed SDK queries for selected mining globals and refining processes, including GUID
  aliases and physical Record selection, without building a Catalog or reading Resource/world
  bodies. Refining retains requested protected text translations and per-value encryption markers.
- Audio Info JSON exposes individual origin evidence for WEM values and for the sound name.
- Ogg summary JSON exposes original source evidence for the sound name, channels and sample rate.
- WAV summary JSON exposes original source evidence for the sound name, channels and sample rate.
- Catalog schema 3 exports blueprint categories as physical definitions with all eight sourced
  Record header fields in definitions.blueprintCategories. It preserves equal-GUID Records,
  replaces the flat list, removes the fabricated category name, and reports unexpected authored
  body fields as incomplete source coverage.
- Media verifies buffered provenance rows without allocating a separate line. Larger rows retain streaming verification.
- Catalog v3 exposes cargo manifests in `definitions.cargoManifests` with physical Record
  identities, exact stored values and per-value source origins.
- The `p4kx ships` JSON and NDJSON exports include source evidence for Record identity, vehicle kind, playability, size, mass, hull health, part counts, individual damage thresholds and cargo totals.
- Commodity data now uses canonical schema-3 definitions and explicitly derived presentation rows,
  with direct origin on identities, text references, links, choices and authored list members. The
  old root Commodity wire view is removed. Existing GUID identity, first-resource/group selection,
  text precedence, finite density units and resource-only fallback semantics are preserved.
- Catalog v3 retains each physical ContractGenerator Record and joins logical contract and
  sub-contract rows to their original occurrences. Title and description projections carry
  exact field and language origins through layered selection and nested token expansion.
- Catalog v3 carries per-value source state and Archive encryption provenance for contract run
  time and buy-in. Sub contracts retain the original parent results evidence.
- Catalog v3 carries source state and per-value Archive encryption provenance for contract
  cooldowns, their individual layers and the nearest layer summary.
- Coverage JSON includes original source evidence for sample Record paths and failed Entry paths.
- DataForge info JSON reports the origins of its header fields and the selected input name.
  Archive Entry names use directory metadata and header values use the payload.
- Export physical dismantle processes under `definitions.dismantleProcesses` with exact numeric source values and provenance for the derived whole-second duration.
- Catalog v3 records source evidence for each stored contract payout and its selection.
  Reward amounts and maxima use exact signed decimal strings.
- Catalog schema 3 retains immediate original-source cells on failed Record identities and diagnostic Record subjects, with shared immutable text storage and context-bound borrowed Health views.
- Catalog v3 records source evidence for authored intro prerequisites and their grant lists.
  Grant IDs retain the original intro occurrences and successful results that supply them.
- Catalog v3 records the origin of each selected contract fact and its layer, including the
  actual Template fields used when a contract falls back to Template defaults.
- The resolved Loadout SDK and Catalog v3 preserve authored port display name keys, including empty
  and placeholder values. Full Catalog documents identify the source of each key.
- Catalog v3 and the resolved Loadout SDK carry encryption markers for the original owning GUID and
  the Ship or Item selection. Catalog consumers read their join keys from `entityGuid.value` and
  `entityKind.value`.
- The resolved Loadout SDK reports separate encryption markers for port flags, offered tags and
  required tags. Full Catalog documents retain the original evidence for each.
- Catalog v3 and the Rust SDK retain encryption markers and interpretation states for minimum and
  maximum Loadout item-port sizes.
- Preserve the authored tag slots and per-path encryption markers of mission location templates in the Catalog and SDK. Full Catalogs identify the source of each path.
- Source loot container entity counts from verified SOC files and directory
  membership. Preserve known zero, verified absence and unreadable input as
  distinct states.
- Catalog v3 Loot placements expose separate source fields for the selected configuration GUID and
  container path, including encryption origin and verified path lookup evidence.
- Catalog v3 Loot placements include per-field origin for the system folder from the selected
  physical Archive directory entry.
- Catalog v3 Loot placements include the per-field source of the selected Starmap parent and
  mining-claim marker decisions along its actual ancestor chain.
- Loot tag GUIDs retain the first original TagId attribute. Counts cite the verified SOC survey and distinguish verified empty, missing and unreadable results.
- Catalog v3 emits canonical Manufacturer definitions with directly sourced headers, Code and
  Localization states, public-name/protected-description references and per-field encryption
  origin. Authored empty Locale keys are retained; item/ship joins use actual emitted definitions.
- Media Archive-root installation flags cite their original v2 directory byte.
- Media Archive-root sizes cite the completed original file read.
- Media exports stream their origin inventories from the existing rows, avoiding two full
  inventory copies during publication.
- Export `definitions.missionLocalities` with original location slots, target resolution and per-value source evidence.
- Catalog schema 3 Mission Locations use the shared directly sourced Record header, individual Bool cells, original entity-cluster references and sourced name collections with physical slot states. The SDK exposes the same source cells.

- Mission Location exports preserve unresolved cluster GUIDs and selection evidence for flags and name occurrences, including unreadable earlier owners, empty collections and repeated or nullable name slots.
- Move mission types into `definitions.missionTypes` with per-field source evidence on the physical Record header and the protected name.
- Shared source origins can retain original Entry identity, container ancestry and encryption
  without copying optional paths or declarations. Full details upgrade the same source proof;
  explicitly omitted contribution coordinates retain their source and known encryption witness.
- Catalog v3 origin schemas reject impossible encryption/completeness combinations, repeated
  contribution references and empty reference identifiers, matching the shared metadata reader.
- Rust API: source-use handles share their original registered descriptions; `reference` and `role`
  borrow that row through ordinary methods and no longer support const evaluation. Existing source
  and use wire identities remain unchanged.
- Catalog schema v3 stores authored Quality distributions and quantizations in canonical
  definition tables with per-value source origins and exact numeric storage. A separate
  inverse projection retains first-eligible ResourceType relationships and explicit
  eligibility while preserving filtered dependencies and incomplete source evidence.
- Tagged catalog numbers enforce exact Int32 and UInt32 bounds; quantization eligibility
  statuses and reasons remain closed.
- Catalog v3 preserves the origin of successful reputation gains, including the selected Reward Record.
  Reputation amounts use exact signed decimal strings.
- Move ResourceType catalog data to schema-v3 `definitions.resourceTypes.rows`, with explicit value
  states and per-value encryption origin through shared physical sources and actual source uses.
  Preserve exact numeric widths and IEEE bits, and resolve all available supported languages through
  separate public-name and protected-description tables.
- Generated v3 schema references name the payload, dataset row or text-reference domain so
  unrelated data families do not renumber existing definitions; exported values stay unchanged.
- Include the ship playability encryption marker in Catalog v3 and the selective SDK. Full Catalogs include its original source uses.
- Ship vehicle kind markers account for the original Record path and effective rolling parts in Catalog v3 and the SDK. Full Catalogs identify the contributors.
- Catalog v3 shop registry values now retain the exact selected XML attributes and their encryption markers, including every container name in the placement chain.
- Catalog schema 3: canonical language values retain the exact decoded `sourceText` and the
  existing normalized `displayText`, each with direct source states and encryption origins.
  Public format templates stay inert; text domains, IDs and display-based summary counts stay intact.
- Wwise Events JSON exposes original ATL trigger names, definition paths, event names and localisation origins.
- Require Rust 1.100.1 and use that exact version for development, CI and release builds.
- Name the game-data export P4KX catalog in the desktop interface, command help and schema v3.
  The desktop suggests `p4kx-catalog.markers.json.zst` by default, `p4kx-catalog.json.zst` for
  full provenance and `p4kx-catalog.diagnostic.json.zst` for a diagnostic marker export.
- Shorten opaque Catalog provenance references for common XML fields in text XML and CryXml.
  Every reference still resolves to the exact source location and contributor role.
- Retain compact original reference proofs for catalog health until their targets are reconciled.
- Catalog v3 writes shorter document-local source-use IDs to reduce repeated provenance bytes.
- Reduce catalog memory used by original DataForge declaration surveys without changing their provenance.
- DataForge ingestion grows its input buffer from received bytes and accepts complete databases within platform capacity. Library callers can choose a decoded-byte budget for a read.
- Merge mission definition results in source order after each parallel window and report the active definition phase.
- Merge the original whole-Record inspections shared by mission dependencies and definitions as the definition reader folds its results.
- Catalog preparation stores unheld DataForge source-use rows in compact memory after each
  record window and at selected projection boundaries while preserving their identities,
  coordinates and per-value encryption. The publisher reuses the sorted packed index when
  sealing its provenance inventory. The packed map entry uses 40 bytes on 64-bit targets.
- Retain shared container path and system text storage and keep one immutable location declaration across repeated physical instances in the Catalog.
- Reuse identical field-origin bundles, store jump-specific evidence only for authored Starmap Record references, and keep one copy of the placement ledger.
- Release parsed world placement data after its last use and reuse the first linked row buffers while preparing the catalog.
- Stage container and location instance rows during the world walk so subsequent projections do not retain either full table in memory.
- Reduce catalog projection memory by sharing Archive Entry receipts and materializing only selected Loot rows.
- Include projection boundaries and blocking diagnostic counts in opt-in catalog phase reporting.
- Share the canonical Tag tree and original field inspections across catalog tag paths, mission dependencies and paint matching.
- Reuse the Archive file index during loadout resolution and release its worker and proof caches after collection.
- Release paint-specific vehicle facts before loadout resolution.
- Release catalog projection state before sealing provenance for a refused export.
- Release localization lookup indexes after the last projection and share equal text origins.
- Retain checked field examples with shared path operands until export health needs the full receipt.
- Merge mission dependency results in original order after each read window and reuse the pending result buffers.
- Fold contract generator results in original order per read window and report the active mission projection phase.
- Reuse original Struct and array positions for mission source lookups instead of storing a second index of every occurrence.
- Coalesce repeated whole-Record inspections during loadout resolution while retaining their source evidence.
- Release duplicate field inspections as Record scan batches finish and index source uses with their existing IDs.
- Collect selected Record rows directly into their catalog tables as each read window finishes.
- Share common Commodity fallback source evidence across ResourceType rows.
- Track mission template source membership by original Record ranges.
- Allocate Record failure details only for observations with a diagnosis.
- Share empty origin markers and store literal DataForge field paths in their compact source identifiers.
- Stage contract generator, contract template and broker definitions as their Record windows complete.
- Stage particle libraries and weapon animation candidates as they are projected.
- Catalog preparation merges parallel Record results in bounded,
  source-ordered windows to reduce intermediate storage.
- Share repeated original coordinates between catalog Reference receipts and allocate raw-pointer diagnostic payloads only where present.
- Construct full Reference receipts when the export reports a reference that could not be resolved.
- Store original Record and value coordinates without separate namespace, index and field allocations for each retained Reference operand.
- Share original path operands between sibling references during catalog preparation.
- Keep compact localization lookup outcomes while preparing the Catalog and rebuild the text forms from the loaded index.
- Accumulate Blueprint reward-source reads in ordered Record batches to reduce temporary export
  allocations.
- Source inventories share physical source ID storage across provenance uses.
- Serialize frozen source inventories directly from shared evidence rows in catalog and origin
  companion exports.
- Catalog shop resolution moves accepted prefab inventory declarations into the merged container
  data and retains each original candidate and its source evidence.
- The Catalog's Shop preparation merges Archive and Prefab scans in worker-sized groups in
  archive order. Shops that resolve to the same inventory share its item list in memory.
- Catalog preparation retains common DataForge source coordinates in compact form. It preserves
  the source-use IDs, coordinate spelling and JSON Schema. The Rust
  `SourceUseDescription::location()` getter still returns a borrowed `SourceLocation` and is now
  evaluated at runtime.
- Share each registered provenance identifier across its catalog fields while keeping the same source-use strings on the wire.
- Stage Catalog weapon animation fragment selectors as the graph is projected.
- Release each retained Ship Loadout tree after its final resource topology join.
- Release complete blueprint source definitions from memory before scanning the rest of the catalog.
- Release complete item Health components from memory as the catalog scans their Records.
- Stream Facility placements into the bounded Catalog row spool during projection.
- Resolve loadouts in parallel windows and stage Item rows in one compressed temporary file.
  Ship loadouts keep their ordered placement and configuration links.
- Stream each indexed Catalog row into its private checksum-protected frame with bounded buffers.
- Share original selection evidence across the six Record-port attributes of each occurrence.
- Catalog v3 emits the literal Player weapon animation playback status
  without repeating the complete source evidence already held in each candidate.
- Catalog v3 and the scoped Ship SDK expose the same sourced cargo quantities and physical mounts.
  The Catalog cargo totals now live in `projections.shipBaseFacts`.
- Reuse admitted Item trees from Loadout selection in the bounded SDK resolver cache.
- Resolved Loadout visits reuse bounded canonical Entity and decoded XML reads across owners while keeping original provenance and dependency coverage per owner.
- Export Blueprint pool definitions, original ordered reward slots, and exact authored weights
  with per-value origins. Separate weight projections and incoming reward references into their
  own tables while retaining physical pool identity.
- Read selected pool definitions and weight projections through the Archive, decoded-Entry,
  session and parsed SDK without building a complete Catalog.
- The schema-v3 catalog includes physical crafting stations and their resolved ship mounts.
  The SDK can read one station or one ship's mounts with original queue order, exact values
  and per-value source information.
- Export original physical crafting-global configuration rows under `configurations.craftingGlobal`
  with per-datum origins, default Blueprint selections, ordered nullable exclusion references and
  additional original fields; replace the merged root view.
- Query the same crafting globals directly through the Archive, decoded-Entry, session and parsed
  SDK without building a Catalog or reading Blueprint, resource or localization payloads.
- Reuse DataForge component lookups across owners in installed Flight configuration queries.
- The SDK serializes harvestable locations with the same row contract
  as the Catalog and retains the physical occurrences separately.
- SDK: the complete Item definition query projects original Record trees in bounded groups.
- Catalog v3 Items use immediately sourced Record headers, first physical component selections,
  English classification and playability. Original Attachment fields remain available through
  physical definition joins, including valid foreign targets, without duplicate raw root fields.
  Variant target provenance remains a separately scoped projection.
- Older loot tables and archetypes carry exact per-value sources and typed states. SDK clients
  can retrieve the same physical rows without producing a Catalog.
- Catalog schema v3 addresses Loadout placements by their original DataForge Record index.
  Join `loadoutRecordIndex` to `loadouts[].sourceRecordIndex.value` and follow the ordered port path.
- Catalog v3: Ship mass, mass basis and hull health carry immediate per-value source origins from
  their actual physical caller, Vehicle XML, Modification and metric fields. Physics fallback uses
  the same calculation as ShipBase. Known absence, unreadable inputs and unavailable original
  coordinates stay distinct. Each caller retains its own source evidence on a cache hit.
- Catalog v3 Ships retain sourced physical Record headers, exact original crew/size numbers,
  authored vehicle selectors and static insurance declarations with independent parameter
  states. Original crew-manifest links and physical positions are available separately from
  playability. XML/Cargo totals and variant interpretation keep their established behavior.
- Preserve the independent vehicle and attachment manufacturer links of each ship in Catalog v3, with original component positions and source evidence.
- Catalog v3: move mineable entities to `definitions.mineableEntities` and retain their physical
  component order, exact signature values and scanner-selection evidence. The same rows are
  available through the selective SDK.
- Assembly and worn armour report an unresolved tagged port helper with its original port, helper
  and attached Record when the selector cannot be evaluated. Placement uses the root helper
  when available. A default worn rigid piece with no usable root helper retains the warning
  and stays at the scene origin. A rejected mount on a replacement holder retains the exact
  helper warning from the replacement port.
- Resolve more RSI pledge identities to verified player Ships in the Catalog and Rust SDK,
  including the Galaxy, Liberator, Hammerhead and three ATLS models.
- Retain separate RSI identities for pledges that map to the same Ship.
- Reuse the selected attachment when reading Loadout port values and their source links.
  Ship source queries skip allocating the standalone placement list.
- Selective contracts reuse a completed Generator transaction and publish its validated text
  registrations once. An all-owner query omits the additional-owner search index.
- Marker-mode Catalog field binding avoids encoding contributor identifiers for single-source
  observations that only require an immediate encryption marker.
- Full Catalog production packs idle DataForge contributor records in batches during Loadout
  resolution. The XML reader normalizes only candidate XML paths.
- Catalog production stages Ship and Item Loadout rows in one ordered spool. The sequential writer
  streams each row into compression with bounded buffering. Compact typed Ship facts support the
  placement and resource joins and release duplicate port names and evidence after staging.
- The SDK uses a smaller original-field index for Item definitions and one shared physical
  Record selector for equipment batches.
- All-Ship queries decode original Record bodies in bounded groups and retain the same
  ordered result and coverage.
- All-Ship SDK queries release a parsed vehicle result after its sole possible use when the
  original root and cache key establish that lifetime. Reusable keys keep the original reads,
  parse outcomes and source positions.
- JSON CLI queries report game-data markers by default. Use `--provenance full` to include
  detailed source evidence for queries that can supply it. The selective SDK uses markers.
- Reuse complete original Port coordinates during all-owner Loadout visits in `MarkersOnly`.
  Each owner retains its exact conversion markers and dependency states. Port and Attachment
  coordinates use separate bounded retention, with complete owner-local reads for incomplete
  sources and reads beyond the retention budget.
- Vehicle XML readers release temporary selector deduplication tables before caching the
  parsed result. Cached results retain the original selector order and file evidence.
- Windows package verification runs PATH and product scenarios on separate native runners.
  Progress reports identify the last observed installer action. Release assembly requires
  completed evidence for both scenarios on each architecture.
- The Rust field statistics shortcuts return markers by default, matching the CLI.
  Request full provenance explicitly for detailed source references. Both profiles
  preserve the statistics, encryption markers and selection diagnostics.
- Catalog generation releases Item comparison data as each variant group is resolved.
  Full exports retain only the distinct entries in each completed source reference list.
  The exported fields, markers and source order stay the same.
- The SDK checks component types before decoding facility owners. It skips unrelated bodies
  when their pointer slots are readable and retains the ordinary checks for uncertain owners.
  The reader releases decoded trees between groups of owners while preserving physical
  row order and reporting unreadable records.
- Contract summaries and detailed queries reuse inspected generator fields and authored
  property sets while resolving dependencies. Loadout XML selectors combine compact markers
  directly. The serial visitor keeps its single-owner read behavior.
- Contract and mission location queries skip building unused Tag tables. Tag path queries
  create rows only for the selected paths while checking the entire graph.
- The standalone Rust `read_crafting` query skips Catalog field accounting during reward
  discovery. It still searches all Records for selected pools and reports unreadable inputs.
- Speed up complete Catalog field indexing by reusing the number of values in each DataForge
  Record tree. Rust callers can read this count with `RecordTree::materialized_value_count()`.
- Ship queries in marker mode reuse the selected vehicle XML file's source information
  across fields. Each field keeps its own role and encryption marker.

### Removed

- Catalog v3 retires `crafters[].issues` in both profiles. Read the state of the
  affected station field or array slot. Keep v2 results if exact warning codes matter.

### Fixed

- Read every direct Starmap child-container list in XML document order and preserve the legacy wrapped-list fallback.
- Follow declared external Starchitect Children using the same Archive path forms as interior assembly.
- Keep HCD companion XML out of the Starmap main-container selection and report a missing placement body when no eligible XML remains.
- GLB exports and the Blender add-on draw the red decal colour above blue when the green mask is clear, as on the Respite Ursa Medivac rear marking.
- Screens: a text field whose style sets no font size takes the size, and the font where its style
  sets none, of its text preset (`Heading1`, `Body`, ...) from the standard text field of the game,
  per brand, instead of a size taken from the box.
- Screens: a canvas without a brand style of the requested manufacturer (`--brand aegs` on the
  shields page) now uses its default entries instead of the first brand style it has, so the
  Aegis shields page no longer takes the RSI canvas with its pale-blue label chip. The chips on
  the RSI power page stay, as its Records enable them.
- Armour: the teeth and eyes of a male generic NPC head are drawn from the male head folder
  instead of the female one. A flag of the head's ports that names only part of a sub-geometry's
  tags no longer selects it; the body of the NPC decides, as in the Entity tree.
- Linux: converting an extracted folder finds a model's companion files and a GFx movie's external
  images when the name in the game file differs in case from the name on the case-sensitive file
  system, as it does on Windows.
- The Blender add-on reports the expected and actual spelling of an incorrectly cased asset path on any filesystem.
- Flatpak accepts opaque Documents API 5 grant IDs containing letters and underscores,
  preserves their exact case, and retains the existing identity and path bounds.
- Documents-portal failures expose their original concrete local error through the
  standard error chain, including shared and cloned failures.
- Linux window, desktop, icon and Flatpak application identities use one reverse-DNS ID.
- A negative process scan inside Flatpak retains unknown status rather than claiming host
  process visibility.
- The Linux AppImage source bundle stages the pinned musl tarball from Alpine's official mirror
  and verifies it against the original recipe's checksum.
- Flatpak: Documents-portal startup and path mapping accept an authenticated runtime
  alias to the visible portal mount while retaining grant symlink, mount-change and
  source-overwrite checks.
- Flatpak file and Blender-package exports select a parent folder and an explicit output name,
  keeping the full destination visible and preserving existing write protection. Cancelled or
  outdated choices cannot dispatch to another source or Character build. The dialog scrolls
  at the minimum window size while keeping its actions visible.
- Flatpak session authentication accepts a valid same-user peer whose PID is outside the
  application's PID namespace, while retaining the kernel UID check and bounded D-Bus handshake.
- System chooser startup failures and unexpected disconnections show their reason in the
  window. Cancelling a chooser remains a normal cancellation and starts no output job.
- Flatpak prerequisite checks distinguish unsupported Documents interface versions from session
  transport failures and retain the measured version in their package verification results.
- Flatpak package checks use each native session's actual output folder so the host
  can verify extracted files under the correct temporary filesystem grant.
- Use the configured platform profile when the local Archive test suite resolves its stored key.
- Archive-derived writes retain source protection through temporary files, final publication and
  cleanup. Descriptor-bound ownership permits fresh outputs without treating unverified existing
  portal targets as safe. Cancellation preserves independent cleanup and retained-output failures.
- Directory namespaces authenticate their own root directly and recheck it during cleanup,
  without treating virtual Documents-portal parents as writable output directories.
- Catalog and single-file Record exports explicitly clean failed unpublished output and keep
  prior output intact; unpublished Record rows are not reported as written.
- Blender package placement, backup and restoration preserve occupied foreign targets and retain
  both errors if recovery fails. Media generations reuse the persistent empty lock without
  changing its contents or deleting its inode while other exporters may be waiting.
- CLI and GUI: keep the conservative game warning when a background process check fails,
  disconnects or cannot start, instead of treating the missing result as confirmed game absence.
- Running-game detection uses the same conservative warning policy on Windows and Linux.
  Failed Windows probes and unreadable Linux process entries stay distinct from a known
  absence; reading and the independent installation write guard continue to work.
- Disk model and UI-image link lookups preserve filesystem failures instead of reporting them
  as missing files; failed directory listings retain their I/O cause when reused.
- Split textures on Linux find uniquely named colour parts, alpha headers and alpha parts when
  their ASCII case differs from the header. Each conversion run shares folder listings and keeps
  the chosen physical paths consistent for metadata, reads and input-overwrite protection.
- Share native and Wine launcher snapshots across patches, MCP and installation protection; invalidate current-source caches on file/context changes and retain monotone protection after partial failures.
- Windows text copy and paste use the system clipboard, so copied text reaches other programs
  and text copied in another application can be pasted into existing P4KX fields.
- Real-Archive localisation verification compares each exported text with independently parsed
  source lines and preserves per-kind baselines, so missing game translations cannot break a
  stale global resolved-text ratio or hide an actual resolver mismatch.
- Preserve every original Quality and Commodity backfill selector in schema v3. Each fallback
  keeps its matching physical relationship evidence when other resources use the same quantizer.
  Remove the quota-only Commodity selection diagnostics.
- Catalog schema 3 retains scoped mission-location properties in templates, objectives and
  broker entries and Generator overrides, including all six filter families, raw enum names
  and ordered references. Canonical mission property sets retain authored values once per
  source position, with ordered links from contracts and stable identities across value edits.
  Authored sets remain available even when no contract row references them.
  Weak property links preserve source identities and resolve only within their original
  owning Record; unsupported or unreadable filter payloads remain explicit failures.
- Keep the exact primary ammunition and magazine component needed by a filtered weapon in the canonical Catalog v3 tables, with each dependency distinguished from ordinary selection.
- Preserve distinct ResourceType cargo references when original slot declarations share a name.
  Address each slot's field origins by its original local position, while keeping resolved
  target-header origins separate.
- Follow every reachable loot container in the catalog, keeping real source read failures attributable to their inputs.
- Count each tag once per entity in placed loot containers. Report count overflow
  or allocation failure explicitly when the catalog cannot represent the result.
- Report own properties of added and removed DataForge structs and distinguish mapped instances from Records in schema comparisons.
- Catalog v3: reject invalid display-transformation Sequence storage in normal publication while
  retaining every readable original occurrence in diagnostic output.
- Catalog v3: read deeply nested display transformations with an explicit stack while preserving
  original Sequence slots and source values.
- Catalog file export checks the Archive again before publication and preserves the previous
  file if the input changes. Catalog input decoding observes cancellation.
- The CLI reports recognized ship and DataForge input changes with exit code 4. Schema commands
  run without Archive setup and honor compact JSON output.
- Catalog: shared ship loadout files retain their original read and parse evidence across
  successive cached ship reads without replaying file-operation rows or diagnostics.
  Concurrent read and parse callbacks retain their exact original document-operation identity.
- Catalog diagnostic examples identify the original field behind unsupported mission vocabulary
  and preserve its exact source receipt.
- Catalog warnings count unsupported mission vocabulary by category. Authored values remain in
  the sourced catalog, and CLI JSON identifies the warning as `unknown_template_values`.
- Catalog exports include measured source-read and projection health, exact affected identities
  and bounded diagnostics separately from Filter completeness. Normal export refuses incomplete
  data before creating the destination; explicit diagnostic export retains its incomplete status.
- The flattened weapon action list handles deeply nested sequences and parallel actions while
  preserving their authored order and the established field precedence.
- ShipBase cargo capacity uses the finite original dimensions and unit values.
  Cell counts that exceed their integer range are reported as unavailable.
- Scope scenario Faction dependencies to the authored reputation link and preserve its unresolved-reference evidence.
- Show failed source Entry operations in normal and diagnostic catalog export outcomes.
- Catalog export reads selected shop inventories to completion without a fixed 16 MiB cutoff.
- Preserve original fractional reputation drift intervals and stored Single bits in the schema-v3
  standing definitions. Export authored rank descriptions, perk texts and icon paths with
  field-level source evidence.
- Classify research pointers consistently in the standalone crafting reader and catalog.
  A null pointer to an unexpected declared base keeps its original value and reports an
  unsupported declaration.
- P4KX catalog: v3 retains the independently authored cooldown, delivery and repair
  parameter blocks of item recovery, along with older direct fields and ordered overrides.
  The configuration rows retain exact numeric storage and per-value source evidence. The same
  policy also retains its ordered recovery conditions and protected notification text references.
- Catalog v3 verifies the original declared target of each mission action wrapper field,
  including empty arrays. Diagnostics retain the incompatible declaration and original values.
- P4KX catalog: mission flows retain the authored MultipleActions and PickRandomAction
  wrappers, including nested action order, exact probabilities and owner-local objective links.
- Catalog schema 3 retains AutoSpawns mission properties and concrete closet-search options,
  investigation suspects and all clue variants, complete option dependencies and tag identities,
  exact integer values, fractional weights and race splits. Faction conditions, fractional
  exclusion distances and ship crew-faction flags retain their authored values. Weak targets
  resolve only inside their original physical Record; unsupported or malformed payloads remain
  explicit source failures.
- AutoSpawns interpretation checks the original reference, pointer and tag-list declarations.
  Incompatible and unreadable declarations have distinct diagnostic reasons.
- Reject package GLBs with missing or empty mesh primitive arrays before handing them to Blender.
- Assembly exports the drawable `Model File` of a character definition without a bound skin and keeps the authored bone attachments on that model's skeleton. Weapons keep their body meshes and attachment transforms.
- Place CDF bone attachments that use model-space position or rotation at the authored frame.
  Mixed model-space and bone-relative poses retain the original contributing coordinates.
- Place rigid CDF attachments on the declared rig when it has no drawable body and the first bound
  mesh is a rigid attachment.
- Audio metadata retains loose WEM candidates for an authored embedded sound when the complete bank index has no matching media ID, with the original storage and separate source evidence.
- Use the material declared by a distinct fitted finish CDF when the tagged variant names no material, and retain the original material selection evidence.
- Use the material named by a model shared with a fitted palette-only SubGeometry when that model
  supplies a library name. Keep the inherited material for models without an embedded name and
  preserve diagnostics for missing or invalid named libraries.
- Textured GLB export and native preview now use selected HardSurface layer specular maps when projecting reflectance.
- Use the Entity's authored Material node for its main geometry and preserve the winning
  field in source provenance. An empty Material node uses the geometry's material path.
- Resolve a Material node's tint palette before the same component's geometry palette.
  Keep the winning field and report unreadable references before falling back.
- Keep distinct physical WEMs that share a short ID when exporting an audio trigger, and use the correct file and loop for each TXTP command.
- Preserve original Archive-key diagnoses through boxed Extraction errors so frontends retain the
  correct missing-key and wrong-key result across nested source operations.
- Media JSON writers preserve independent serialization and source-check failures together while retaining typed cancellation and Archive-change results.
- Media export checks cancellation and the source Archive before returning an unchanged generation.
- Select representative model, texture, Interior and audio verification fixtures by documented
  capabilities when preferred fixtures are absent. Preserve exact physical source identities,
  conversion failures and existing acceptance thresholds, and report unavailable coverage per case.
- Resolve documented virtual-root and authoring material references through the Archive index,
  retaining original names and mapped targets in diagnostics and model JSON. Keep disk companions
  local, reject unsafe or ambiguous paths, and preserve material assignments during GLB export.
  Keep rooted and sibling libraries distinct in Assembly caches and Blender packages, including
  when a rejected reference shares their bare name.
- Model source metadata retains every chunk of visibility-only LOD geometry companions,
  including known skipped and unknown chunks, without adding nonexistent meshes or skeletons.
- Media export uses the byte budgets to bound artifact manifests, including for records with
  multiple converted outputs.
- Diagnostic Media exports retain the original DBA names and clip metadata that remain readable after a malformed controller block, with the unavailable controller data identified separately.
- Animation definition scopes with only wildcard declarations retain their tracks-database
  links without opening unrelated DBA payloads.
- Honour cancellation while preparing, projecting and compressing authored material data in
  Blender packages, preserving the previous package on interruption.
- Keep Blender package manifests small by writing authored material data and exact per-field
  provenance into lossless compressed companions recorded in the package receipt.
- Stream complete material source trees, surfaces and dependency lookups in budgeted JSONL batches,
  preserving original field origins and compatibility with earlier material records.
- Keep shader links bound to the original selected submaterial list when authored XML is only partially retained.
- Reuse the validated source context for material fields inside a batch.
- Media export errors preserve their original typed causes through the standard error chain,
  including nested source, checksum, limit and cleanup failures.
- Audio exports stop before touching the destination when the trigger resolver hits a traversal limit. CLI and MCP inspection identify capped results.
- TXTP builds, renders and drops groups iteratively while retaining existing command order and formatting.
- Preserve truncated DialogueEvent link fragments without interpreting their bytes as weights.
- MusicSwitch treats shared decision nodes consistently. Large route expansions are represented by the original graph with an explicit compact marker in CLI JSON, MCP and Media.
- Retain each Wwise MusicTrack clip's original track ID with its exact field receipt in the Media export.
- TXTP: report omitted stinger synchronization from the original declaration
  followed by a rendered Trigger route.
- TXTP: report omitted music transition scheduling for recognised source sync,
  destination entry and playlist jump selectors, including Switch MusicTrack sync.
- Keep TXTP choices separate for physical Event holders and repeated authored action occurrences.
- Report when a music TXTP omits authored Random or Sequence subtrack selection, with the original bank fields in the origin receipt.
- The ATL observed-match count now cites only the query selector and the actually matched source declarations.
- Reuse the encoded source-use list for repeated Media field origins within an occurrence, preserving the same provenance bytes and cancellation checks.
- Independent reference checks require source-bound pre-conversion manifests and complete logical
  output coverage, reject empty/partial or colliding runs, and verify producer errors independently
  of exit code. XML outputs retain their original source extension; Record coverage distinguishes
  declared standalone and embedded locations.
- Differential byte verification accepts unp4k's encrypted zero trimming only for evidenced direct
  decoding and the producer's exact retained-prefix boundary; compressed logical-byte loss and
  unknown producer/source contexts remain differences.
- v2 Archives include extension Entries and names, reject inconsistent section declarations and
  enforce nested limits against the combined directory before allocation.
- v2 Archives explicitly marked as incompletely installed fail to open with an actionable error.
  Raw flags and bounded per-Entry installed-byte counters remain available through the Archive API;
  missing v1 installation status is reported as unavailable.
- Preserve apostrophes inside unquoted shader description words and retain diagnostics for unmatched delimiters.
- The macOS Guard uses volume-specific path identity to protect installations and opened Archives.
  It warns when the process list shows Star Citizen under Wine or CrossOver, or cannot establish
  that the game is stopped.
- Media Export accepts the verified macOS system paths for temporary directories and checks
  Archive and installation protection at their resolved locations.
- Extraction reports an Archive case collision when an earlier Entry occupies a required folder
  name on a case-insensitive volume.
- Linux release packaging retries temporary gateway, connection and request-timeout failures for pinned tools and sources without relaxing digest verification or retrying permanent failures.
- Manual Windows MSI diagnostics report checkpoint capture and upload in separate runner
  steps. Progress records cover request validation, process observation and file storage.
- The optional Finish supervisor records request binding, process creation and receipt storage.
- The optional Finish probes track source checks, waits and receipt writes. A synthetic
  check exercises the fourth probe while its worker is active.
- The Finish diagnostic logs watchdog activity, cleanup, the first receipt lookup, helper actions
  and errors. It retries a failed phase upload once.
- Preserve original timestamp strings when reading native MSI diagnostic feedback so strict deadline admission keeps their precision and timezone offsets on every culture.
- The manual Windows MSI diagnostic records waiter readiness before the Finish wait and
  captures the exit result under the original deadline.
- MSI environment notifications exclude proven windows of their own short-lived helper process,
  avoiding a same-thread installation failure while retaining strict handling of other failures.
- Windows package checks record progress from the MSI worker journal. A release requires
  the foreground worker to return successfully, close every phase and verify cleanup.
- Windows MSI: order PATH ownership checks around directory resolution and preserve the
  invocation binding through install, repair and rollback. Maintenance noops and disabled
  rollback refusals preserve the existing PATH.
- Native Windows MSI phase snapshots supervise their complete reader process and preserve unproven stage files even when a synchronous observation stalls. Snapshot expiry cannot attest installation or cleanup; original lifecycle acceptance and its existing deadlines remain required.
- Windows MSI: preserve the user's PATH existence, Registry string type and exact bytes
  across installation, repair, replacement, rollback and removal using a private Rust
  helper. Keep foreign PATH edits and require native raw-value checks on both CPUs.
- Workflow lint uses the shared bounded download retries and pinned digest verification when installing actionlint.
- Retain every authored Wwise event in admitted ATL triggers so late events remain searchable.
- Distinguish selected soundbank owners when detecting audio graph cycles, retaining equal object IDs in different banks and genuine returns to the same bank object.
- Preserve rigged materials' authored base colour in Blender 5.3 when its glTF importer links COLOR_0 through a geometry attribute.
- Test the package importer against Blender 5.2 LTS and 5.3 on Windows and Linux.
- Catalog v3 retains complete mission broker Flow source values in one physical owner arena, with
  flat shared conditions/actions and typed links. Deep readable flows no longer fail at a fixed
  condition depth; unknown required meanings still refuse normal publication and retain diagnostic
  source facts.
- DataForge owned values retain readable deep structures and large scalar pools beyond fixed
  depth and mixed work-count cutoffs. Iterative tree operations and XML/JSON/flat writers share
  source positions, while actual inline Class cycles keep precise error cells.
- The catalogue summary displays the names of all exported datasets and game languages
  in the selected interface language.
- Share repeated character bone-attachment model data within one character read while retaining each attachment’s exact material variant, transform and vertex charge.
- Retain all admitted character-definition bone attachments and every undrawn attachment occurrence in source order.
- A failed resource read preserves the readable commodity and the original resource reference in
  the export diagnostic, including its encryption origin.
- Archive comparison reports equal-size entries with different checksum algorithms as incomparable.
  The CLI and comparison window show them separately from confirmed changes.
- Follow every eligible indexed soundbank reference in an audio event walk, share active decoded
  bank owners and retain each event's first source-read failure without keeping all completed banks.
- Inspect every materialized catalog reference and later field without separate count, metadata-byte,
  depth or value-count cutoffs; share repeated descriptive reference metadata during inspection.
- Retain all admitted material texture slots and layer declarations in source order, including empty and repeated layers, and keep raw-fragment and companion limits separate from typed lists and MCP response admission.
- Catalog: retain every readable objective phase in source order with its parent instead of rejecting a template after32 phase edges. Canonical read failures remain explicit.
- Search: inspect complete admitted text lines, including matches and invalid UTF-8 after the
  first mebibyte, while retaining bounded literal and excerpt state. Preserve original line
  offsets, Unicode matching and explicit size/result limits; keep a cancellation request
  authoritative even when a later callback returns false.
- Resolve shop inventories from valid authored paths longer than 256 bytes using the same
  file-stem comparison and source evidence.
- Retain valid DataForge inheritance chains beyond 64 Structs in Record layouts, Queries,
  completion, schema drift counts and coverage; report actual repeated Struct indices as cycles.
  Remove the obsolete public `MAX_INHERITANCE_DEPTH` constant and unreachable
  `DataForgeError::InheritanceTooDeep` variant. Owned value nesting remains a separate policy.
- DDS arrays and volumes retain readable source topology beyond fixed device count limits.
  Aggregate image counts and image-plan indices remain exact without 32-bit saturation, and
  direct image-plan tail access avoids constructing preceding images.
- Archive comparison preserves unchanged occurrences under duplicate paths and marks ambiguous pairs.
- Catalog flow conditions, token actions and random mission phases select weak-reference target fields by their original typed positions, including distinct fields with the same name.
- Keep complete readable Tag hierarchies and paths in the SDK, CLI, GUI and v3 Catalog. The Rust Tag observer now exposes a borrowed path view and UInt32 depth. The released limit constants and counters are deprecated compatibility APIs. The counters return zero.
- Preserve original source metadata for failed Generator property declarations, nested property variants and context calculations.
- GLB exports bind textures only to primitives with the required texture coordinates.
  Primitives without those coordinates keep their material factors.
- Keep harvestable starmap locations through every finite mining-marker parent chain;
  report actual marker cycles and missing parents without a sixty-four-marker cutoff.
- CLI help: mark file-pattern examples as code, and resolve model and GLB API documentation links.
- Catalog: item-stat lookups retain readable nested fields and types beyond the former
  16/32-level cutoffs, preserving root precedence and stored depth-first order with an
  iterative walk over all materialized owned values.
- Loadout diagnostic target GUIDs retain the original Record or XML class-name selector and the
  selected Entity header, with separate encryption markers and repeated cache observations.
- Loadout read observers retain original XML Include dependencies as direct operation links,
  including failed child reads and explicit refusals before a read. Cached XML results preserve
  those original dependencies and the current caller without repeatedly replaying a shared graph.
- Loadouts resolve the complete reachable Include graph by default. An optional SDK read budget
  reports the exact first Include it cannot admit.
- Missing loadout diagnostics retain the original failed path and the selectors of the actual
  caller, including when the resolver reuses a cached result.
- Evaluate complete decoded loadout Requirements without treating deep decidable NOT/OR chains as spawn-dependent; retain exact group selection and genuine uncertainty notes.
- Retain repeated Loot Reference target paths and types as original borrowed text,
  avoiding one string allocation per occurrence while preserving their complete data and origins.
- Catalog v3 retains every original Loot-filter field and ordered value in
  `definitions.lootPoolFilters`, including deep children, additional properties, equal occurrences,
  null/error slots, exact numeric storage and complete original error facts with per-datum origins.
- Retain complete authored material element lists by default; explicit finite element limits continue to report their original source boundary.
- Material choices retain readable descendants and siblings beyond fixed projection depth and
  node-count cutoffs. Selection, copying, comparison, diagnostics and cleanup traverse complete
  owned trees without recursive thread-stack growth.
- MCP audio: inspect every indexed WEM candidate until metadata or decoding succeeds, so a
  readable sound after eight prefetched or malformed locations is found. Preserve candidate
  order, explicit-path selection and the existing error and excerpt limits.
  Prefetch-only errors describe the searched index scope.
- MCP audio responses retain complete names, paths and Entity reference coordinates within
  the existing response budget. Paging retains full items and retries an oversized item at its
  continuation cursor; response rendering errors stay distinct from Entity lookup failures.
- Return complete admitted MCP audio event lists and Loadout notes within the existing response budget, preserving actual match decisions and explicit oversized-result refusal.
- Preserve every admitted MCP material shader parameter and explicitly refuse an oversized complete item instead of hiding values beyond a fixed prefix.
- MCP Loadout responses retain complete identities, paths, definition values and unresolved
  reasons within the existing response budget. Oversized items are explicitly refused;
  continuation cursors retain the exact unreturned port.
- MCP material summaries retain complete names, paths and parameter values within the existing
  response budget. Paging stops before an oversized material and retries that exact item through
  its continuation cursor; a material that cannot fit by itself is explicitly refused.
- Catalog v3 exports every eligible contract pickup place instead of stopping after five, preserving
  location ranking, duplicate removal, non-star selection and broker fallback.
- Unchanged extraction and origin receipts can be published through writable Linux Documents grants using an exclusive directory lease shared with native destinations.
- Query: evaluate wildcard conditions over complete source arrays without losing matches at a
  projected-value limit. Required value-reading failures now report the original Record and
  comparison instead of a successful empty selection; cancellation drops partial selections.
  CLI, GUI and MCP preserve prior exports and cache only completed selections.
- The Reference index keeps the physical target of each link and indexes all readable occurrences
  by default. An explicit occurrence budget reports truncation if it omits a link.
- Catalog ResourceGroup diagnostics retain the original record fields and membership positions
  when a definition or reference cannot be interpreted.
- Blueprint reward-source collection visits every readable owned descendant without a depth
  cutoff, preserving source order, duplicate references, enclosing identities and original chances.
- Still render reports identify required game arrays even when a list widget is active.
- Catalog schema v3: reject unknown publication, health, accounting and positive-reference result
  states while retaining extensible source vocabularies, kind identifiers and diagnostic reasons.
- Catalog documentation consistently targets schema version 3 for all catalog kinds and shared
  CLI/GUI exports, while retaining the released version 2 compatibility contract.
- SCMDB development comparisons reject malformed reference containers and conflicting contract
  projections, compare integer buy-ins and reputation thresholds exactly, and report empty or
  unproven reward coverage explicitly instead of treating it as agreement.
- BuildingBlocks screens preserve clipping beyond 24 logical masks, including nested boundaries
  and SVG output. Rasterization continues to admit actual live mask bytes and drawing work.
- Read complete inherited DataForge layouts without a fixed field-count quota. Preserve original
  field positions and specific source errors while sharing validated segments across Queries,
  Completion, statistics and pointer inspection. Report layout allocation failures explicitly.
- Resolve each indexed music stinger in its declaring soundbank when another soundbank contains the same segment or track IDs.
- Retain all non-null stingers from admitted soundbanks and across the audio index, preserving late trigger resolution and per-bank deduplication.
- Assembly reads every materialized SubGeometry level in original breadth-first order, preserving
  inherited tags and descendants of nodes without their own model.
- Tag trees report unreadable family selectors as unclassified Records instead of a clean empty
  result. CLI JSON and warnings expose that count, and the Tags tab keeps incomplete empty
  results in its existing warning view. Raw catalog counts and source events remain distinct.
- Tag relationship diagnostics retain their original array occurrences and per-datum source evidence; the SDK's `TagBuildEvent::RelationSkipped` reports the actual `TagPathIncoming`.
- Repeated Weak References share the decoder's immutable instance-location text while preserving
  exported values, per-datum encryption markers and original-source contributions.
- CryXml conversion emits well-formed XML 1.0 names and repairs forbidden default namespace
  bindings while retaining their raw source locations.
- Extraction through a writable Linux Documents grant verifies the committed file with its owned descriptor before writing its origin receipt.
- CI: use the ordinary Cargo target directory on Windows ARM64, where the optional ReFS
  optimization's Hyper-V cleanup commands are unavailable. Native builds and package checks remain strict.
- Tagged release assembly verifies the complete asset inventory and every provenance and CycloneDX bundle. Checksum files consistently exclude both checksum outputs.
- Archive-key demand counts identify physical Entries across complete nested container chains,
  including duplicate paths. An Entry encountered without a key and with a wrong key contributes
  once to the distinct unread total while retaining both failure causes.
- MCP: a result the server keeps across calls (the audio index, the Loadout trees) built without
  the Archive key now keeps saying so: every call that reuses it carries the same note and `_meta`
  as the call that built it. Once a key is stored, such a result is built again on next use, so
  the note goes away.
- Trace each audio extraction JSON file to its original trigger and WEM selection, and its measured length to the media actually written.
- Trace audio export failures and skipped TXTP events to the original trigger and terminal source, distinguishing missing evidence from confirmed authored reasons.
- Catalog v3: blueprint category and category-list field diagnostics retain exact original
  field and array-element locations with independent per-datum source markers.
- Include original source evidence for the soundbank name, BKHD words and selected HIRC object
  IDs and types in `p4kx bnk objects --json`.
- Publish byte-bound source-origin companions for PNG and OpenEXR files written by bulk texture conversion.
- Ship cargo origins include the original component and Record fields used
  to admit or exclude a reached cargo grid.
- Ship cargo origins retain the original XML port names and Include attributes
  used when one loadout port replaces another.
- List Screen references, widget assets and nested canvases at their full source depth and count.
- Nested Archive summaries exclude every removed empty-folder diagnostic from the total, including
  folder issues beyond the listed sample, while retaining the complete count for admitted Entries.
- Source origins: distinguish unavailable original coordinates from capture limits in the
  shared producer, schema and Media reader, retaining the actual source and encrypted
  witnesses while marking contributing opaque evidence incomplete.
- Archive extraction and folder conversion publish field-level origin
  companions for XML written from binary CryXml.
- Catalog v3: gameplay-property diagnostics retain their original field and nested array
  locations, including unsupported transformations and readable sequences with wrong storage.
- Read deeply nested GFx and SWF sprite definitions in source order.
- Extraction and folder conversion summaries show the origin receipts of written Record XML
  files and any companion publication failures.
- The extraction and folder-conversion summaries list the origin receipts
  published for unchanged files, converted CryXml and converted audio.
- Report a stop during GLB target identity checks before publication as cancellation.
- Catalog v3: retain each unresolved Reference datum and pointer parameter with its original
  source contributions and shared report text, using private paired readonly Rust accessors.
- DataForge: original weak-instance target receipts retain exact field and array positions,
  including duplicate field names, without changing canonical Reference or Location values.
- Mark encryption on each resolved Loadout port name in Catalog v3 and the direct SDK. Full Catalogs retain the source of each name.
- Catalog and SDK encryption markers account for the vehicle lookup, selected Part and XML
  attributes for port sizes, flags, tags and display-name keys. Full Catalogs identify the
  contributors, including the current Record on cache hits.
- Bind bulk PNG and OpenEXR conversion from loose folders to the actual opened headers and selected image parts, including replayed merge data and alpha inputs, while retaining unknown original P4K encryption.
- Catalog v3: manufacturer field diagnostics retain their actual original field paths, nested
  source types and per-datum source markers while preserving readable values and references.
- Replacing a file invalidates its old source origin companion even when the bytes match.
  Unrelated companions are preserved.
- Retire outdated source receipts when ordinary extraction or folder conversion replaces a file, including replacements with identical bytes.
- Create new ordinary files atomically without a lock when the destination and its receipts are absent.
- Loadouts reject a supplied canonical tree from another DataForge even when its GUID and
  Record position match. Original field declarations and resolved target bindings remain
  available without changing value equality or canonical Record JSON/XML.
- Observed loadout reads retain original admission and actual cached read/parse failures;
  reuse does not invent additional operations, and source-evidence failure remains fatal.
- Follow the physical mission locality selected by each contract Reference when the same GUID occurs in multiple Records.
- Catalog v3: quality and resource field diagnostics retain their actual original paths, concrete
  types and per-datum source markers, including required fields absent from the declaration list.
  Diagnostic exports keep readable raw values and authored slots while normal publication still
  refuses incomplete required data.
- Catalog schema 3: canonical Record families retain exact filenames and separate metadata-tag
  declaration states through one shared header. Header and body provenance coordinates remain
  distinct even for equal field names; normalized paths and class names retain their actual
  source inputs. Standalone Record output, catalog identities, selection and ordering stay unchanged.
- Report archive paths using the reserved origin lock name as invalid output names.
- Bind schema comparison JSON fields to the physical DataForge inputs from each Archive.
- Compiled shader-cache inventory reports directory provenance for cache family and count.
  Raw cache digests report the payload provenance.
- Socpak list, extract and verify refuse ambiguous container paths and report every matching Entry
  index in the owning Archive layer.
- Record the original directory name and selection route for each container in Socpak JSON listings.
- The ShipBase JSON and NDJSON exports preserve the authored CargoGrid mount,
  capacity and geometry inputs. Full provenance includes the vehicle implementation
  route and the source reads attempted for each applicable field.
- Distinguish DataForge subtree selection from field payloads. Inline classes retain their
  layout and array selectors, and Strong Pointer words retain their own selector coordinate.
- Include the actual container selection path for descendant fields in complete observed Records.
- Use the original Reference GUID, pointer selection and resolved target facts for each emitted member in Record JSON and comparison.
- `p4kx texture info --json` reports the origin of the complete alpha-tail metadata.
  An unreadable alpha header retains an incomplete origin and unknown encryption.
- Include the exact WEM sources of newly written audio files in TXTP selection provenance, including non-loop audio and embedded media placement.
- UI rendering finds an imported font when the matching export occurs after the first two
  ranked movies, within the existing import resource budgets.
- Vehicle-grid media exports bind original DataForge layout selectors and values through the
  shared query reader.
- Report field origins for verification JSON, including the original Entry, checksum domain and checked byte extent.
- A short Vorbis metadata chunk cannot take a frame count from the following chunk.
- Write digest-bound source receipts for resolved sound files from the CLI and Sounds window.
- Publish the original trigger, language, broken-link count and index issue origins in the Wwise extract JSON report.
- Report original per-value source evidence for Wwise JSON variant media IDs and source kinds, including physical MusicTrack source ordinals.
- The MCP Query tool now sends the required failed array on every successful page, including when it is empty.
- Preserve baked light offsets when anchoring a direct vehicle container group to its declared tile item port.
- Read vehicle MultiLight attachment points and preserve SOC group helpers and port indices.
- Keep proven linear-colour PNGs distinct from Non-Color shader data in Blender packages, including when one DDS serves multiple texture roles.
- Encode proven linear diffuse inputs as sRGB in glTF, preserving alpha and data channels and reporting exact transfer origins for embedded images.
- GLB exports preserve bright static materials' emissive strength with the optional Khronos glTF extension.
- Blender applies an authored zero material-layer gloss multiplier when calculating roughness.
- Validate Blender package GLBs before scene creation and report invalid meshes by ID while importing the remaining assets.
- Blender package preflight rejects explicit material slot tags that point to the wrong GLB
  material. Legacy packages can still match materials by name.
- Preserve selected DDS alpha coverage in Blender packages and convert premultiplied opacity to straight PNG without altering packed data.
- Replace an existing Blender package containing declared DDS textures.
- Validate a declared authored SOC scene and include it in Blender package checksum verification.
- Stop static Blender package exports during GLB writing when cancelled and preserve
  the previous complete package.
- Diagnose global animation images with an unsupported container or a missing expected index chunk while retaining the original bytes and chunk table.
- Apply the same padded GLB JSON budget when exporting and importing Blender packages. An
  oversized mesh reports the actual size and budget before it can replace an earlier package.
- Catalog v3 retains rigid ammunition physics controllers and their original fields with per-value provenance.
- Catalog Starmap and Loot retain all physical candidates for ambiguous container paths and
  refuse normal publication before choosing a payload.
- Interior commands report duplicate matches for an explicit container path. Geometry assembly
  skips ambiguous child containers and reports their physical Entry indexes.
- Normal Catalog publication retains present offline Shop Inventory Entries with zero decoded
  bytes as empty sources and keeps the existing warning.
- Loadout assortments preserve a selected empty XML path as a choice that adds no layer.
- The catalog follows supported Loot authoring path aliases when their full virtual key identifies
  one physical Archive Entry. The original selector and sourced lookup repair remain visible.
- Catalog v3 retains original container-link occurrences, Entity attributes and configuration references from the EntXML documents reached by the Loot walk, including links without a configuration. Exact directory candidates and per-value provenance remain available in diagnostic exports without weakening normal publication checks.
- Catalog: recognize the declared NotStarted mission phase and preserve its original enum cell
  and per-value source evidence.
- Loadout picks use the stored alternative index when earlier assortment pointers are null or malformed.
- Resolve a structured Shop inventory path ending in .jsonn when the Archive contains one unambiguous same-stem JSON target.
- Bind shop inventory file declarations in decoded SOC chunks to their original XML slots and container entity metadata.
- Read every selected Starmap Child declaration and placement without a fixed count quota.
  The Catalog and local mining SDK accept separate optional caller allowances for physical
  declarations and instantiated visits; exhausted allowances retain incomplete coverage and
  cannot replace a complete Catalog generation.
- Follow deeply nested Starmap Child lists in binary XML and retain the original placement route.
- Follow reachable Starmap container chains beyond 32 links while preserving each authored placement and reporting cycles.
- Place deeply nested Starmap Children from text XML and preserve their original source routes.
- Preserve original Starmap Child declarations when their uniquely resolved target body cannot be read or parsed, while keeping required export failures explicit.
- Catalog v3 keeps original Starmap and Loot container references with `notFound`, provenance, and
  a warning when the archive directory proves that the selected target is absent. Harvestable
  locations retain the warning when they depend on the same Starmap lookup. Incomplete lookups
  and read failures block publication.
- Report incomplete jump endpoint and connection coverage when Starmap traversal skips an authored route.
- GLB: unlayered HardSurface materials use the first readable authored gloss map for roughness
  when the normal map supplies no smoothness alpha.
- Model export and the Blender add-on apply explicitly selected HardSurface palette finish to
  sampled smoothness together with the authored layer multiplier. Layered GLB roughness retains
  the contributing material, palette and texture origins; alpha minification preserves the
  scalar smoothness channel without changing RGB or normal processing.
- Selected HardSurface finishes read explicit Gloss from red independently of DDNA alpha;
  the generic unselected RGB-Gloss convention stays unchanged.
- Catalog v3 and the SDK distinguish container occurrences that share Child ordinals across
  inline and external descriptor routes. The SDK exposes exact occurrence selection.
- Read harvestable location presets to the first match or end of the SOC stream, including
  matches beyond 256 MiB. A cancelled Catalog stops long scans between chunks.
- Distinguish proved absent container links from incomplete placement coverage in the selective mining SDK.
- Report missing and rejected Archive keys separately in shop inventory queries and Normal catalog refusals.
- Catalog ship and loadout provenance follows stable source read order across worker counts.
- Blueprint presentation retains authored category GUIDs with incomplete source knowledge when
  matching physical candidates cannot be classified. The Catalog and selective SDK share this
  decision and exclude proven unrelated candidates. Full Catalogs retain the original header evidence.
- Contract scenarios use the original physical Faction for reputation links and preserve the authored GUID for incompatible targets.
- Catalog and SDK: retain explicitly nested installations below empty loadout
  ports, including the original port position and selector.
- Retain an explicitly empty vehicle modification field as original selection evidence
  for the base vehicle implementation. Paint compatibility and vehicle-port origins
  keep that selector alongside their original vehicle XML inputs.
- Accept a verified missing explicit vehicle patch in Paint compatibility. Keep
  incomplete directory and unreadable patch outcomes distinct.
- The catalog reports duplicate GUID owners for indexed location, NPC spawn and Starmap definitions while keeping physical references resolved.
- SDK: expose the authored item-port alignment-axis enumeration status and its
  encryption marker through a typed public accessor.
- Preserve unavailable Item playability inputs when their values could change the decision.
- Propagate a read observer's stop through scoped Record queries.
- Catalog and SDK Loadouts retain ordered subtype restrictions and display keys from vehicle XML
  ports.
- Mission SDK Template and Broker family and GUID queries now apply the Normal
  Catalog's admission policy. Exact RecordIndex queries can inspect excluded
  original records.
- Proved weapon projectile routes retain their exact readable Ammo definitions, including
  secondary ammunition outside the Catalog filter.
- Preserve the exact Modification name in the vehicle cache when both spellings are authored.
- Archive opening preserves the outer directory when binary ZIP comments contain end-record
  signatures, refuses conflicting physical frames, and reports missing outer end records instead
  of certifying a nested empty ZIP as a complete empty Archive.
- Keep Ship variant comparisons usable when the complete original Archive proves that an explicitly authored vehicle patch is absent. Preserve the affected owner's sourced absence and the healthy peers' comparison.
- Keep each physical ship Record's own implementation key when grouping variants. Equal GUIDs
  with different implementations no longer make another ship's base link depend on source order.
- Characters: use the same item's main tint palette when its worn geometry declares none. This
  preserves authored colours in Outfit and character Entity exports.
- Vehicle GLB exports and Blender packages apply the fitted hull paint from either authored
  variant list and preserve the observed sources of the selected model, material and palette.
  Ambiguous selections produce an appearance diagnostic. The Blender add-on applies a slot's
  paint to every material that Blender creates from that glTF slot.
- Report when an attached model lacks an authored item offset helper or its transform cannot be used, while keeping its port placement.
- Align rigid worn parts directly with a valid authored item locator so backpacks such as Palatino Deadlock and DOOM stand upright.
- Report unresolved tagged helpers when a rigid attachment uses the root helper of a skin port.
- Explicit armour overlays use the current compatible authored port for rigid attachments. Newly added
  pieces use a unique free port. Ambiguous, incompatible and unavailable mounts leave out the affected
  rigid piece and report the reason.
- The reduced Basetool catalog and SDK paint queries include compatible
  ATLS exosuits and preserve distinct physical Ships that share a GUID.
- Textured GLB export approximates the standard Hammerhead bow material's Blender package
  reflectance through an optional specular texture.
- All-owner SDK Loadout snapshots resolve small groups in canonical order and release each
  group's resolver evidence while preserving field markers and dependency coverage.
- Windows installer verification can finish when a descendant keeps its output
  open or the runner stops reading the console. The package summary shows the
  last available phase and any separate shell return for interrupted jobs.
  Release checks still require the original verifier result and complete evidence.
- Windows package verification rejects malformed MSI phase events, ambiguous
  worker results and array-wrapped receipts. Repeated JSON properties and
  failed CLI or MCP commands in the journal invalidate a success report.
- Windows package uploads omit the temporary copy of the runtime receipt.
  Release assembly rejects unexpected files and writes checksums and release
  notes with consistent line endings on every platform.
- Limit the number of Records and field contributions held together when
  writing NDJSON with a source companion.
- Preserve encryption markers when deriving storage measurements.
- Respect nearer property overrides when resolving hauling orders and retain
  multiple declarations at the same level.
- Building the Blender extension on Windows now preserves the same ZIP
  member order and permission metadata as the release builder. Identical
  inputs and compression produce matching checksums across platforms.
- Reject empty primitive attributes and skin references without a mesh during Blender preflight.
  Transform-only parents can still carry visible children.
- Read DBA 0x901 clip timing and names. Metadata byte slices can contain 44 or 48 bytes.
  The owned animation header uses a boxed slice.
- Reject truncated CAF and DBA headers and controller tables at the chunk boundary.
  Animation keys can still use a shared pool beyond the chunk.
- Device intake rejects repeated JSON properties before signing and preserves
  timestamp-shaped text through release validation. Maintainers can prepare
  an unchecked Windows desktop receipt from the package and GUI hashes.
- Read finite fractional SCU amounts and container limits in catalog and SDK hauling orders.
  Preserve integer amounts and the stored values for unlimited quantities.
- Both macOS test hosts verify the signed disk image on fresh runners. Release
  assembly requires their checksums to match the distributed image. Standalone
  builds still verify locally. Temporary access failures report visible open
  handles for the affected file.
- Media exports on Windows can publish artifacts whose staging paths exceed the legacy
  Windows path length limit.
- Read shorter IVO node and bone tables when the declared sizes and names identify their offsets.
  Preserve physical ranges for both layouts.
- Release verification checks the exact structure of package scan reports and
  device submissions. It rejects duplicate scan fields and arrays in place of
  individual records while preserving lists of desktop observations.
- Release scans share a deadline across packages and retain progress when a
  report is delayed. Tag assembly checks every package against the report
  from the selected scan attempt before writing the release notes.
- Contract rows, compact SDK summaries and mission board candidates expose
  `fieldOrigins` for handler settings, template previews, calculated success
  rewards and standing requirements. Existing values keep their original
  types. The SDK includes encryption markers. Full catalogs also identify
  the inputs used for each decision. Local generator sources expose the
  origin of their handler slot as `handlerIndexOrigin`. Reduced contracts
  retain the selected markers. Regenerate cached preview exports before
  validating them against the release schemas.
- Expose encryption markers for individual harvest placement matches and configuration references, including empty matches and unresolved inputs.
- Catalog and contract summaries expose individual encryption markers for
  mission string options' linked properties and values. Full catalogs retain
  the inputs used for each target field and unresolved pointer diagnostic.
  Mission links follow stored positions even when distinct fields share the
  same display path or a field name contains dots or brackets.
- Report encryption separately for each wheel and movement setting in Ship exports and SDK queries. An encrypted adjustment to one setting can leave adjacent values unchanged.
- The marker catalog schema rejects a plain-source claim for an unreadable Item or Ship
  variant decision. Its encryption marker can be true or unknown.
- Facility queries on an SDK session honor its language selection for Medical Bed
  injury labels. Standalone queries keep the same keys without loading translations.
- When the Archive directory is incomplete and no system root is visible,
  the Catalog and SDK report the affected placement tables as unavailable.
  A complete search with no roots still establishes absence.
- The reduced Basetool schema rejects invented jump connections, inconsistent jump
  availability, contradictory Shop encryption markers and diagnostics that
  disagree with the inventory resolution.
  Valid version 1 exports keep the same format.
- Contract exports, SDK summaries and board candidates resolve reputation amounts
  by reward type across folders. Refresh cached contracts to pick up missing gains.
- JSON output from `dcb fields` and the SDK field statistics report skip per-value
  source tracking in marker mode. This reduces memory and lock contention on large inputs
  while preserving encryption markers and incomplete-read diagnostics.
- Contract bounds and reputation prerequisites retain a referenced GUID when the target
  Record is missing. Consumers can distinguish that case from an unset requirement.
- Read Arena Commander custom spawn presets from the inline loadout declaration,
  including the title, icon and ordered default item slots.

## [0.4.2] - 2026-11-01

A 3D, character, audio and catalog update.
- **Exports:** ships, creatures and characters export more completely:
  - creatures are skinned, with opt-in animations (`--animations`);
  - story characters get their own heads, and hair follows the head's joints and expressions;
  - stencil decals take the livery's primary decal colour, and glass is see-through;
  - worn parts hide what they cover;
  - `--loadout-pick` chooses a loadout alternative.
- **Blender package:** format 1.8. It states the layer shares and the creature rigs.
- **Audio:** vgmstream `.txtp` files and the object hierarchy of a soundbank.
- **Extraction:**
  - `p4kx convert` converts a folder extracted earlier;
  - `--exclude` Filters;
  - file names that are valid on Linux and Windows;
  - DataForge files open without an Archive.
- **Basetool catalog:** the new kinds `contractTemplates`, `missionBrokerEntries`,
  `cargoManifests`, `contractNpcSpawns` and `contractEntitySpawns`, and the values of the contract
  properties. All are additive, so the catalog stays `schemaVersion` 2.
- **Graphics:** on Windows the window opens Direct3D 12 first and falls back to the other backends.

### Added

- Audio: `p4kx wwise extract --txtp` also writes one vgmstream `.txtp` text file per Wwise event of
  the trigger next to the sounds. It layers an Event's actions and blend containers, chains
  sequence containers, selects the first child of a random or switch container and carries the
  loop of each sound; an event with broken links is marked incomplete, and an event with a sound
  that has no whole file is listed instead. P4KX writes the text only; it does not run vgmstream.
- UI screens: `p4kx ui render --screen` takes `--var NAME=VALUE` (repeatable) to set game
  variables before the bindings are evaluated, e.g. `--var powerstate=1` for a ship that is
  powered on. The report lists the variables in force and the names no canvas of the screen
  reads. The UI tab offers the state "At rest" or "Powered on" and a field for more variables.
- Story characters: the head of a character with a `.RigLogic` file of its own, such as Miles
  Eckhart, now has expressions and a face animation. `p4kx armour glb --loadout` and
  `p4kx character package` write the blendshapes of the head's geometry as morph targets
  (`--expression NAME`, `--no-expressions`), place the facial joints by the head's own skeleton
  file and animate them from the face clips of the character's folder.
- `p4kx-character`: `RigLogic` reads the joint delta records of a rig (`joint_records`,
  `joint_step`, `FaceRig::from_logic`) and `SkinBlendshapes` reads the `BShapesGpu` chunk of a
  head. `RigLogic` no longer implements `Eq`, as it holds the scales of the records as `f64`.
- Assembly: the bone attachments of a character definition, such as the housing of a thruster, are
  drawn at their bone of the skeleton, offset by their position and rotation, as nodes below the
  part in the GLB, the Blender package and the viewer. Their vertices count against the budget.
  An attachment whose file is missing or whose bone is unknown is reported.
- Basetool catalog: the new kind `contractTemplates` lists the `ContractTemplate` Records that
  `contracts[].templateGuid` names: display flags, class settings, deadline, mission properties,
  ship spawn and location links, hauling orders, partial reward payouts, modifiers, owner, mission
  flow, comms and the objective tokens with their handlers, reward contributions, properties and
  texts (game texts, flagged `x-gameText`). A stored name the catalog does not know is `null` and
  counted in the new warning `unknown_template_values`; a template that nests its phases or
  conditions too deep is a failure of the build.
- Basetool catalog: the new kind `missionBrokerEntries` lists the `MissionBrokerEntry` Records, the
  offers of the mission board, with their texts (game texts, flagged `x-gameText`), links,
  availability, schedule, cooldowns, instance limits, reward, deadline, reputation requirements and
  results, mission properties, ship spawn and location links, hauling orders, objectives, partial
  payout, modifiers and mission flow. Contracts name their entry in the new field
  `brokerEntryGuid`. The modifiers `factionHostility`, `hostileMission`,
  `ignoreMissionPlayerCriminality` and `lawLicense` and the flow conditions `anyTokensState` and
  `onMissionStart` are variants of the contract templates too (`anyTokensState` occurs three times
  and `onMissionStart` once on LIVE). A modifier, mission flow condition or action of a struct the
  catalog does not know fails the Record, in a template as in a broker entry, and is listed in the
  failures of the build; the unions of `contractTemplates` changed before the kind was first
  released.
- Basetool catalog: the new kind `cargoManifests` lists the cargo manifests of the Archive (how the
  game fills the cargo grid of a ship it spawns), and every contract entry gains `haulingOrders`,
  what the contract has to haul: commodities in SCU, entities and mission items, with the
  alternatives of an `or`. Schema version 2 keeps its number (ADR-0265).
- Basetool catalog: the new kinds `contractNpcSpawns` and `contractEntitySpawns` list the distinct
  NPC and entity spawn descriptions of the contracts, templates and broker entries with every field
  the Archive states (groups, options, spawn settings, tags, inventory items, the embedded NPC names
  as game texts flagged `x-gameText`). Contracts, contract templates and mission broker entries link
  to them in the new fields `npcSpawns` and `entitySpawns`. The value of an objective property is
  now `npcSpawnDescriptions`, `entitySpawnDescriptions` or `organization` where it was `other`; a
  value of any other struct fails the Record and is listed in the failures of the build. The
  `other` variant of `contractTemplates` and `missionBrokerEntries` was not part of a release.
- Extraction: `p4kx extract --filter` and `p4kx search` take a repeatable `--exclude <FILTER>` that
  leaves out the Entries it matches, with the rules of the Filter, e.g. `--filter 'Data\Objects\*'
  --exclude '*_lod?.cgam'` for all models without their level-of-detail companions. A texture whose
  header is excluded is left out with its parts; with `--convert`, an excluded part of a texture
  that stays is still read to build the texture, and a note says so. A pair that selects nothing is
  invalid input and names the side that removed everything. The Extraction dialog has a **Leave
  out** field with one Filter per line. Filter text is limited to 1024 bytes and 32 wildcards.
- Entity export: the skeleton file a character definition (`.cdf`) names is checked. A missing or
  unreadable skeleton is listed as the notes `skeleton_missing` and `skeleton_unreadable` in
  `entity glb` and `entity package`; the skin is still written. A real-Archive census lists which
  Entities with a `.cdf`, `.chr` or `.skin` outside the human rigs draw.
- Soundbanks: `p4kx bnk objects` prints the object hierarchy of a bank in bank order (type, ID,
  parent, children and, for music objects, segment durations and markers, track clips and playlist
  items with their loop counts), filtered by `--type` or `--id` and paged with `--limit` and
  `--offset`; objects the reader cannot decode are listed and counted. `--json` gives the same
  data.
- DataForge: every `p4kx dcb` command, the DataForge tools of the MCP server and the window
  (Archive menu, **Open DataForge file…**) read a `Game2.dcb` file on disk in place of an Archive.
  The file is recognised by its content; `dcb export --lang` takes the texts from `--archive`.
- `p4kx convert <folder> --out <folder>` converts a folder of files that were extracted earlier
  without conversion: CryXml, split textures, sounds, soundbanks and a DataForge file are written
  as `extract --convert` writes them. The window offers **Convert folder…** with progress and
  cancel.
- MCP: `list_soundbank_objects` lists the `HIRC` objects of a soundbank in bank order, paged with a
  cursor and narrowed by `type` and `id`, in the shape of `p4kx bnk objects --json`. Objects the
  reader does not decode are listed and counted, not skipped.
- GUI: the Extraction summary (with Conversion on) and the Record export summary list the Records
  whose file does not follow their name or record path, with GUID, record path and reason. A
  renamed Record does not count as failed.
- Exclusion Filters: `p4kx grep`, `p4kx verify`, `p4kx convert`, `p4kx socpak verify` and `p4kx
  socpak extract` take a repeatable `--exclude` with the rules of `p4kx search`, and the
  Extraction dialog of the window offers the *Leave out* field for the changes of a Comparison
  side too, with the same texture rule as for the Archive.
- Filter text from outside is bounded everywhere: more than 1024 bytes or 32 wildcards is invalid
  input in every command that takes a Filter, an error of the MCP tools, and a red field in the
  window.
- Library: `convert_folder` of `p4kx-extraction` takes the `FolderSelection` of
  `FolderSource::select` instead of a Filter, and `FolderSource::count_matching` is removed.
- Basetool catalog: a contract lists the payout it states itself in `fixedRewards` (currency,
  amount, maximum and bonus flag as stored). The UEC reward of most contracts is calculated by the
  game and is not part of the Archive, so it stays out of the catalog.
- Basetool catalog: the item `stats` gain the blocks `miningLaser` (throttle, modifiers and filter
  of a mining laser, ship and FPS) and `miningModifier` (activation, charges, lifetime, laser, rock
  and filter modifiers and damage multipliers of a mining module or gadget), and every fire mode
  gains `hitType`, `fullDamageRange` and `zeroDamageRange`. `schemaVersion` stays 2.
- Basetool catalog: `contracts` lists the time to complete, the buy-in, whether a contract can be
  shared or is illegal, once-only, the players per instance, availability in prison, the
  re-accept rules, hidden in mobiGlas and the intro contracts a contract requires. Each value
  that several levels can state names the level (sub contract, contract, handler or template) it
  comes from. Schema version 2 keeps its number.
- Basetool catalog: contracts list the ship spawn descriptions and location queries they state
  (`shipSpawns`, `locationQueries`, `locationPrerequisites`), with the new kinds
  `contractShipSpawns`, `contractLocationQueries` and `missionLocationTemplates`. The queries are
  exported as stored, never resolved to places.
- Basetool catalog: every `contracts` entry has a `description` game text (`x-gameText`, not to be
  passed on to third parties), resolved like the title.
- UI screens: the canvas a canvas widget holds is now the one a style entry or a boolean binding
  picks, so a powered MFD enters the canvases it swaps in (the Avenger Titan MFD with
  `--var powerstate=1`: 206 widgets in 18 canvases instead of 48 in 6). A setting can name the
  canvas it is meant for, `--var mapdisplaymaster::isradar=1`. The UI tab keeps the game state
  and the typed variables across sessions.
- Basetool catalog: every contract entry lists all places it is offered at (`offeredAt`: the
  localities and location objects its prerequisites name, without the five-place cap of
  `pickupPlaces`), the faction it is stated for with the place that names it (`giverFaction`: the
  handler, a positive reputation result or a reputation prerequisite; a rival with a negative amount
  does not count) and the blueprint pools it hands out on success (`blueprintRewards`, per entry,
  so a consumer can tell which sub contract gives a blueprint). The fields are additive in schema
  version 2.
- Entity export: `entity glb --animations` writes the clips of a creature as animations of its
  skeleton. They are the clips the creature's animation database names, found in the animation
  folders of its skeleton's parameter file; additive clips and clips that move no bone are left
  out and listed. Without the option the GLB stays static (ADR-0307).
- UI screens: state tags that a canvas binds to its widgets, the text a text field holds
  (`Type Text` selectors) and animations that hold their last frame are evaluated, so the
  Avenger Titan MFD with `--var powerstate=1` draws its bars, frames and some texts (52 shapes
  and 4 texts instead of none). The report lists every texture the Archive lacks per screen
  (`missing_textures`, and `texture not in the Archive: <path>` on stderr), and the asset
  listing of a screen follows the canvases its styles swap in.
- Entity export: `--loadout-pick <group>=<index>` on `p4kx entity loadout`, `entity glb` and
  `entity package`, the `loadout_pick` parameter of the MCP tool `entity_loadout` and a field in
  the GUI's Entity export choose another alternative than the first of a group of a generated
  Loadout (a creature's or an NPC's). A bare index applies to every group that has it; an index
  beyond a named group is reported as a Loadout issue and the group keeps its first alternative.
  Without a pick nothing changes.
- Entity, armour and Interior exports: the JSON report of `p4kx entity glb`, `armour glb` and
  `interior glb` carries `unresolved_layers`, the number of layer files of the material libraries
  that are missing, unreadable or over the load budget, and `first_unresolved_layer`. The Export
  of an Entity as GLB shows them in its summary, in German and English.
- UI screens: `--var landscapecanvasguid=<record path or GUID>` puts a page in the powered MFD
  (`portraitcanvasguid` for the portrait view), and `--var mfdviewname=<name>` names it in the
  tab bar, which now draws its chevrons and its name on every page. The pages of the Avenger Titan
  MFD (power, weapons, scanning, diagnostics, shields, configuration, communications and self
  status) can be rendered one by one and compared with the game.
- MCP: the `entity_loadout` tool states the `notes` of an Entity next to its `issues`, in the
  shape of the CLI JSON: what the Archive cannot decide, such as an `assortment_requirement`.
- Basetool catalog: the `contractProperties` of `contractTemplates` and the `missionProperties` of
  `missionBrokerEntries` state their value in the new field `value`, the same union as the
  properties of an objective, with the types `missionItem`, `aiName`, `combinedDataSetEntries`,
  `haulingOrders`, `reward`, `timeTrialRace` and `starMapLocation` added to it. `valueType` stays.
  A value of any other struct fails the Record.

### Changed

- Armour and Character export: a head at `--lod 1` and up now has its expressions as morph targets,
  carried from level 0 over its surface, so the face animation drives them at every level. By
  default all expressions are written at every level; `--expression` and `--no-expressions`
  apply at every level. The expressions make the file of a distant level about four times
  larger, so `--no-expressions` shrinks the files of distant levels.
- Layered materials: the layer files of one ship are fetched and parsed once for all its material
  libraries, and one load reads at most 64 MiB of them. `p4kx model info` and the MCP model tools no
  longer read layer files. The Export as GLB summary lists how many layer files are missing, as
  `p4kx model glb` does.
- Armour: a worn piece whose Record hides a port (`HiddenParts`) leaves out the piece at that port:
  a hat hides the hair, an undersuit the clothing under it, a jacket the shirt. The piece is
  reported as `part_hidden`, and the body shows where it covered it. A clothing chunk whose
  condition names no port and no tag now covers its zone; a chunk conditional on ports or tags
  still covers nothing and is reported as `clothing_conditions_undecided` when it names a zone of
  the body. A garment partly covered by another is still drawn whole (ADR-0279).
- Characters: the hair, brows, lashes and beard of a head are bound to the head's facial joints
  through the skin weights of the head vertices around them, so a facial animation moves the beard
  with the jaw and the lashes with the eyelids (ADR-0299).
- Releases: the checksum files are now `SHA256SUMS.txt` and `SHA3-512SUMS.txt`, so they open in
  any text editor with a double click. The release notes and the verification guide use the new
  names.
- Entity export: `entity glb` and `entity package` fail when the main geometry of the Entity
  itself is not in the Archive (exit code 2) or cannot be read (exit code 3), naming the file, and
  write nothing; before they wrote a GLB or package without meshes. A part below the Entity that
  cannot be drawn is still listed and skipped.
- Extraction and Record export write only file names that are valid on both Linux and Windows,
  whatever the platform. An Entry with a forbidden character, a Windows device name, a trailing dot
  or space, a part over 255 bytes or a full path over 260 characters is reported with the rule it
  breaks and the run goes on. Entries that differ only in case count as a collision. A Record with
  such a name is written under its GUID, a record path with such a part is escaped (`a|b` becomes
  `a%7Cb`), and the report lists each of them.
- Window: a DataForge file opens as its DataForge only, with no Entry table, no folder tree and no
  Entry counts in the status bar, and the Search tab is hidden for it. `p4kx dcb`, the MCP server
  and the window read a DataForge file through one shared source type.
- Audio: the sound files of `p4kx wwise extract` and `p4kx entity audio --extract` and the `.txtp`
  files take their names from the portable file-name rule of the extraction. A forbidden
  character becomes `%` and two hex digits instead of `_`, letters beyond ASCII and spaces are
  kept, and names that differ only in case stay distinct. A sound whose path is too long is
  reported as failed instead of aborting in the file system.
- Entity export: `entity glb` writes a creature, an Entity whose root geometry is a character
  file with a skeleton, with its skins bound to that skeleton: the bones as nodes, one glTF skin and
  joints and weights on the skinned meshes, so it can be posed in Blender or a viewer. Bones the
  skeleton lacks follow their nearest parent and are listed as `bones_not_in_skeleton`; a creature
  whose skeleton is missing or unreadable stays static. The JSON report counts `bones` and
  `skinned_meshes`.
- Record JSON, Record XML and Query JSON: a Reference to a Record that does not exist keeps its
  error value and also carries the GUID of the missing Record, as `"guid"` next to `"error"` in
  JSON and as the `guid` attribute of `p4kx:error` in XML. The Record JSON schema accepts it, and
  exports without it still validate.
- Game texts: leading and trailing blanks and line breaks are removed from the texts of the Basetool
  catalog and from the text the Localisation tab copies, e.g. `Antium Arms Moss Camo ` is now
  `Antium Arms Moss Camo`. Record XML and JSON, `p4kx loc` and `dcb export --lang` keep the text
  as the `global.ini` stores it.
- Entity export: the `--help` text of `entity glb` and `entity package` and the exit-code section
  say that a missing (exit code 2) or unreadable (exit code 3) geometry of the Entity itself
  fails the run and writes nothing.
- Basetool catalog: the `names` of a `missionLocationTemplates` entry carry the `displayName` game
  text (`x-gameText`) again, with its English and German text, instead of only the `nameKey`.
  Where the German file lacks a key, `de` is `null` and the Basetool falls back to `en`.
- Blender package: `entity package` of a creature whose skeleton the Archive holds writes one
  skinned GLB with the skeleton, the skins and the parts on its bones, and its `scene.json` says
  so in the mesh's `rig`. The Blender add-on imports it as an armature with skinned meshes. A
  creature without its skeleton stays a set of static meshes. Package format 1.8: `rig.body` is
  optional and the part origin `skin` is new (ADR-0316).
- Entity assembly: a worn Entity whose port another worn Entity hides by its `HiddenParts` (a
  hat hides the hair, an undersuit the clothing under it, a jacket the shirt) is left out, as in
  the Armour, and reported as `part_hidden`. It covers no zone of the body, so the body shows
  where the hidden garment covered it (ADR-0304).
- Screens: bound sizes, anchors, pivots, scales, positions, paddings and margins are evaluated at
  rest, and the text of a text field takes the colour of an entry that selects it by its parent.
  The powered MFD of the Avenger Titan now draws its header and counters.
- Entity export: the Requirement of a loadout assortment and of its groups is now read. A group
  that names no tag always applies. A group that depends on tags of the spawn still applies and is
  noted as `assortment_requirement` in the new `notes` of `entity loadout`; it is not an issue and
  does not appear in the catalog's loadout `issues`.
- Window: on Windows the graphics instance opens Direct3D 12 only, so the Vulkan loader, the
  Vulkan drivers and the overlay layers injected into them are no longer loaded. A machine where
  Direct3D 12 yields no adapter or device within a few seconds falls back to the default backends,
  and `WGPU_BACKEND` still overrides the choice.

### Fixed

- Blender add-on: a layered material without a blend map, mask map or vertex colours shows its
  layers by position and `WearBlendBase` as the GLB does, instead of only the first layer; a layer
  that is the only one with weight is shown. The package (format 1.5) states the shares per layer
  (`layer_shares`). A texture that cannot be loaded falls back to the material's colours instead
  of a black image, and decals with a stencil map take their `StencilDiffuseColor` and
  `StencilOpacity`.
- Screens: a canvas with the coordinate method `aspectOverridesWidth` or `aspectOverridesHeight`
  is laid out in the whole box of its canvas widget instead of a box of the aspect of its own
  size. The footer and header of every MFD page now span the screen. ADR-0106 records which layout
  guesses the cockpit screenshots of the Gladius and the Constellation confirm, refute or leave open.
- Characters: the body of a CHF character takes the base material and skin tone the character
  chose for it, so body and head match at the collar instead of a pink body under a dark head.
  The strands of a short beard that hang below the chin are the beard's own data and stay.
- Assembly: the face parts of a head (eyelashes, teeth, eyes, brows) take the sub-geometry tagged
  with the head's flags before the one tagged for the body, in `entity glb` and `entity package`
  as in `armour glb`. Miles Eckhart's eyelashes are his own again instead of the generic male ones.
- Armour: the natural colour of a hair material clamps its tint and dye to 0..1 and ignores a
  tint or dye with fewer than three components, so a bad value no longer reaches the exported
  base colour.
- Blender add-on: an `Illum` material with a specular map now multiplies that map by its `Specular`
  colour, as the GLB writer does. The Cutlass Black's landing gear, engine pipes and nozzles come
  out dark metal instead of light, almost white, metal. A specular map on a material without a
  `Specular` colour (default 0.04), including materials of 1.0 packages, no longer gives metal,
  matching the GLB writer.
- Assembly: the body of an NPC is found by its `Char_Body` attach type and the folder of the
  variant's body skin instead of an exact skin file name, so a body that names another skin file of
  the same variant is cut too. A cut that finds no body part, several, or one of another variant
  is not made and is reported as `body_zones_unknown`.
- Blender add-on: glass with the generation mask `PER_VERTEX_TINT`, such as the lamp lenses of the
  Cutlass Black, takes its colour from the vertex colours instead of being plain white glass.
- Blender add-on: glass is see-through in EEVEE and the viewport's Material Preview. Its alpha
  follows the glass colour (clear glass 0.15, darker tints more opaque) and the palette colour
  follows `GlassTintStrength`. In Cycles the same alpha makes glass lighter and less tinted.
- Materials: stencil decals (`MeshDecal` with `STENCIL_MAP`, such as the branding of the ANVL
  Paladin) are cut out by their stencil map in the GLB export and in the Blender add-on instead of
  being drawn as solid quads. The motif takes `StencilDiffuseColor` and `StencilOpacity`, a
  `StencilTintOverride` takes the primary palette colour, and a decal whose motif the game fills in
  at run time (`$TintPaletteDecal`) is left out. Blender packages are format 1.6: the stencil map
  has the texture usage `stencil` and each stencil decal states `stencil`.
- Entity export: the head, teeth and eyes of a story character such as Miles Eckhart are his own
  skins, as in the armour export, instead of the generic head skins.
- GLB export: `COLOR_0` is written only on the primitives whose material reads the vertex colours
  (glass with `PER_VERTEX_TINT`, layered surfaces without a blend map). Glass such as the hull
  windows of the Cutlass Black is no longer tinted and faded by mask data in glTF viewers. Blender
  packages are format 1.4: each material description states `reads_vertex_colours`, and the add-on
  builds its vertex-colour nodes from it.
- Assembly: an item port of a creature's skin, such as the collar of a Kopion, is placed at the
  bone of the creature's skeleton its helper names instead of at the origin with the note
  `helper_not_found`. A helper no skeleton holds stays a listed note.
- Entity export: creatures whose Loadout is generated at random from loadout assortments, the
  Quasigrazers, now draw their body skin and eggs; P4KX takes the first alternative of each group.
  A creature whose Loadout file the Archive lacks, such as the Aloprat, lists
  `loadout_unreadable` with the reason instead of exporting an empty scene silently.
- Entity Assembly: the mobiGlas of a human NPC and the items its body holds, such as the tumbler
  of Miles Eckhart or the weapons in the right hand, hang on the body bone their port names
  instead of sitting at the origin between the feet. A rigid prop on a skin port is placed like a
  bone attachment; skins, clothing and other character items keep their bind pose. A helper that
  the skeleton of a human root holds is no longer listed as `helper_not_found`.
- Blender add-on: dark tinted glass is no longer nearly opaque in EEVEE. Glass tints the scene
  behind it by its colour, as the game's glass does, and EEVEE and Cycles now agree.
- Catalog: the cooldown of a contract or sub contract that overrides it through a parameter
  override (`PersonalCooldownTime` and similar) is exported with the override's value and level;
  `cooldownLayer` is now `handler`, `contract` or `subContract`, and the new `cooldownLayers` names
  the level of each cooldown field.
- Basetool catalog schema: the closed value sets `FactLayer`, `StandingLevel`, `SpawnLevel`,
  `HaulingSource`, `HaulingItemKind`, `LocationCount`, `CargoFillType` and `CargoSpawnKind` are
  strings with their known values in `x-values`, so a catalog with a new value still validates.
  The catalog data does not change.
- Hologram render on the software adapter: on Windows the software adapter now opens a Direct3D 12
  instance only, so the Vulkan drivers and the capture overlays injected into them are no longer
  loaded. That removes the multi-second start-up stalls and the rare crash (exit code 2173) seen
  under load.
- Viewer: releasing the graphics device no longer blocks `p4kx ui hologram` or the window for
  longer than a time limit. The command waits for the queue to go idle and drops the device on a
  worker thread, and prints a warning that names the stage the driver stopped in when it did not
  finish in time; the window ends the process with status 4 ten seconds after it has saved its
  settings and leaves a note in the settings folder.
- Characters: at `--lod 1` and up the hair, brows, lashes and beard follow the expressions of
  the head like at LOD 0 (ADR-0305). The GLB of a dressed character grows by about three and a half
  times with expressions at every level; `--no-expressions` writes the small file.
- Entity Assembly: the clothing and armour of a generic NPC no longer appears as a cardboard box or
  armour crate at the origin of the character. When the head names no body, the body Entity
  decides, the clothing takes the `Male` or `Female` models of the body, and the body skin is cut
  under it. A worn item whose only geometry is a world prop is left out and listed as
  `world_prop_not_worn`.
- UI screens: the constant of an integer comparison in a screen (`seatdashboard/currentmode`
  equal to 4, say) was read as zero, so the powered MFD drew every mode of its self-status page at
  once, with two large light-blue blocks at the lower corners. A runtime image such as the ship
  diagram no longer fills its box with a colour, a notification of the power page is no longer
  drawn at rest, and the arrows of the tab bar take their colour.
- Materials: a stencil decal with a `StencilTintOverride` of 2, such as the logos of the RSI Ursa
  Medivac, paints the red, green and blue masks of its stencil map with the livery's decal colours
  in the GLB export and in the Blender add-on, instead of one grey from the primary palette
  colour. Blender packages are format 1.7: a palette states its `decal` colours and such a decal
  has the `palette` value `decal`.
- Characters: an NPC with the generic head (most NPC archetypes) now takes its body from its
  `Char_Body` Entity in `p4kx armour glb --loadout`, the character window and `p4kx entity glb`,
  so a female NPC is no longer built on the male body. `body` of the `p4kx entity glb` report gains
  `named_by` and `named_by_head`.
- Ursa Medivac and every other layered hull: a GLB no longer multiplies the layer shares stored in
  the vertex colours into the hull colour, so the Respite livery is dark grey and black instead
  of purple. The Blender package is unchanged.

## [0.4.1] - 2026-10-28

A catalog and release-process update. The Basetool catalog gains these kinds and fields; all are
additive, so the catalog stays `schemaVersion` 2:
- the scan signature of mineable rocks;
- the crafting stations with their queue limits, crafting-time modifiers and the ships that mount
  them;
- contract cooldowns;
- the older loot Records;
- a more precise `playability`, checked against the RSI ship matrix.

Every Release from now on carries a VirusTotal report, build provenance with attestation bundles,
CycloneDX SBOMs and SHA-256 and SHA3-512 checksums.

The third-party notices and P4KX's own licences ship as Markdown. The README and the documentation
are brought up to date, and every GitHub Action is pinned to a commit. There are no breaking
changes.

### Added

- Basetool catalog: the new warning `harvest_locations_without_object` counts the harvestable
  locations that have no starmap object although one is recorded above their container, with one
  line per reason: the object is not in the starmap objects, 64 or more mining claim markers lie
  above, or a marker has no object above it.
- Basetool catalog: the kinds `legacyLootTables` and `legacyLootArchetypes` with the older loot
  Records, so that `lootConfig.lootTableGuid` of a slot resolves. The loot container scan sums all
  `.soc` files of a container and warns about placed containers the Archive lacks and about entity
  files that name several containers or multi configs.
- Releases: every Release now carries `SHA256SUMS` and `SHA3-512SUMS`, a CycloneDX SBOM per
  binary, Sigstore attestation bundles for offline verification with `gh attestation verify`, a
  VirusTotal report of the MSI and the portable ZIP, and GitHub's list of merged pull requests.
- Basetool catalog: the new kind `mineableEntities` lists the mineable rocks and deposits with
  their composition, mining parameters, radar contact type and scan signature. The slot of the
  scan signature is the one the radar parameters name; the raw `signatures` are exported too.
- Basetool catalog: the new kind `crafters` lists every crafting station with `maxJobsInHistory`
  and, per queue, `maxJobsInProgress` and `maxJobsWaiting`. The Archive holds no per-player
  blueprint cap; these are its only crafting limits.
- Basetool catalog: each contract carries its cooldowns (`hasPersonalCooldown`,
  `personalCooldownTime`, `personalCooldownTimeVariation`, `abandonedCooldownTime`,
  `abandonedCooldownTimeVariation`) and `cooldownLayer`, the level that states them. The numbers
  are as stored; the Archive does not state their unit.
- Basetool catalog: the `crafters` kind carries `baseCraftingTime` and the crafting `modifiers`
  (type, `timeMultiplier` and the blueprint categories a modifier applies to), per queue the
  accepted blueprint categories and process types, and the `type`, `subType` and `size` of the
  crafter, which a ship's crafter port is matched against. A modifier type, condition or queue
  rule the export does not know is kept by name and reported in `issues`.

### Changed

- The third-party notices are now `THIRD-PARTY-NOTICES.md`, a Markdown document with a table of
  every Rust crate (version, licence, link) and the licence texts in fenced blocks. P4KX's own
  licences also ship as `LICENSE-MIT.md` and `LICENSE-APACHE.md`. The portable ZIP and the MSI
  carry the Markdown files next to the plain licence files.

### Fixed

- Catalog: the `AI_Super` ships of Anvil Hornet F7C Mk II and RSI Perseus are `ai` instead of
  `player`, and those of Drake Corsair, RSI Polaris and MISC Fury are `ai` instead of `null`. The
  `playability` rule reads the Record tag `SystemsDesign` as an AI marker.
- Catalog: Basher, Sabre Raven EX, Skylark, Railen, S-65 Stingray, Tyilui and Constellation Mk V
  Centaurus are `player` instead of `null`; an exploding hull no longer keeps a `ReadyToInclude`
  ship out of `player`.

## [0.4.0] - 2026-10-28

The fourth Release brings the 3D side of the tool:
- whole ships and vehicles as Assemblies, with Loadouts, palettes, textures and landing gear, in the
  GLB export and the 3D viewer;
- interiors, characters and armour with their faces and animations;
- the Blender package and its add-on;
- MFD screens and holograms;
- Wwise sound resolution.

The Basetool catalog adds:
- ship insurance and the item recovery rules;
- mining compositions and harvestable locations;
- factions, reputation, mission types and localities;
- loot tables and placed loot containers;
- a playability class for ships and items.

The GUI follows P4KX's own theme and fits the smallest window without sideways scrolling.
Differential tests compare P4KX with the output of unp4k, unforge and StarBreaker.

Breaking changes:
- The repository moved to `p4kx-org/p4kx`, which changes the Record XML namespace and the Record
  JSON schema `$id`.
- The Basetool catalog and the ship base data are now `schemaVersion` 2.
- The default CSV of `dcb query` and `dcb fields` changed.
- Several library types changed; see Changed.

### Added

- MCP server: the tools `list_chunks`, `get_model_info` and `list_model_items` list the chunks of a
  chunk file Entry and summarise a model Entry (nodes, meshes, levels of detail, materials, bones,
  animations), paged and without returning chunk data. Unknown chunk types are marked, and broken
  or missing files give clear tool errors.
- Assembly export: `p4kx entity glb --materials textures` embeds the diffuse, normal and
  metallic-roughness textures of every part, each image once however many parts use it (liveries
  share it unless a specular map bakes the palette colours in), at the mip that `--texture-mip` picks for the whole Assembly. Textures that cannot be read
  keep the plain colour and are listed in the report.
- Assembly export: the tint palette of each part, the one its Entity names or else the default of
  its material library, gives the colours of the materials that take one, so liveries look right.
  A palette that cannot be resolved is listed (`palette` issue); the part falls back to the
  colours of its library.
- Entity: `p4kx entity loadout` and `p4kx entity glb` take `--exclude <port>` and
  `--replace <port>=<entity>`, each repeatable, to export a ship without its weapons or with
  other components. A replacement is checked against the port's item types and sizes, from its
  definition in the Record or from the vehicle implementation, and rejected with the reason
  (exit code 2); the replacing Entity brings its own Loadout. The Loadout tree marks the ports
  `excluded` and `replaced`.
- GUI: the new Entities tab lists the ships, vehicles and weapons of the open Archive, searchable
  by class name and record path and filterable by kind. Selecting an Entity shows its Loadout as a
  tree of ports and attached Entities, where a branch can be left out and an Entity replaced by
  another one that fits the port's item types and sizes. "Export as GLB…" writes the Entity with
  those changes as one GLB with the level of detail, material (plain colours or textures, with
  the tint palettes of the Entities) and texture size choices, which are remembered. The export
  runs in the background with progress and cancel and ends with a report of the parts that could
  not be resolved and the textures that are missing.
- Assembly: `PortNode::constraints` returns the port's constraints built once, `LoadoutChanges`
  can be edited in place (`set_excluded`, `set_replacement`, `remove`, `action_for`), and
  `EntityCatalogue` lists every Entity with its kind and item facts for pickers.
- GUI: the Entities tab shows the selected Entity with its Loadout in a 3D view above the tree.
  The view draws the same Assembly the GLB export writes, at the chosen level of detail (0 to 3)
  and with plain colours or the diffuse textures, with the tint palettes of the parts. Leaving a
  port out or replacing an Entity builds the view again; "Hide" and "Show" in the tree hide a
  branch in the view only. Parts that share a model are uploaded once and drawn as instances,
  parts outside the view or smaller than a pixel are not drawn, and the Assembly is built in the
  background with progress and a stop button. "Export as GLB…" starts with the detail and
  materials of the view.
- 3D viewer: a model with bones shows a bar under the view with a Skeleton checkbox that draws its
  bones over the model. A skinned model also lists the animations that move its bones, and plays,
  pauses, loops and scrubs the chosen one on a timeline; the vertices are skinned on the graphics
  device. The preview panel opens taller for models to make room.
- Interior: `p4kx interior glb <archive> <container>... --out <file>` exports a socpak container as
  one GLB: the models its `.soc` files place, at their transforms, and the containers nested in it
  at their position and rotation, recursively. Cycles, missing containers, files and models are
  listed. `p4kx-model` reads object container descriptions and the `IncludedObjects` of `.soc`
  files.
- Interior: `p4kx interior glb` also places the props of the `.soc` entities and writes their lights
  with `KHR_lights_punctual`: point, spot and directional lights with colour, intensity and range
  (the intensity is the raw engine value and the colour an approximation).
  Ambient and planar lights, which glTF cannot express, are listed. The JSON report gains `props`
  and `lights`. `p4kx-model` reads the entity chunk of a `.soc` file (`SocEntities`).
- Interior: `p4kx entity glb <archive> <entity> --interior --out <file>` adds the rooms of a ship
  to its GLB. The socpak containers the Entity's Record names (`VehicleComponentParams` and
  `SObjectContainerComponentParams`) are placed at their bone of the hull with the Record's
  offset, below an `Interior` node of the Entity, with the containers nested in them. Containers
  and parts that cannot be resolved are listed; without the flag only the hull is written.
- Entities tab: the checkbox Interior in the 3D view builds the rooms and props of the Entity's
  object containers in the background, with progress and Stop, and shows them with the hull;
  switching it off hides them without building again. The Entity export has the same choice,
  remembered with the other options, and a socpak Entry in the Archive offers Export Interior as
  GLB with level of detail, materials, progress and a report.
- Library: `Interior::build_watched` and `EntityInterior::build_watched` can be stopped and report
  their progress, and `Interior::write_glb_with` embeds textures.
- CLI: `p4kx wwise extract <archive> <trigger> --out <folder>` and `p4kx entity audio --extract
  <folder>` write the sounds of an audio trigger or an Entity as Ogg, WAV or raw WEM files named
  `<trigger>[_<WEM ID>].<ext>`, safe for the file system and unique. A sound that cannot be
  decoded is reported and written unchanged; `--conflict` decides about existing files.
- GUI: the new Sounds tab lists the audio triggers of an Entity (by class name, GUID, record path
  or the selected Record) and searches triggers and Wwise events by name. Each trigger shows its
  sounds with soundbank, WEM ID, source kind and language; a sound plays with the audio player,
  and the sounds of a trigger or of the whole list are exported as Ogg, WAV or raw WEM with the
  trigger name in the file names, with progress and cancel. The audio is indexed off the UI thread.
- Armour: `p4kx armour glb <archive> --piece <entity> --body male|female --out <file>` writes
  pieces of armour and clothing worn on the default body of a variant as one skinned GLB: the
  body's skeleton once as bone nodes, the skin of the body, and for every piece the geometry its
  Record names for the variant's tag, skinned to the skeleton by bone name. `--piece` can be given
  several times; a piece with no geometry for the variant or whose model cannot be read is
  skipped and listed. `p4kx armour bodies` lists the variants.
- Armour: `p4kx armour glb --loadout <loadout>` takes the pieces from a Loadout instead of a list:
  an Entity's default Loadout by class name, GUID or record path, or an XML Loadout by its path in
  the Archive or as a file on disk. The armour and clothing anywhere in its tree are worn, other
  items such as weapons are not; entries that cannot be resolved are listed. `--piece` can be
  added: it takes the place of the Loadout's piece of the same item type, or is added.
- Characters: `p4kx chf glb <archive> <file> --out <file>` writes the head of a CHF character as
  one skinned GLB: the head skin of the character's head rig, shaped into the character's
  neutral face by its face DNA, worn on the default body of the character's body variant. The
  DNA rig reader (`p4kx-character`) reads the neutral and expression morphs, joint and region
  weights and delta records of the rig. Hair, eyes, teeth and expressions follow later.
- Characters: `p4kx chf glb` now dresses the head. The teeth, eyes, hair, brows, lashes and beard the
  character wears are in the GLB: the eyes and teeth shaped by the face DNA, the rest following
  the shaped head. The character's material choices are applied (its head material, skin tone,
  iris colour, hair melanin and dye) and the textures of the skin, eyes and hair are embedded
  (`--materials`, `--texture-mip`); hair cards are cut out by their opacity maps. Items,
  materials and textures the Archive does not have are listed in the report.
- Characters: `p4kx chf glb` writes the expressions of the head rig as named glTF morph targets of
  the head (399 for the male and 406 for the female default character, e.g. `CTL_expressions
  blinkR`), mixed by the character's DNA so that they move the character's own face, and stored as
  sparse accessors (3.3 MB for a head). `--expression NAME` (repeatable) limits them and
  `--no-expressions` leaves them out; only LOD 0 has expressions. `p4kx-gltf` writes morph targets
  (`RigPiece::with_morphs`), `p4kx-character` reads the `RigLogic` names and blends the
  expressions, and the GLB checker of the testkit validates sparse accessors and morph targets.
- Characters: `p4kx chf glb` and `p4kx armour glb` take `--anim NAME` and `--anim-from ENTRY` and
  write body animations on the body skeleton. For a CHF character, face animations are evaluated
  through the rig logic of the head into the poses of the facial joints and the weights of the
  expression morph targets. The facial joints of the head skin are now part of the skeleton, at
  the character's own joint positions, and the head is skinned to them.
- Characters tab: composes a Character from a body, a head (a CHF file of the Archive or one you
  pick), pieces of armour and clothing and a Loadout, shows it in the 3D view with skeleton overlay,
  previews the expressions of the head, lists the pieces that could not be fitted, and exports it as
  GLB with progress and Stop.
- Blender package: `p4kx entity package <archive> <entity> --out <folder>` writes an Entity as a
  folder that does not depend on Blender's file format: `scene.json` (format version, source
  Channel and Build, node hierarchy with names and transforms), one GLB per distinct mesh, shared
  by every node that draws it, and the textures of the materials as PNG, each written once. The
  folder is written beside the target and moved into place when complete, and the JSON Schema of
  `scene.json` is checked in. See `docs/blender-package.md`.
- Blender package format 1.1: `scene.json` describes every material of the meshes and of their
  layers as the game defines it (shader, generation mask, texture slots with their UV modifiers,
  layers with tints, tiling and palette entries, shader parameters kept as name and value), lists
  each tint palette once, and the package holds the textures of every slot. `p4kx entity package`
  reports the materials and palettes. Packages of format 1.0 stay readable.
- Blender: the new add-on in `blender_addon/` imports a Blender package with File > Import > P4KX
  Package. It keeps the hierarchy, names and transforms, imports shared meshes once as linked
  instances, loads the textures and gives the materials a basic node setup. A package with a
  newer format version is refused with a message to update the add-on. It targets Blender 5.2 LTS.
- Blender add-on: material node trees from the package's material descriptions (format 1.1):
  layered surfaces blended by their masks, palette tints, wear, glass, decals, holograms and
  alpha modes, with shared node groups. Unknown shaders get a basic material and a warning.
- Blender package: `p4kx entity package --interior` writes the Entity's Interior into the package
  (format 1.2): containers, models and props as nodes and lights as nodes with type, colour, raw
  intensity, range and cone angles. The schema and `docs/blender-package.md` describe them. The
  Blender add-on builds the containers and instances and creates Blender point, spot and sun
  lights; the import option *Light strength* scales their energy.
- Blender package: `p4kx character package <archive> --out <folder>` writes a Character, the head
  of a CHF file and the armour and clothing of pieces or a Loadout on a body, as a package of
  format 1.3 with one skinned GLB that holds the skeleton, the head's expressions as morph targets
  and the animations. The Blender add-on imports it as an armature with shape keys and actions
  that can be posed and animated. `p4kx_blender::write_character_package` is the entry point for
  front-ends.
- Library: `Mesh` and `PackageSummary` of `p4kx-blender` no longer implement `Eq`, because they
  hold floating-point values now.
- Desktop window: the export of an Entity offers "Blender package" next to "GLB file". The package goes
  into a folder you pick, which may be new, empty or hold an earlier package that is replaced as a
  whole. The export shows its progress with Cancel and ends with a report of what the package holds.
- Release: every GitHub Release now attaches the Blender add-on as `p4kx_importer-<version>.zip`
  next to the MSI and the portable ZIP. Its version always equals the Release version; `cargo
  xtask` fails when the add-on manifest and the workspace version differ.
- CLI: `p4kx ui screens <archive> <entity>` lists the `BuildingBlocks` screens of an Entity and of
  its Loadout (MFDs, radar, annunciators, HUD) with the canvases, textures, vector graphics, movies
  and localisation keys each uses and the widgets by element type; `p4kx ui render <archive>
  --screen <canvas>` renders such a canvas as a PNG or SVG still through the GFx renderer: the
  layout and the boxes, circles and polygons in the colours of the style cascade. Texts, textures
  and the other widget types without a renderer are left out and listed (exit code 1).
- UI renders: the radar screens of ships (`p4kx ui render --screen`, for example
  `components/map/mapdisplaymaster`) list what the game fills at run time by its reason (maps, 3D
  models and windows, stalk lines) instead of as widgets without a renderer, and separators draw
  the canvas of the ModularKit that holds their look. A custom shape without a graphic draws the
  box its style gives it and is listed as a graphic the game sets at run time.
- CLI: `p4kx ui hologram <archive> <entity> --out <file.png>` draws the hologram of a vehicle as a
  PNG: its Assembly with the Loadout, as a transparent tinted shell with a glowing edge, seen
  through the camera of the game's `UIHoloVehicle_Config` Record (field of view, view angle and
  distance factor, each overridable). `--size`, `--background` (`transparent` or a colour with
  alpha), `--view-angle`, `--elevation`, `--tint`, `--opacity`, `--glow` and `--software` shape
  the picture. It is drawn offscreen without a window, by the renderer the 3D viewer uses.
- GUI: a UI tab browses the GFx and SWF files of the Archive and the screens of every ship or
  vehicle, draws the picked one off the UI thread, lists what the drawing left out, and exports
  it as PNG or SVG like `p4kx ui render`.
- Keyboard: the lists of the Extraction summary and the summary of the DataForge tab take the focus
  with Tab and scroll with the arrow keys, Page Up, Page Down, Home and End.
- Textures: array and volume textures decode per image. The Extraction and `p4kx texture png`
  write one PNG per array element (`<name>_layerN`) or volume slice (`<name>_sliceN`), and the
  Image tab tiles the images on one sheet and names the number of layers. `R16G16_FLOAT` and
  `R32_UINT` textures decode too.
- Library: `p4kx-cryxml` gains `compare_trees` and `TreeComparison`, which count where the child
  table of a CryXml file differs from the tree its parent indices give. The reader itself is
  unchanged; on LIVE the child table never changes the output (ADR-0142).
- Record export: the flat value export writes one row per leaf value of the Records, as CSV
  (`values.csv`, for spreadsheets) or NDJSON (`values.ndjson`), with the Record GUID, name and
  path, the field path, the array indices, the kind, the value and the target path of a Reference
  (`docs/record-flat.md`). `p4kx dcb export --flat --format csv|ndjson` writes it, `--lang` adds
  the resolved text of localisation keys and `--csv-raw` writes the exact values without byte order
  mark and without the leading `'` that keeps a spreadsheet from running a text as a formula; the
  Record export dialog of the desktop app offers the three flat forms. There is no SQLite output
  (ADR-0112).
- Wwise: the soundbank reader decodes the music segments, tracks, switch containers and
  playlists, the node base parameters of sounds and the soundbank a Play action names. Trigger
  resolution follows them, and PlayEvent actions, to sounds; a Play action that names another
  soundbank is a broken link of the new kind `other_soundbank`. Entities also name audio
  triggers through string fields whose name contains `audioTrigger`, e.g. the audio trigger name
  of a melee weapon.
- Library: `HircValue` and `HircObject` of `p4kx-audio` no longer implement `Eq` and `Hash`,
  because the music objects hold floating-point values now. `SoundSource.parent_id` and
  `ActionTarget.bank` are new public fields, and `BreakReason` has the new variant
  `OtherSoundbank`.
- Textures: floating-point textures (`R16G16B16A16_FLOAT`, `R32G32B32A32_FLOAT`, `R16_FLOAT`,
  `R32_FLOAT` and the others) are high range like BC6H. The Extraction and `p4kx texture png`
  write them as OpenEXR with 32-bit float RGB, one file per image, and 8-bit output is
  tone-mapped (ADR-0010, ADR-0123). Textures in `R11G11B10_FLOAT`, `R9G9B9E5_SHAREDEXP`,
  `R32G32_FLOAT`, `R32G32B32_FLOAT`, `R8_SNORM`, `R8G8_SNORM` and `R8G8B8A8_SNORM` decode too.
- Models: a mesh that stores no normals gets smooth normals computed from its triangles
  (`Mesh::normals_computed`); quantised positions can be read with the model box
  (`Model::read_with_box`); `LodSelection::OnlyOrBase` reads a missing level from the base meshes
  and reports an issue instead of failing; nodes keep the scale, geometry type and `key=value`
  properties of the node table and the model its list of material indices. `p4kx model info`
  shows them (ADR-0119).
- Record XML and Record JSON: a Record now carries its name and, in a version 8 DataForge, its
  tag. Record JSON has `$name` and `$tag` after `$path`; Record XML has the root attributes
  `p4kx:name` and `p4kx:tag` after `path`, and the root of every document declares `xmlns:p4kx`.
  Version 6 and Records without a tag have no tag. The Comparison reports the tag next to the
  name and treats a different tag as a change of the Record; the Comparison window shows it as a
  row of its own. The change is additive; the Record
  JSON Schema and the Comparison report schema are updated (ADR-0124).
- MCP server: `list_entries`, `search_entries`, `read_entry_text` and `read_entry_bytes` read
  inside socpak containers with paths like `outer.socpak::inner.socpak::path`. New tools:
  `image_preview` returns a DDS texture as a PNG image block (chosen mip, cubemap face),
  `mtl_summary` summarises a `.mtl` material library, and `entity_loadout` lists the Loadout
  tree of an Entity with the reason for every unresolved port. All are read-only, paged where they
  list, and bounded in size.
- MCP server: the audio tools `search_audio_triggers`, `get_entity_sounds`, `resolve_audio_trigger`,
  `list_soundbank_wems` and `get_wem_info` follow an Entity's audio from trigger through Wwise
  events and soundbanks to WEMs, paged and with metadata only. `get_audio_excerpt` returns a
  short decoded WAV excerpt of a WEM, at most 10 seconds and 1 MiB.
- CHF: `p4kx chf to-json` writes the name of a hash beside it (`port_label`, `attachment_label`,
  `name_label`, `gender_hash_label`) for the item ports, material slots, sub-materials and
  parameters it can resolve, and counts the hashes it cannot, on stderr, after the conversion line
  and in the `--json` summary. `--archive` adds the names the Archive knows. `from-json` ignores
  the labels, so the byte-exact round trip still holds.
- CLI: `p4kx extract --threads <n>` limits the worker threads of an Extraction. A Filter that
  matches no Entry now also says what to try, for example that a glob must match the whole path.
- Archive: `Archive::open_with` and `OpenOptions::recover` rebuild an Archive whose end of central
  directory is missing or whose central directory is damaged by scanning the last 4 GiB for
  directory records; `EntryIssue::Recovered` says so. The command line offers it as the global
  `--recover` flag. Without it nothing changes.
- Soundbanks: `p4kx bnk list` and the Audio tab classify every embedded media item as WEM, MIDI,
  plug-in data or unknown, and `bnk list --json` carries the `class`. Sounds whose source is a
  plug-in or the External Source plug-in are marked as having no file, so the audio index does not
  report them as missing media.
- Chunk files: `p4kx chunks list` names the chunk types of `.soc` files (`CryXmlB`, `AreaShape`,
  `IncludedObjects`, `ModelPaths` and others) instead of marking them unknown, and
  `p4kx chunks dump --text` writes a `CryXmlB` chunk as XML and a `Json` or `ModelPaths` chunk as
  text.
- CLI: `p4kx prefab list <archive> [<library>]` lists the prefab libraries below `Data\Prefabs` or
  the prefabs of one, and `p4kx prefab dump <archive> <library> <prefab>` prints a prefab with
  every nested prefab expanded: each object with its type, class, geometry file and transform to
  the prefab's space, the rotation and scale of the parents applied. Nested prefabs are found by
  their GUID or name; one that is missing, contains itself or is nested deeper than 16 levels
  stays unexpanded and is listed. `--json` gives the same as data.
- Assembly: `PrefabSet` reads the prefab libraries of an Archive and resolves a prefab to its
  objects with full transforms, with cycle and depth limits; `PrefabLibrary` in `p4kx-model`
  reads one library file.
- CLI: `p4kx actionmap export` writes the action maps of the default profile as JSON or CSV:
  every action with its localised label (`--language`) and its default keyboard, mouse, gamepad
  and joystick bindings. Library: `read_action_maps` and `write_action_maps` in `p4kx-export`.
- CLI: `p4kx chf diff <a.chf> <b.chf> [--format text|json]` lists the fields in which two CHF
  character files differ, by path with old and new value: header, face DNA by part and blend, item
  ports and materials down to colour and float parameters. Hashes are shown as names where a name
  is known.
- Basetool catalog: the kinds `factionReputations`, `reputationScopes`, `reputationStandings`,
  `reputationContexts`, `missionTypes`, `missionLocalities` and `contractScenarios`, and the contract
  fields `minStandingGuid`, `maxStandingGuid` and `standingRequirements`. A faction is lawful by the
  `entityLawful` property of its Record, not by its class name. On LIVE 3,976 of 5,175 contract
  entries have a standing range.
- Basetool catalog: the kinds `mineableCompositions`, `miningGlobalParams`,
  `harvestableProviderPresets`, `subHarvestableMultiConfigs` and `harvestableLocations`. A
  provider preset links each harvestable to its entity and mineable composition; a location names
  the starmap object a container with a provider preset hangs below (19 of 49 presets on LIVE).
- Basetool catalog: the kinds `lootTables`, `lootArchetypes` and `lootPoolFilters` with the weights
  of the V3 loot Records, `lootContainers` with the containers placed with a multi config per
  location, and the field `lootConfig` of the sub harvestables of a multi config. On LIVE 3,004
  containers name 41 multi configs.
- Basetool catalog: every ship has the new field `insurance` with the claim time
  (`baseWaitTimeMinutes`), the mandatory wait (`mandatoryWaitTimeMinutes`), the expediting fee
  (`expediteFee`), `restoreOnClaim` and `shipEntityClassName` of its Record, or `null` when
  the Record has none. This belongs to the unreleased catalog version 2.
- Basetool catalog: the new object `itemRecovery` holds the item recovery multipliers of the game
  (`claimCostMultiplier`, `maxExpeditedClaimCostMultiplier`, the delivery rates and the override
  groups with the GUIDs of their entity classes), so the Basetool can work out claim fees itself.
  The catalog states no fee for an insured Loadout; the game computes it at run time.
- `model info` prints bone names sanitised, shows the bone count of a level of detail that carries a
  skeleton of its own, and counts the vertices per mesh whose texture coordinates were not finite
  numbers (`Bad UVs`, `skeleton_bones` and `non_finite_uvs` in JSON).
- `model glb --max-influences N` keeps the strongest N bones of a vertex and scales their weights
  to add up to 1; 4 writes the first influence set only, for viewers such as Three.js.
- `entity glb --json` reports `placements`: how each part was placed.
- Models: `p4kx_model::ModelError::Unsupported` with the new `UnsupportedLayout` (`BigEndian`,
  `StreamedMesh`, `MeshVersion`, `PhysicsVersion`, `PhysicsPrimitive`) and
  `ModelIssue::PhysicsSlotsIgnored`. This is breaking for a `match` on `ModelError` that has no
  wildcard arm.
- Search tab: opening an Entry hit scrolls the Text or XML preview to the line of the hit (#387).
- `p4kx entity glb --expand-docked-vehicles` places the Loadout parts of docked vehicles too; the
  text summary of `p4kx entity loadout` shows the number of docked vehicles.
- Basetool catalog window: the summary lists the warnings of the game data, in German and
  British English, as `p4kx catalog` prints them, and the progress window shows the step that
  reads the crafting data. `p4kx catalog` shows the same step on its status line.
- Basetool catalog: the new kind `shipStoreSlugs` maps the slugs of the RSI pledge store to the
  ships of the catalog (205 of 256 slugs on LIVE), with retired slugs flagged. It is curated data
  that ships with the tool (ADR-0117); `p4kx catalog` prints the slugs whose mapping went stale,
  and a real-Archive test fails while there are any.
- Window: the Entity picker of the Entities tab folds cosmetic variants under their base, the
  groups of `variantOf` (ADR-0066). The base shows the number of its variants and a chevron that
  lists or folds them, also from the keyboard; a search finds a variant and lists it under its
  expanded base. The Record list and tree are unchanged.
- 3D viewer: the doors, turrets and landing gear of a static model with helper bones now play
  their animations in the viewer.
- Loadout reader: `p4kx entity loadout` lists the base Loadout and the outfits of an NPC actor,
  with their name tags and which of them are worn, as `outfit` lines and as `outfit` in the JSON
  output; `armour glb --loadout` and `character package --loadout` report the same under
  `loadout`. Outfits without name tags all apply, and the first one applies when all have name
  tags (ADR-0181).
- Sounds tab: a row of language buttons beside the actions chooses the language folder in which
  localised sounds are resolved, like `--lang` on the command line. Choosing one resolves the
  selected trigger again and applies to the sound export.
- Interiors: entities that only name the Record of their class, such as doors, panels and
  cabinets, are placed as props with the model, material library and tint palette of that Record
  (`interior glb`, `interior package`, `entity glb --interior`, `entity package --interior` and the
  window). Models and props are drawn with the tint palettes the `.soc` file or the Record names,
  else the default palette of their material library.
- CLI: `p4kx ui render --screen` draws the texts of `BuildingBlocks` screens (`WidgetText`,
  `WidgetTextField`) as glyph outlines of the fonts in `fonts_en.gfx`, in the font, size, colour,
  alignment, case and wrapping the widget and the style cascade set; localisation keys resolve in
  the new `--lang` (English by default), texts the component parameters of a nested canvas fill
  are included, and every text left out or approximated (run-time texts, missing keys or glyphs,
  default fonts) is listed. The report counts the texts drawn and left out. Widgets now paint in
  the order of their `layer`.
- CLI: `p4kx ui render --screen` draws the textures and vector graphics of `BuildingBlocks`
  screens: image widgets with their scaling method (fill, contain, cover), flips and colour, icons
  and custom shapes from their SVG files (paths, basic shapes, transforms, solid fills and
  strokes, colour overlays, palette slots named in element ids, nine-slices), in PNG and SVG
  output. A texture or SVG file that is missing, unreadable or beyond a limit is listed and its
  widget skipped. The report counts the images drawn and left out; the textures and the paths of
  one screen are bounded by `Limits`.
- Models, Entities, interiors, armour and characters: with `--materials textures`, layered
  materials such as the `LayerBlend_V2` clothing and the `HardSurface` hulls are drawn from the
  diffuse and normal maps of their layers, tiled and blended by the material's blend map, instead of
  one flat colour; the viewer draws the same base colour image. `layers_without_diffuse` now lists
  only the layered materials none of whose layers has a diffuse map (ADR-0147).
- Blender package: `p4kx interior package <archive> <container>... --out <folder>` writes the
  Interior of a socpak container on its own as a package of format 1.3, with the same container,
  object and light nodes, props and lights as `entity package --interior`, and `--lod`,
  `--texture-mip` and `--no-vertex-colours`. The Blender add-on imports it.
  `p4kx_blender::write_interior_package` is the entry point for front-ends.
- Desktop window: the export of an Interior container and of the Character of the Characters tab
  offers a Blender package next to the GLB file, with the folder checks, progress, Cancel and
  summary of the Entity package. The package of a Character carries the animations of its
  animation folders unless "None" is chosen. The Characters export button is renamed to "Export…" and opens a
  setup; the Interior export button and window are renamed to "Export Interior…".
- Characters: `p4kx armour glb --loadout <npc entity>` and `character package --loadout` export a story
  character such as Miles Eckhart in one command. The Entity's outfit Loadout (base Loadout and
  clothing) is resolved, the head with its own skins (head, teeth, eyes, brows, lashes) replaces
  the generic Protos head, and the hair takes the material of its colour item. The body follows
  the head, and `--anim` looks in the character's own animation folder first; `--anim-folder`
  names the folders to look in. `armour glb` takes `--materials textures` and `--texture-mip`.
- Extraction: `p4kx_dataforge::FLAT_TAG_COLUMN` and its re-export `p4kx_extraction::FLAT_TAG_COLUMN` name the last column of the flat value export.
- Basetool catalog: modifier ranges of a blueprint with a struct type the reader does not know are
  counted and reported as the crafting warning `unknown_modifier_ranges` (a `count` and the
  `details` types) in `p4kx catalog --json`, on stderr and in the catalog windows of the GUI, in
  German and British English. A Build without such a range has no warning.
- Library: `CompiledQuery::shared_prefixes` and `SharedPrefix` return the groups of columns
  that walk their first path steps once per Record.
- Record export: the setup window offers to write the tag path next to every tag Reference, for
  the JSON and NDJSON forms, as `p4kx dcb export --tags` does.
- Record preview: a tag Reference shows its tag path next to the link.
- Basetool catalog: the new kind `qualityQuantizations` lists the quantised quality steps of the
  game (`bands` with `start`, `end` and `mappedValue`) and links each to the `ResourceType`s that
  use it by `resourceTypeGuids`. A Record that no `ResourceType` uses is kept with an empty list; a
  Record that cannot be read is listed as failed. `p4kx catalog` prints and `--json` reports a
  `quantizations` summary with the unused Records and the links that reach no quantization; it
  does not change the exit code. This belongs to the unreleased catalog version 2.
  `read_crafting` returns them as `Crafting::quality_quantizations`.

### Changed

- Assembly export: parts that use the same model, level of detail and material library are
  written as one mesh that their nodes share, so ships with repeated parts give smaller files
  (the Gladius shrinks from 55.8 MB to 44.8 MB). `p4kx entity glb` reports `shared_meshes`,
  `shared_materials` and `shared_textures`.
- Models: a `HairPBR` material whose `TexSlot1` is an opacity map (`_opac`), such as hair cards,
  is now written alpha-masked with that map as the alpha of a white base colour image, in
  `entity glb`, `model glb` and `chf glb`, so the cards are cut out instead of opaque.
- Textures: floating-point textures are written as OpenEXR `<name>.exr` instead of `<name>.png`,
  so their file names change; the `format` of `p4kx texture png --json` is `exr` instead of `png`
  for them, and four-channel ones keep their alpha in the file. The 8-bit preview and
  `--tone-map` output of these textures is tone-mapped instead of clamped to 0..1.
- Extraction remembers the target folders it has made, still checking each is a real folder
  before it writes there, which makes a repeated Extraction of 76,000 Entries about 3 times
  faster on LIVE. Selecting Entries by path or by Filter now runs on all processors (about 30
  times faster on 32 of them).
- `p4kx bnk list` gains a `Class` column. The text of `p4kx wwise` names a source without a file
  as a plug-in or external source and counts it as without a file. MIDI media is extracted as
  `.mid` instead of `.wem`.
- DataForge version 5 and older are not supported (ADR-0136): they are reported as an unsupported
  version, with exit code 5 on the command line and a named message in the Records tab, and
  the documentation lists versions 6 and 8 as the supported ones.
- Models: the four-byte second normal stream of the meshes is read as their second texture
  coordinate set (`Mesh::second_uvs`) instead of as a last-resort normal source, and the
  unverified 16-byte tangent layout, which no Archive holds, is no longer read (ADR-0114).
- Smallest window: the work surface now fits a window of 640 × 400 without scrolling sideways, so
  the Search, Localisation and Tags buttons are in view. Toolbars of the Browse, Record search and
  Characters tabs wrap their actions into a line of their own.
- Legal notices: the source link in the About window is a hyperlink and the window scrolls in a
  very small window. `p4kx -V` and `p4kx-mcp -V` show the legal notice like `--version`. The MCP
  tools that list Entries, chunks, Records, structs and enums say that their content may be
  forwarded and must not be redistributed. The test-channel notice calls the Channel one that
  carries test builds, and the Comparison tab uses the plural form for two test Channels. The notice for EPTU adds
  that its content may be covered by a non-disclosure agreement.
  `docs/cli-json.md`, the README and the user help describe the notice.
- GLB export: the inverse bind matrices of a skeleton are composed from the relative bone poses, so
  they agree with the node transforms even for a file whose stored world poses are inconsistent.
- Loadout: ports that only the vehicle implementation declares are listed in the tree with the
  new `source` value `empty`, so `--replace` can attach an Entity to them. A script that checks
  `source` must accept new values.
- Models: a `CrCh` model with a layout the reader does not implement (a mesh in data streams, a
  big-endian chunk, another chunk version or physics primitive) now exits with code 1 instead of
  3, as unsupported rather than corrupt. A `Mesh` chunk of another version than `0x801` that a
  node refers to used to give a node without a mesh and exit code 0; `p4kx model info` and
  `p4kx model glb` now exit with code 1. `p4kx model info` lists a `CrCh` mesh that names
  physics data in further slots, which are not read.
- CLI: `p4kx wwise events` now exits with 1 when the Entity lookup fails (DataForge, key or
  Archive read error); it exited with 0 before. The triggers are still listed, and
  `--no-entities` still exits with 0.
- Model info: `p4kx model info` lists the animations in the model's folders from their headers
  without decoding any key, and finding the animation files of a model no longer compares every
  path of the Archive on one thread (about 110 ms down to about 5 ms on LIVE). An animation
  in a model's folder whose key format the reader refuses is now listed in `animations` instead of
  `unread_animations`; the files `--anim-from` names are still decoded in full, so there it stays
  unread and an unreadable file still exits with 3. The `reason` of an unreadable file starts with
  the Entry path or file, then the cause, without repeating the file name inside the cause.
- CSV: breaking for scripts that read or compare the default CSV of `dcb query`, `dcb fields` and
  `loc export`; `--csv-raw` gives the old bytes. The default CSV of all three now starts with a
  byte order mark (`dcb query` and `dcb fields` wrote none before; `loc export` already did) and
  puts a `'` before a text that a spreadsheet would run as a formula (`=`, `+`, `-`, `@`, tab,
  carriage return); numbers stay unchanged. The Query export of the desktop app follows the same
  rules.
- Field statistics: a Reference now has a distinct count, a Record with too many values adds
  nothing to the counts, and the memory of a count is bounded by the number of threads. A field
  path can be turned into a Query path, and a type name with a backtick is rejected.
- Public patch: the RSI Launcher log is read once per detection or command and by `p4kx-channels`
  only. Public patches come from the last 16 MiB of each log file and lines up to 64 KiB, and the
  most recent 4096 changes are kept; library folders are still read from the whole file, with lines up to 1 MiB. The
  comparison and schema drift reports and the MCP `list_channels` and `archive_info` now state the
  public patch of each Build; the report schemas list `public_patch` as optional. The MCP server
  keeps the patches until a log file changes.
- Log sources: `p4kx channels` reads the launcher folder of `P4KX_LAUNCHER_DIR`; `info`, `catalog`,
  `ships`, `compare` and the packages read `P4KX_LAUNCHER_LOGS` or the launcher's own log folder.
- Library API: `Build::with_public_patch` now takes the value and reads nothing,
  `Build::with_public_patch_from` is removed, `schema_report` takes the public patches as a fourth
  argument, and `CatalogOptions`, `ShipBaseOptions` and `CompareOptions` have a new public field
  `public_patches`.
- Basetool catalog: a blueprint with a `CraftingCost_Select` nested deeper than 32 levels is no
  longer exported with its cost tree cut off; it is left out of `blueprints` and counted as a
  failure (stderr, `failed` in `--json`, the summary), so `p4kx catalog` exits with code 1 for such
  a DataForge. This belongs to the unreleased catalog version 2; no blueprint of LIVE is that deep.
- Vehicle implementations: an item port now tells its types with their sub-types, its display name
  and where each of its values comes from; the Modification's applied `Elem` overrides and the file
  a value was read from can be asked. New API: `ElemOverride`, `VehicleItemType`,
  `VehicleImplementation::{elems, elem_overriding, source_path}` and
  `VehicleItemPort::{item_types, display_name, origin_of}`.
- A patch with several children of one name (two `Parts`) keeps all of them, the first replacing
  the base's first child of that name (further base children of the name stay); before, the last
  one won. A choice not tested on real data.
- Text XML nested deeper than 128 elements is refused by the material, object container, `.soc`
  entity, audio trigger, shop and star map readers, as it already was for vehicle implementations
  and Loadout files. The material, object container and `.soc` readers return the new `TooDeep`
  error variants, the audio reader gives a reason string, the shop and star map readers treat the
  file as unreadable. New API: `p4kx_cryxml::{check_text_depth, MAX_TEXT_DEPTH, TextTooDeep}`.
- Breaking: `PartKind` and `PortVisibility` are `#[non_exhaustive]`; matches on them need a wildcard.
- Record JSON Schema: the `tag` key is allowed only on a Reference of type `Tag`.
- Model preview: the animations next to a model are read after the model, so the 3D view appears
  without waiting for them. The Info tab shows "Reading…" until they are counted, reads at most
  64 files or 64 MiB of them ("Not read" beyond that), stops reading when another Entry is
  selected, and reads none for a model without bones. Export as GLB lists an animation none of
  whose tracks matches a bone of the model under "Animations not written".
- Docked vehicles: the `NOITEM_Vehicle` marker of an item type ignores case, and the Records
  below a docked vehicle are no longer read ahead when docked vehicles are not expanded.
- Basetool catalog (breaking for the Basetool, part of `schemaVersion` 2): ships whose record path
  or name holds the word `temp`, `display` or `hijacked` are left out and counted as skipped, 21
  ships on LIVE, 15 of them `player` (ADR-0167). The other kinds are not affected. The Basetool
  must accept version 2 before it reads the new catalogs.
- `p4kx ships` and `build_ship_base` apply the same rule, which is a breaking change of the ship
  base data: its `schemaVersion` is now 2 and the 21 ships are no longer listed
  (`docs/ship-base-data.md`).
- Basetool catalog: the summary window shows how many items and ships are `player`, `ai`, `mission`
  and `special`, and how many are unclassified, in German and English.
- Basetool catalog: the rule that assigns `categoryGuid`, `parentGuid` and `typeGuid` changes, a
  breaking change covered by the `schemaVersion` 2 bump (ADR-0054). A blueprint whose category is a
  left-out leftover or unreadable now has a `null` `categoryGuid`, and a group names a parent or a
  `ResourceType` only through the groups the `resourceGroups` kind selects, so no reference points at
  an entry the catalog lacks. No value changes on LIVE. The documentation states that the groups form
  a forest of unfixed depth.
- Basetool catalog: the reward sources of a blueprint pool come from one scan of every Record
  instead of the reference index (ADR-0154). Nothing is capped any more. The warning
  `UnreadableReferenceRecords` became `UnreadableRewardRecords`, which counts only unreadable
  Records of a type that holds a reward source elsewhere, or every unreadable Record when no source
  is found; an unrelated unreadable Record no longer makes `p4kx catalog` exit 1. In
  `p4kx catalog --json` this is a breaking change of `warnings`: the kind
  `unreadable_reference_records` is now `unreadable_reward_records`.
- `p4kx-export`: `CatalogProgress` has a `phase` (`CatalogPhase::Crafting` or `Records`), and
  `CraftingWarning` has `kind()`, `count()` and `details()`. `p4kx-dataforge`: the
  `ReferenceIndex` constructors with a limit or a stop are replaced by
  `build_with(forge, limit, stop)`.
- Basetool catalog: a gameplay property whose name is a placeholder key keeps the key in `name`,
  like items and blueprints. None of the 29 properties of LIVE has one, so no catalog of LIVE
  changes.
- Basetool catalog: `schemaVersion` is now 2, a breaking change for the Basetool import. A paint
  lists only the ships whose port and Record tags offer the tags the paint itself requires, so
  `paints[].shipGuids` has 40 fewer entries on LIVE 4.7 (ADR-0161); the Basetool must accept
  version 2 before it reads the new catalogs.
- Library: `p4kx_export::Kind::rule()` returns `Option<KindRule>`, `None` for the derived kinds
  `Paints`, `Loadouts` and `Shops`; `CatalogSummary::skipped()` no longer adds the leftovers of the
  derived kinds twice.
- Ships: `p4kx ships` lists numbers of which only a prefix was read (`12,5x` as 12) in `partial`
  next to `unreadable`, names the XML Loadout file of a ship's default Loadout in `loadoutSource`,
  gives each Loadout port the Record or XML Loadout file that supplied it in `suppliedBy`, and
  rounds the `health` of hull thresholds like their `damage`. It checks `--out` before the
  Archive is read. Invisible format characters of the whole Unicode category Cf are dropped from
  numbers.
- Basetool catalog: the summary states the size as "{compressed} compressed (of the upload limit
  of {limit}), {size} uncompressed". The progress window shows its bar only while Records are
  checked, not at 100 % during the long write. `p4kx catalog --out <file>.gz` is refused with exit
  code 2 instead of silently writing plain JSON. The user help says that the file name, not the
  file type of the save dialog, decides between `.json.zst` and plain `.json`.
- Catalog: the build reads the vehicle implementation of each ship once, takes the paint ports
  from it and shares one Entity index between the ship readers and the Loadout readers, which makes
  it faster. `ShipReader::with_entities` and `LoadoutResolver::with_entities` share an index;
  `LoadoutResolver::entities` is no longer a `const fn`; `VehicleKind` and `MassBasis` are
  `#[non_exhaustive]`.
- Basetool catalog window: the summary lists the loadouts with their ports, unresolved
  attachments, docked vehicles and Entities without an entry in items or ships.
- Basetool catalog: a ship whose own loadout cannot be resolved stays in `ships` and is listed
  under the failures with a reason that starts with `loadout: `.
- Catalog: the starmap positions read every reachable container once, in parallel, instead of
  reopening a container for each reference. A container without the main XML name and a second
  child list in one element now show up in the starmap diagnostics. `StarmapReport` has accessor
  methods instead of public fields.
- MCP server: `list_chunks`, `get_model_info` and `list_model_items` read at most two chunk files or
  models at a time, so concurrent calls cannot exhaust memory. `list_model_items` builds only the
  section it lists, and `get_model_info` no longer binds every animation. `list_chunks` accepts
  chunk files up to the same size as the CLI, and a missing Entry is named by its own path.
- GUI: changing the Loadout of an Entity in the Entities tab no longer reads the DataForge and
  indexes its Entities again for every click. One worker per Loadout does that once, resolves one
  change after the other and stops a resolution a newer change supersedes. Cancel now also takes
  effect while an Export of an Entity is still resolving its Loadout. The progress of that export
  shows a bar that fills only for the Interior, the one step that counts its work, and a sweeping
  block for the steps without a measure instead of invented fractions. The Loadout and export
  messages for a Record the DataForge lacks are translated.
- Assembly: `LoadoutChanges::set_replacement` refuses a port below an excluded one with
  `ChangeError::Conflict`, `LoadoutResolver::with_stop` lets `resolve_with` end with the new
  `ChangeError::Cancelled`, and the `EntityKind` documentation says that the item type counts
  for a weapon.
- 3D viewer: the preview panel of a model keeps its height on every tab and cannot be dragged so
  small that the playback bar covers the view. Play, the position slider and Loop are dimmed while
  nothing can play, and a graphics device that cannot skin a model no longer shows playback
  controls that do nothing.
- Entity Assembly: the Interior now includes the object containers of attached Entities, each
  placed relative to the Entity that names it, with an `Interior` node below that Entity. A docked
  vehicle brings its containers only when docked vehicles are expanded. The Interior of an Assembly
  without parts is written at the top of the scene. `EntityInterior::build` returns the new
  `AssemblyError::TreeMismatch` for a tree other than the Assembly's own. The `helper_not_found`
  and `offset_differs` texts name the Entity's model instead of the parent's or the hull.
- Interiors: with the DataForge, every model and prop without a palette of its own is drawn with
  the default tint palette of its material library, as the parts of an Assembly are, so existing
  Interior exports and the 3D view change their colours. Interior lights are brighter, because the
  stored colour is linear and is no longer converted a second time.
- Library: `SocEntities::other` no longer counts the entities that name a class Record; they are
  listed in the new `SocEntities::classed`.
- Entities: the 3D view of an Assembly samples textures from mip levels, so minified textures no
  longer shimmer, and draws glass from the far part to the near one. Changing the Loadout or
  the detail again reuses the models already read. "Show all" no longer counts hidden ports that
  were left out, and a replaced, hidden port shows both chips.
- Screens: `p4kx ui render --screen` lays out clones, lists and library templates, stack, grid and
  wrapping flex containers, anchor, pivot, rotation, scale, clipping, minimum and maximum sizes,
  automatic sizes from the content and rounded and chamfered corners. Raw canvases count fixed
  values in pixels of their own size, world-space canvases such as HUDs fit their root widget, and
  the aspect modes and scaled canvas widgets are applied. Lists draw their template once per row
  of a static array; rows that the game fills at run time are listed. What is still approximated
  is listed per widget type in the report (ADR-0106).
- Screens: `p4kx ui render --screen` evaluates the `Child` and `Count` selectors and the break
  conditions of `Ancestor` selectors in style entries, and applies the margins, flex growth and
  shrink, orientation offsets, width and height behaviours and flex settings that style entries
  set. A screen is drawn in its state at rest: the bindings of each canvas, calculated with every
  game variable at zero and the parameters its canvas widget hands it, decide which widgets are
  instantiated and active and what their alpha is, so the radar of a ship no longer shows every
  state at once. The `stylesheetOverride` of a canvas widget styles the canvas it holds. A widget
  that a style entry hides no longer leaves its room in the layout. Bound fields that are not
  evaluated, and root widgets that a binding takes out of the screen, are listed in the report as
  `Binding`, so many screens now exit with code 1 (ADR-0110).
- Characters: the hair, brows, lashes and beard of a head now follow its expressions. `p4kx chf
  glb` gives them a morph target for each expression that moves them (on the first mesh of each,
  at LOD 0 only), and a facial animation sets their weights with the head's; its budget counts
  these weights too, so a facial clip near the limit can now be refused. The GLB grows by some 25
  to 45 MiB with all expressions; `--no-expressions` or `--expression` keeps it small. The Blender
  package carries the hair targets too.
- Breaking: the repository moved to `p4kx-org/p4kx`. The Record XML namespace is now
  `https://github.com/p4kx-org/p4kx/record-xml`, and the Record JSON schema `$id` is now
  `https://github.com/p4kx-org/p4kx/schemas/record-json.schema.json`. Links, the update check, the
  About text, the installer and the Blender add-on name the new repository.
- Face animations: long clips are smaller. The sample reduction tolerates 0.5 mm of a joint
  translation, 0.001 per quaternion component of a joint rotation (about 0.1 to 0.2 degrees) and
  0.01 of a morph weight instead of 0.1 mm, 0.0001 and 0.001, so a 151-second idle clip drops from
  34.3 MB to 20.7 MB. A head skin whose stored control hashes do not match the control names is
  refused.
- GUI: every second row of a table is now striped in a lighter grey that reads across a wide
  table, and the tiles of the Comparison summary take the darker bar fill so they stand out from
  the panel.
- CLI: the hologram of `p4kx ui hologram` is now clearly see-through. Every surface of the model is
  drawn, weaker the deeper it lies, so the inner structure and the far side show through the hull
  and the edge glow stays on the silhouette; overlapping surfaces no longer make bright spots. The
  default `--opacity` is 0.25 (it was 0.22) and, with `--glow`, caps how opaque the shell can get.
- Loadouts: a Loadout with a `Char_Head` Entity now exports that head instead of the generic
  Protos head, and `--body` is no longer required when the Loadout names a head.
- Screens: `p4kx ui render --screen` names the Record field (`imageSource`, `svgPath`,
  `urlOptional`) that would name the graphic the game picks at run time, for the widgets it lists
  as filled in at run time.
- Characters: animations left out for the same reason are one `animation_not_used` issue with
  their count and the names of the first three, instead of one issue each. `scene.json` of a
  Character package with `--anim all` no longer grows with the number of animations. The
  `skipped animation … of <file>` lines of the CLI are summed up the same way per reason (#584).
- Wwise: trigger resolution follows Play and PlayEvent actions into the soundbank they name or
  the one that holds the Event, chosen by the audio language, and follows Trigger actions to the
  segments of music stingers. A walk reads at most one other soundbank, and at most 8 PlayEvent
  and Trigger actions may follow one another (new break kind `chain_too_long`). On LIVE 22 more
  events resolve to sounds, 5 982 variants lead through music, and `other_soundbank` breaks fall
  from 238 to 2.
- Library: `BreakReason` has the new variant `ChainTooLong`; `p4kx-assembly` exports
  `MAX_ACTION_CHAIN` and `MAX_STINGERS`; `p4kx-testkit` has
  `TestHircObject::music_segment_stinging`.
- `p4kx-export`: `CraftingWarning` is no longer `Copy`, and `UnreadableVehicleFiles` and
  `UnreadableShopInventories` are struct variants with `count` and `details` instead of tuple
  variants, which breaks a `match` on them.
- Record export: the flat value export carries the Record tag of a version 8 DataForge. The CSV
  gets a last column `record_tag`, so its header changes (every existing column keeps its
  position; the tag is the ninth column, or the tenth after `text` with `--lang`); NDJSON rows get
  an optional `record_tag` key (`docs/record-flat.md`, ADR-0112).
- MCP: the containers kept open per Archive have a byte budget (256 MiB, counting the decoded
  bytes they keep in memory; none above 128 MiB is kept), a container is decoded outside the cache
  lock under its own permit, calls for the same container share one decode and its error, and a
  path inside a container is found through its index. `entity_loadout` resolves the Loadout of an
  Entity once while its pages are read, within a budget of ports.
- Archive: `Archive::resident_len` returns the decoded bytes an Archive or container keeps in
  memory.
- MCP: `get_wem_info` pages its `locations` with `cursor` and `limit` instead of stopping at 50,
  and a WEM selected by `path` reports its language folder. `get_entity_sounds` and
  `get_wem_info` reject an out-of-range cursor before they build any item (#625).
- Models with textures: the textures decoded at once are bounded to 2^27 pixels by their headers
  inside the glTF writer, whatever the loader allows per texture, so a hull with many large
  materials holds at most about 1 GiB of them instead of about 3.5 GiB. Cancelling a GUI export also stops
  the texture header reads (#633).
- Catalog: where several parts of a vehicle file share a port name, the first part now gives the
  port its sizes, types and flags, as in the Loadout tree. On LIVE the `Radar_Helper` port of eight
  Ursa ships no longer lists `start_hidden`. Part of the `schemaVersion` 2 change.
- Browser: clicking a column header on an Archive with about a million Entries redraws the table
  faster, because the sort no longer recounts every Entry or reallocates the row list.
- Basetool catalog: every `ResourceType` that a quality quantization links to is listed as a
  commodity, so each `resourceTypeGuids` entry resolves to a `subtypeGuid`. This belongs to the
  unreleased catalog version 2.
- Loadout replacement: a replacement that does not fit the port's item types, sub-types or sizes
  is no longer refused. `--replace` of the `entity` and `ui hologram` commands attaches it, warns
  on stderr, lists it as `incompatible` in the JSON and exits 0; the replacement chooser of the
  Entities tab lists every Entity, the fitting ones first and the others marked "Does not fit",
  and the Loadout panel and the export summary of the Entities tab warn about a replacement that
  does not fit. The data of LIVE does not keep its own port definitions, so a strict check
  refused items the game ships. A port whose largest size is 0 beside a smallest size of 0 or
  none states no limit, and an item of size 0 counts as an item without a size.
- Entities: with the Interior on, changing the Loadout or the detail again reuses the Interior's
  models already read instead of reading them from the Archive once more.
- Assembly: 538 of the 1144 ships and ground vehicles of the LIVE Archive now draw the right-hand
  model on their right ports (Gladius, Hornet, Idris, Constellation and more). This changes
  `entity glb`, the packages, the viewer and the holograms. The Hammerhead pairs its main thrusters
  diagonally because its data says so, and the NPC Miles Eckhart gains one head part with a
  model in `entity glb`.
- Basetool catalog: an unreadable `ItemRecoveryConfigurationParams` Record is now listed in the
  failures of the build instead of being skipped silently, so `itemRecovery` being `null` with a
  failure differs from `null` without one. The Record is selected by the path and type rule of a
  kind, under `entitlementpolicies/`. The numbers of `itemRecovery` and the wait times of
  `insurance` also read integer and double values. The documentation marks the meanings taken
  from field names as inferred and states that the catalog holds no claim fee.

### Removed

- Models: `CorruptChunk::BigEndian`, `CorruptChunk::StreamedMesh` and
  `CorruptChunk::PhysicsPrimitive` in `p4kx-model`; the layouts are now
  `ModelError::Unsupported`. This is breaking for an exhaustive `match` on `CorruptChunk`.
- `p4kx catalog --json`: the warning kind `reward_sources_truncated` no longer exists, because the
  reward sources are no longer capped (ADR-0154). `p4kx-export`: `read_crafting_limited` and
  `CraftingWarning::RewardSourcesTruncated` are removed.
- Record writers: `RecordXml::write_with`, `RecordJson::write_with`,
  `RecordXml::write_element_with` and `RecordXml::write_wrapped_element_with` in `p4kx-dataforge`
  (also re-exported by `p4kx-extraction`). Call `write_annotated(tree, texts.into(), out)`,
  `write_element_annotated(tree, texts.into(), depth, out)` or
  `write_wrapped_element_annotated(tree, texts.into(), depth, out)` instead; `texts` is the same
  `Option<&dyn TextResolver>` and the output is unchanged.
- Loadout changes: `ChangeError::Incompatible` in `p4kx-assembly`; a replacement that does not
  fit its port is applied and returned by `ChangedLoadout::mismatches`. This is breaking for an
  exhaustive `match` on `ChangeError`. It is also breaking for scripts: `--replace` of `entity
  loadout`, `entity glb`, `entity package` and `ui hologram` with an Entity that does not fit the
  port used to exit with code 2 and print no JSON, and now exits with code 0 and lists the
  mismatch in `incompatible`.

### Fixed

- Verification: a checksum mismatch of the data is no longer replaced by a read error of the
  stored bytes that follow it. A hash block (`0x5003`) of another length than 32 bytes is reported
  as an Entry issue.
- Read-only guard: the refusal names the installation as `C:\Games\StarCitizen` and no longer with
  the `\\?\` prefix. Library and Channel folders added by hand to the settings are protected in the
  window and on the command line when they hold the game's `Bin64` folder or a child that does; a
  folder without it stays writable. A manually added Archive counts as an installation when its
  folder holds `Bin64`. The running-game notice says that the RSI Launcher updates the Archive.
- Entity export: thrusters and other parts whose geometry is a character definition (`.cdf`) are
  drawn with their skin instead of being reported unreadable, and the other attachments are
  listed as `attachments_left_out`. A model that has only levels above the requested one is
  drawn at its lowest level. A part below a parent without a model no longer reports a missing
  helper, and the vertex budget holds within a wave of models.
- Model textures: the image budget of a GLB is checked from the texture headers before anything is
  decoded, each source texture is decoded once though two images use it, and a normal map whose
  alpha tail has fewer mips is exported at the tail's last mip instead of being lost.
  `p4kx model glb --materials textures --json` for a model file without an Archive reports one
  `textures_note` instead of a fallback per texture.
- CLI: `p4kx wwise events` gives the reason as `entities_skipped` in the JSON when the Entities
  cannot be looked up, so that `entities: null` differs from `--no-entities`. It warns about Entity
  Records that cannot be read (`unreadable_records` in the JSON), skips reading the DataForge for
  an empty page, and, like `p4kx entity audio`, ends quietly on a closed pipe also while it
  prints the warnings.
- Content search: a search started right after a cancelled one waits until the cancelled one has
  ended instead of running beside it, and cancelling stops the read of DataForge. The memory
  budget of 256 MiB now counts the tables parsed from a `CryXml` Entry and the decoding buffer of
  UTF-16, so a search over all text Entries of LIVE peaks at about 140 MiB of heap instead of 390
  MiB. A `CryXml` file whose tables overlap is refused as corrupt. A lone carriage return ends a line, as it does in the preview. `i` finds `İ`, and the final
  sigma `ς` matches `σ`. Separators, zero-width characters and the byte order mark are replaced in
  excerpts, and `p4kx grep` aligns wide characters in its table (#387).
- `ui render`: two imports of one font name from different movies keep their own fonts, and a
  movie's own export of that name no longer replaces an imported one. The import budget counts a
  movie by the uncompressed length it declares and refuses an oversized one before decompressing
  it. `--lang` also picks the localisation folder for imported fonts, and whitespace in a text
  field no longer draws boxes when its font has no outline for it.
- Vehicle implementations: a file nested exactly one level deeper than the 128 allowed was read when
  it was CryXml but refused when it was text; both now read 128 levels and refuse 129.
- Tags tab: reading the tag tree stops when the Archive changes on disk, is closed or another one
  is opened, instead of running on in the background. While a search filters the tree no row shows
  a chevron, because it could not expand anything. The search finds tags whose paths hold umlauts
  and other non-ASCII letters whatever their case. The tab lays out its texts and rows once instead
  of every frame, which takes about a third of its allocations away.
- `p4kx dcb tags`: the last line reads "4 of 4 tags" instead of "4 tags of 4 tags".
- Vehicle implementations: the memory a vehicle XML and its patch may use now counts the size of every element and attribute record, so a small hostile file can no longer expand to hundreds of megabytes.
- Basetool catalog under a `--filter`: a blueprint no longer links a dismantle process the filter
  left out, and a Record outside the filter that cannot be read is no longer listed as failed.
- Basetool catalog: a `ResourceType` that only a cost of a later tier uses becomes a commodity too.
- Catalog: a paint no longer lists ships whose port and Record tags lack the tags the paint itself
  requires (40 wrong assignments on LIVE), and the leftover paints are counted as skipped in the
  `paints` line.
- Loadout changes: a replacement by the root Entity or by an Entity the port lies below is now an
  error (exit code 2) instead of a silently replaced port. Where docked vehicles are not expanded
  (`entity glb` by default, `entity package`, `ui hologram` and `entity loadout
  --stop-at-docked-vehicles`), a change to a port below one no longer fails; it is not applied,
  warned about on stderr and listed as `ignored` in the JSON. The sub-types of a vehicle's item
  ports are checked when an Entity replaces what a ship hardpoint holds.
- `p4kx wwise extract` and `p4kx entity audio --extract` stop on Ctrl+C without leaving `.part`
  files and report the cancelled run (`cancelled` in the JSON, exit code 1). `--conflict
  if-changed` streams the sound into a temporary file instead of holding it in memory. A WEM that
  several variants lead to is exported from its full copy, not from a prefetched start, and the
  WEMs of one soundbank are converted in parallel.
- Armour: the notes `not_skinned` and `bones_not_in_skeleton` describe the level of detail that is
  exported. A piece worn through its main geometry, which is not a skin, gets the note
  `main_geometry_worn`. Nodes below a skinned mesh keep the transforms above it in the GLB.
- Models, Assemblies and the viewer: a material painted with a dark tint palette colour and a
  bright specular colour keeps its tint instead of turning into a plain metal.
- Sounds tab: opening another Archive while the audio is still being indexed stops indexing the
  old one. Clicking through the embedded sounds of one soundbank reads the soundbank once. A
  sound that should play but has no Entry to read says so instead of showing nothing. The
  column dividers of the trigger table end above the list footer, and the status and language
  columns are wide enough for their longest German and British English texts.
- Interior: the models of `.soc` files whose object table has a record length other than 208 bytes
  (14 % of the tables in the Archive) are placed completely; records of kind 16 are skipped
  instead of ending the list, and a placement that is no rotation with a scale is counted as
  invalid. A `.soc` file with an object table layout that is not known gives a `FileUnreadable`
  issue. `Interior::add_to_scene` returns `None` when the Interior has no parts.
- Armour from a Loadout: an unresolved attachment below a weapon or another item that is not worn
  no longer counts as a failed armour piece. A Loadout that a worn item cannot read in full, such
  as a missing XML include, is now listed as `loadout_unreadable` under the item's name without
  counting as a skipped piece. In the JSON report a `piece_not_found` for a Reference that cannot
  be read is now named `<port>/unreadable` instead of `<port>/<path of ports>`.
- Desktop: in a window narrower than 1020 points the sidebar hides behind a narrow rail with a
  button that shows it, and the work tabs scroll instead of squeezing their controls into each
  other, down to the minimum window size of 640 x 400. The Browse list no longer overlaps the
  preview below it, its extract buttons move below the search field when they do not fit beside
  it, and the Entry table fits its columns again after the window got smaller.
- Blender package: a move into place that fails because another program holds the folder open is
  tried again for a short while and then reports that the folder is in use. Meshes, textures and
  the folders are flushed to disk before the move, a failed run removes the parent folders it
  created, and a NaN or infinite number from bad source data becomes an issue instead of a `null`
  in `scene.json`. `p4kx entity package` reports `lod_fallbacks` like `p4kx entity glb`, each mesh counted once.
- Characters: the tangents and normals of a head shaped by its DNA now turn with the new surface,
  so normal-mapped shading no longer drifts on moved areas. A CHF whose body type does not belong
  to the head rig of its DNA is listed as the issue `body_type_mismatch`; the head is still made.
- Interior lights: the colours the game stores are linear and were converted from sRGB a second
  time, which made the lights too dark; they are written as stored. A scene node that holds a light
  and a model or children is no longer rotated by the light's quarter turn: the light sits on a
  child node.
- Blender package: a layer file shared by several materials is followed again whenever it is
  reached at a shallower layer depth, together with the layers below it, so the package no longer
  depends on the order of the materials. The material indices in the mesh GLBs are written by the
  GLB writer (`GlbOptions::material_indices`), so a package mesh keeps the key order and numbers
  of `entity glb`.
- Characters: a hair material choice that only sets the redness of the melanin is now applied
  instead of being ignored.
- Models, Assemblies and the 3D view: materials with `MatLayers` (the hull materials of ships) are
  drawn in the colour their layers give instead of black or white. The layer files are read, and
  the layers are blended by their tint or palette entry and the wear share of the material; a
  missing layer file is reported and the material keeps its own colours.
- Entities: with the Interior switched off, the extent, the mesh count and the issue count of the
  3D view leave it out, as the parts and triangles already did. Stop ends reading the Interior
  within a model file instead of after a wave of 256, and the model count of the progress ends at
  its total.
- Export: the export dialog keeps its top edge below the header when its height changes, instead
  of jumping between the GLB and the Blender package form. The progress and summary windows of an
  export open in the middle below the header and stay clear of the status bar; their body scrolls
  in a small window. The setup of an Interior container fits the default window without a scroll
  bar.
- Export: the summary of an Entity export counts its object containers, the summary of a
  container exported on its own the containers opened, and each says so; `p4kx entity glb` and
  `p4kx entity package` follow with "object containers".
- Characters: an expression on a head without a skeleton now moves the face the right way. The
  facts bar over a 3D view cuts a value that does not fit instead of running out of the bar, and the
  status row above the view only takes room while the build runs, is stopped or failed.
- Screens: two font styles that share a paint file but differ in name, weight or bold flag no
  longer share one font choice, and a text of automatic size is shaped once instead of twice.
- Eyes: the ambient occlusion and specular overlay materials of the eye shader are no longer
  drawn as opaque shells, which showed the eyes red with a tiny pupil.
- Armour and characters: the body no longer shows through worn clothing. The body zones that the
  clothing's Records cover (`SCItemClothingParams`) are left out of the body skin in `armour glb`,
  `character package` and the viewer, and listed as `body_zones_hidden`; a body skin that does not
  fit the zone table stays whole (`body_zones_unknown`). With `--materials textures`, layered
  clothing materials without a diffuse map are listed as `layers_without_diffuse` and drawn in
  their layer colours (ADR-0140).
- `p4kx catalog`: the warnings `unreadable_vehicle_files` and `unreadable_shop_inventories` name
  the files and why they cannot be read (`details` in the JSON summary). A vehicle implementation
  the Archive lacks is no longer counted as an unreadable vehicle file.
- Textures: the plain normal map that a layered material keeps as a fallback is no longer made,
  and no longer takes one of the 256 images, when the layered normal image was made. Exports near
  the cap give the slots to the materials that need them.
- Rendering: the offscreen renderer no longer waits forever for the graphics driver. An adapter or device request or a picture read-back that stays unanswered for 60 seconds fails with an error, and the test runs stop a render test that is still running after three minutes.
- Layered materials: the blend mask of a `LayerBlend_V2` material takes its channels by
  precedence (red over green over blue), so armour such as the guard's ORC-mkV is black with
  yellow stripes instead of half white. In the Blender add-on a painted layer's specular map no
  longer makes metal, the wear from vertex colours is no longer inverted, a packed detail map
  tints only through its diffuse channel, and the vertex colours no longer tint Character
  materials. A scripted Character import without a window context now brings in the armature.
- Assembly: a part takes the sub-geometry that its port's flags name (`left`, `right`), so the
  side doors of the Cutlass Black are drawn and the right thrusters of the Prospector sit on the
  right instead of repeating the left model. When that sub-geometry is not in the Archive, the part
  keeps the main geometry of its Entity and the new note `sub_geometry_missing` names the file.
- Armour: worn pieces are drawn with their tint palette, the one their geometry names or the
  default of their material library, so that layers that take a palette entry, such as the plates
  of the Defiance Core Tactical, are no longer white. `armour glb`, `character package`, `chf glb`
  and the Characters tab are affected.
- Shading: a palette entry with a bright specular colour paints a metal again, so the MISC
  Prospector is brushed silver and not glossy black; usual paints such as the Cutlass Black stay
  dark paint, in the glTF export and in the Blender add-on.
- Models and the Blender add-on: decals that draw no colour are no longer drawn as opaque white
  panels and lines. A mesh decal without any texture and a relief-only decal with a diffuse opacity
  of 0 are hidden, so the Cutlass Black's engine pods and the ANVL Arrow's panels show their
  surface again.
- Character package: a worn backpack without bone weights now hangs on the bone of its port on the
  back of the armour and follows it, instead of lying at the Character's origin between the feet.
- Assembly: the landing gear of a ship are written as parts (`landing_gear/<bone>`) with their
  model placed at the bone of the ship's model, in GLB, package and viewer, and deployed: posed at
  the end of the extend clip of the gear's skeleton. A gear without such a clip keeps the pose of
  its model and is listed as `gear_not_deployed`; a gear whose bone the model lacks sits at the
  origin and is listed. In a package they are nodes of the kind `object`.
- Characters: the scalp and stubble shells of hair and beards are no longer drawn as opaque black
  skins in GLB exports and Blender packages. They are blended by their density map, taken from the
  character's own body. Without the map they are transparent, and a GLB export lists the missing
  file as a texture fallback.
- Entity: items on ports the vehicle implementation or the port definition marks `invisible` are
  no longer drawn in the GLB, the package and the viewer (the Prospector's components no longer
  stick out of the cabin walls or hang below the hull). They stay in the Loadout tree and in the
  part list, marked hidden, with no model and no object containers; `entity glb --json` reports
  `hidden_parts` and `hidden` per placement. A Modification that clears the flag draws the item
  again.
- Contract change: a port whose definition carries the flag `invisible` and that the vehicle
  implementation does not name now reports `invisible`; it used to be `unspecified` (absent in
  JSON). This applies to the catalog's `loadout.ports[].visibility`, to `p4kx entity` (text and
  JSON) and to the MCP loadout.
- Entity models: an item port of a model with a skeleton, such as the drill arm of the Prospector,
  is anchored to its helper when that is a bone of the skeleton. The mining laser now hangs at the
  tip of the arm instead of inside the nose, and the part is no longer listed as `helper_not_found`.
- Entity: an attached part that names no tint palette of its own (side doors, ramp, landing gear)
  now takes the palette of the ship it hangs on, so the Cutlass Black's doors and the gear of the
  Cutlass Black and the Arrow are no longer light grey or white. Parts with their own palette keep
  it, and the default palette of a material library applies only where no ancestor has one.
- Entity assembly: the clothing of a character or NPC takes the sub-geometry of its body (`Male`,
  `Female`), as armour does. `entity glb` and `entity package` of Miles Eckhart no longer draw the
  jacket as a placeholder box and now draw his shirt, pants, boots, hair and teeth. Ships and
  vehicles are unchanged (ADR-0219).
- Models and the Blender add-on: the Hammerhead's hull and thrusters are no longer purple. A packed
  detail map in a material's own diffuse slot (`aegs_ext_detail_01.tif`) is a detail map, not a
  diffuse map. White relief decals (a `MeshDecal` with parallax occlusion mapping, a displacement
  map and no tint) are hidden, so the white contour lines on the Hammerhead and the Gladius are
  gone.
- Characters: the eyelashes are no longer white in `p4kx character package` and `p4kx chf glb`. A
  hair material the Character made no choice for, such as the lashes, takes the colour of its own
  shader parameters (ADR-0226).
- Query: the Record count below the result table no longer paints over its last rows in a window
  of medium height.
- Entities: in a narrow window the name of the Loadout and its changes no longer overlap; the
  changes move to a second line when they do not fit beside the name.
- Entity assembly: the body of an NPC no longer shows through its clothing. `entity glb` and
  `entity package` hide the body zones that the worn clothing covers, by the rule of the character
  package, and report them as `body_zones_hidden` (ADR-0228).
- Entity assembly: clothing of a character that takes a body's sub-geometry no longer gets the
  material library or tint palette of the placeholder box; a sub-geometry file the Archive lacks
  is listed as `body_geometry_missing`, and a port-flag choice that equals the main geometry is no
  longer overridden by the body. `entity glb` reports the body and the head that names it.
- Assembly: a part on a skin port, such as an NPC's clothing, is drawn in the body's bind pose.
  Its helper and offset no longer move it, so Miles Eckhart's pants are centred on the body, and
  it gets no `helper_not_found` note. The part reports the new placement `skin`.
- Models and the Blender add-on: white relief decals are hidden only while their diffuse map is
  grey. Decals with a coloured map (switch buttons, damage impacts, trim, headlight glows) are
  drawn again. The Blender add-on no longer repeats the rule.
- Models and the Blender add-on: decals the game fills at runtime (`$RenderToTexture`: registration
  marks, name plates, serial numbers) are hidden instead of showing as white strips. Layers that
  have a tint but no palette entry draw as grey metal with detail instead of white.
- Assembly: a skin port without a helper node is now recognised as a skin, so its part is drawn
  in the bind pose and reports the placement `skin`.
- GUI: the Localization and Tags tables no longer run under the footer in a short window.

## [0.3.0] - 2026-10-24

The third Release, and the first as P4KX: the tool and its repository are renamed (formerly
P4K-Extractor, now `greluc/P4KX`) and get their own logo, and the settings folder moves to `P4KX`
with a one-time copy.
The Basetool catalog becomes a full game-data export: ship fields, loadouts, paints, item stats
including armour, clothing, radar, tractor beams and salvage, variant groups, the starmap with
world positions, contracts, mineable elements and refining processes, and shops with their item
lists; the catalog is written as `.json.zst` for the upload. New tools: `p4kx coverage` and the
schema drift of `p4kx compare --schema`.

Two breaking changes: the Archive key is no longer part of the tool and is entered once, and the
Record XML namespace and the Record JSON schema `$id` now use `https://github.com/greluc/p4kx/`.

### Added

- P4KX has its own logo, data brackets around an X: the window and taskbar icon, `p4kx-gui.exe`,
  `p4kx.exe`, the installer and its Start-menu shortcut show it, and the header shows its mark
  before the wordmark. The logo files and rules are in `docs/design/` (ADR-0075).
- Streamed and localised sounds. `p4kx wwise resolve` locates a streamed or prefetched WEM as the
  loose WEM Entry named by its ID below `Data\Sounds\wwise\` and resolves localised events,
  soundbanks and WEMs for `--lang <language>` with `--fallback-lang` (`English(US)` by default),
  both language folders read from the Archive; each variant states whether it is localised, the
  language it was resolved in and whether that is the fallback, and a localised sound without a
  WEM in either language is listed as a `no_localisation` broken link. `p4kx entity audio
  --sounds [--lang] [--fallback-lang]` lists the variants of every trigger with source and
  location. `ArchiveAudio::resolve_trigger_in`, `LanguageChoice`, `AudioIndex::languages`,
  `AudioIndex::loose_wem`, `WemLocation::Entry` in `p4kx-assembly`,
  `SoundSource::is_language_specific` in `p4kx-audio` (ADR-0033).
- Models: levels of detail, tangents and vertex colours. `p4kx model info` lists every LOD with
  its vertex and triangle counts and whether its meshes have normals, tangents and colours;
  `p4kx model glb --lod <n>` exports the level of detail `n` (0 by default; a level the model
  lacks exits with code 2) from the geometry companion `<stem>_lod<n>.<extension>m`, with the
  nodes of the base model file. The GLB now carries `TANGENT` (with handedness) and `COLOR_0` for
  the meshes that have them; `--no-vertex-colours` leaves the colours out. `Model::read_with`,
  `LodSelection`, `Mesh::tangents`, `Mesh::colours` in `p4kx-model`, `GlbOptions::vertex_colours`
  in `p4kx-gltf`. Real-Archive tests check the tangents against the texture axes, the LODs of 360
  models and the node chain against the `MeshInfo` box (docs/model-lods-and-vertex-attributes.md,
  ADR-0028). The vertex colours are read as BGRA; models whose names say `blue` are mostly blue
  and those named `red` or `orange` mostly red under that order, which a real-Archive test checks.
- Entry checksums: `p4kx verify <archive> [--filter <filter>]` checks the data of all or the
  filtered Entries against the CRC-32C of the Archive directory in parallel and reports every
  mismatch (exit code 1, `--json` lists them as `mismatched`); `p4kx extract --verify` and
  `p4kx socpak extract --verify` check each Entry while it is written, do not write a mismatching
  Entry and count it in the summary; `p4kx socpak verify` does the same with the plain CRC-32 of
  a container. The checksum is computed while the data streams, without a second pass, and
  reading stays unchecked unless asked for. `Archive::open_entry_verified` and
  `ExtractOptions::verify` are the library switches.
- socpak containers in the path tree of the window: a container expands like a folder, opened in
  the background with a spinner and cancelled by collapsing it, and nested containers expand too.
  Selecting a container lists its Entries for search, preview and the extraction of the selected
  or shown Entries. Opened containers are kept per Archive within 1 GiB of memory, closing the
  least recently used collapsed ones first; a corrupt container says so on its row, and a change
  of the Archive on disk closes them.
- Audio Conversion during Extraction: with `p4kx extract --convert` and the Conversion switch of
  the window, WEM sounds are written as Ogg (Wwise Vorbis and Opus without re-encoding, WAV for
  other codecs), as WAV or unchanged (`--audio ogg|wav|raw`, the same choice in the Extraction
  setup, remembered in the settings file). Each soundbank is written unchanged and unpacked into
  a folder of the same name, its WEMs named by ID and converted alike. A sound whose codec cannot
  be decoded is reported with the codec and written unchanged; the Extraction continues. Progress,
  cancellation and Conflict policies cover every converted file, a cancelled run lists the sounds
  of a soundbank it did not unpack, a soundbank folder exists only when a sound is written into
  it, and sounds are converted on their own threads within a memory budget.
- `p4kx ui render <archive> <entry> --out <file.png> [--size <W>x<H>|<W>] [--background
  transparent|movie|#RRGGBB[AA]]`: renders the first frame of a UI movie with its sprites as a
  PNG, drawn with tiny-skia. Shapes with solid, gradient and bitmap fills (external images and
  sub-images included) and strokes are drawn with the transforms, colour transforms and masks
  of their placements, morph shapes at their ratio. Texts, buttons and videos are skipped,
  filters and blend modes are not applied, and every element left out is listed with its
  reason, plain or with `--json` (exit code 1). Placements, paths, shape conversions, masks,
  gradient stops, sprite nesting, the canvas size and the area the fills cover (64 times the
  canvas) are bounded. Also for movie files on disk.
- `p4kx-mcp` DataForge tools: `get_record` returns a Record by GUID, or every Record of a record
  path, as Record JSON; `search_records` finds Records by record path and type name with Filters,
  in Record order; `list_structs` and `list_enums` list the struct definitions with parent and
  fields (data type, array, target struct or enum) and the enums with their values; `run_query`
  runs a Query and returns its typed columns and one page of rows as `p4kx dcb query --format
  json` writes them, the failed Records and the unresolved References, and an invalid Query as an
  error with its byte span. Every result pages with a cursor and holds at most 256 KiB of items;
  a single Record or row larger than that is an error. The DataForge is read once per open
  Archive, kept open with its indexes and read again when the Archive file changes. A Query is
  limited to 64 columns and 128 comparisons, selecting its Records stops after 30 seconds or when
  the client cancels, and the selection is kept for the pages that follow.
- `p4kx wwise resolve <archive> <trigger> [--json]`: resolves an audio trigger to its sound
  variants. Each Wwise event is followed through its Play actions and random, sequence, switch and
  blend containers to the Sound objects; every variant is listed with its soundbank, WEM ID,
  source (embedded, prefetched, streamed or plug-in) and container path, and an embedded WEM is
  located in the soundbank that holds it, with its offset and length. Broken links (a missing,
  unreadable or unfollowed object, a cycle, or a limit of depth, fan-out or size) are listed with
  the object where the chain breaks. Soundbank containers of version 154 are now decoded to their
  children.
- Query tab: completion of struct and field names from the DataForge schema while typing, after
  `from`, `.`, `->` and in `[…]`, with the field types; and saved Queries that are kept in the
  settings, run with one click, renamed and deleted.
- Looping sounds: `audio info` reports the loop of a WEM, `audio wav` keeps it in a `smpl` chunk
  and `audio ogg` in `LOOPSTART` and `LOOPLENGTH` comments.
- Soundbanks in the Audio tab: select a BNK Entry to see the WEMs it embeds as a list of ID,
  codec, duration and size, and select one to see its facts and play it with the controls of a
  loose WEM, without unpacking the bank. A WEM the bank holds only the prefetched start of and
  plug-in media are marked and explained instead of played; a corrupt soundbank shows a message
  and the rest of the window keeps working. The preview opens taller for soundbanks, and the list
  scrolls with the keyboard.
- Models: materials as plain colours. A model's `.mtl` file (text XML or CryXml) is read into a
  `MaterialLibrary` of sub-materials with shader, surface type, flags, colours, opacity, glow and
  texture slots; the material ID of a submesh is the position of its sub-material, and a file
  without sub-materials serves every ID. `p4kx model glb --materials colours` (the default)
  writes one glTF material per sub-material with base colour, opacity, roughness, metalness and
  emissive colour and no textures; alpha-tested materials mask, translucent ones, decals and
  glass blend, `MtlFlags` two-sided draws both faces, and submeshes whose material draws nothing
  (the `NoDraw` flag or shader, opacity 0) are left out. A library the model names with a bare
  name is looked for beside the model first. A missing, unreadable or unsafe `.mtl` path is
  reported by `model info` and `model glb` (text and `--json`) while the model exports with a
  grey default material, as does a material ID beyond the sub-materials or an entry of the
  sub-material list that is no material. `model info` lists the materials. `MaterialLibrary`,
  `MaterialStatus`, `Model::materials` in `p4kx-model`, `MaterialMode` in `p4kx-gltf`
  (docs/model-materials.md, ADR-0032).
- Models: textured PBR materials. `p4kx model glb --materials textures` embeds the textures of
  the materials in the GLB as PNG images, found through the Archive's path index (a `.tif` name in
  the `.mtl` file is the `.dds` Entry, with its alpha tail): the diffuse map (`TexSlot1`) as base
  colour, the normal map (`TexSlot2` or `TexSlot3`, `_ddna`/`_ddn`) with its blue channel
  reconstructed and its green channel flipped to glTF's up, and a metallic-roughness image whose
  roughness is the inverse of the normal map's smoothness (its alpha tail) and whose metalness
  comes from the specular map (`TexSlot4`); a metal's colour is its specular colour, so with a
  specular map the base colour holds the tinted diffuse and specular colours. `--texture-mip <n>`
  picks the mip level, 0 (the largest) by default. Masked materials use the texture's alpha.
  An image several materials use is embedded once; at most 256 images and 2^29 pixels per file.
  A texture that is missing, has an unsafe path, cannot be decoded or does not fit leaves the
  material's plain colour and is listed in the summary (`textures`, `textured_materials`,
  `texture_pixels` and `texture_fallbacks` in `--json`), names sanitised for the terminal.
  `write_glb_with` and `TextureLoader` in `p4kx-gltf`, `Texture::from_index` and
  `ModelSource::write_glb_textured` in `p4kx-extraction` (docs/model-materials.md, ADR-0042).
- Models: skeletons and skinning. `.skin` and `.chr` files are read with their bones (parent,
  bind pose relative to the parent and in the model's space, controller ID) and, for skins, the
  weights of up to eight bones per vertex; the `CompiledBones` form of static models with animated
  parts is read too. `p4kx model glb` writes a skin with its skeleton as a glTF skin: the bones as
  nodes, `JOINTS_0`/`WEIGHTS_0` (and a second set for vertices with more than four bones), inverse
  bind matrices, all in Y up and metres like the mesh; a `.chr` is written as its bone nodes. A level
  of detail whose own `_lod<n>` file has a different skeleton is weighted to that one. `model info`
  lists the bones with parent, node and bind position, and marks skinned meshes (new `Skinned`
  column; `--json` has `bones` with both poses and `skinned` per mesh); `model glb` reports the bones
  and skinned meshes. `Bone`, `BoneTransform`, `Influences`, `Mesh::influences`, `Lod::bones` and
  `Model::bones_of` in `p4kx-model` (docs/model-skeletons-and-skinning.md, ADR-0039).
- Models: `p4kx model glb --anim <name>` writes the animations of `.caf` files and `.dba`
  databases as glTF animations on the bone nodes of a skinned model or skeleton, or on the nodes a
  static model's helper bones drive (a door, a turret). `--anim all` takes every animation found in
  the model's folders, `--anim-from` adds files to look in. `p4kx model info` lists the animations
  with their duration. Tracks for bones the skeleton lacks are left out and reported. Additive animations (offsets
  to a base animation) are left out and listed as skipped unless named.
- Chunk files: `ChunkFile::chunk_data_to_end` returns the bytes from a chunk to the end of the file.
- Models: the older `CrCh` container. `p4kx model info|glb` reads nodes (name, hierarchy, parent
  relative transform), the physics mesh a `Mesh` chunk refers to as LOD0 with one submesh, and
  the material library from the `MtlName` chunk of a `CrCh` model, and reports unknown chunks as
  for `#ivo`. The Archives hold one such model, a Carrack collision proxy; only its chunk layouts
  are read (docs/crch-models.md, ADR-0041). `p4kx model` prints node and material names with
  control characters replaced.
- Window: a model file (`.cgf`, `.cga`, `.skin`, `.chr`) gets an Info tab next to Model that lists
  what the file holds: nodes, meshes, levels of detail with their vertices and triangles, the
  geometry file, the material library and the material IDs in use, the bones, the animations of the
  `.caf` files and `.dba` databases next to it, and the chunks counted as read, skipped and unknown
  with the ones the model did not read listed by file, type and type ID. It works for a model the 3D
  view cannot draw, such as a skeleton file. Export as GLB…
  (at the right end of the preview tab bar and in the Export menu) writes the selected model as one
  GLB file: a dialog chooses the level of detail, the material mode, the vertex colours, whether to
  write the animations of a model that has some (additive ones are left out) and the file,
  which cannot lie inside a Star Citizen installation. The export runs in the background with a
  progress bar and Cancel, writes the file only when it is complete, and ends with a summary of what
  the file holds, the animations written and the ones left out, the chunks it skipped, the materials
  that fell back to the default material and, with textures
  (choose "With textures" and a texture size), the textures the Archive lacks;
  a failure shows a message and the rest of the window keeps working, and a missing Archive key
  opens the key dialog. The choices are remembered in the settings file. `ModelSource::write_glb_observed`
  in `p4kx-extraction` writes with the animations, progress and cancellation
  (`ConversionError::Cancelled`) (ADR-0047).
- `p4kx entity glb <archive> <entity> --out <file>`: exports an Entity as one GLB, its geometry
  and the geometry of every Entity of its default Loadout placed at its port. Each part is a node
  named `<port>/<entity>` below the node of the Entity it is attached to, placed at the port's
  helper in the parent's model with the port's offset. `--lod <n>` applies to every model (a model
  without that level is written at the nearest lower one) and `--materials colours` writes plain
  colours, with the material library an Entity's Record names replacing the one its model names.
  Parts whose Entity or geometry cannot be resolved are skipped and listed in the report, as text
  or with `--json`. Models are read once and in parallel.
- `p4kx-assembly` builds an `Assembly`, a scene graph of placed models, from a Loadout tree, and
  `p4kx-gltf` writes a `Scene` of placed models as one GLB, writing equal materials once.
- 3D viewer tracer: selecting a model Entry (`.cgf`, `.cga`, `.skin`) opens the new Model tab of the
  Preview, which draws the model's most detailed level with wgpu inside the window: lit, framed
  to fit and shown beside a facts bar (vertices, triangles, size in metres). Drag orbits, a right
  or Shift drag pans, the wheel zooms; with the keyboard focus the arrow keys orbit, Shift and the
  arrow keys pan, `+` and `-` zoom and Home resets; **Reset view** frames the model again. The
  model is read and flattened on a background thread (at most 4,000,000 vertices and 8,000,000
  triangles, files up to 256 MiB), its buffers are uploaded once and replaced when another model
  is selected, and a device that cannot draw the view or is lost gets a message while the rest of
  the window keeps working. Materials, LOD and skeleton switches follow (ADR-0031, design
  decision D.35).
- `p4kx wwise events [--search <text>]` searches the audio triggers and Wwise events of the ATL
  definitions by name (substring or glob, ignoring case) and lists for each result the trigger,
  its events, the soundbanks that hold them and the Entities that name the trigger. The output is
  plain or `--json`, in definition order and paged with `--limit` and `--offset`; `--entities`
  bounds the Entities listed per trigger and `--no-entities` skips the DataForge.
- `p4kx ui render … --svg`: writes the first frame of a UI movie as an SVG document that scales
  without loss, for the movie file or an Entry. Shapes become `<g>` elements placed with `<use>`,
  gradients, strokes, colour transforms and masks become the matching SVG elements, and bitmaps
  are embedded as PNG data; the output is deterministic, streamed to the file, and bounded by the
  limits of the PNG, so both end at the same element, and at most 1 GiB. The title is the Entry
  name, or the file name without its directory, escaped. A bitmap fill that does not repeat is
  drawn once, without continuing its edge pixels, and a stroke painted with a non-repeating
  bitmap tiles it. The `--json` report of `ui render` names the written `format`.
- `p4kx ui render`: static texts (`DefineText`) and text fields (`DefineEditText`) are drawn from
  the glyph outlines of the embedded fonts, with their size, colour and alignment, in the PNG and
  as paths in the SVG. Text fields honour the Flash HTML subset (`<p align>`, `<font face size
  color letterSpacing kerning>`, `<br>`), word wrap, margins, indent, leading and password
  fields. A character whose font or glyph is missing is drawn as an empty box and listed in the
  report (`missing_font`, `missing_glyph`, `missing_glyph_index`); no system font is used. With
  `--lang <language>` and an Archive, localisation keys (`@key`, with `,P=` parameters) resolve in
  that language's `global.ini`; an unknown key is drawn as it is and listed (`unlocalised`). A
  text field shows at most 4096 characters and a frame lays out at most 131072; the rest is
  listed (`text_truncated`, `too_many_glyphs`).
- Incoming References: `p4kx dcb refs <archive> <guid|record path> --incoming|--outgoing [--format table|json]`
  lists the Records that refer to a Record, or those it refers to, with the field and the array
  indices of every Reference, the References to a GUID no Record has apart; `--files` lists the
  edges between record files, `--unresolved` every Reference to a GUID no Record has. The window
  shows a *Referenced by* tab for the selected Record, a Query selects Records with `referencing
  "<GUID or record path>"`. One index over all Records, built in parallel on first use and kept
  per Archive, serves all of them.
- Content search: `p4kx grep <archive> <text> [--in records,loc,entries] [--filter <filter>]
  [--lang <language>,…] [--limit <n>] [--per-item <n>] [--format table|json]` finds a text, ignoring
  case and as part of a word (`Gladi` finds `AEGS_Gladius`), in the string, localisation key and
  enum values of all Records, in the localisation texts of each language and in the lines of text
  and CryXml Entries. A hit names the Record and its field path, the language and key, or the
  Entry and its line, with a short excerpt. Binary and oversized Entries and encrypted Entries
  without the Archive key are skipped and counted. The window gets a *Search* tab with the same
  three sources: a click on a hit selects the Record, opens the localisation key or selects the
  Entry. Each search scans in parallel without an index (ADR-0044); on LIVE it takes about a second
  for all Records, 0.15 s for all localisation texts and two seconds for all text Entries.
- Field statistics: `p4kx dcb fields <archive> [<type or Query>] [--path <glob>] [--format table|csv|json]`
  lists every field path of the Records, e.g.
  `Components/SCItemWeaponComponentParams/fireActions/SWeaponActionFireRapidParams/fireRate`, with
  how many values it has, in how many Records, of which kinds, how many are empty or distinct, and
  the smallest and largest number, to find the field a Query needs. The target of a strong pointer
  adds its actual struct to the path. One parallel pass counts all Records of LIVE in about two
  seconds.
- CLI: `p4kx coverage <archive>` checks a reference list of the game data a companion app reads
  against the Archive: for each Record type, component of an `EntityClassDefinition` and vehicle
  definition folder whether it exists, how many Records, instances or Entries it has, and whether
  they read, export and convert. The list is data in the repository; the result is a table or
  JSON ([docs/coverage.md](docs/coverage.md)).
- `p4kx ui render`: fonts that a UI movie imports from another movie (`ImportAssets`,
  `ImportAssets2`), which most text fields of the game name, are resolved in the Archive and the
  texts are drawn with their glyphs instead of boxes. The exporting movie is found from the import
  URL relative to the importing movie, with `.swf` and `.gfx` as alternatives and the UI and
  English localisation folders as fallbacks, read once per render, and followed through chains of
  imports up to 4 levels deep; the report lists the movies read and the fonts not found
  (`imports`). On the LIVE Archive 98.6 % of the text fields with imported fonts resolve, and the
  first frames of the movies with text lose 1388 of 1424 `missing_font` entries.
- `p4kx ui assets`: lists the imports (`imports`), symbol classes, nine-slice grids, the frame index
  of every frame label (`frame_labels`) and the known tags whose content is not read
  (`unread_tags`).
- Entity: `p4kx entity loadout` reads the vehicle implementation XML of a ship with the
  Modification its Record selects. The tree shows per port whether the implementation hides it
  (`invisible`), and lists the ship's treads, wheels and landing gear; the JSON has `vehicle`,
  `landing_gear` and a port `visibility`. `p4kx-assembly` offers `VehicleImplementation::read`
  for exports.
- `PortNode::nested` in `p4kx-assembly`: the ports of the nested Loadout of an empty port.
- Loadout: docked vehicles (attached Entities whose item type starts with `NOITEM_Vehicle`, such
  as snub craft) are marked in `p4kx entity loadout`, in the text and as `docked_vehicle`,
  `expanded` and `docked_vehicles` in the JSON. `--stop-at-docked-vehicles` leaves their ports
  out; `LoadoutResolver::stopping_at_docked_vehicles` does the same for library users.
- Entry SHA-256: every Entry of the Archives measured states a SHA-256 of its stored bytes (the
  `0x5003` block of the v1 directory), which `Entry::sha256` returns and `p4kx verify` and
  `--verify` check in addition to the CRC-32C, while the data streams. It covers the bytes before
  decryption and decompression, so it needs no key; a mismatch is reported with the kind `sha256`
  and 64 hex digits (ADR-0034, docs/verify.md). The 32 bytes of a v2 record are read and returned
  by `Entry::sha256` but not checked until a real v2 Archive confirms the layout. `Checksum::hex`
  was added in `p4kx-archive`.
- DataForge: the tag tree. Fields such as `Tags`, `RequiredTags` and `PortTags` refer to Tags by
  GUID; `TagTree` in `p4kx-dataforge` reads the `TagDatabase` into the tree of Tags with their tag
  paths (`Ship.Series.Avenger`), parents and children, and answers tag GUID to tag path. A Tag the
  `TagDatabase` does not reach is a root of its own; Tags listed twice, dangling children and
  cycles are counted and never fail (ADR-0052). The tree is reachable from `p4kx-extraction` and
  `p4kx-export` for the Basetool catalog kinds that match tags.
- `p4kx dcb tags <archive> [<tag>] [--tree] [--format table|json]` prints the tag tree, or one Tag
  and everything below it; `--tree` indents the names or nests the JSON. `p4kx dcb export --tags`
  writes the tag path next to every Reference to a Tag, as the `tag` attribute of Record XML and
  the `tag` key of Record JSON (`RecordExportOptions::tags`, `Annotations`); without it the output
  is unchanged (docs/record-xml.md, docs/record-json.md, docs/cli-json.md).
- The Tags tab of the window shows the tag tree with GUID and legacy ID, expands and collapses
  Tags, searches the tag paths and copies the path or GUID of the selected Tag.
- Comparison: `p4kx compare <old> <new> --schema` lists the structs, properties (data type, conversion type, target), enums and enum options that were added, removed or changed between the DataForges of two Builds, with the number of Records each concerns; `--json` prints the report, whose JSON Schema is `schemas/schema-drift-report.schema.json`. The Comparison tab shows the same drift in a new Schema list once the Record level was compared.
- Ship base data: `p4kx ships <archive> --out <file>` writes the hull mass, the hull points with
  the destruction and detach thresholds of the parts, the cargo capacity of the cargo grids of the
  default Loadout, `AttachDef.Size` and the default Loadout as class names per port path of every
  ship as JSON or NDJSON, each value with the file and field it was read from (the Record, the
  vehicle implementation, the Modification's patch file or its `Elem`). Docked vehicles are marked
  and not counted. `build_ship_base` and `ShipReader` in `p4kx-export`;
  `VehicleImplementation::totals`, `ValueOrigin` per part value, `VehiclePart::destroy_ratio`,
  `EntityNode::loadout`, `EntityNode::attach_type` and `EntityNode::inventory_container` in
  `p4kx-assembly` (docs/ship-base-data.md, ADR-0061).
- Basetool catalog: every weapon, shield, quantum drive, power plant, cooler and missile in `items`
  carries typed stat blocks in a new `stats` field, as raw Archive values without derived
  figures (ADR-0065). The catalog stays at version 1 (ADR-0054).
- Basetool catalog: the new kind `starmapObjects` lists the starmap objects (star systems, planets,
  moons, stations, jump points) with `type`, `parentGuid`, the localised `name` and the world
  `position` in metres. The position composes the `pos` and `rot` of every `Child` element of the
  system containers, with the full rotations of the containers above it. Additive; `schemaVersion`
  stays 1 (ADR-0054). `p4kx catalog` prints the placement counts and warns about containers it
  cannot read (exit code 1).
- The Build carries the public patch version (for example `4.7.2`) when the RSI Launcher log has a
  line with the Build's change number. `p4kx info`, `p4kx channels --json` and the Basetool
  catalog's `source.build.publicPatch` show it; it is `null` when the log has no such line.
- Basetool catalog: every ship and item carries `variantOf`, the GUID of the base of its cosmetic
  variant group, or `null` (ADR-0066). `p4kx catalog` counts the groups and variants per kind. The
  catalog stays at version 1 (ADR-0054).
- Legal notices: README, the new window "About P4KX" under Help, `p4kx --version` and
  `--help`, the `p4kx-mcp` help and instructions, and the notes of every Release state that
  P4KX is an unofficial Star Citizen fan project, not affiliated with or endorsed by the
  Cloud Imperium group of companies, ships no game data, reads only your own installation, and
  that you are responsible for complying with the Star Citizen EULA and Terms of Service. README
  and the About window also carry the trademark notice of the Fankit (text only; in the English
  wording in German too).
- MCP server: the README, the server instructions and the descriptions of `read_entry_text`,
  `read_entry_bytes`, `get_record` and `run_query` say that returned content may be forwarded by
  the MCP client to third parties such as a cloud model provider, and that game texts and media
  must not be redistributed.
- Read-only use: Extraction, Export and every other write refuse a target folder inside a Star
  Citizen installation (the folder holding the opened Archive and the Library folders), however
  the path is spelled. While `StarCitizen.exe` runs, the window and the command line warn that the
  tool should be used with the game closed; reading continues. Only the process list is read.
  The whole installation counts, including a Channel's `user` folder, so `p4kx chf from-json` no
  longer writes into `CustomCharacters`: copy the file in by hand.
- Archives of test Channels (PTU, EPTU, TECH-PREVIEW, HOTFIX): the window shows a persistent
  warning notice, `p4kx` prints one line on stderr and `p4kx-mcp` adds a note to its responses that
  the material of test builds is confidential under the Star Citizen Terms of Service and must not
  be shared or published. Opening, browsing, extracting and comparing work as before (ADR-0038).
- Basetool catalog: every ship and item carries `playability` (`player`, `ai`, `mission`,
  `special` or `null`), decided from crew manifests, tags, the inclusion mode and the shop display
  of the Records, never from names. `p4kx catalog` prints the count per value and `--json` lists
  them under `playability`. The catalog stays at `schemaVersion` 1.
- Basetool catalog: the kind `loadouts` lists, for every ship and every item that has ports, the
  ports with size, item types, flags, tags and visibility, and the Entity the Default Loadout puts
  into each as an `itemGuid` into `items` or `ships`, with the ports of the attached Entity nested
  below it (the Loadout's overrides applied). Docked vehicles are marked and not expanded. The kind
  is additive, `schemaVersion` stays 1 (ADR-0054, ADR-0064). `p4kx catalog` and `--json` count the
  ports, the attached Entities and those without an entry in `items` or `ships`; the window lists
  the kind (docs/basetool-catalog.md).
- Basetool catalog: the kinds `resourceGroups` (the `ResourceTypeGroup` Records, with the group that
  lists each as `parentGuid`) and `blueprintCategories` (the `BlueprintCategoryRecord` Records).
  Every commodity `typeGuid` and every blueprint `categoryGuid` now resolves to an entry. The
  kinds are additive and keep `schemaVersion` 1 (ADR-0054). `p4kx catalog` and the Basetool
  catalog summary of the desktop app list their counts.
- Basetool catalog: every ship carries `mass`, `massBasis`, `hullHealth`, `cargoScu`,
  `cargoGridsWithIssue`, `size` and `vehicleKind` (spaceship or ground vehicle) from the ship base
  data. Unknown values are `null`, never 0. `p4kx ships` states the `vehicleKind` too.
- Basetool catalog: every blueprint lists all its `tiers` with the selections ("choose n", with
  `count` and `options`), the quantity multiplier per cost line and the quality modifiers, next to
  the unchanged first-tier fields `craftTimeSeconds` and `ingredients`; it also states
  `defaultAvailable` and its `dismantle` link. The new kinds `gameplayProperties`,
  `qualityDistributions` (with their location overrides), `blueprintPools` (with the places that
  reward them and their chance) and `dismantleProcesses`, and `craftingGlobal` with the resources
  and items a dismantle excludes, complete the crafting data. All additive; `schemaVersion` stays 1
  (ADR-0054). `p4kx catalog` lists the counts and warns when the reference index is truncated or
  holds several dismantle processes (exit code 1).
- Crafting library: `Crafting::warnings` reports a truncated reference index, the Records it could
  not read and several dismantle processes instead of dropping reward sources silently;
  `dismantle_return()` links only the single dismantle process and exposes the tier and
  `excluded_resources`. The catalog and the library select blueprints by one rule.
- Basetool catalog: every commodity carries `densityGramsPerCubicCentimetre` and
  `refinedSubtypeGuid` from its `ResourceType` (additive in schema version 1). The DataForge holds
  no yields; see `docs/commodity-refining.md`.
- Basetool catalog: the kind `paints` lists every paint (an item of the type `Paints`) with the
  ships it fits, `shipGuids`, found structurally: the paint port of a ship (`SItemPortDef` of its
  Record or `ItemPort` of its vehicle implementation, with the Modification applied) requires tags
  that the paint's `Tags` carry or lie below in the tag tree. The kind is additive, `schemaVersion`
  stays 1 (ADR-0054). `p4kx catalog` and `--json` count the paints that fit a ship and those that
  fit none; the window lists the kind (docs/basetool-catalog.md).
- Basetool catalog: an output name ending in `.zst`, for example `p4kx catalog <archive> --out
  basetool-catalog.json.zst`, writes the catalog as one zstd frame (level 19, content size and
  checksum declared, so a plain `zstd -d` decodes it), compressed while it is serialised. The desktop save dialog offers the
  second file type, and the summary shows the compressed and the uncompressed size. The size
  warning compares the compressed file with the 64 MB upload limit and the decompressed catalog
  with the 1 GB limit of the Basetool; `p4kx catalog --json` gains `compressed_size`,
  `decompressed_limit` and `decompressed_warning`. Plain `.json` stays the default.
- Basetool catalog: the new kind `contracts` lists every contract and sub contract with its
  resolved title, mission type and the reputation it grants on success. Version 1 stays.
- Basetool catalog: the new kinds `mineableElements` and `refiningProcesses`. A mineable element
  carries `resourceTypeGuid` (a commodity's `subtypeGuid` only when the catalog has that commodity;
  20 of 41 on LIVE), `instability` and the other plain numbers of the `MineableElement` Record;
  several elements may share one `ResourceType`, so none is picked per commodity. A refining process carries `processName`, `refiningSpeed` and
  `refiningQuality`; the DataForge holds no yields. Additive; `schemaVersion` stays 1 (ADR-0054).
- Basetool catalog: the new kind `shops` lists the shops of the registry `LayerBackups.xml` (Stanton
  and Pyro) with their identity (`key`), internal names, the container chain, `body` and `location`,
  `kind` and `brand` from the shop containers, a link to the starmap object of the location
  (`starmapObjectGuid`) and a flag for commodity exchanges. It holds no prices, stock or item list;
  the inventory files cannot be assigned to shops (ADR-0069). Additive; `schemaVersion` stays 1
  (ADR-0054). `p4kx catalog` prints the shop counts.
- Basetool catalog: a shop carries `inventory` and `itemGuids` when its shop containers name an
  inventory file in their `.soc` (ADR-0071); 331 of the 1,184 shops on LIVE get a list. It holds the
  item GUIDs only, no price, stock or rental data. `p4kx catalog` counts the shops with and without
  a list and warns about inventory files it cannot read.
- Basetool catalog: `stats` of an item now also covers suit armour (`armor`), clothing and
  armour worn values (`clothing`), radars (`radar`), tractor beams (`tractorBeam`) and the salvage
  and tractor multipliers of attachments (`weaponModifier`), and every fire mode has a
  `damagePerSecond` (the power of a mining laser) and a `spread`. The document states, for each
  gameplay property a blueprint modifies, the `stats` field it changes or why there is none
  (ADR-0072). The catalog stays at version 1.

### Changed

- The window, the installer and the documentation no longer name an organisation. The look is
  unchanged, and the earlier P4KX glyph gives way to the new logo. The copyright reads "Copyright (c) 2026 the P4KX contributors", the installer manufacturer is "P4KX
  contributors", and the installer writes `HKCU\Software\P4KX` instead of a key below the earlier
  organisation path; an installed version upgrades and its old key is removed.
- **Breaking:** the Archive key is no longer part of the tool; you enter it
  ([ADR-0027](docs/adr/0027-archive-key-comes-from-the-user.md)). The constant `ARCHIVE_KEY` of
  `p4kx-foundation` is gone: `ArchiveKey` is a value that `Archive::open_with_key` or
  `Archive::set_key` give an Archive, and `p4kx_testkit` encrypts its Archives with a test key
  of its own. Without a key an Archive still opens, lists, searches and compares, and reads every
  unencrypted Entry; an encrypted Entry fails with `ArchiveError::KeyRequired`, and a key that
  does not decrypt the Archive with `ArchiveError::WrongKey`, found by decrypting one encrypted
  Entry and comparing its CRC-32C. `p4kx --key <hex>`, the environment variable
  `P4KX_ARCHIVE_KEY` and the key stored with `p4kx key set|show|remove` in your profile give
  the key, in that order; the MCP server takes the same three (`--key`, `P4KX_ARCHIVE_KEY`, the
  stored key), and the window asks in a dialog when an encrypted Entry is first needed, and from
  **Archive key…** in the Archive menu. A missing or wrong key exits `p4kx` with the new code 7.
  The key is stored in `archive.key` next to the settings, written atomically and readable by
  your user alone where the platform allows it, and never appears in logs, error messages or JSON.
  `cargo xtask keys` fails when a tracked file holds a key-like literal named as a key, or the
  real key while `P4KX_ARCHIVE_KEY` is set. Real-Archive tests need `P4KX_ARCHIVE_KEY`.
- Models: `p4kx_model::ModelFile` is `#[non_exhaustive]` and has the new variant
  `LodGeometry(u32)` for the geometry companion of a level of detail from 1 on (`lod<n>-geometry`
  in the `chunks` of `model info`), so a `match` on it needs a wildcard arm. The table of
  `p4kx model info` has the columns Tangents and Colours, and its chunk table is wider for the
  `lod<n>-geometry` names.
- GUI: the window follows the measured palette: the house orange is `#E77E23` again, the canvas `#0F0F0F`, the panel `#282C30`, the
  bar `#1A1D21`, the control `#373E43` (hover `#434B51`), the hairline `#36373B`, the count badge
  `#2F394C`, the text `#D1D2D3` and the muted text `#A2A5A9`; the selected tint is 26 % orange,
  every orange tint and glow follows, tooltips fill with the control colour, and the glyph and
  logo SVGs use the house orange, tree rows hover in 2.5 % white and the drop target fills with
  6 % orange as the CSS of the design sets them. The earlier values were sampled from HDR screenshots and were
  too light.
- GUI: the window follows the design after an adaptation to a website palette: house orange `#FB8A28`, the canvas `#202020`
  with panel `#35393D`, bar `#2A2D31` and control `#3F474C` fills, the lighter text and border
  greys, the new text tints, and the `radius-sm` corner of 4 points on buttons, fields, segments,
  chips, alerts, modals, dropdowns, tiles, the list panel and the preview. Header, status bar and
  tab bar use the bar surface, table rows hover in `control-bg` and tree rows in 3 % white, the
  ghost button hovers in `color-accent-light`, tooltips are square on near-black with the orange
  glow, focus rings follow the radius of their control, and the range thumb is round. The empty
  state no longer hides the work tabs, the dialogs' foot no longer stretches the dialog to the
  window height, and read-only and text fields draw the rounded input frame. The desktop spec and
  its JSON follow.
- Folders whose names differ only by ASCII case, or whose Entries use `/` and `\` alike, are one
  folder, in the window's tree as in `list_entries` of `p4kx-mcp`, named as its first Entry in
  path order spells it (ADR-0023). `list_entries` lists the Entries of a folder in path order and
  pages in time proportional to the page; the window and the server share one folder index.
- DataForge: a format drift that no known database has is read and reported instead of failing the
  Record or the file. Bits above the low byte of a property's conversion type are ignored, so a
  flag no longer turns a single value into an array slot and breaks the struct layout; a Record
  whose name offset is `0xFFFFFFFF` reads with an empty name and one whose tag offset is
  `0xFFFFFFFF` without a tag. `DataForge::issues` lists these deviations (one per property or
  Record, at most 1024 listed, all counted by `issue_count`), and `DataForge::survey` counts the
  format details no tool interprets (docs/dataforge-format.md). A real-Archive canary test
  checks them for `P4KX_DATA_P4K` and `P4KX_DATA_P4K_B`.
- Three `#ivo` chunk types change their name in `p4kx chunks list` and `p4kx model info`, also in
  the `type` field of their `--json` output: `0x2B7ECF9F` is `PositionBonemap` (was
  `BoundingData`), `0x58DE1772` `StatObjPhysics` (was `LodMeshData`) and `0xBE5E493E`
  `ExportFlags` (was `AssetMetadata`); `0x57A38888` is now `BShapesGpu` and `0xF5C6EB5B`
  `BShapes`.
- Models: the `TANGENT` attribute of a GLB has the handedness `w` negated, so that the bitangent
  points up the image as glTF's does; the engine's points down it, and the normal maps of
  textured materials have their green channel flipped to match (ADR-0042, which settles the open
  question of ADR-0028).
- GUI: alerts fill the width of their panel like the theme's `.alert`, and the tabs of
  the preview scroll sideways with the mouse wheel when they do not fit next to Back, Forward and
  Copy, like `.tab-nav` with `overflow-x: auto`.
- `p4kx ui render`: a font without any glyph outline is a missing font (`missing_font`, drawn as
  boxes) instead of drawing nothing, and fonts of other movies are found by name only, never by
  their own ID.
- `p4kx entity glb` places a docked vehicle, such as the Merlin of a Constellation or an
  Archimedes, as one part without the parts of its own Loadout, so nothing is counted twice.
- `p4kx-archive`: `Checksum::value` now returns `Option<u32>`, `None` for a SHA-256 digest, which
  breaks library users that relied on a plain `u32`.
- Changelog fragments: a user-visible change adds a file `changelog.d/<issue>.md` instead of an
  entry in `CHANGELOG.md`, so parallel pull requests no longer conflict there. `cargo xtask
  changelog` checks the fragments, and `cargo xtask changelog --release <version>` folds them and
  the entries under `## [Unreleased]` into the section of the version (ADR-0035).
- Basetool catalog: new kinds and fields may be added to version 1 without raising `schemaVersion`
  (ADR-0054), and a new value in a closed value set is additive. The JSON Schema now allows unknown
  properties, types `itemClass` as a string, and marks every game-text field with `x-gameText`. The
  documentation lists the guarantees for readers and says that a production import takes `LIVE`
  catalogs only.
- Basetool catalog: the window suggests `basetool-catalog.json.zst` as the file name and lists the
  compressed form first. Plain `.json` stays selectable but is over the 64 MB upload limit; a
  warning advises `.json.zst`.
- Breaking: the Record XML namespace URI is now `https://github.com/greluc/p4kx/record-xml` and
  the `$id` of the Record JSON schema is
  `https://github.com/greluc/p4kx/schemas/record-json.schema.json`. These replace the
  identifiers of earlier versions in one step. A consumer that checks the old
  namespace or schema id must switch to the new one. The update check, the About text and the
  installer link point to the new repository.
- The tool is now called P4KX, and its repository is `greluc/P4KX`. The window, the About text,
  the help, the installer and the artefacts (`P4KX-<version>-x86_64.msi` and the portable ZIP)
  carry the new name. The MSI keeps its upgrade code, so an installed P4K-Extractor upgrades to
  P4KX; its install folder, Start menu shortcut and `PATH` entry move to the new name.
- Converted audio carries `P4KX` in the Ogg and Opus vendor string, so the bytes of converted
  files differ from earlier versions. The generator of exported glTF files reads `P4KX <version>`
  and the update check identifies itself as `P4KX/<version>`.
- The settings folder is now `P4KX` in the platform config directory (`%APPDATA%\P4KX` on
  Windows). On first start, when it does not exist yet, the content of the old `P4K-Extractor`
  folder (the settings and the stored Archive key) is copied into it; the old folder stays as a
  backup, and the copy never overwrites a file. When the copy fails, the old folder stays in use
  and the next start tries again.
- Basetool catalog: shops get their item list from shop components in every container and from the
  shop prefabs, not only from the shop folders, and the components that later positions of a
  container file hold are found by object name or `CryGUID` (ADR-0073). For the shops that name the
  placeholder inventories `temp_outpost_shopinventory` and `inv_cryastro_dummy`, `inventory` and
  `itemGuids` are now `null` instead of the placeholder list. On LIVE 294 of 1,184 shops have a
  list, 64 are unscanned instead of 144. The shape of the catalog does not
  change; `p4kx catalog --json` counts the new cases in `shops`.

### Removed

- `ModelError::UnsupportedContainer` in `p4kx-model`: `CrCh` models are read.

### Fixed

- Archives with a malformed field in the directory record of a single Entry now open instead of
  failing as a whole, and the Entry is reported as an Entry issue (ADR-0025): an Entry path that
  is not UTF-8 is listed with its invalid bytes replaced and extracted under a name that spells
  them as `%XX`, so Entries with equal replaced paths no longer overwrite one another; an
  encryption field or 0x5002 block value other than 0 or 1 is read as encrypted, and a 0x5002
  block of another length than 6 bytes is reported; a v2 Entry whose data lies outside the file is
  reported when the directory is read and fails only when it is read. `p4kx info`, `list` and
  `extract` print the issues to stderr, `p4kx info` counts them, and `archive_info` of `p4kx-mcp`
  lists them; at most 1024 issues are listed and all are counted. A ZIP64 locator that does not
  stand right before the end record is found by searching backwards. Extraction now also rejects
  the Windows device names `COM¹` to `COM³` and `LPT¹` to `LPT³` as Entry paths.
- CHF: a file whose body changes keeps the last 8 bytes of the original file (the game writes
  `efbeadde efbeadde` there; all 41 CHF files of the LIVE Build have it) instead of zeroing them,
  with a correct CRC-32C. A new frame that would reach into non-zero ones is an error, not an
  overwrite. An unchanged JSON still gives the original file byte for byte (ADR-0014).
- Localisation: `@blank_space`, the filler Records use for an empty line (372 fields in the LIVE
  Build), is a placeholder key like `@LOC_EMPTY`: it has no text, so `p4kx loc get` reports
  `placeholder` instead of the single space of the English `global.ini`, and `p4kx dcb export
  --lang` no longer annotates it. A `global.ini` that holds both `key=` and `key,P=` keeps both
  lines; a lookup prefers the plain key (`GlobalIni::resolve_suffixed` returns the other). The
  Basetool catalog of the LIVE Build is unchanged.
- Soundbanks of a version above 154 are no longer misdecoded: their layouts differ (an Event
  starts with other fields), so a Sound, Action, Event or container of such a bank is kept raw and
  reported as an object whose layout is not known (`docs/audio-bank-versions.md`). `HircKind::of`
  maps the type numbers of `HIRC` objects by bank version, which differ up to version 126. Star
  Citizen's banks are all version 154 and decode as before.
- A Sound object of a version 150 soundbank is decoded correctly: it has no `cacheID`, which
  versions from 151 on write before the in-memory media size, so the media size was read one field
  late. Star Citizen's version 154 banks were not affected.
- A WEM with the format tag `0x0002` is no longer always taken for IMA ADPCM: a `fmt` chunk that
  holds DSP coefficients (`12 + 46 × channels` bytes after the common fields) is DSP ADPCM, which
  is reported as unsupported, and one with a block alignment of 260 bytes per channel is PTADPCM
  and decodes. These are console variants; every Star Citizen WEM is Wwise Vorbis.
- Soundbanks with a quirk that leaves the rest readable are no longer rejected whole: bytes after
  the last `HIRC` object, a repeated `DIDX` WEM ID (the first entry is kept), `DIDX` without
  `DATA` and a non-UTF-8 name in `STID` are worked around and listed by `Soundbank::warnings`.
  The audio index reads soundbanks up to 32 MiB instead of 16 MiB, and `Wem::chunks` and
  `Wem::chunk` list every RIFF chunk of a WEM, `smpl`, `cue ` and `LIST` after `data` included.
  No soundbank or WEM of the LIVE, PTU and TECH-PREVIEW Archives has any of these quirks
  (`docs/audio-survey.md`).
- Mesh dequantisation: a survey of LIVE, PTU, TECH-PREVIEW and EPTU compares the two boxes of
  the mesh chunks (static models only; skins store floats). Of the about 30,000 `.cgfm` chunks
  and about 31,000 `.cgam` chunks of each Archive whose boxes differ, the face normals can decide
  about 6,000 in LIVE, and 99 % of those choose the second, scaling box; the rest are axis-aligned
  and undecidable. The reader keeps the second box for every mesh, documents the evidence and its
  limits (docs/mesh-bounding-boxes.md) and tests it with a differing model box; no exported model
  changes.
- Mesh streams: both normal tags now take 4-byte packed and 12-byte float vectors, and a
  16-byte tangent stream (two quaternions) gives normals, so a mesh that stores only such a
  stream keeps its normals; no real file has the 16-byte layout, so reading the normal from its
  first quaternion is unverified. The packed vectors of the second normal tag rank last: in LIVE they
  disagree with the tangent frames of the 17,902 meshes that hold both, so no exported model
  changes.
- Mesh streams: a mesh chunk that holds one of the streams a model reads (indices, vertices,
  normals, tangents) twice is reported as corrupt (`RepeatedStream`) instead of the later stream
  silently replacing the first. No mesh chunk of LIVE, PTU, TECH-PREVIEW or EPTU does.
- The `#ivo` chunk type table follows a survey of LIVE, PTU and TECH-PREVIEW
  (docs/chunk-types.md): twelve types that `p4kx chunks list` reported as unknown are named
  (`BShapes`, `BShapesGpu`, `RigLogic`, `RigInfo`, `ProtosInfo`, `PhysicalHierarchy`, `VisAreas`,
  `Skeleton` and four more), seven stay unknown, and the table entries that occur in no measured
  Archive are marked unverified.
- A WEM whose odd-sized chunk is not followed by a pad byte, as Wwise writes it, no longer
  misaligns the chunks after it: the reader takes the position right after the chunk when it
  holds a valid chunk header, and skips the pad byte of plain RIFF otherwise. No WEM of the LIVE,
  PTU and TECH-PREVIEW Archives has an odd-sized chunk before its last.
- Models: a skin with a texture coordinate that is NaN or infinite (14 `.skinm` of LIVE, helmets
  among them) no longer fails to open; the coordinate reads as 0.
- Models: a model whose geometry companion holds only visibility areas (a `VisAreas` chunk and no
  mesh, as in the interior visarea corridors of ships) reads as helper nodes without meshes
  instead of failing with a missing mesh; `model info` lists the chunk as skipped.
- Loadout: an entry without an Entity (an XML `<Item>` with an empty `itemName`, or a DataForge
  manual entry without target) that carries nested entries no longer drops them. The port stays
  empty and the nested entries appear below it as `PortNode::nested` in `p4kx-assembly`. This
  changes the output of `p4kx entity loadout`: the text lists them indented below the empty port,
  the JSON gives every Port a `nested` array, and `ports`, `attached` and `empty` count them. On
  LIVE it affects the two human body Entities (`Body_ItemPort` with 10 nested items) and
  no ship or vehicle.
- `THIRD-PARTY-NOTICES` now carries the licence text and copyright notice of every Rust crate
  linked into `p4kx`, `p4kx-gui` and `p4kx-mcp` (ISC, Unicode, MPL-2.0, Zlib, OFL and the other
  licences that were missing), plus the Lato fonts. CI fails when a dependency change leaves the
  file out of date (`cargo xtask notices`).
- Vehicle implementations: a number with an invisible Unicode format character inside it, such as
  the U+202C in the Carrack's `mass`, is read in full instead of up to the character.
- Query: a completion request made right after the Archive changed on disk is no longer ignored
  while the build of the schema for the previous DataForge is still running.
- `p4kx coverage`: `SolarSystem` is counted as the `StarMapObject` Records of that
  `StarMapObjectType` (new `starmap-type` kind and `starmap_types` JSON array) instead of as a
  missing Record type, so the exit code no longer reports a gap that does not exist.
- Catalog: ships whose vehicle definition differs only in case or path separator now fall into
  one variant group. Items with weak pointers into different instances of their Record no longer
  compare equal, and a repeated GUID in a malformed Archive no longer counts as a group without
  variants.
- Catalog: contracts whose `ContractTemplate` Record lies outside `contracts/contracttemplates`
  now take title and mission type from it. An organisation token without a variant is resolved
  only for an organisation with a single string variant. A cancelled build stops while the
  contract records are read, and a Filter that matches no generator no longer reads them.

## [0.2.0]

The second Release: readable game data. CryXml and DataForge Records as XML and JSON, the
Basetool catalog, the Comparison of two Archives, textures and localisation, and first commands
for Queries, audio, models, UI movies, socpak containers, CHF files and the MCP server.

### Added

- Verification of textures and localisation against all installed Channels, recorded in
  `docs/m5-verification.md`. A texture header Entry that ends with the 8-byte CryEngine trailer
  `CExtCEnd` after its last mip (`cm_inventory_probe_cm.dds`, in every Channel) is no longer
  refused with "not a whole number of mips": the trailer is left out of the merged DDS and of
  the mips read. Opening a texture only checks the trailer's size; `merge` and `read_mip` of a
  mip from the header Entry's tail verify its bytes (`TextureError::UnknownTrailer`), `read_mip`
  of a mip from a part does not.
- GUI: the menu "Record texts" chooses the language of the texts the Record preview shows next
  to localisation keys, in the Record tab and in the Record XML. It lists the languages whose
  `global.ini` the open Archive holds plus "Keys only", follows the interface language until
  one is chosen, and stores the choice in the settings (`record_language`). A key without a text
  in the language is marked "Missing"; control, bidirectional and line feed characters of the
  texts are shown as escapes. A language is read, indexed and copied once per Archive; switching
  it re-renders the open Record from the DataForge already held, without reading it again.
  `LanguageTexts::owned` resolves with an `OwnedTextSet`.
- GUI: a Localisation tab next to Query. It reads the `global.ini` of every language of the open
  Archive off the UI thread behind a loading indicator and shows one row per localisation key
  and one column per language, with missing translations marked. The search matches keys and
  texts of all languages ignoring case, runs off the UI thread while typing and keeps the
  window responsive on a full table; control and bidirectional characters in texts are shown as
  escapes. The key or the text of the selected cell is copied with two actions or Ctrl+C, and
  the table scrolls with the keyboard. All texts are in the German and British English interface
  files.
- Verification of the Basetool catalog against all installed Channels: Records with the words
  `debug`, `deprecated` or `dev` in their path are left out as development leftovers, and the
  measured sizes (at most 21.1 MB against the 64 MB upload limit) are recorded in
  `docs/basetool-catalog.md`.
- An unreadable selected Record no longer aborts `p4kx catalog` and the desktop app's Basetool
  catalog: it is left out and counted as a failure, the catalog is still written, `p4kx catalog`
  lists the failed Records on stderr and under `failed` in `--json` and exits with code 1, and the
  summary window lists them.
- `p4kx dcb export --lang <language>`: Record XML, Record JSON and NDJSON with the text of every
  localisation key next to the key, in the `global.ini` of that language; a key without a text is
  marked missing, a placeholder key stays alone. Additive: without `--lang` the output is byte
  for byte the same as before, and the export report names the `language` only with it.
  `RecordXml::write_with`, `RecordJson::write_with` and `TextResolver` in `p4kx-dataforge`,
  `LanguageTexts` and `RecordExportOptions::texts` in `p4kx-extraction`; the Record JSON Schema
  allows the new `{"key", "text"|"missing"}` object. `RecordFileFormat::write_file` takes the
  texts as an extra parameter.
- `p4kx model info|glb <archive> <entry>`: static `#ivo` models (`.cgf` with their `.cgfm`
  geometry companion) shown with their nodes, LODs, meshes, materials, bones and chunks, and
  exported as one glTF 2.0 binary file (GLB) that Blender opens upright and in metres: one node
  per model node with its transform, one primitive per submesh with positions, normals and
  texture coordinates, and one material per material ID. Unknown chunks are skipped and listed.
  Both commands also take a model file on disk with its companion next to it.
- `p4kx entity audio <archive> <entity> [--json]`: the audio triggers an Entity names, each with
  the Wwise events its ATL definition posts and the soundbanks whose `HIRC` section holds them,
  matched by the events' Wwise short IDs (FNV-1). Triggers without definition, without event or
  in no soundbank are listed with the reason; ATL definitions and soundbanks that cannot be read
  are warned about. The audio index reads every ATL definition and soundbank of the Archive once,
  in parallel.
- `p4kx ui assets <archive> <entry> [--json]` and `p4kx ui extract <archive> <entry> --out
  <folder>`: list the tags, shapes, morph shapes, bitmaps, fonts and sprites of a GFx or SWF UI
  movie with their IDs and export names, and write its bitmaps as PNG and its shapes as JSON in
  twips. Compressed (zlib, LZMA) and uncompressed movies are read, unknown tags are kept and
  counted, a broken tag is reported without failing the movie (exit code 1), and GFx external
  images are decoded from the DDS textures next to the movie, on disk only inside the movie's
  `Data` folder. Also for movie files on disk.
- `p4kx socpak list <archive> <container…>` and `p4kx socpak extract <archive> <container…>`:
  socpak containers, also nested ones, are read from the Archive without extracting them first,
  listed like Archives and extracted with `--filter`, `--out`, `--conflict` and `--convert`.
  Nesting depth, Entry count, decoded size, compression ratio and overlapping Entry data are
  bounded; a corrupt container fails with exit code 3 and an error naming its Entry.
- `p4kx chf to-json <file> [--out <file>]` and `p4kx chf from-json <file> --out <file>`: CHF
  character files as JSON and back. The new `p4kx-character` crate checks magic, size and
  CRC-32C, decompresses the zstd body and reads its inner versions (7 and 8), body type, face DNA,
  item ports and material choices; an unchanged JSON gives back the original file byte for byte,
  an edited one a new file with a correct CRC-32C. Unknown versions and CRC-32C mismatches are
  errors that name them.
- `p4kx-mcp`: a read-only MCP server over stdio for AI clients, with the tools `list_channels`,
  `archive_info`, `list_entries` and `search_entries`. An Archive is named by Channel or by
  absolute path, per call or with `--archive`; listings page with a cursor, at most 1000 items a
  page. `p4kx-mcp.exe` ships in the portable ZIP and the MSI next to `p4kx.exe`.
- `p4kx-mcp` tools `read_entry_text` and `read_entry_bytes`: read an Entry in ranges from a byte
  offset, as text (CryXml converted to XML, UTF-16 by its byte order mark, otherwise UTF-8;
  binary Entries are an error) or as base64. A range is at most 256 KiB of text or 192 KiB of
  bytes; a larger `max_bytes` is clamped and the result says so, and `next_offset` continues.
  Stored Entries, encrypted or not, are read from the offset directly; compressed ones decode at
  most 1 GiB to reach it. At most four Entries are decoded whole for text at a time.
- The Audio tab of the preview: select a WEM to see its codec, channels, sample rate and
  duration, and play it without extracting, with play, pause, seek and volume. PCM, IMA ADPCM,
  PTADPCM and Wwise Vorbis sounds play; another codec, a missing audio device or a sound too long
  to hold is named instead.
- The Query tab of the window: run Queries over the DataForge of the open Archive in the
  background with progress and cancel, see an invalid Query explained with its line and column
  and underlined in the editor, sort the result table by any column, page through large results,
  and export the result as CSV or JSON exactly as `p4kx dcb query --out` writes it.
- The Record changes of a Comparison in the window: a Records tab lists every added, removed,
  moved, changed and unreadable Record with its record path and type, sorted and filtered like the
  Entries, and a selected Record shows its field changes with old and new value, links by the
  record path of their target and unreadable values with their reason.
- The Export menu of the window with **Record export…**: the Records selected in the Record tree
  or matching a record-path filter as Record JSON, one file per Record or one NDJSON file, into a
  new or an existing folder with a Conflict policy, in the background with progress, cancel and a
  summary of the Records written and those with error values. DataForge and the planned files are
  read once per open Archive and reused by every later export.
- **Export › Basetool catalog…** in the window: the Basetool catalog of the open Archive into a
  file chosen in the save dialog, in the background with progress and cancel, writing no partial
  file, and a summary of the entities and skipped Records per kind, the resolved and missing texts
  per language and the size with a warning near or over the basetool upload limit. The Record
  export and the catalog share the DataForge read once per open Archive.
- `p4kx_export::build_catalog_from`: builds the Basetool catalog from a DataForge Entry already
  read.
- `p4kx_export::write_planned_record_export` with `RecordFilePlans`, and
  `p4kx_extraction::export_planned_record_files` with `RecordFilePlan`: Record exports that plan
  the files of a DataForge's Records once; `RecordExportOptions::progress` reports every Record
  as it ends.
- `p4kx entity loadout <archive> <entity> [--json]`: the default Loadout tree of an Entity found
  by class name, GUID or record path, resolved recursively through nested and overriding
  Loadouts, XML Loadouts and port default items, with each port's sizes, types and helper; a port
  without Entity or with a dangling Reference, an unknown class name or a cycle is listed with the
  reason instead of failing the tree.
- `p4kx dcb query <archive> "<query>"`: Queries over the Records of the DataForge, defined in
  `docs/query.md`: select Records by type (subtypes included) and record-path glob, and list
  scalar fields by dot path as columns of a table, the record path first. Errors name the problem
  and mark its position in the Query, with a suggestion for a mistyped type or field name.
- `p4kx dcb query --format table|csv|json [--out <file>]`: Query results as RFC 4180 CSV with a
  header row or as JSON, an array of objects keyed by column with values typed as booleans,
  numbers and strings, written page by page to stdout or to a file; the columns of the table
  fit every row.
- `where` conditions in Queries: comparisons with `=`, `!=`, `<`, `<=`, `>`, `>=` on numbers,
  strings, GUIDs, enums by name and booleans, string matching with `contains`, `starts with` and
  `like` ignoring case, joined by `and`, `or`, `not` and parentheses. A comparison of
  incompatible types is marked as an error, and a missing value never matches.
- Paths into nested data in Queries: dot paths through inline structs and strong pointers, `[n]`
  for one array element (null when out of range), `[*]` for every element and `[TypeName]` for
  the elements of a polymorphic array of that type, e.g.
  `Components[VehicleComponentParams].crewSize`. A path through `[*]` or `[TypeName]` gives a
  list per cell, a JSON array in CSV and JSON, and a comparison over it holds when one of its
  values holds.
- `->` in Query paths follows a Reference to the Record it links to, or a weak pointer to its
  instance, in `select` and `where`, chained and behind array elements, e.g.
  `AttachDef.Manufacturer->Code` or `escorts[*]->name`. A null or dangling Reference gives null
  and is counted as unresolved in the result summary; `->` where no Reference stands is marked
  as an error.
- `p4kx catalog <archive> --out <file>`: the Basetool catalog in its new, versioned format with
  Channel, Build and completeness per kind, starting with the manufacturers; test, template,
  dummy, debug, deprecated and dev Records are left out and counted, `--filter` makes it partial,
  and a warning comes before the 64 MB upload limit. `p4kx catalog schema` prints its JSON Schema, checked in as
  `schemas/basetool-catalog.schema.json`.
- English and German names and descriptions in the Basetool catalog, resolved from the Archive's
  `global.ini` files next to their localisation keys, with `\n` as a line feed; a key or
  language the Archive lacks or an empty text leaves that text `null`, the placeholder keys
  `@LOC_EMPTY`, `@LOC_PLACEHOLDER` and `@LOC_UNINITIALIZED` give no text, and `p4kx catalog`
  counts resolved, unresolved and placeholder texts per language. A corrupt `global.ini` ends
  `p4kx catalog` with exit code 3.
- `p4kx texture info` and `p4kx texture merge`: read a DDS texture split into a header and mip
  parts, from an Archive or from files on disk, and merge it into one standard DDS file.
- `p4kx texture png`: decode a mip of a BC1, BC2, BC3 or uncompressed texture with pure-Rust
  decoders and write it as an 8-bit PNG; the largest mip by default, another with `--mip`.
- Cubemaps and alpha tails: `p4kx texture merge` merges split cubemaps and texture arrays face by
  face, `p4kx texture png` writes a cubemap as six face files or with `--cross` as one cross, an
  alpha or smoothness tail `.dds.a` is merged into the alpha channel of the PNG, and
  `p4kx texture info` reports it.
- High-range BC6H textures, signed and unsigned: `p4kx texture png` decodes them with a pure-Rust
  decoder to floating-point RGB and writes OpenEXR (`.exr`, 32-bit float RGB) instead of a PNG, so
  their range is not clipped, cubemaps as six faces or a cross; `--tone-map` writes a Reinhard
  tone-mapped 8-bit PNG instead.
- `p4kx compare <old> <new> [--entries] [--filter] [--report <file>]`: the Entries added, removed
  and changed between two Archives, from their central directories without decompressing, with
  counts per top-level directory, a JSON report with a checked-in schema, and exit code 1 when the
  Archives differ.
- The Comparison tab of the window: pick an old and a new Archive from the detected Channels, the
  Recent Archives or any file, compare their Entries, their Records or both off the UI thread with
  progress and cancel, and see both Builds, the counts per change kind and per top-level directory,
  and the sortable list of added, removed and changed Entries, filtered with the rules of the
  search. **Save report…** writes the same JSON as `p4kx compare --report` with the current
  levels and Filter, the Record level included.
- `p4kx compare --records`: the Records of both DataForges joined by GUID and listed as added,
  removed, moved or changed, with each changed scalar field and its old and new value, in the
  summary counts and the JSON report; a Record that cannot be read is listed as unreadable with
  the reason. Without `--entries` or `--records` both levels run.
- `p4kx compare --records` compares the whole Record tree: changes inside nested structs and
  arrays carry their location, e.g. `hull.plates[1].armor`, array elements added or removed at the
  end are listed as such, and changed References show the old and new target's GUID and record
  path; weak pointers compare by their location inside the Record as well.
- `p4kx compare <old> <new> --diff <entry>`: the line diff of one text, XML or CryXml Entry as a
  unified diff, or as JSON hunks with `--json`; CryXml is converted to XML first, an added or
  removed Entry is diffed against an empty side, and a binary Entry is reported as changed or not.
- `p4kx audio info` and `p4kx audio wav`: describe a Wwise WEM sound from an Archive or from disk
  and write PCM WEMs as WAV files; every Wwise codec is detected.
- `p4kx audio ogg`: rebuild a Wwise Vorbis WEM as a standard Ogg Vorbis file without re-encoding,
  from an Archive or from disk. The headers are rebuilt with the default codebooks and checked
  with a Vorbis decoder, falling back to the aoTuV codebooks; the file plays for the sound's exact
  duration. The codebook libraries come from ww2ogg under the BSD 3-Clause licence, whose notice
  ships as `THIRD-PARTY-NOTICES` in the ZIP and the MSI.
- `p4kx audio wav` and `p4kx bnk extract --format wav` decode Wwise IMA ADPCM and PTADPCM WEMs,
  mono and multi-channel, to 16-bit WAV. IMA ADPCM durations count 64 frames per 36-byte block
  per channel, as Wwise writes them, instead of 65.
- `p4kx audio wav` and `p4kx bnk extract --format wav` decode Wwise Vorbis WEMs to 16-bit WAV for
  the sound's exact duration, with the codebooks the Ogg export picks; the channels keep the
  order and speaker mask of the WEM. A sound that cannot be decoded fails with an error naming
  the WEM and the reason.
- `p4kx audio ogg` and `p4kx bnk extract --format ogg` repackage Opus WEMs (Wwise Opus, Ogg Opus
  in a WEM and Switch Opus) as standard Ogg Opus files without re-encoding, with the pre-skip,
  the channel mapping of the Wwise layout and the sound's exact duration; `p4kx audio wav` and
  `p4kx bnk extract --format wav` decode them at 48 kHz to 16-bit WAV in the speaker order of the
  WEM, with the pure-Rust decoder opus-pure under the BSD 3-Clause licence, whose notice ships in
  `THIRD-PARTY-NOTICES`. The `OggReport` of `p4kx-audio` gains a `codec` field and its
  `codebooks` becomes an `Option`, `None` for Opus; `p4kx audio ogg --json` reports `codec` and a
  `null` `codebooks` for Opus.
- `p4kx bnk list` and `p4kx bnk extract`: list the WEMs a Wwise BNK soundbank from an Archive or
  from disk embeds, with ID, codec and duration, and write them as `<id>.wem`, converted to WAV or
  rebuilt as Ogg Vorbis; the `BKHD`, `DIDX`, `DATA`, `HIRC` and `STID` sections are parsed, and a
  corrupt soundbank fails with an error naming the section.
- `p4kx chunks list` and `p4kx chunks dump`: list the chunks of a CryEngine chunk file (`.cgf`,
  `.cga`, `.skin`, `.chr`, their geometry companions, `.caf`, `.dba`) from an Archive or from disk,
  in the `#ivo` (`0x900`) or the `CrCh` (`0x746`) container, with type, type ID, version, chunk
  ID, byte order, offset and size, unknown types marked; and write one chunk's bytes to a file.
- `p4kx cryxml`: convert a CryXml file on disk (`CryXmlB`, `CryXml`, `CRY3SDK`, either byte
  order) to well-formed UTF-8 XML; text XML is written unchanged.
- Conversion during Extraction: `p4kx extract --convert` and the Conversion switch of the
  Extraction window write CryXml Entries as UTF-8 XML; text XML and every other Entry stay
  unchanged. The switch is remembered with the other Extraction settings, and the summaries and
  `--json` count the converted Entries.
- Texture Conversion during Extraction: with `p4kx extract --convert` and the Conversion switch,
  each texture is merged into one DDS file and its largest mip exported as PNG once, not once per
  part, with its alpha tail in the PNG's alpha channel, a high-range texture as OpenEXR and a
  cubemap as six face files; `--textures merge,png,raw` and `--mip <level>`, and the same choices in the Extraction
  window, pick the outputs and keep the raw parts. A texture that cannot be converted is listed
  with its reason, its raw Entries are written and the Extraction continues. The choices are
  remembered with the other Extraction settings.
- `p4kx dcb info`: the version and the number of Records, structs and enums of the DataForge
  (`Data\Game2.dcb`, falling back to `Data\Game.dcb`); versions 6 and 8 are read, so it works on
  every current Channel, and any other version is reported as not supported.
- `p4kx dcb export`: write Records as Record XML, one file per Record under its record path, with
  owned structs nested, arrays in stored order, References and weak pointers as links (GUID,
  record path, type and, inside the Record, the location) and explicit nulls. Unreadable values
  such as dangling References are reported per value while the rest of the Record is written.
- `p4kx dcb export --format json|ndjson`: write Records as Record JSON (`docs/record-json.md`,
  with a checked-in JSON Schema), one file per Record under its record path or one
  `records.ndjson` with one Record per line in record-path order, with the structure and field
  order of the Record XML, References as objects with `guid`, `path` and `type`, and errors with
  their reason. The new service crate `p4kx-export` writes the Record export in every form.
- `p4kx dcb export --combined`: every selected Record in one Record XML file in record-path
  order, named after the DataForge Entry, built in parallel and streamed to disk, byte-identical
  across runs.
- Conversion of DataForge during Extraction: with `p4kx extract --convert` or the Conversion
  switch of the Extraction window, the DataForge Entry is written as one Record XML file per
  Record below its folder instead of the `.dcb`, with progress and cancellation per Record; the
  summaries and `--json` count the Records and their error values.
- DataForge in the window: a DataForge node below the folders of the path tree shows the Records
  as folders by record path, with record folders where several Records share one. It loads in the
  background the first time it is opened, with a loading indicator, and is kept until the Archive
  is reloaded or changes on disk; an unsupported version or a load error is named on the node. The
  new DataForge tab of the preview shows the version, the numbers of Records, structs and enums and
  the first Records.
- Archive menu entries "Reload" (F5) and "Extract selected…" (Ctrl+E), with the same keyboard
  shortcuts working anywhere in the window.
- Texture groups in the window: a split texture (`.dds` with `.dds.N` parts and an Alpha tail)
  is one row with its total size, its parts one level in below it. Checking a row checks all its
  Entries, a search that matches a part shows the whole texture, sorting by size uses the total
  size, and "Selected" and "Shown" extract every part. Parts without a header stay single rows.
- The long views of the preview and the Comparison scroll with the keyboard: Tab focuses the Text,
  Hex and Image previews, the line diff, the field list of a Record change and the field list of
  the Record preview, and the arrow keys, Page Up, Page Down, Home and End scroll them like the XML
  view.
- The Extraction summary lists the Records that were not written with their record path, GUID and
  reason, as it lists failed Entries.

### Changed

- `p4kx list` folds the parts of a split texture into the row of its header: sizes of the whole
  texture, a ` (+N parts)` suffix on the path and a `parts` field in `--json`. `--parts` restores
  one row per Entry.
- `p4kx extract --filter` and `p4kx socpak extract --filter` now also take every Entry of a
  texture whose header, part or Alpha tail matches.
- The window follows the P4KX design and its desktop spec: buttons, toggles,
  tabs, tables, tree, modals and alerts, Lato in three weights, the P4K-Extractor glyph as window
  icon and header mark, an empty state with an "Open Archive" action.

## [0.1.0]

The first Release: open, browse and extract Star Citizen Archives.

### Added

- Reading Archive layouts v1 and v2: ZIP64 central directory, Store, Deflate and Zstandard
  Entries, AES-128-CBC encrypted Entries.
- Detection of the installed Channels and the Build of each, plus manually added folders and
  Archives.
- The `p4kx` command line: `list`, `search` and `extract` with JSON output and documented exit
  codes.
- The P4K-Extractor window: Channel picker, drag and drop, recent Archives, path tree, sortable
  Entry table, search with quick-filter chips, text and hex preview, and Extraction of selected,
  shown or all Entries with progress, cancellation and conflict policies.
- A notice with a reload offer when the open Archive changes on disk.
- German and British English interface, dark look.
- A portable ZIP and a per-user MSI installer.
- An optional check for a newer Release at start, off by default and switchable in the Help menu.
