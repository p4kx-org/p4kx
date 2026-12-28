# Roadmap

P4KX opens, browses, compares and extracts Star Citizen Archives and converts their
formats. It replaces the owner's earlier reference tool and covers the functionality of unp4k and StarBreaker with
an own Rust core (ADR-0001). Terms follow [CONTEXT.md](../CONTEXT.md).

GitHub Actions builds tagged SemVer releases and uses `CHANGELOG.md` for their notes.
The [v0.5.0 native release contract](supported-platforms.md) defines each target's required
packages and the evidence needed before publication.

## Status

| Release | State | Content |
|---|---|---|
| 0.1.0 | Released | Archive, browsing, Extraction and the command line |
| 0.2.0 | Released | Readable game data: CryXml and DataForge as XML and JSON, the first catalog, the Comparison, textures, localisation and first commands for Queries, audio, models, UI movies, socpak containers, CHF files and the MCP server |
| 0.3.0 | Released | The first Release as P4KX; the catalog as a full game-data export, `.json.zst` for the upload, `p4kx coverage` |
| 0.4.0 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.4.0) | The 3D side: Assemblies, interiors, characters and armour, the Blender package and add-on, MFD screens and holograms, Wwise resolution; more catalog kinds with `schemaVersion` 2; P4KX's own theme and the smallest-window layout. Milestones M1 to M14 are complete |
| 0.4.1 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.4.1) | The first follow-ups of the 3D, render, texture, material, character and Assembly work, further catalog kinds and documentation |
| 0.4.2 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.4.2) | Creatures, hair, heads and skins, liveries and stencil decals in the primary decal colour, glass and layered materials, MFD screens with game variables, Direct3D 12 first in the window, audio (`.txtp` files, soundbank objects), exclusion Filters, folder conversion, portable file names, DataForge files without an Archive, and the contract kinds of the catalog (templates, broker entries, NPC and entity spawns, property values) |
| 0.5.0 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.5.0) | Catalog schema v3, selective SDK queries, a reduced Basetool catalog, expanded Media and Assembly exports, and [native packages for all five targets](supported-platforms.md) |
| 0.5.1 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.5.1) | Character body zones, location redirects and additional equipment and contract fields in the reduced catalog |
| 0.5.2 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.5.2) | Container origin checks, cargo selections, platform package names and installer fixes |
| 0.5.3 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.5.3) | Targeted SDK queries, hotfix identification, expanded Basetool data, ship materials and Blender import fixes |
| 0.5.4 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.5.4) | The reduced Basetool catalog from the window's Export menu |
| 0.5.5 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.5.5) | Blender presentation scenes, faster imports, character materials and Javelin interior fixes |
| 0.5.6 | [Released](https://github.com/p4kx-org/p4kx/releases/tag/v0.5.6) | Planet and moon radii, Loadout port permissions, ship systems and combat formula version 2 |
| 0.5.7 | [In preparation](https://github.com/p4kx-org/p4kx/milestone/27) | Optional values-only reads in the SDK, CLI and MCP, faster catalog queries and searches, expanded Basetool data, combat formula v3 for weapon sequences, separate freight, crafting and mining capacities, texture streaming and character inspection |

Each GitHub milestone tracks the remaining work for its release. The milestones M1 to M14
below describe the completed v0.4.0 plan.

## Product decisions

| Topic | Decision |
|---|---|
| Purpose | End-user tool first; the core is a library so Exports for other tools need no rework |
| Front-ends | `p4kx` (CLI), `p4kx-gui` ("P4KX", egui/eframe), `p4kx-mcp` (MCP server, stdio, read-only) |
| Platforms | Releases through v0.4.2 shipped native Windows AMD64 builds. v0.5.0 requires native Windows and Linux on AMD64 and ARM64, plus [macOS 26+ on Apple Silicon](macos-support.md). [The platform contract](supported-platforms.md) defines the required runtime evidence. |
| Distribution | v0.5.0 requires per-user MSI and portable ZIP for Windows, tar.gz, AppImage, deb and Flatpak for Linux, a DMG for macOS, and one architecture-independent Blender add-on ZIP. [Windows packages](windows-packages.md) and [Linux packages](linux-packages.md) give installation details. |
| Licence | `MIT OR Apache-2.0`; the repository `p4kx-org/p4kx` is public |
| UI languages | German (`de-DE`) and British English (`en-GB`) via Fluent, chosen from the system locale, switchable |
| Look | P4KX uses Noto Sans with four display modes and selectable accents (ADR-0421). On Windows DWM tints the window frame. |
| State | Settings and the stored key follow [platform profile locations](profile-folders.md). Windows uses known folders, Linux uses XDG, and macOS uses Application Support. |
| Channel detection | Read-only launcher logs, platform-specific install and Wine roots, and manually added folders or Archives. The [discovery contract](channel-discovery.md) covers Proton, Bottles, Lutris and CrossOver, plus the exact files read. |
| Network | Only an optional, switchable check for new GitHub releases, off by default (ADR-0007); no telemetry, no crash reports |
| Live changes | Archives are opened read-only with shared access; a changed size, timestamp or Build cancels running jobs and offers a reload |

## Milestones

M1 to M14 are all done and their GitHub milestones closed; each description states what the
milestone delivered.

### M1 — Archive, browsing, Extraction, CLI

- Read Archive layouts v1 and v2 (`Jiji` trailer): ZIP64 central directory, Store / Deflate / Zstd
  (method 100), AES-128-CBC encrypted Entries with a key the user supplies (ADR-0027); positional
  reads from a handle pool.
- Read the Channel's Build from `build_manifest.id`.
- GUI: Channel picker, drag and drop, path tree, sortable Entry table, preview (text, hex), search
  with globs and substrings, quick-filter chips, status bar.
- Extraction of selected, shown or all Entries, cancellable with progress; default target is a new
  folder `SC-EXPORT-<Channel>-<Build>-<timestamp>`, an existing folder asks skip / overwrite / only
  if changed; paths outside the target are rejected.
- CLI `p4kx list | search | extract` with JSON output and documented exit codes.
- Workspace, lints, layer and file-size checks, CI, release workflow with EXE and MSI.

### M2 — CryXml and DataForge

- CryXml to XML.
- DataForge versions 6 and 8, not 5 and older (ADR-0136) (`Game2.dcb`, falling back to `Game.dcb`) into the canonical Record
  tree; owned children nested, References as links (ADR-0004).
- Record XML, one file per Record under its record path, optionally one combined file.
- GUI: DataForge mounted as a virtual Record tree, XML and DataForge preview tabs.

### M3 — Exports (replaces the earlier reference tool)

- Versioned catalog (ADR-0002): manufacturers, items, ships, commodities,
  blueprints; Channel, Build and completeness per kind; JSON Schema generated from the Rust types
  and checked in.
- Record export as one JSON file per Record or one NDJSON file, from the same Record tree.

### M4 — Comparison

- Entries added, removed and changed (size and CRC from the central directory, no decompression).
- Records added, removed and changed, field by field on the Record tree.
- Line diff for XML and text Entries.
- GUI view and a JSON report.

### M5 — Textures and localisation

- DDS: merge split mips (`.dds.1` … `.dds.N`, cubemaps, alpha tails), decode BC1–BC7 and
  uncompressed formats, reconstruct normal maps; preview and PNG export.
- Localisation: `global.ini` per language, `LOC_` keys resolved in previews and Exports, searchable
  table.

### M6 — Audio

- WEM: Vorbis, PCM, ADPCM and Opus detection; export as Ogg or WAV, chosen at Extraction.
- BNK soundbanks: embedded WEMs; playback in the preview.

### M7 — Models

- CryEngine chunk files (`#ivo`, `CrCh`): meshes, LODs, skeletons, animations (CAF, DBA).
- glTF / GLB export with materials (`.mtl`) and textures as PNG, skeletons and animations.

### M8 — Queries and MCP

- Query language with dot paths and component selectors, in GUI and CLI.
- `p4kx-mcp`: read-only tools for Archive, DataForge, Queries and chunk files.

### M9 — Assembly and 3D viewer

- Assemblies of Entities with their Loadout (ships, vehicles, weapons) as one GLB with LOD, mip and
  material options.
- GUI 3D viewer (wgpu): orbit, LOD and material switch, skeleton, animation playback.

### M10 — Interiors

- socpak containers placed into the Assembly of their Entity.

### M11 — Wwise resolution

- Entity to audio trigger to soundbank to WEM, including streamed and localised sources; sounds per
  Entity in the GUI.

### M12 — Characters and armour

- CHF and DNA heads, body, armour and clothing as Characters; face and body animation.

### M13 — Blender package

- Decomposed package (`scene.json`, GLB parts, textures) and a Python importer add-on in
  `blender_addon/`.

### M14 — MFD and holograms

- Ship screens and vehicle holograms rendered to images. Ship screens are `BuildingBlocks_Canvas`
  Records of DataForge, laid out and drawn by `p4kx-screens` through the 2D GFx renderer, not SWF
  movies; the movies only provide fonts and pieces (ADR-0089). Stills of boxes, circles and
  polygons come first; texts, textures and vector graphics follow as their own issues.

## Engineering

- Workspace of `p4kx-*` crates in three layers with enforced direction (ADR-0003, ADR-0019):
  - foundation: `p4kx-foundation`
  - formats: `archive`, `cryxml`, `dataforge`, `localization`, `texture`, `audio`, `chunks`,
    `model`, `character`, `gfx`
  - services: `assembly`, `blender`, `channels`, `comparison`, `export`, `extraction`, `gltf`,
    `guard`, `render`, `screens`, `search`, `settings`, `update`
  - front-ends: `p4kx`, `p4kx-gui`, `p4kx-mcp`
  - `p4kx-testkit` (synthetic fixtures and real-Archive helpers) belongs to no layer
- Libraries are synchronous and parallelise with rayon; tokio only in `p4kx-mcp`.
- Rust edition 2024, `rustfmt`, clippy `all`, `pedantic`, `nursery` and selected `restriction`
  lints as errors, `missing_docs`; suppressions only as `#[expect(lint, reason = "…")]`.
- `unsafe_code = "forbid"` with the bounded Windows module exceptions documented for the
  [DWM integration](adr/0006-p4kx-theme-dark-and-lato-only.md) and the
  [MSI environment notification](adr/0354-msi-path-ownership-and-bounded-environment-notification.md).
- `thiserror` in libraries, `anyhow` only in binaries; no `unwrap` / `expect` outside tests.
- Source files stay below about 400 lines; clippy `too_many_lines` and `cognitive_complexity`.
- Tests: synthetic fixtures from own test writers (Archive, DataForge, CryXml, DDS / WEM headers)
  run in CI; tests against real Archives run locally when `P4KX_DATA_P4K` points to one.
- CI uses the [five native targets](supported-platforms.md) for lints, tests and doctests.
  Repository checks enforce formatting, layer direction and file sizes.
- References: StarBreaker and unp4k (both MIT) and the observed behaviour of the owner's earlier reference tool;
  ported code keeps its copyright notice.
