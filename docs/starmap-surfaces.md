# Orbital surface packs

Use these maps for local 3D globes at orbital distances. They are approximations
derived from the selected Archive. Keep the pack private and separate from catalog
uploads. Consumers need a dedicated image loader. The Basetool catalog import
accepts catalog data only.

```powershell
p4kx starmap-surfaces .\Data.p4k --out .\surfaces.json --json
p4kx starmap-surfaces .\Data.p4k --system nyx --out .\nyx.json
p4kx starmap-surfaces .\Data.p4k --native-colour --out .\surfaces-detail.json
```

The default selects Stanton, Pyro and Nyx. A single system can be selected with
`--system stanton|pyro|nyx`. Use the usual Archive key configuration. Each selected
system must have placed bodies. Missing required maps, duplicate body GUIDs,
an observed Archive change or cancellation fail the job before replacement.
The command line report with `--json` contains `bodies` and `out`.

## Reading version 1

The output is one UTF-8 JSON object. Check `format` against
`p4kx-starmap-surfaces` and `formatVersion` against `1`. Check the optional
`channel` and `build` (including `build_id` and `version` when available) before
joining to a catalog. Treat unknown Build identity as unverified. A
`containsEncryptedSource` value of `true` means encryption was observed on the
DataForge Entry or a body container. A null value means unknown. This marker
does not certify every contributing texture or grant redistribution rights.

Each object in `bodies` is keyed by the placed Starmap Record `guid`. Use the
catalog placement's `objectGuid` for the same Build and `system`. Local database
IDs and translated names are unsuitable. The array is sorted by GUID.

| Field | Consumer interpretation |
| --- | --- |
| `kind` | `star`, `planet` or `moon` |
| `container`, `sources` | Body container and selected source references as diagnostic strings. Resolve no external resources. |
| `rotationWxyz` | Unit quaternion from the body frame into the system frame, including parent rotations. Apply once. Convert to XYZW if required. |
| `radiusMetres` | Terrain radius when present. Use the catalog for placement and stellar size. |
| `colourPng` | RGB8 display colour, interpreted as sRGB. Use unlit emission for stars and directional lighting for other bodies. |
| `nativeColourPng` | Optional full-resolution RGB8 map from `--native-colour`. Read its dimensions from the PNG header. Use it in place of `colourPng` at high zoom. |
| `gasGiant` | True for a gas giant whose visible surface is the cloud deck. Omitted on stars. |
| `atmosphere` | Optional source parameters for the consumer's atmospheric lighting and cloud shell. |
| `heightPng` | Optional unsigned 16-bit greyscale terrain. Decode losslessly as linear data. |
| `heightMapping` | Null without relief. Otherwise use the scale, zero and sea parameters below. |
| `cloudsPng` | Optional 8-bit greyscale coverage for a separate cloud shell. Use as linear data. |

All images are standard base64 PNG strings without a data URI prefix. The compact
maps use `width` × `height` (1024 × 512). All maps share `projection` equal to
`equirectangular-z-up-north-first-negative-x`. For pixel centres use
`u = (x + 0.5) / width` and `v = (y + 0.5) / height`.
Longitude is `2π(u − 0.5)`, latitude is `π(0.5 − v)`. The seam is at −X,
the centre at +X and north at +Z. Positive longitude turns towards +Y from +X.
Wrap horizontally, clamp vertically and reverse the rows once for a texture
buffer starting at the south pole. Use the static placement orientation only
when the scene has not already applied it.

For sample `s` compute terrain metres above the reference sphere as
`(s / 65535 − zeroLevel) × scaleMetres`. A non-null `seaLevelMetres` sets the
visible water or ice surface above lower terrain. `frozen` distinguishes ice.
Preserve the 16-bit channel when deriving normals. Standard 8-bit canvas
readback loses fine elevation. Decode only the images needed for visible bodies.

## Appearance and limitations

- `starmapTexture` follows the Starmap Record's `starMapMaterialPath` and
  `TexSlot4` of that material. The compact map uses the corresponding texture mip.
  The optional native map keeps every RGB sample of mip zero when larger, at
  a substantial cost in memory and file size. Both have the quarter-turn
  material offset applied. The consumer must not add another turn.
- The authored artwork includes surface colours, oceans, ice and gas bands.
  Preserve them when deriving normals. Global terrain and cloud fields use
  their own half-turn offset. Each height value preserves the 16-bit source
  sample at the output pixel centre. A zero terrain scale suppresses displacement. A gas giant uses
  its colour map alone without a second opaque cloud deck.
- `atmosphere.geometry.heightKm`, `rayleigh` and `mie` scale heights,
  `absorption` layer height and thickness and optional `cloudLayer` base and
  top use the source kilometre convention. Convert distances to match the
  globe radius. The RGB `betaPerKm` values use inverse kilometres.
  `mie.anisotropy` and `shading.inscatterTint` are dimensionless.
  Treat these as renderer inputs. Use restrained effects where the artwork
  already shows haze or clouds. The mask is a coverage approximation.
- `stellarGranulation` uses the authored light colour and deterministic synthetic
  variation seeded by GUID. This is an illustration of the photosphere.

The maps omit dynamic weather, runtime scattering, lighting, local surface objects,
buildings and navigable terrain geometry. Use placement data for markers and
verify landmark alignment independently before relying on coordinates.
