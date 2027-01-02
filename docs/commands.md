# Command line and MCP server reference

Every command, option and exit code of `p4kx`, and the tools of the MCP server `p4kx-mcp`. The
[README](../README.md) gives the overview; `p4kx --help` and `p4kx <command> --help` are the
authority on the exact options of the installed version. Terms follow [CONTEXT.md](../CONTEXT.md);
the JSON shapes are in [cli-json.md](cli-json.md).

## Flatpak prerequisite and write refusals

Flatpak execution requires host Documents-portal API 5 or later with authenticated
`GetHostPaths`. CLI and MCP check this before profiles, stored keys or normal work. A missing
capability reports `[p4kx.runtime.documents-api5]` and exits 1; help/version remain available.
An observed unsupported Documents version also reports
`[p4kx.documents.unsupported-interface:N]`, with its exact unsigned version. Transport or
authentication failures retain their own typed cause and do not report that version marker.
The native package and Flatpak host requirements are described in [Linux packages](linux-packages.md).

Archive-derived writes retain their actual source Archive context. A known installation is
reported as an installation refusal. Unavailable source identity, target identity or source
installation membership is reported separately with `[p4kx.write.source-identity]`,
`[p4kx.write.target-identity]` or `[p4kx.write.source-membership]`; an attempt to replace the
source itself uses `[p4kx.write.source-overwrite]`. Different Documents paths or grant IDs
alone do not prove that an existing target is a different host file.

## Commands

The first argument of nearly every command is the path of a `Data.p4k` Archive, written
`<archive>` below.

Read-only JSON reports use `--provenance markers-only` by default. Pass `--provenance full`
for the detailed evidence, including source-use references, when the report supports it.
Pass `--provenance values-only` for an explicitly unassessed read. This skips optional
source evidence. Incompatible operations return exit code 2 before publication.
See the [command matrix](cli-json.md#values-only-queries) and
[CLI JSON provenance](cli-json.md#provenance-on-queries).

- `p4kx check-update` makes one anonymous request for the latest GitHub Release. It prints the
  compatible package link for the running application, or the Release page if the distribution
  identity or package is unavailable. `--json` writes `{ "update": { "version": "…", "url": "…" } }`
  for a newer release and `{ "update": null }` otherwise. The command downloads and installs no
  software.
- `p4kx list <archive>` lists every Entry of an Archive: compression method, encryption flag,
  compressed size, size and path. Archives in the v1 (ZIP64) and the v2 (`Jiji` trailer) layout
  are recognised automatically; any other layout version is rejected with its number. A split
  texture (`.dds` with its parts and alpha tail) is one row with the size of the whole texture and
  ` (+N parts)` behind its path (`parts` in `--json`); `--parts` lists every part as an Entry of
  its own.
- `p4kx search <archive> <filter>` lists the Entries whose path matches a Filter, in the same
  columns as `list` but unfolded: every matching part is a row of its own. A Filter with `*` or `?` is a glob over the full path: `*` matches any run of
  characters, separators included, `?` exactly one character, and the glob must match the whole
  path (`*.xml`, `Data\Libs\*`, `*\defaultProfile.???`). Any other Filter matches when it occurs
  anywhere in the path (`Libs\Config`). Both ignore ASCII case and treat `\` and `/` alike; every
  other character, spaces and brackets included, is literal, and an empty Filter matches every
  Entry. Without exclusions, a search with no matches exits with code 0 and returns an empty result.
  Repeat `--exclude <filter>` to remove matches using the same rules. Leaving out a texture header
  also leaves out its parts. With `--exclude`, an empty selection exits with code 2. The error
  distinguishes an include Filter with no matches from exclusions that removed every match.
  `--json` lists the exclusion Filters as `exclude`. A Filter is at most 1024 bytes with at most
  32 `*` and `?`; an
  empty or blank exclusion Filter is refused. Every command that takes a Filter refuses text beyond
  these limits as invalid input (exit 2), and the MCP tools answer with a tool error.
- `p4kx grep <archive> <text> [--in records,loc,entries] [--filter <filter>] [--exclude <filter>]
  [--lang <language>,Ã¢â‚¬Â¦] [--limit <n>] [--per-item <n>] [--format table|json]` finds a text in the
  contents: in the string, localisation key and enum values of all Records (with the field path),
  in the texts of each language's `global.ini` and in the lines of text and CryXml Entries (CryXml
  converted to XML first). It matches part of a word and ignores case, so `Gladi` finds
  `AEGS_Gladius`. Nothing is indexed or stored: each search scans in parallel and streams, in a
  second or two on LIVE. Results are bounded (`--limit` per source, `--per-item` per Record or
  Entry) and say whether more exist; Entries with binary data, above `--max-entry-size` or
  encrypted without the Archive key are skipped and counted on stderr
  ([docs/cli-json.md](cli-json.md)). `--exclude`, repeatable, leaves out every Record,
  localisation key and Entry whose record path, key or path an exclusion Filter matches, with the
  rules of `search`; it also works without `--filter`. The window searches the same way in its
  *Search* tab.
- `p4kx verify <archive> [--filter <filter>] [--exclude <filter>]` checks the data of every Entry
  (or those the Filter matches, without those a repeatable `--exclude` matches, with the rules of
  `search`; a selection they leave empty is invalid input, exit 2) against the CRC-32C the Archive
  directory states, in parallel and without writing anything, and prints every mismatch with the
  stored and the computed value; an Entry that cannot be read is reported as failed. The checksum
  is computed while the data streams past, so a run needs one read and decode of the Archive (timings in [docs/verify.md](verify.md)).
  Exit code 1 when an Entry mismatches or fails. `p4kx extract --verify` does the same for each
  Entry while it is written: a mismatching Entry is not written, and the summary counts it
  (`mismatched` in `--json`). `p4kx socpak verify <archive> <containerÃ¢â‚¬Â¦>` and `socpak extract
  --verify` check a container with the plain CRC-32 of its directory. Checking is off unless
  asked for.
- `p4kx extract <archive> <entry pathsÃ¢â‚¬Â¦> [--out <folder>] [--conflict <policy>] [--convert [--textures <outputs>] [--mip <level>] [--audio <format>]]` writes the
  given Entries (stored, deflate or zstd, encrypted or not) into a new folder
  `SC-EXPORT-<Channel>-<Build version>-<timestamp>` in the current directory (the Channel is the
  name of the folder holding the Archive, an unknown Build is `UnknownBuild`, the timestamp is
  UTC), or into `--out`. Entry paths match with `\` or `/` and ignore case.
  `--conflict` decides what happens to a file that already exists in the target: `skip` (the
  default) keeps it, `overwrite` replaces it, and `if-changed` replaces it only when its size or
  CRC-32C differs from the Entry; kept files are reported as skipped. Entries are written in
  parallel, each to a temporary file that replaces the destination once complete. Entry paths
  that are absolute, carry a drive prefix, contain `..` or name a Windows device are rejected,
  and nothing is written outside the target. Only file names valid on both Linux and Windows are
  written, whatever the platform (ADR-0248): an Entry with a forbidden character, a Windows device
  name, a trailing dot or space, a part over 255 bytes or a path over 260 characters is reported
  with the rule it breaks and the run goes on, and Entries that differ only in case collide. A
  corrupt Entry fails alone and is named with the reason. While stderr is a terminal a progress
  line shows the Entries done; Ctrl+C cancels the run promptly, leaves no partial file and
  reports the Entries not written as cancelled; a second Ctrl+C quits at once. The
  run ends with a summary of extracted, skipped, failed and cancelled Entries.
  `--convert` writes CryXml Entries (`CryXmlB`, `CryXml`, `CRY3SDK`, either byte order) as
  UTF-8 XML under their own path; text XML and every other Entry stay byte-identical. A CryXml
  Entry that cannot be converted fails alone with the reason, and `if-changed` compares an
  existing file with the converted XML. The summary then also counts the converted Entries.
  `--convert` also writes the DataForge Entry (`Data\Game2.dcb`, falling back to
  `Data\Game.dcb`) as one Record XML file per Record below its folder instead of the `.dcb`,
  e.g. `Data/libs/foundry/records/Ã¢â‚¬Â¦`, each file under `--conflict`; Records with error values are
  still written, and the summary counts the Records with their error values.
  `--convert` also converts each texture (`<name>.dds`, its parts `<name>.dds.1` Ã¢â‚¬Â¦ `.N` and any alpha
  tail `<name>.dds.a` with `.1a` Ã¢â‚¬Â¦ `.Na`) once; the PNG carries the tail in its alpha channel, a
  high-range texture (BC6H or floating point) is exported as OpenEXR `<name>.exr` instead, keeping its range, and a
  cubemap as six faces `<name>_posx` Ã¢â‚¬Â¦ `<name>_negz`, a texture array as one PNG per element
  `<name>_layer0` Ã¢â‚¬Â¦ and a volume as one PNG per slice `<name>_slice0` Ã¢â‚¬Â¦:
  `--textures` picks the outputs, by default `merge,png`: `merge` writes one standard DDS under
  the header's path, `png` the mip `--mip <level>` (0, the largest, by default; a texture with
  fewer levels gives its smallest) as `<name>.png`, and `raw` the Entries unchanged as well, with
  `merge` only the parts. With `merge` and no `png`, an alpha tail is merged like any split
  texture under its own path `<name>.dds.a`, so it is not lost. A selected header takes its
  parts from the Archive even when they are not selected. A texture that cannot be converted,
  e.g. a missing part or a format without a decoder, is reported as not converted with the
  reason, its raw Entries are written (the parts only when the merged DDS was written), and the
  Extraction continues with exit code 1. A part selected without its header is written
  unchanged.
  `--convert` also converts WEM sounds (`<name>.wem`) as `--audio` says, by default `ogg`: Wwise
  Vorbis is rebuilt as Ogg Vorbis and Opus repackaged as Ogg Opus, `<name>.ogg`, without
  re-encoding, and every other codec decoded to a 16-bit PCM WAV `<name>.wav`; `wav` decodes every
  sound to WAV, and `raw` keeps the WEMs. Each soundbank (`<name>.bnk`) is written unchanged and
  unpacked into the folder `<name>` next to it, each embedded WEM named by its ID and written in
  the same format. A sound whose codec cannot be decoded is reported as not converted, naming the
  codec, and written unchanged as `.wem`; plug-in media and the prefetched start of a streamed WEM
  are written unchanged without a report. Every file follows `--conflict`, `if-changed` comparing
  with the converted output. Sounds and soundbanks are converted on a few threads of their own,
  within a memory budget of 1 GiB.
  `p4kx extract <archive> --filter <filter>` extracts every Entry the Filter matches instead; a Filter that matches nothing is invalid input and the error says what to try, e.g. that a glob must match the whole path.
  `--exclude <filter>`, repeatable and only with `--filter`, leaves out every Entry an exclusion
  Filter matches, with the rules of the Filter: `--filter 'Data\Objects\*' --exclude '*_lod?.cgam'`
  extracts the models without their level-of-detail companions. A texture whose header an
  exclusion Filter matches is left out with its parts; an excluded part of a texture that stays is
  not written, and with `--convert`, which still reads it to build the texture, a note on stderr
  gives their number. A pair that selects nothing is invalid input (exit 2), and the error says
  whether the Filter matched none (`no Entry matches Ã¢â‚¬Â¦`) or the exclusion left out all it matched
  (`the exclusion Filters leave out all N Entries that Ã¢â‚¬Â¦ matches`). A Filter longer than 1024 bytes
  or with more than 32 `*` and `?`, an empty or blank exclusion Filter and more than 64 of them are invalid
  input too.
  `--threads <n>` limits the worker threads (default one per logical processor); more than about four rarely help on one disk (docs/performance.md).
- `p4kx convert <folder> --out <folder> [--filter <filter>] [--exclude <filter>] [--textures <outputs>] [--mip <level>] [--audio <format>] [--conflict <policy>] [--copy-other] [--threads <n>]`
  converts a folder of files that were extracted earlier without conversion, as `p4kx extract
  --convert` converts the same Entries (ADR-0272): CryXml (by content), a texture header
  `<name>.dds` with its parts `<name>.dds.N` and alpha tail `<name>.dds.a`, `.wem` sounds, `.bnk`
  soundbanks and one DataForge file, which becomes one Record XML file per Record. The
  paths below the input folder act as Entry paths, the options are those of `extract`, the output
  names follow the rule of ADR-0248, and `--conflict` defaults to `skip`. A header whose parts are
  missing is reported as not converted and written unchanged. A file with nothing to convert is
  counted as not converted and left out; `--copy-other` writes it unchanged. The DataForge is the
  file at a path the game reads, `Data\Game2.dcb` before `Data\Game.dcb` (also `Game2.dcb` when
  the folder is the `Data` folder), because a stale `Game.dcb` next to the current one must not
  win by sorting order; without one, the first `.dcb` file by path that starts like a DataForge;
  without one, the first file of any name that does. Every other DataForge file the rule found
  is named on stderr as `left out` and in `dataforge_left_out` of the JSON report. `--filter` matches the relative paths with
  the rules of `p4kx search`; one that matches no file is invalid input. `--exclude`, repeatable
  and also without `--filter`, leaves out the files an exclusion Filter matches, with the texture
  rule of `extract`: a texture whose header it matches is left out with its parts, a part it
  matches alone is not written but still read to build the texture, which a note on stderr tells;
  a pair that selects no file is invalid input. Links (symbolic links and
  junctions) in the input folder are never followed and are listed as failed, as are names that
  are not UTF-8 or hold a separator. An output folder that is the input folder, lies inside it or
  contains it, or lies inside a Star Citizen installation is invalid input (exit 2) and nothing is
  written; an input that is no folder is too. Progress, Ctrl+C, `--json` and the exit codes are
  those of `extract`; the JSON report of [`p4kx extract`](cli-json.md#p4kx-extract----json) adds
  `not_converted`, the number of files left out, when it is not 0. The window offers **Convert
  folderÃ¢â‚¬Â¦** in the Archive menu with progress and cancel.
- `p4kx info <archive>` prints the Channel, the Build (branch, version, change number, BuildId)
  from the `build_manifest.id` next to the Archive, and the number, encryption and sizes of its
  Entries, and the number of Entry issues (ADR-0025). An Archive without a readable manifest has
  an unknown Build and still opens. A malformed field of one directory record, such as a path
  that is not UTF-8, an encryption value other than 0 or 1 or v2 data outside the file, does not
  stop an Archive from opening: `info`, `list` and `extract` print up to ten `warning: Entry Ã¢â‚¬Â¦`
  lines to stderr for the Entries concerned.
  JSON output also includes cached source-layout `metadata`, with exact declarations and
  explicit absence as defined in [Archive source layout](media-archive-layout.md).
- **Input of every `p4kx dcb` command:** `<archive>` is a `Data.p4k` Archive or a DataForge file
  on disk, e.g. a `Game2.dcb` kept from an earlier patch (ADR-0249). A file is recognised by its
  DataForge header and opened read-only. Archive and file inputs support versions 6 and 8 and read
  the complete decoded payload within platform capacity. An unrecognized input, such as a
  zero-filled file, an executable or a file shorter
  than the header, exits with code 3. `export` without `--out` names its default folder
  `SC-EXPORT-UnknownChannel-UnknownBuild-<timestamp>` for a file, as a file carries neither Channel
  nor build. A DataForge holds no localisation texts: `export --lang` on a file needs
  `--archive <Data.p4k>` for them and exits with code 2 without it. Tags and the other values
  resolve from the DataForge alone. The `archive` field of the JSON documents holds the path that
  was given.
- `p4kx dcb info <archive>` opens the DataForge of the Archive (`Data\Game2.dcb`, falling back to
  `Data\Game.dcb`) and prints the Entry it was read from, its version and its number of Records,
  structs and enums. DataForge versions 6 and 8 are read; any other version, version 5 and older included, is
  reported as not supported with exit code 5 (ADR-0136). Inputs larger than platform capacity or
  refused by the allocator are reported with exit code 5. A decoder or source read failure uses
  exit code 3.
- `p4kx dcb export <archive> [--format xml|json|ndjson] [--combined] [--filter <filter>]`
  `[--lang <language> [--archive <Data.p4k>]] [--tags] [--out <folder>] [--conflict Ã¢â‚¬Â¦]` writes
  Records as Record XML
  ([docs/record-xml.md](record-xml.md)) or Record JSON
  ([docs/record-json.md](record-json.md)), one file per Record: `<record path>.xml`, or
  `<record path>/<Record name>.xml` for Records that share a record path (`.json` for JSON).
  `--format ndjson` writes one `records.ndjson` with one Record per line in record-path order.
  `--filter` selects Records by record path with the rules of `search`; `--out` and `--conflict`
  work as for `extract`. A value that cannot be read is written as an error at its field and the
  Record is still written; the summary counts these error values. A Record whose name is no valid
  file name on Linux and Windows is written under its GUID and a record path with such a part is
  escaped (`a|b` becomes `a%7Cb`, ADR-0248); the summary lists each of them as renamed. The same
  Record always gives the same bytes. `--combined` writes every selected Record into one file in
  record-path order, named after the DataForge Entry (`Game2.xml`), under one `p4kx:records`
  root element.
  `--flat --format csv|ndjson` writes one row per leaf value instead
  ([docs/record-flat.md](record-flat.md)): `values.csv` (UTF-8 with byte order mark, formulas
  neutralised; `--csv-raw` for the exact values) or `values.ndjson`.
  `--lang` writes the text of every localisation key next to the key, or marks the key missing,
  in the chosen language; without it the output carries no texts. `--tags` writes the tag path
  (`Ship.Series.Avenger`) of the Tag next to every Reference to a Tag; without it the output carries
  only GUIDs.
- `p4kx dcb tags <archive> [<tag>] [--tree] [--format table|json]` prints the tag tree of the
  `TagDatabase`: every Tag with its tag path, GUID and legacy ID in tree order, or with `--tree` the
  names indented below their parent. `<tag>` is a tag path or GUID and limits the listing to that Tag
  and everything below it; with `--json` the document has the shape described in
  [docs/cli-json.md](cli-json.md). The Tags tab of the window shows the same tree.
- `p4kx dcb refs <archive> [<target>] --incoming|--outgoing|--files|--unresolved [--format table|json]`
  lists References. `--incoming` gives the Records that refer to the Record `<target>` (a GUID or a
  record path), with the field of each Reference; `--outgoing` the Records it refers to, with its
  References to a GUID no Record has listed apart; `--files` the record files that refer to other
  record files (the File graph), limited by `<target>` to the files that refer to its file or are
  referred to by it; `--unresolved` every Reference to a GUID no Record has.
- `p4kx dcb fields <archive> [<selection>] [--path <glob>] [--format table|csv|csv-strict|json] [--csv-raw]`
  lists every field path of the Records with how often it occurs, in how many Records, of which
  kinds its values are and the smallest and largest number. `<selection>` is a type name or a Query
  ([docs/query.md](query.md); its `select` clause is ignored) and limits the Records counted;
  `--path` keeps the field paths that match, with the rules of `search`. The shape is described in
  [docs/cli-json.md](cli-json.md).
- `p4kx dcb query <archive> "<query>"` runs a Query ([docs/query.md](query.md)) over the
  Records and prints a table: the record path first, then one column per path of `select`, one
  row per Record in record-path order, e.g.
  `p4kx dcb query Data.p4k 'from EntityClassDefinition at "*/spaceships/*"'`. `from <type>`
  selects a type and every type deriving from it, `at "<glob>"` selects by record path with the
  rules of `search`. An invalid Query exits with code 2 and marks its position. `--format csv`
  writes UTF-8 CSV with a header row. `--format csv-strict` validates the ASCII fields
  against RFC 4180 §2. `--format json` (or `--json`) writes one line of JSON, an
  array of objects keyed by column with typed values; `--out <file>` writes the result to a file
  instead of stdout and prints a summary. A value-reading failure needed to decide `where`
  exits with code 5 before writing any result; Query-filtered `dcb fields` follows the same rule.
- `p4kx entity loadout <archive> <entity>` prints the default Loadout tree of an Entity named by
  class name (`AEGS_Avenger_Titan`), GUID or record path: every port with the Entity attached to
  it, its size and helper, and recursively the ports of each attached Entity. Ports that cannot be
  resolved, such as a dangling Reference, are listed with the reason. A Loadout generated at
  random from loadout assortments, as a creature or an NPC has it, resolves to the first
  alternative of each group (ADR-0289); `--loadout-pick <group>=<index>` takes another one
  (`Body=2`, a bare `<index>` for every group that has it, counting from 0, repeatable or
  separated by commas), also on `entity glb`, `entity package` and `ui hologram`: an index beyond
  a named group is reported as a Loadout issue and the group keeps its first alternative. A group
  whose Requirement names tags of the spawn still applies and is listed in `notes` as
  `assortment_requirement`. For a ship it also reads the
  vehicle implementation XML with the Modification its Record selects: ports the implementation
  hides are marked `(invisible)`, and the treads, wheels and landing gear are listed. With
  `--json` the tree has the shape described in [docs/cli-json.md](cli-json.md). A docked
  vehicle, such as the Merlin in a Constellation's docking collar, is listed as
  `[docked vehicle]`; `--stop-at-docked-vehicles` leaves out its own ports. `--exclude <port>`
  drops a branch of the Loadout and `--replace <port>=<entity>` attaches another Entity, with its
  own Loadout, to a port; a port is its path of port names joined by `/`, and an Entity that does
  not fit the port's item types and sizes is attached all the same and warned about on stderr.
  Both can be given several times, here and for `entity glb`.
- `p4kx entity glb <archive> <entity> --out <file>` exports an Entity as one GLB: its geometry and
  that of every Entity of its default Loadout, each placed at its port as a node named
  `<port>/<entity>` below the node of the Entity it is attached to. `--lod <n>` applies to every
  model. The Entity's material library overrides its model's library.
  `--materials colours` writes flat colours without reading material images.
  `--materials sampled` (the default) matches the Colours export in the Entities viewer.
  It uses linear RGB averages for eligible `HardSurface` layers and
  unpainted `Illum` diffuse maps. It requests DDS mip 8 for ordinary maps and mip 4 for
  cutouts and eligible opaque diffuse atlases. Each primitive gets a flat colour from
  the atlas regions its triangles use. For cutouts, only texels passing the alpha test
  contribute. Use `--materials textures` to show the openings. Coloured palette entries
  retain their paint. Missing samples leave the plain colour in place. Sampled GLBs
  embed no images.
  See [material selection and sampling](model-materials.md).
  `--materials textures` embeds the textures of every part as PNG, each image once.
  `--texture-mip <n>` selects the mip for embedded images only.
  The tint palette of each part (its Entity's, else the default of its material
  library) gives the colours of the materials that take one, so liveries look right. Parts
  below the Entity whose Entity or geometry cannot be resolved are skipped and listed, and so are
  unresolved palettes and failed texture embeddings. When the geometry of the Entity itself is not in
  the Archive (exit code 2) or cannot be read, also for want of its `.chrm` companion (exit code
  3), the command fails naming the file and writes nothing; `entity package` does the same.
  Entity GLB exports publish a sibling `<file>.p4kx-origin.jsonl` bound to the written bytes.
  The ordinary export reports original geometry for the emitted POSITION accessor counts where
  its source was retained. Whole-artifact geometry evidence is partial. With
  `--json` the report has the shape described in [docs/cli-json.md](cli-json.md). A docked
  vehicle such as a Merlin or an Archimedes is
  placed as one part, without the parts of its own Loadout, unless `--expand-docked-vehicles`
  places those parts too. A creature, an Entity whose root geometry is a character file with a
  skeleton, is written with its skins bound to that skeleton (bones as nodes, one glTF skin,
  joints and weights); bones the skeleton lacks are listed as `bones_not_in_skeleton`, and a
  creature whose skeleton is missing or unreadable stays static. With `--animations` it also
  gets the clips its animation database names, as glTF animations of the bones; without it the
  GLB is static. The bone attachments of a character definition are drawn at their bone, rigid
  props on a skin port at the body bone the port names, and a worn Entity whose port another worn
  Entity hides by its `HiddenParts` is left out and reported as `part_hidden`.
  `--interior` adds the ship's rooms:
  the socpak containers the Records of the ship and of its attached Entities name, each at its
  bone of the Entity that names it, below an `Interior` node of that Entity; a docked vehicle
  brings its containers only with `--expand-docked-vehicles`. What cannot be resolved is listed,
  and without the flag only the hull is written.
- `p4kx entity package <archive> <entity> --out <folder>` writes an Entity as a Blender package,
  a folder that does not depend on Blender's file format: `scene.json` (format version, source
  Channel and Build, the node hierarchy with names and transforms), one GLB per distinct mesh
  and the textures of the materials as PNG, each written once. `--texture-container dds`
  opts into verified DDS textures, including supported DDNA normal and smoothness pairs.
  `--lod`, `--texture-mip`,
  `--exclude` and `--replace` work as for `entity glb`. A creature whose skeleton the Archive
  holds is written as one skinned GLB with the skeleton, the skins and the parts on its bones and
  its textures embedded at `--texture-mip` (default 0, about 110 to 120 MB; `--texture-mip 1`
  shrinks it), as a Character is (ADR-0316); without its skeleton or its skin it stays a set of
  static meshes. The folder is written beside the target
  and moved into place when complete; it must not exist or must hold an earlier package. The
  format is described in [docs/blender-package.md](blender-package.md), the JSON Schema of
  `scene.json` is [schemas/blender-package.schema.json](../schemas/blender-package.schema.json).
- `p4kx character source <archive> --body <male|female> --out <file>` writes the selected
  default CHF, player loadout declarations and Player actor animation sources. See
  [the source format](player-source.md). Use `--bundle` with one or more distinct `--body` selections
  and a new output directory to share original data across bodies.
- `p4kx character package <archive> --out <folder>` writes a Character as a Blender package: the
  head of a CHF file (`--chf`) or the Archive's default head (`--default-chf --body male|female`),
  and armour and clothing (`--piece`, `--loadout`) on the default body. The package has one
  skinned GLB with the skeleton, the
  head's expressions as morph targets and the animations (`--anim`, `--anim-from`,
  `--anim-folder`), listed in `scene.json`; `--materials` and `--texture-mip` pick plain colours or
  textures. The optional `--vertex-maps` records the GLB's source-stream vertex ordinals.
  Add `--body-zones` to record body and identifiable garment primitive addresses and authored clothing coverage
  for each emitted part. Use `--body-zones=intact` to keep the body under the outfit for later changes.
  See [modular Character outfits](blender-package.md#modular-character-outfits).
  A `--loadout` of a story character such as Miles Eckhart exports his outfit and his
  own head, hair and eyes. An explicit CHF head takes precedence over the Loadout head.
  `--default-chf` requires a body and uses its original default CHF Entry, including the head's
  items. Armour and clothing follow the explicit piece and Loadout selections. The Blender add-on imports
  it as an armature with shape keys and actions.
- `p4kx starmap-surfaces <archive> --out <file.json>` writes a local
  [orbital surface pack](starmap-surfaces.md) for Stanton, Pyro and Nyx. Select one with
  `--system stanton`, `--system pyro` or `--system nyx`. Add `--native-colour` for the
  original resolution alongside the compact maps. The file contains game-derived
  imagery. Keep it separate from catalog imports. With `--json` stdout reports the body
  count and destination. The destination is replaced only on success.
- `p4kx interior glb <archive> <container>... --out <file>` exports the Interior of a socpak
  container, a ship's rooms or a room on its own, as one GLB: a node per container, per streamed
  `.soc` file and per placed model, containers nested in it at their position and rotation.
  `--lod <n>`, `--materials colours` and `--no-vertex-colours` apply to every model. Containers nested in themselves,
  and containers, files and models that cannot be resolved, are listed; with `--json` the report
  has the shape described in [docs/cli-json.md](cli-json.md).
- `p4kx interior source <archive> <container>... --out <file>` writes the versioned authored
  SOC scene JSON. It includes nested placements, room registries and area shapes, entity links
  and inline loadout overrides with source coordinates and per-value encryption evidence.
  [SOC scene format](soc-scene.md).

- `p4kx interior package <archive> <container>... --out <folder>` writes the Interior of a socpak
  container on its own as a Blender package: the same container, object and light nodes, props
  and lights as `entity package --interior`, without an Entity around them. `--lod`,
  `--texture-mip`, `--texture-container` and `--no-vertex-colours` work as for `entity package`;
  the folder is written
  beside the target and moved into place when complete. The Blender add-on imports it.
  Add `--authored-soc` for the optional [SOC scene companion](soc-scene.md).
- `p4kx prefab list <archive> [<library>]` lists the prefab libraries below `Data\Prefabs` or the
  prefabs of one; `p4kx prefab dump <archive> <library> <prefab>` prints a prefab with its nested
  prefabs expanded: every object with type, class, geometry file and its transform to the prefab's
  space, the parents' rotation applied. A prefab that is missing, contains itself or is nested more
  than 16 deep stays unexpanded and is listed; `--json` has the shape in
  [docs/cli-json.md](cli-json.md).
- `p4kx armour glb <archive> --piece <entity> --body male|female --out <file>` exports pieces of
  armour and clothing worn on the default body of a variant as one skinned GLB: the body's
  skeleton once as bone nodes, one skin over them, the skin of the body and, for every `--piece`
  (repeatable; class name, GUID or record path), the geometry its Record names for the variant's
  tag, with its bones matched to the skeleton by name. `--loadout <loadout>` takes the pieces from
  a Loadout instead: a file on disk of that name is tried first and read as an XML Loadout,
  otherwise an Entity's default Loadout by class name, GUID or record path, or an XML Loadout
  (`Scripts/Loadouts/Ã¢â‚¬Â¦xml`) by its path in the Archive; its armour and clothing (`Char_Armor_*`,
  `Char_Clothing_*`) are worn. A `--piece` then takes the place of the Loadout's pieces of the
  same item type, or is added. An Entity whose default Loadout is an outfit, an NPC such as Miles
  Eckhart, gives its base Loadout and its clothing; its `Char_Head` is worn with its own skins
  instead of the generic head and decides the body, so `--body` is optional (it overrides).
  `--materials textures` embeds the textures as PNG at the mip `--texture-mip <n>` picks (default
  `colours`), `--anim <name>` (or `all`) and `--anim-from <entry>` add animations, looked for first
  in the character's own folder `Animations/pu/<body>/<name>`, and `--anim-folder <folder>`
  names the only folders to look in. A story character's own head that has a `.RigLogic` file
  (ADR-0281) gets its expressions as morph targets, read from the blendshapes of its geometry at
  LOD 0 and carried to the vertices of a lower level (ADR-0293): all of them, `--expression <name>` (repeatable) for some, `--no-expressions` for none;
  its facial joints take the poses of its skeleton file and the face animations of its folder
  move them. The zones of the body that the worn clothing covers
  (`SCItemClothingParams`, ADR-0140) are left out of the body skin, as the game does not draw
  them, and listed as `body_zones_hidden`; with `--materials textures`, layered materials such as the `LayerBlend_V2`
  clothing are drawn from the diffuse and normal maps of their layers blended by the blend mask
  (ADR-0147), and those whose layers have no diffuse map are drawn in their layer colours and
  listed as `layers_without_diffuse`. A piece with no geometry for the variant, one that cannot
  be resolved, or whose model is missing or unreadable, is skipped and listed; with `--json` the report has
  the shape described in [docs/cli-json.md](cli-json.md). `p4kx armour bodies` lists the
  variants. Each Armour GLB has a digest-bound sibling `<file>.p4kx-origin.jsonl`.
  It records observed geometry for emitted POSITION accessor counts and the original sources of
  rigid mount fields when present. The whole-artifact marker reflects this partial coverage.
  In a Loadout, a rigid piece follows the skeleton bone resolved from its holder port helper.
  A valid item locator aligns directly with the holder's authored port and offset. A rigid part
  with no usable item locator uses the 90-degree X fallback described in ADR-0231. When `--piece`
  replaces a holder, each retained rigid attachment resolves its original slot against the
  current holder's physical port. A new rigid piece needs one demonstrably free, visible,
  compatible port. `worn_mount_unresolved` reports competing, occupied or unproven slots and
  the affected rigid mesh is omitted. An unresolved authored `SubHelpers` selector uses the
  root helper when available. `port_helper_unresolved` identifies the original port and array
  position, including when a default worn piece has no usable root helper and stays at the
  scene origin.
- `p4kx wwise resolve <archive> <trigger>` lists the sound variants reached for an audio trigger with
  its soundbank, WEM ID, source and container path, e.g. `Play_QDrive_Spool in SSQD_QDrive.bnk:
  WEM 98393519 embedded, not located; event 2178236557 > action 98720655 > blend 228967944 > Ã¢â‚¬Â¦`;
  broken links are listed with the object where the chain breaks, and `--json` gives the shape in
  [docs/cli-json.md](cli-json.md). A streamed WEM is located as its loose WEM Entry, and
  localised sounds are resolved for `--lang <language>` with `--fallback-lang` (`English(US)` by
  default), e.g. `WEM 8000 streamed localised German, at Data\Sounds\wwise\Media\German\8000.wem`.
- `p4kx wwise events <archive> [--search <text>]` searches the audio triggers and the Wwise events
  they post by name (a substring or a glob such as `Play_*_Spool`, ignoring case) and lists each
  trigger with its events, their soundbanks and the Entities that name it, in definition order;
  `--limit` and `--offset` page through large results, `--entities` bounds the Entities listed
  per trigger, `--no-entities` skips the DataForge (when it cannot be read otherwise, the command
  warns and exits with 1), and `--json` gives the shape in
  [docs/cli-json.md](cli-json.md).
- `p4kx entity audio <archive> <entity>` lists the audio triggers an Entity names, each with the
  Wwise events of its ATL definition and the soundbanks holding them, e.g.
  `Play_QDrive_Spool: Play_QDrive_Spool in SSQD_QDrive.bnk`; triggers that reach no soundbank are
  listed with the reason, and `--json` gives the shape in [docs/cli-json.md](cli-json.md);
  `--sounds` lists the sounds of every trigger with their source and location, in `--lang`.
- `p4kx wwise extract <archive> <trigger> --out <folder>` writes the sounds of an audio trigger as
  `<trigger>[_<WEM ID>].ogg|wav` (`--format ogg|wav|raw`, `--conflict skip|overwrite|if-changed`,
  `--lang`); a sound that cannot be decoded is reported and written as `.wem`. Names follow the
  portable file-name rule of ADR-0248. A trigger can export multiple files with the same
  short ID when the resolved paths use different physical WEMs. Repeated paths to the same
  physical WEM share one file. An available same-language whole copy can replace an
  embedded prefetch prefix when the resolved paths name exactly one such copy.
  File names escape forbidden characters, `#` and a leading space as `%` and two hex digits.
  An empty name becomes `%`. Names that collide under the case fold receive suffixes such as
  `_2` and `_3`. A sound whose path exceeds its limit is reported as failed while the others
  are written. `--txtp` also writes one vgmstream `<event>.txtp` text file per Wwise event of the
  trigger next to the sounds (ADR-0254). It writes text for vgmstream. A generated choice of
  several alternatives reports `select-first-alternative` in its header and the JSON report.
  A rendered MusicTrack reports `omit-music-clip-timing` for finite nonzero clip start or trim
  times, `omit-music-clip-events` for authored posted Events and
  `nonfinite-music-clip-timing` for nonfinite timing words.
  Rendered MusicPlaylist, MusicSwitch and Switch MusicTrack paths also report
  `omit-music-transition-fades` for nonzero transition fade time or offset.
  MusicPlaylist and MusicSwitch report `omit-music-transition-segments` for an
  allocated transition object with an authored segment ID. Known scheduled
  sync selectors and active entry, jump and transition flags are reported as
  `omit-music-transition-scheduling` where present on the rendered path.
  A rendered Trigger route whose stinger declares a known non-immediate sync
  control reports `omit-music-stinger-scheduling`.
  A rendered Random or Sequence MusicTrack with several declared subtracks reports
  `omit-music-track-subtrack-selection`.
  `p4kx entity audio --extract <folder>` does the same for every trigger of an Entity.
  `wwise resolve`, `wwise extract` and `entity audio` accept an optional `--max-visits <count>`
  per trigger. The count includes each attempted HIRC object and MusicTrack source in authored
  Event and selected soundbank order. A budget cutoff aborts the requested export before creating
  or replacing files. The error identifies the blocking trigger, event and limit.
- `p4kx loc languages <archive>` lists the languages the Archive holds a `global.ini` for, with
  their codes (`en`, `de`, `fr`, `it`, `es-ES`, `es-419`, `pt-BR`, `ja`, `ko`, `zh-Hans`,
  `zh-Hant`); `p4kx loc get <archive> <key> [--lang <language>] [--fallback <language>]` prints the
  text of a localisation key, with or without the leading `@`, ignoring case, in `--lang` (English
  by default) and otherwise in `--fallback`, with `\n` decoded; a key with no text in either is
  reported as missing and exits with code 2, a placeholder key such as `@LOC_EMPTY` prints
  nothing and succeeds. `p4kx loc export <archive> [--lang <language>,Ã¢â‚¬Â¦] [--format json|csv|csv-strict]
  [--out <file>]` writes every key with its text per language, sorted by key. A `--lang` is a
  code, a folder name such as `german_(germany)` or a name such as `german` where one language has
  it. UTF-8 with or without a byte order mark and UTF-16 files are read; invalid bytes become
  U+FFFD and lines without `=` are skipped, and a `note:` line on stderr names each such Entry
  (also for `catalog`). The commands read each selected language in full, subject to Archive
  integrity checks and available memory. `loc export --format csv` writes a UTF-8 byte order mark and CRLF line
  ends. File exports write a sibling origin companion. Raw stdout can carry a separate receipt
  through `--origin-stderr` or `--origin-out <file>`. See [localisation origins](source-origin.md#localisation-tables).
  `--fallback en` is the usual choice; there is no default. `--json` gives the shapes in [docs/cli-json.md](cli-json.md).
- `p4kx actionmap settings <archive>` reports the authored general and VR client profile
  attribute files with ordered XML and encryption markers by default. Add `--provenance full`
  for exact source references or `--provenance values-only` for unassessed values.
  Both options retain read failures. See [client profile settings](client-profile-settings.md).
- `p4kx actionmap export <archive> [--format json|csv|csv-strict] [--csv-raw] [--language <language>]
  [--out <file>]` writes the action maps of `Data\Libs\Config\defaultProfile.xml`: every action with the
  localised label of its key and its default bindings for the keyboard, mouse, gamepad and
  joystick. The CSV has one row per action and a cell per device, bindings joined with ` | `; the
  JSON lists every binding with its device, input and activation mode ([ADR-0180](adr/0180-the-action-map-export-lists-every-default-binding-of-the-default-profile.md)).
  A label whose key has no text in `--language` (English by default) stays empty.
  File exports write a sibling origin companion. With raw stdout, use `--origin-stderr` or
  `--origin-out <file>` to receive the same per-field evidence without changing the export.
  See [Action-map origins](source-origin.md#action-map-exports).
- `p4kx media export <archive> --out <directory> [--kind <kind>] [--filter <filter>]
  [--exclude <filter>] [--conflict skip|overwrite|if-changed] [--audio-format raw|wav|ogg]
  [--animation-skeleton <entry>] [--animation-entity <entity> | --animation-model <entry>]
  [--diagnostic]` writes the
  versioned `p4kx-media` inventory as JSONL streams, exact decoded raw payloads and an atomic
  `media-index.json`. Repeat `--kind` and `--exclude` for explicit selections. Omission selects
  all registered providers. The optional animation skeleton is one exact Entry in each selected
  CAF or DBA's owning Archive. A nested Archive resolves the same path separately.
  The shader stream preserves
  nested `.ext` declarations and inventories `.cfib`/`.cfxb`/`.shcb` caches with explicit coverage.
  The material stream includes standalone/unused .mtl libraries without geometry conversion;
  [material source metadata](media-material-metadata.md) describes its exact retained fields.
  Selecting both `--kind material --kind shader` adds original MTL shader/flag references with
  explicit physical-target resolution and actual read receipts; filtered targets stay unselected.
  The Audio stream preserves [standalone and embedded WEM metadata](media-audio-metadata.md),
  original RIFF chunk ranges, cue and LIST annotations, and [soundbank metadata](media-bank-metadata.md)
  including typed Action, Event, Sound, container and music fields. Raw bytes and immediate
  field origins stay available.
  Use `--audio-format wav` to add 16-bit PCM WAV artifacts from PCM, IMA ADPCM, PTADPCM, Wwise Vorbis and Opus
  WEMs. Use `--audio-format ogg` to add Ogg artifacts from Wwise Vorbis and Opus WEMs. The default
  `raw` retains metadata and source bytes. Unsupported codec conversions prevent complete publication.
  A diagnostic generation can retain the original source and conversion failure.
  A known kind without a provider
  fails explicitly. Incomplete diagnostic generations remain separate from the complete root
  index. Byte, count, nesting and reference limits are exposed as `--max-*` options; their defaults,
  scopes, publication rules and provider API are in [media-export.md](media-export.md).
  `p4kx media schema` prints the index schema; mutually exclusive `--record`, `--reference` and
  `--source` select the JSONL record, common reference and retained-source schemas.
- `p4kx catalog <archive> --out <file> [--provenance markers-only|full] [--filter <filter>] [--diagnostic-partial]
  [--exported-at <seconds>] [--progress-phases] [--zstd-level <level>]` writes the
  P4KX catalog ([docs/catalog.md](catalog.md)):
  schema version (3), Channel and Build, Filter selection scope per kind, read/projection health
  and the kinds of the catalog:
  manufacturers, items (with their item class), ships and ground vehicles, commodities, crafting
  blueprints, loadouts, paints, shops, the starmap, contracts (with their ship, NPC and entity
  spawns, location queries, hauling orders and canonical mission-property sets), contract templates, mission broker entries and
  cargo manifests, factions and reputation, mining,
  refining and loot, plus the full global Tag taxonomy, original root/child edges and selected
  Entity GUID tags ([Tag contract](catalog-tags.md)). Definition kinds are ordered by GUID, with test, template, dummy,
  debug, deprecated and dev Records left out and counted as skipped, and names and descriptions
  resolved in every supported language with an available original Entry. The canonical text tables
  carry the original keys, language forms and source evidence. Global Tag definitions retain all source Records, including
  development-like names. Their convenience paths retain tree order. `--filter` keeps the full
  global `tags` and physical `shopInventories` selections in scope. An unreadable required
  inventory Entry prevents Normal publication. Record-filtered kinds have partial selection scope.
  Entity tag declarations follow the owning Entity selection. The summary reports read and
  projection health separately. [Physical offline shop inventories](catalog.md#physical-offline-shop-inventories)
  The command prints the counts per
  kind, the item classes read and the unresolved texts per language and warns when the catalog
  nears or exceeds the transfer or decoded-size reference thresholds. An `--out` name ending in
  `.zst` writes the catalog as one zstd frame with content size declared. `--zstd-level <level>`
  selects a compression level from 1 to 22 for a `.zst` output. The default is 19. Plain `zstd -d`
  decodes it. A read/projection failure or a source warning that makes the export incomplete
  refuses normal publication with exit code 1, before creating or replacing the destination.
  `--diagnostic-partial` explicitly permits writing the diagnostic result, marks its publication
  mode in the file and CLI status, and still exits with 1 when incomplete. Each invocation must
  request that permission; a healthy Filter-scoped export needs none. A consumer must check
  `exportHealth` and selection scope before treating missing rows as removals.
  The `source` block states `archiveKey` (`given`, `missing` or `wrong`) and
  `encryptedEntriesUnread`, the encrypted Entries the export could not read without a usable key.
  `--progress-phases` reports each phase as a `catalog phase: <identifier>` line on stderr,
  including when redirected. It works in both publication modes and leaves stdout for the summary.
  If normal publication is refused, stderr includes the read and projection status,
  diagnostic counts by kind, stage and code, and retained technical field and type examples.
  Failed Entry operations are grouped by kind, source role, operation, code, stage and
  whether a physical Entry coordinate was captured.
  After publication it also prints
  `catalog storage: staged_row_bytes=<n> publication_bytes=<n> peak_temporary_bytes=<n>`.
  The peak counts the logical bytes of the private row spools and the unpublished output file
  while both are open. Filesystem allocation and process write counters are measured separately.
  After `read-dataforge` loads the original Entry, `read-inputs` marks the start of preparation.
  `open-dataforge`, `read-localization`, `index-localization` and `initialize-origins` mark the starts
  of database validation, reading and decoding language Entries, indexing translations and binding
  the original input sources, respectively.
  Within `projections`, `resolve-loadouts` marks default loadout resolution,
  and `project-locations` marks starmap, harvest and loot projections.
  `project-missions` starts generator selection. `read-mission-dependencies` marks the index read,
  and `project-mission-definitions` starts definition projection. `project-contract-templates`,
  `project-mission-broker-entries` and `project-mission-location-templates` report the three
  definition reads in order. `project-contract-generators` marks the generator read and row
  assembly. Scenario faction references resolve during the record scan.
  Within `project-configurations`, the phases are `project-shops`, `resolve-jump-operators`,
  `read-independent-configurations`,
  `project-particle-libraries`, `project-flare-libraries`, `project-subsumption-events` and
  `project-weapon-animation`.
  `finalize-projections` marks selected row capture. The remaining phases before `export-health` are
  `project-blueprint-tables`, `resolve-cargo-capacities`, `project-facility-loadouts`,
  `project-resource-topology` and `project-starmap-placements`. When facility interior
  projection runs, `project-facility-interiors` follows the facility loadout joins.
  Marker provenance is the default. It writes the `p4kx-catalog-markers` format v1
  containing the v3 dataset. Select `--provenance full` for the standalone v3 document with
  proof references. `p4kx catalog schema` prints the default marker schema. Use
  `p4kx catalog schema --provenance full` for the standalone schema.
- `p4kx catalog ship-facilities <archive> --record-index N [--json]`
  lists mounted and interior placements for one physical Ship Record, including
  unresolved dependencies and room findings. Use `--provenance values-only` for
  unassessed occurrences and read failures. See the [response fields](cli-json.md#ship-facilities).
- `p4kx catalog item-storage <archive> [--record-index N | --guid GUID] [--json]`
  streams item storage, mass, linked container definitions and Tag ancestry into a
  staged JSON response. Use `--provenance values-only` to skip field and
  dependency assessments. See the [response fields](cli-json.md#item-storage).
- `p4kx catalog part-index <archive> [--record-index N | --guid GUID] [--language CODE] [--json]`
  streams physical Item identities, fit fields and public names into a staged JSON response.
  Repeat `--language` for several languages. Use `--provenance values-only` for an unassessed index.
  [Check coverage and exit status](cli-json.md#part-index).
- `p4kx catalog board-candidates <archive> [--record-index N | --guid GUID] [--language CODE] [--json]`
  lists original mission boards, shared contract summaries and static candidate
  links. The selector restricts board providers. Repeat `--language` to choose
  locales. The default requests all supported languages. Use `--provenance values-only`
  for unassessed board and summary rows.
  See the [response fields](cli-json.md#board-candidates).
- `p4kx catalog spawn-loadout-presets <archive> [--record-index N | --guid GUID] [--language CODE] [--json]`
  lists Arena Commander spawn rules and authored loadout layers, including ordered
  item slots. Repeat `--language` to choose locales. The default requests all supported
  languages. Use `--provenance values-only` for unassessed mode and layer rows.
  See the [response fields](cli-json.md#spawn-loadout-presets).
- `p4kx catalog basetool <archive> --out <file.json.zst> [--exported-at <seconds>]`
  writes the fixed Basetool selection as `p4kx-basetool-catalog` format v1. It retains
  English and German text references and per-value encryption markers. The export requires
  complete health for the selected profile, which accepts the verified source gaps documented
  in the export scope. A refused export leaves the previous file in place.
  The single Zstandard frame is limited to 64,000,000 compressed bytes and its JSON
  to 1,000,000,000 decoded bytes. With `--json`, stdout reports the format, version
  and both byte counts. Use `p4kx catalog schema --profile basetool` for its
  structural schema. The window writes the same file with **Export › Basetool catalog…**
  ([help](user-help.md#creating-the-p4kx-catalog)). [Basetool export scope](catalog-basetool-scope.md)
- `p4kx ships <archive> --out <file> [--format json|ndjson] [--filter <filter>]
  [--exported-at <seconds>]` writes the base data of every ship
  ([docs/ship-base-data.md](ship-base-data.md)): hull mass and hit points summed from the
  vehicle implementation XML with its Modification applied, the cargo capacity of the cargo grids
  of the default Loadout, `AttachDef.Size` and the Loadout as class names per port path, each
  value with the file and field it was read from. Docked vehicles are marked and not counted. A
  ship that cannot be read is listed on stderr and the exit code is 1. The `source` block of the
  file and the `--json` summary state `archiveKey` and `encryptedEntriesUnread`
  (`archive_key`, `encrypted_entries_unread`) as `catalog` does.
- `p4kx coverage <archive> [--format table|json]` checks the game data a companion app reads
  ([docs/coverage.md](coverage.md)) against the Archive: whether each listed Record type,
  `EntityClassDefinition` component and vehicle folder exists, how many it has and whether it
  reads, exports and converts. Exit code 1 when something listed fails.
- `p4kx channels` lists the installed Channels with Build version, source and Archive path. It
  reads the native launcher logs and the library locations for the running platform. On Linux it
  searches Wine prefixes, Proton compatibility data, Steam and external libraries, Bottles, and
  immediate `~/Games/*` prefixes for Lutris or custom installations. Incomplete discovery is
  reported on stderr. Add a Channel folder, library folder or Archive by its host path with
  `p4kx channels add '/absolute/path/to/LIVE/Data.p4k'`. Pass the same path to `p4kx channels remove`
  to remove that entry from `settings.toml`. [Channel discovery](channel-discovery.md), [Linux Archive setup](linux-packages.md#find-an-archive)

  `--config-dir` (`P4KX_CONFIG_DIR`) selects the folder containing `settings.toml`. Without it,
  P4KX uses the active profile. `--launcher-dir` (`P4KX_LAUNCHER_DIR`) and `--default-library`
  (`P4KX_DEFAULT_LIBRARY`) replace the respective native locations while keeping Wine discovery.
  The Windows defaults are `%APPDATA%\rsilauncher` and
  `C:\Program Files\Roberts Space Industries\StarCitizen`. P4KX reads `log.log` and `log.old.log`
  below each launcher's `logs` directory. [Profile folders](profile-folders.md), [Launcher log contract](adr/0005-library-folders-from-the-launcher-log.md)
- `p4kx cryxml <file> [--out <file>]` converts a CryXml file on disk, e.g. an Entry extracted
  earlier, to UTF-8 XML on stdout or in `--out`. All three signatures (`CryXmlB`, `CryXml`,
  `CRY3SDK`) and both byte orders are read; the XML is indented by two spaces with LF line
  endings, and the same input always gives the same bytes. The output is always well-formed:
  characters a name cannot hold, `:` included, become `_`, a repeated attribute name gets the
  first free suffix `_2`, `_3`, Ã¢â‚¬Â¦, and bytes that are not UTF-8 read as `?`. A file that already
  is text XML is written unchanged. A truncated or corrupt file is an error and writes nothing.
  A successful `--out` also writes a sibling `<file>.p4kx-origin.jsonl`. With XML on stdout,
  `--origin-stderr` writes the companion to stderr and `--origin-out <file>` saves a copy.
  See [Standalone field origins](source-origin.md) for the binding and per-datum markers.
- `p4kx texture info <archive> <entry>` prints the format, size, depth, mip count, array size,
  cubemap faces and number of mip parts of a DDS texture; `p4kx texture merge <archive> <entry>
  --out <file>` merges the header Entry and its mip parts `<entry>.1` Ã¢â‚¬Â¦ `<entry>.N` into one
  standard DDS file that common tools open. Merge publishes a sibling
  `<file>.p4kx-origin.jsonl` with [header and mip origins](source-origin.md#merged-dds).
  Both also take a header file on disk instead of an
  Archive and an Entry, with its parts next to it. Legacy and DX10 headers are read; a missing,
  truncated or oversized part is named in the error and nothing is written. A split cubemap or
  texture array, whose parts hold one mip of every face, merges face by face into a valid
  cubemap or array. `info` also names the alpha or smoothness tail `<entry>.a` with its parts
  `<entry>.1a` Ã¢â‚¬Â¦ `<entry>.Na`; `merge <archive> <entry>.a` merges the tail on its own.
- `p4kx texture png <archive> <entry> --out <file>` decodes the largest mip of a texture and
  writes it as an 8-bit RGBA PNG; `--mip <level>` picks a smaller one, 0 being the largest. It
  takes a header file on disk like `info` and `merge`. BC1 to BC7 and the uncompressed formats in
  use decode with pure-Rust decoders; any other format fails with a message naming it and exit
  code 1. An alpha or smoothness tail is decoded and merged into the alpha channel. A cubemap is
  written as six face files `<stem>_posx.png` Ã¢â‚¬Â¦ `<stem>_negz.png` next to `<file>`, or with
  `--cross` as one horizontal cross in `<file>`. A texture array is written as one file per
  element `<stem>_layer0.png` Ã¢â‚¬Â¦, a cubemap array per element and face `<stem>_layer0_posx.png` Ã¢â‚¬Â¦
  (with `--cross` one cross per element) and a volume as one file per slice of the mip
  `<stem>_slice0.png` Ã¢â‚¬Â¦; the numbers are padded to the width of the last. A high-range BC6H or
  floating-point texture is written as OpenEXR
  with 32-bit float RGB instead, with the extension `.exr`, so its range is not clipped;
  `--tone-map` writes an 8-bit PNG instead, Reinhard tone-mapped and sRGB-encoded (ADR-0010). The
  message names both the requested and the written files, and `--tone-map` on any other texture
  only prints a note.
- `p4kx compare <old> <new> [--entries] [--records] [--filter <filter>] [--report <file>]`
  compares two Archives, e.g. an older against a newer Build. The Entry level joins both central directories
  by path (ignoring case and separator kind) and lists Entries as added, removed, or changed when
  their size or comparable declared checksum differs. Equal-size pairs with different checksum
  algorithms are listed separately as incomparable. The Entry level reads directory metadata.
  The Record
  level joins the Records of both DataForges by GUID and lists them as added, removed, moved (same
  GUID at another record path) or changed, with every changed scalar field and its old and new
  value; enum fields show the option names, and a value that cannot be read is a change with the
  reason. A Record that cannot be read at all is listed as unreadable with the reason, and the
  other Records are still compared. It prints both sides (Channel and Build) and the counts per
  change kind, for Entries also per top-level directory. `--filter` selects Entries by path and Records by record path
  with the rules of `search`; `--report` writes the full Comparison as JSON (see
  [docs/cli-json.md](cli-json.md#p4kx-compare-old-new---json)). Every level is compared when
  none is given; the Record level needs a DataForge in both Archives (exit code 5 otherwise). The
  exit code is 1 for differences or incomparable Entry pairs and 0 when neither occurs.
- `p4kx compare <old> <new> --schema` compares the schema of both DataForges instead of their
  contents: the structs, properties (data type, conversion type, target), enums and enum options
  added, removed or changed, each struct and enum with the number of Records it concerns on both
  sides. Added and removed structs list their own property declarations. `--json` also includes
  direct mapped-instance counts for structs (see
  [docs/cli-json.md](cli-json.md#p4kx-compare-old-new---schema---json)); the Comparison tab
  of the window shows it in the Schema list once the Record level was compared. The exit code is 0
  without and 1 with differences.
- `p4kx compare <old> <new> --diff <entry>` prints the line diff of one Entry between both Archives
  as a unified diff: CryXml is converted to XML first, UTF-16 with a byte order mark is decoded,
  other text and text XML are compared byte for byte, and an Entry on one side only is diffed
  against an empty side. A binary Entry, or one larger than 128 MiB or 4 194 304 lines, gets a note
  saying whether it changed. `--json` prints the hunks as JSON (see
  [docs/cli-json.md](cli-json.md#p4kx-compare-old-new---diff-entry---json)). The exit code is
  0 when the Entry is unchanged and 1 when it was added, removed or changed, also when its lines are
  equal after conversion.
- `p4kx audio info <archive> <entry>` prints the codec, channels, sample rate and duration of a
  Wwise WEM sound; `p4kx audio wav <archive> <entry> --out <file>` writes a PCM, IMA ADPCM,
  PTADPCM, Wwise Vorbis or Opus WEM as a 16-bit WAV file, and
  `p4kx audio ogg <archive> <entry> --out <file>` rebuilds a Wwise Vorbis WEM as a standard Ogg
  Vorbis file and an Opus WEM as a standard Ogg Opus file, both without re-encoding. All three
  also take a WEM file on disk instead of an Archive
  and an Entry. PCM, IMA ADPCM, Wwise Vorbis, Opus, PTADPCM and the console codecs are
  detected; a conversion the codec does not support yet fails with an error naming it, and a
  corrupt or truncated WEM fails with the reason.
- `p4kx bnk list <archive> <entry>` prints the ID, codec and duration of every WEM a Wwise BNK
  soundbank embeds; `p4kx bnk extract <archive> <entry> --out <folder>` writes them as
  `<id>.wem`, with `--format wav` converted to WAV, or with `--format ogg` rebuilt as Ogg Vorbis or Ogg
  Opus.
  Both also take a soundbank file on disk. A corrupt soundbank fails with an error naming the
  section.
- `p4kx bnk objects <archive> <entry> [--type <type>] [--id <id>] [--limit <n>] [--offset <n>]`
  prints the objects of the `HIRC` section in bank order: type, ID, parent and children, and for
  music objects a segment's duration, markers and stingers, a track's clips, a switch container's
  groups and targets and a playlist's items with their nesting and loop counts. Version-154
  ActorMixers list the original ordered child IDs and parent. Their JSON detail records the
  bank-relative spans of the shared node base, child count and child list. DialogueEvent JSON
  includes checked original argument, node and property rows with their per-value source evidence.
  It exposes possible child windows and targets alongside the original decision-node words.
  Random/Sequence JSON exposes original controls and playlist words with the same field receipts.
  Switch JSON includes original membership groups, ordered members and per-child fade words.
  Blend JSON includes original child IDs, Layer RTPC curves and crossfade graph words.
  MusicTrack JSON includes original sources, clips, automation, switch members and fade words.
  `--type` keeps
  one object type, `--id` one object (decimal or `0x` hexadecimal); `--limit` (default 100) and
  `--offset` page the result, and the summary line gives the next offset. Objects of a type the
  reader does not decode, of a bank version it does not support or with a malformed body are
  marked and counted in the summary line, not skipped. It prints the structure only; `p4kx wwise
  resolve` resolves a trigger to its sounds.
- `p4kx ui assets <archive> <entry>` lists what a GFx or SWF UI movie holds: its header, every
  tag code with its count (unknown tags kept and counted), and the shapes, morph shapes, bitmaps
  (lossless, JPEG, PNG, GFx external and sub-images), fonts and sprites with their IDs and export
  names; a tag that cannot be read is listed instead of failing the movie, with exit code 1.
  With `--json`, `fieldOrigins` uses JSON Pointers into the report and `provenance` identifies the
  selected movie and its actual contributors. Origins distinguish individual tag occurrences,
  multi-item declarations, and the declarations used for each value. Original input coordinates
  use `gfxMovieInput` ranges `[offset, length]`. A `gfxDecoded*` location addresses decoded movie
  bytes and links to the original compressed input used. Authored external paths are sourced to
  the movie declaration. For standalone files, Archive encryption lineage is unknown.
  `p4kx ui extract <archive> <entry> --out <folder>` writes every bitmap as `bitmap_<id>.png`
  and every shape as `shape_<id>.json` (morph shapes as `morph_shape_<id>.json`) in twips as the
  movie stores them; an external image is decoded from the DDS texture it names next to the
  movie (on disk only inside the movie's `Data` folder), a sub-image is cut from its bitmap.
  Extract writes `.p4kx-origin.jsonl` for the committed assets, with byte bindings and exact
  source uses. A partial run records the assets it actually wrote. The JSON summary includes
  `originReceipt`, `fieldOrigins`, and `provenance`.
  Both also take a movie file on disk, compressed (`CWS`, `CFX`, `ZWS`) or not (`FWS`,
  `GFX`).
- `p4kx ui render <archive> <entry> --out <file.png> [--size <W>x<H>|<W>] [--background
  transparent|movie|#RRGGBB[AA]]` renders the first frame of a UI movie, with its sprites, as a
  PNG: shapes with solid, gradient and bitmap fills (external images included) and strokes, with
  the transforms, colour transforms and masks of their placements, and morph shapes at their
  ratio. `--size` with both sides fits the stage centred into them, with one side keeps its
  aspect ratio; the default is the stage size. Static texts and text fields are drawn from the glyph
  outlines of the fonts of the movie, with their size, colour and alignment; a character whose font
  or glyph is missing is drawn as an empty box and listed, since no system font is used. Buttons and
  videos are skipped, filters and blend modes are not applied, and every element left out is listed
  (exit code 1). A movie is
  untrusted: placements, paths, conversions, masks, the canvas and the area the fills cover are
  bounded, and what lies beyond a limit is listed instead of drawn.
  Movie PNG and SVG files have a sibling `<file>.p4kx-origin.jsonl` companion
  that binds the bytes and records the actual inputs.

- `p4kx ui render Ã¢â‚¬Â¦ --lang <language>` resolves the localisation keys (`@key`, with `,P=`
  parameters) of text fields in the `global.ini` of that language of the Archive; it needs an ENTRY.
  A key the language does not hold is drawn as it is and listed. The language is also the
  localisation folder in which imported fonts are looked for after the folders of the UI.
- `p4kx ui render Ã¢â‚¬Â¦ --svg` writes the frame as an SVG document instead, which scales without loss:
  shapes are written once and placed with their transforms, gradients, strokes, colour transforms
  and masks become SVG elements, and bitmaps are embedded as PNG data. The same input gives the
  same bytes, `--size` and `--background` set the size and the backdrop of the document, and the
  same limits end the frame at the same element as for the PNG. A bitmap fill that does not repeat
  is drawn once without continuing its edge pixels, and a stroke painted with a non-repeating
  bitmap tiles it. Text is written as paths, never as `<text>` elements. A document is at most 1 GiB;
  a larger one is an error and no file is left.
- `p4kx ui hologram <archive> <entity> --out <file.png> [--size <W>x<H>|<side>] [--background
  <colour>] [--view-angle <degrees>] [--elevation <degrees>] [--fov <degrees>] [--distance-scaler
  <factor>] [--tint <colour>] [--opacity <0..1>] [--glow <0..4>] [--lod <n>] [--software]
  [--exclude <port>] [--replace <port>=<entity>]` draws the hologram of a vehicle: the Assembly of
  the Entity with its Loadout, as a see-through tinted shell, every layer drawn, that glows along its edges, seen
  through the narrow lens of the game's `UIHoloVehicle_Config` Record (field of view, view angle
  and distance factor, 10, 60 and 1.5 in the current game, each overridable). The picture is
  drawn offscreen without a window, by the same wgpu renderer as the 3D viewer, on the graphics
  card or with `--software` on the software adapter (WARP, lavapipe; on Windows a Direct3D 12
  instance only), which gives a picture that does not depend on the graphics card. Releasing the
  device waits for the queue to go idle for a limited time; a driver that does not finish in it
  leaves a warning that names the stage it stopped in. The background is `transparent` or
  `#RRGGBB[AA]`; the PNG has straight alpha. Textures and interiors are not drawn.
  A sibling `<file>.p4kx-origin.jsonl` binds the committed PNG by name, byte length and SHA-256.
  With `--json`, the report includes its name, artifact origin and the individual camera origins.
- `p4kx ui screens <archive> <entity>` lists the `BuildingBlocks` screens of an Entity and of
  everything in its default Loadout, e.g. the MFDs, the radar and the HUD of a ship: per screen the
  port, the Entity, the canvas Record and its size, the canvases, textures, vector graphics, movies
  and localisation keys it uses, and its widgets by element type with whether they are drawn; the
  UI movies the Entities name are listed after them. `--json` carries the same.
- `p4kx ui style <archive> <style> [--json]` reads the authored rules and palette of
  a shared BuildingBlocks style. Pass its Record path, GUID or physical index.
  Use [shared style declarations](cli-json.md#shared-style-declarations) to follow a canvas link.
- `p4kx ui bindings <archive> <canvas> [--json]` reads the authored operations, styles,
  scene and library of a single canvas. Select it by path, GUID or physical Record index.
  Use [the JSON fields](cli-json.md) to follow local references and inspect display thresholds.
  Supply runtime values separately when preparing a preview.
- `p4kx ui render <archive> --screen <canvas> --out <file.png> [--svg] [--size Ã¢â‚¬Â¦] [--background Ã¢â‚¬Â¦]
  [--brand <code>] [--var <name>=<value>]Ã¢â‚¬Â¦` renders such a canvas, named by record path or GUID,
  as a still through the
  GFx renderer: the layout of its widgets (sizes, margins, padding, flex containers, raw units)
  is computed from the Records and the boxes, circles and polygons are drawn in the colours of
  the style cascade (palette slots of the default and manufacturer style, style entries with type,
  tag, parent and ancestor selectors at rest). The renderer draws supported texts, textures and
  vector graphics. The report lists skipped widgets and approximated layout (exit code 1).
  PNG and SVG have a sibling `<file>.p4kx-origin.jsonl` companion. `--json` reports the
  artifact origin and the independent origins of summary values. The renderer evaluates the
  screen at rest with game variables at zero, so the MFD of a
  cold ship is off; `--var powerstate=1` sets one (repeatable), and the report lists the variables
  in force and those the screen does not read. `--var CANVAS::NAME=VALUE` limits a setting to the
  canvases of that Record name, which are not told apart when several share it; `a::b::c` is
  refused (ADR-0277). The canvas a canvas widget holds is the one a style
  entry, a boolean binding or a game variable picks (ADR-0277, ADR-0306): the powered MFD
  `m_mfd_screen` shows the page named by `--var landscapecanvasguid=<record path or GUID>` (the
  `mc_s_*_master` Records below `mfdscreens/mc_mfdcomponents/screens`, among them `power`,
  `weapons`, `scanning`, `diag`, `shields`, `config`, `comms` and `self`), `portraitcanvasguid` in the portrait view, and its tab bar
  names the page by `--var mfdviewname=<name or @key>`, an `@key` being looked up in the
  language (`--lang`). The UI tab keeps its state and typed
  variables across sessions. The render report identifies omitted game render targets, runtime
  list arrays and unresolved fields by widget and authored field. See
  [Screen render diagnostics](cli-json.md#screen-content-diagnostics).
- `p4kx chf to-json <file> [--out <file>] [--archive <Data.p4k>]` converts a CHF character file, e.g. one saved by the
  character customiser, to indented JSON on stdout or in `--out`: its inner versions (7 and 8
  are read), body type, face DNA with every face part named, item ports and material choices.
  `p4kx chf from-json <file> --out <file>` writes the JSON back as a CHF file: unchanged, it
  gives the original file byte for byte; edited, a new file with a correct CRC-32C. The tool never
  writes into a Star Citizen installation, and that includes the `user` folder of a Channel, so
  `--out` cannot be `LIVE\user\client\0\CustomCharacters` (exit code 2): write the file elsewhere
  and copy it in by hand. A file with
  a wrong size, magic or CRC-32C, an unknown version or a corrupt body fails with the reason
  (exit code 3), as does invalid or unwritable JSON (exit code 2). The JSON is described in
  [docs/cli-json.md](cli-json.md#the-chf-json); which hash function names which field is in
  [docs/chf-hashes.md](chf-hashes.md). A hash that a known name matches gets that name in a
  `*_label` key beside it (`from-json` ignores the keys), `--archive` adds the names the Archive
  knows, and the hashes without a name are counted.
  The file outputs have a sibling `<file>.p4kx-origin.jsonl` companion. For
  raw JSON on stdout, `to-json --origin-stderr` writes the companion to stderr
  and `--origin-out <file>` saves it. See [Standalone field origins](source-origin.md).
- `p4kx chf diff <a.chf> <b.chf> [--format text|json] [--archive <Data.p4k>]` lists the fields in
  which two CHF files differ, by path with the old and the new value: header, DNA by face part and
  blend, item port tree, and materials down to textures, float and colour parameters. Hashes that
  a known name matches are shown as names; the raw path keeps them. It finds which field a control
  of the character customiser changes. Exit code 1 when the files differ, 0 when not; the JSON is
  described in [docs/cli-json.md](cli-json.md#p4kx-chf-diff-achf-bchf---json).
  For text output, `--origin-stderr` writes a byte-addressed companion to stderr,
  and `--origin-out <file>` saves it. A completed comparison with changes still exits with 1.
- `p4kx chf glb <archive> <file> --out <file>` exports the head of a CHF character as one skinned
  GLB: the head skin of the character's head rig, its vertices moved by the character's face DNA
  into the character's neutral face (the neutral morphs of the DNA rig beside the skin, mixed by
  the DNA's blends: per face part up to the four strongest heads), worn on the default body of the
  character's body variant. The teeth and what the character wears on its head are included: the
  eyes, hair, brows, lashes and beard, with the materials the character chose (its head and body material,
  skin tone, iris colour, hair melanin and dye) and their textures (`--materials colours` leaves
  the textures out, `--texture-mip N` picks their size). The head rig's expressions (about 400 of
  its 495 blendshapes, e.g. `CTL_expressions blinkR`) are written as named morph targets of the
  head, mixed by the DNA so that they move the character's own face and stored sparse;
  `--expression NAME` (repeatable) limits them, `--no-expressions` leaves them out. A lower level carries the
  targets of LOD 0 to its own vertices (ADR-0293). Hair, brows, lashes and beard get morph targets of their own that follow the head's
  (on the first mesh of each, at every LOD, ADR-0305; they multiply the size of the GLB by about 3.5 at
  every level, `--no-expressions` writes the small file); eyes and teeth have none. `--lod N` picks
  the level of detail of head and body, `--no-vertex-colours` leaves the vertex colours out (they
  are written as `COLOR_0` only on primitives whose colour they are, ADR-0318). A head
  that cannot be shaped (its rig is missing, belongs to another rig or does not match the skin) is
  listed and left out of the GLB, which is still written, and the exit code is 1; an item or a
  material the Archive does not have is listed, and a character without face DNA exits with 2. The
  report is described in [docs/cli-json.md](cli-json.md).
- `p4kx socpak list <archive> <containerÃ¢â‚¬Â¦>` lists the Entries of a socpak container in the
  columns of `list`, read from the Archive without extracting the container first; each further
  path names a container inside the one before. `p4kx socpak extract <archive> <containerÃ¢â‚¬Â¦>
  [--filter <filter>] [--exclude <filter>] [--out <folder>] [--conflict <policy>] [--convert]`
  writes its Entries, or those the Filter matches, without those `--exclude` matches, with the
  rules of `extract`; `--exclude` alone leaves out of all Entries, and a pair that leaves nothing is
  invalid input. `p4kx socpak verify <archive> <containerÃ¢â‚¬Â¦> [--filter <filter>] [--exclude
  <filter>]` selects the same way. `if-changed` compares with the CRC-32 containers store.
  A container path matching several physical Entries fails with exit code 2 and reports the
  requested path, Archive layer and all matching Entry indexes.
  Containers nest at most 8 deep; a container whose Entries overlap, whose stored sizes disagree or
  which declares more than 2048 times its stored size for an Entry is refused, as are compressed
  containers that together decode to more than 512 MiB along one chain. A container that cannot be
  opened fails with exit code 3 and an error naming its Entry.
- `p4kx chunks list <archive> <entry>` prints the chunk table of a CryEngine chunk file (`.cgf`,
  `.cga`, `.skin`, `.chr`, their geometry companions, `.caf`, `.dba`) in the `#ivo` or `CrCh`
  container: index, type, type ID, version, chunk ID, byte order, offset and size, with unknown
  types marked; `p4kx chunks dump <archive> <entry> --chunk <index> --out <file>` writes one
  chunk's bytes unchanged, or with `--text` as text for the `CryXmlB`, `Json` and `ModelPaths`
  chunks of a `.soc` file. Both also take a chunk file on disk, e.g. an extracted `.soc`.
- `p4kx model info <archive> <entry>` shows an `#ivo` model (`.cgf` or `.skin` with its geometry
  companion `.cgfm` or `.skinm`, or a skeleton file `.chr`): its nodes with their hierarchy, its
  LODs and meshes with vertex and triangle counts, the material library and material IDs, its bones
  with parent and bind position, and every chunk with whether it was read, skipped or unknown, and
  the materials of its `.mtl` file;
  `p4kx model glb <archive> <entry> --out <file> [--lod <n>] [--materials colours|textures]
  [--texture-mip <n>] [--max-influences <n>]` writes it as one glTF 2.0 binary file (GLB), Y up and
  in metres (`--max-influences 4` keeps four bones per vertex, for viewers that read one set), with the
  normals, tangents and vertex
  colours the meshes have, as `COLOR_0` on the primitives whose colour they are (glass with
  `PER_VERTEX_TINT`; ADR-0318), `--no-vertex-colours` leaves
  the colours out, and lists the unknown
  chunks it skipped. `--lod` picks the level of detail, 0 by default; the LODs come from the
  companions `<name>_lod<n>.<extension>m`, and a level the model lacks exits with code 2.
  `--materials colours` (the default) gives every sub-material of the model's `.mtl` file a glTF
  material with base colour, opacity, roughness, metalness and emissive colour without textures.
  When the static emissive magnitude exceeds the core range, a normalized emissive colour and the
  optional `KHR_materials_emissive_strength` extension retain its tint and strength.
  Submeshes whose material draws nothing (collision and helper geometry) are left out, and a
  missing or unreadable `.mtl` file is reported while the model exports with a grey default
  material. `--materials textures` also embeds the textures of the materials as PNG images: the
  diffuse map as base colour, the normal map (green flipped to glTF's up, the blue channel
  reconstructed), a metallic-roughness image from the normal map's smoothness and the specular
  map, shared images once; `--texture-mip` picks the mip level, 0 (the largest) by default. A
  texture that is missing or cannot be decoded leaves the plain colour and is listed. A skin
  (`.skin`) is written with its skeleton and bone weights as a glTF skin (up to eight bones per
  vertex, `JOINTS_0`/`WEIGHTS_0` and `_1`), a `.chr` skeleton file as bone nodes. Both also take a
  model file on disk with its companions next to it, which has no textures to read.
  `model glb`, `armour glb` and `chf glb` accept `--aim <name>` to sample a directional pose.
  Give `--aim-yaw <degrees>` (−180 to 180, positive left) and `--aim-pitch <degrees>`
  (−90 to 90, positive down). Both default to zero. Alternatively use `--aim-target X,Y,Z`
  in model metres (X right, Y forward, Z up). The default output is a static pose.
  Add `--aim-overlay` with exactly one matching, non-additive timed clip selected by
  `--anim` to include a combined clip alongside the original. With an overlay,
  `--aim-target-end X,Y,Z` moves the point linearly from `--aim-target` over the clip.
  Use `--aim-target=-2,4,1` for a negative first coordinate.
  With a target, `--aim-ik` corrects the spine and follows compatible hand targets
  on AIM rigs with an active correction chain. With a target and overlay,
  `--aim-smooth-ms 200` damps yaw and pitch over time (0–65535 ms, zero disables).
  Both options default to off and approximate procedural motion.
  See [Procedural tracking](model-animations.md#procedural-tracking) for limits.
  A loose model needs its sibling
  `.chrparams` and `Animations/DirectionalBlends.img` under the same Data root, or
  `DirectionalBlends.img` beside the model outside a Data tree.
  See [Directional poses](model-animations.md#directional-poses) for selection and sampling.
  In `model info --json`, the primary skeleton supplies field origins for `/bones` and the emitted
  bone rows, including each pose component. The byte ranges refer to the decoded primary Entry.
  A loose model marks these fields' Archive origins unknown.
- Encrypted Entries need the Archive key, which you enter yourself; the tool does not contain it
  ([ADR-0027](adr/0027-archive-key-comes-from-the-user.md)). Without it an Archive still
  opens, lists, searches and compares, and reads every unencrypted Entry; an encrypted Entry fails
  with a message that says the key is missing, or that it does not fit. `--key <hex>` (32
  hexadecimal digits) or the environment variable `P4KX_ARCHIVE_KEY` gives it for one run, with
  the option before the variable before the stored key. `p4kx key set [<hex>] [--archive <archive>]`
  stores it in your profile (`%APPDATA%\P4KX\archive.key` on Windows, the platform
  config directory elsewhere, readable by your user alone where the platform allows it), after
  checking it against an encrypted Entry of the Archive, an installed Channel when none is named;
  without `<hex>` it reads the first line of stdin, which keeps the key out of the process list
  and the shell history. `p4kx key show` shows the stored key and the one in use with all but
  the last four digits hidden, `p4kx key remove` deletes the stored key. The key never appears in
  logs, error messages or JSON. `--key-file` (or `P4KX_KEY_FILE`) names another file for the stored
  key, for the command line, the window and the MCP server alike. A command that asked for
  encrypted Entries it could not read for want of a key, or with a key that does not fit, prints
  one note on stderr after it ran (the cause, the number of Entries, the first one and how to give
  the key); its exit code does not change. `catalog` and `ships` also state it in `source`
  (`archiveKey`, `encryptedEntriesUnread`).
- `P4KX_FOLDERS_ROOT` selects an absolute root for separate `config`, `cache` and `data`
  application folders on every platform. An explicitly empty or relative root has no profile
  fallback. [Profile folders](profile-folders.md) documents paths and key-file precedence.
- `--recover` on any command rebuilds an Archive whose end of central directory is missing or
  whose central directory is damaged, by scanning its last 4 GiB for directory records. Entries
  whose records are lost are missing, and a warning says the Archive was recovered. Without the
  flag such an Archive does not open.
- `--json` on any command prints its result as one line of JSON instead of text; the shapes are
  documented in [docs/cli-json.md](cli-json.md).

### Exit codes

| Code | Meaning |
|------|---------|
| 0 | Success: every requested Entry was extracted or already existed; `verify`: every Entry matched its checksum; `compare`: no differences |
| 1 | Partial failure: some Entries or Records failed or were cancelled, the data of an Entry does not match its checksum (`verify`, `extract --verify`), the target or the settings cannot be written, a texture, sound, soundbank or model cannot be read, converted or written, a tag or definition of a UI movie cannot be read or written, `ui render` leaves an element out (skipped, drawn without an effect, or beyond a limit; for `--screen` also a widget type without a renderer or an approximated layout), `chf glb` or `character package` could not shape the head by its DNA (the output is written without the head), `wwise events` could not look up the Entities (the triggers are still listed), or `coverage` finds a listed item failing; `compare`: the Archives or the `--diff` Entry differ; `chf diff`: the CHF files differ |
| 2 | Invalid input: bad arguments, an Entry path the Archive does not contain (for `compare --diff`: neither Archive contains), an empty selection in a command that requires a match, a Channel path that does not exist or was never added, a texture, sound, soundbank, chunk file, UI movie, model or geometry companion file that does not exist, the geometry of the Entity that `entity glb` or `entity package` exports when it does not exist, a mip level, chunk or LOD the file does not have, an output that is one of its inputs or lies inside a Star Citizen installation (the tool never writes there), a package folder that holds something other than an earlier package, an invalid Query, an Entity that no Record or several Records match, a malformed `--exclude` or `--replace`, an audio trigger no ATL definition has, an audio or localisation language the Archive holds nothing for, a `ui render` canvas that is empty, larger than 16384 pixels a side or 2^25 pixels, or not named by exactly one canvas Record, `--json` without `--out` for `cryxml` or `chf to-json`, a catalog `--out` ending in `.gz`, CHF JSON that is invalid, has an unknown version or cannot be stored as CHF, and a CHF file for `chf glb` or `character package` that holds no face DNA or whose DNA belongs to an unknown head rig |
| 3 | The Archive, a socpak container in it or the input file cannot be read: missing, not an Archive, not CryXml, CHF, a chunk file or a UI movie, corrupt, a corrupt model or companion (for `entity glb` and `entity package` the geometry of the Entity itself, or its `.chrm` companion, that cannot be read), with a CHF CRC-32C mismatch or unknown CHF version, also a `compare --diff` Entry that cannot be read, does not hold its stated size or holds corrupt CryXml, a `global.ini` of `catalog` or `loc` that cannot be read, decoded or indexed (invalid bytes and lines without `=` are reported as notes), and a prefab library that cannot be read; a missing texture, sound, soundbank, chunk file, UI movie or model file is 2 |
| 4 | The Archive changed on disk while it was open, e.g. updated by the RSI Launcher; the Extraction stopped, and Entries written before may be stale |
| 5 | The DataForge cannot be read: the Archive holds none, its version is not supported or it is corrupt, or the Record of the Entity whose Loadout or audio is shown cannot be read, or a demanded Query value cannot be read to decide the selection |
| 6 | `compare`: the report or the output cannot be written |
| 7 | The Archive key is missing or wrong: an Entry is encrypted and no key was given with `--key`, `P4KX_ARCHIVE_KEY` or `p4kx key set`, or the key does not decrypt the Archive |
| 130 | Interrupted: a second Ctrl+C ended an Extraction at once; temporary `.p4kx-*.part` files may remain |

`media export` returns 0 for published, unchanged or validated skipped generations; 1 for diagnosed
incompleteness, unsupported providers, resource limits, cancellation or generation failures; 2 for
invalid bounds, unsafe destinations or protected output; 4 for source changes; and 7 for original
missing or wrong Archive-key errors, including errors wrapped by source retention. A root Archive
that cannot be opened uses the existing Archive error codes. Failures before publication keep the previous
complete index.

`p4kx --help` lists every case of each code.

## MCP server

`p4kx-mcp` is a read-only [Model Context Protocol](https://modelcontextprotocol.io) server over
stdio, so an AI client can look into the Archives. It is built with the official Rust MCP SDK
(`rmcp`) and speaks every protocol version the SDK negotiates, up to `2026-07-28`. Its tools never
write a file.

Run `p4kx-mcp --check-update` separately to query GitHub and print a newer Release link if one is
available. The command exits without starting a session. Normal MCP sessions do not check for
updates.

What the tools return is the content of the Star Citizen Archive. The AI client may forward it to
third parties, for example the cloud model provider behind the client. Game texts and media must
not be redistributed. You remain responsible for complying with the Star Citizen EULA and Terms of
Service.

Every tool accepts the optional argument `evidence`. Omitting it or choosing
`"checked"` keeps the standard result with field origins. For a local
inspection, use `"evidence": "valuesOnly"`, for example
`{"folder":"Data","limit":10,"evidence":"valuesOnly"}` with `list_entries`.
For game data, `structuredContent` then includes `"evidence":"unassessed"`
and omits the optional field origins and provenance inventory. Soundbank
objects also omit the `source_fields` and `node_fields` evidence trees.
`list_channels` accepts both choices and always reports
`originApplicability: "notApplicable"`.

Choose the same mode for every page. Changing it requires starting at the first
page because the evidence affects how many rows fit. Each new call defaults to
checked, including retries. Use checked results to assess sources before
publication. A successful values-only call makes no claim about source
encryption or complete dependencies. File errors, result limits and content
restrictions still apply.

A tool that reads an Archive of a test Channel (`PTU`, `EPTU`, `HOTFIX`, `TECH-PREVIEW`) adds
the test-build notice of [ADR-0038](adr/0038-test-build-archives-carry-a-notice.md) to its
result as one more text content block. The structured content and the output schemas do not
change. `p4kx-mcp --version` and `-V` show the legal notice.

| Tool | Result |
|------|--------|
| `list_channels` | Detected Channels with Archive path, source and Build, found like `p4kx channels`, and `originApplicability: "notApplicable"` on every page |
| `archive_info` | Channel, Build, number of Entries and encrypted Entries, sizes, cached source-layout `metadata`, `issue_count` and the first 50 `issues` (Entry path and defect) of the directory |
| `list_entries` | One folder of an Archive (`folder`, e.g. `Data/Libs`): its subfolders with their Entry count, then its Entries |
| `search_entries` | The Entries matching a Filter (`filter`), with the rules of `p4kx search` |
| `read_entry_text` | A range of an Entry as text (`path`, `offset`, `max_bytes`): CryXml as XML, UTF-16 by its byte order mark, otherwise UTF-8 |
| `read_entry_bytes` | A range of an Entry's data as base64 (`path`, `offset`, `max_bytes`) with per-field provenance |
| `get_record` | A Record by `guid`, or every Record of a record `path`, as Record JSON |
| `search_records` | The Records whose record `path` and `type` name match Filters, in Record order |
| `list_structs` | The struct definitions matching a `name` Filter, with parent and declared fields (data type, array, target struct or enum) |
| `list_enums` | The enum definitions matching a `name` Filter, with their values |
| `run_query` | One page of a Query result (`query`): typed columns, rows as `p4kx dcb query --format json` writes them, failed Records, unresolved References |
| `list_chunks` | The chunks of a chunk file Entry (`path`) as `p4kx chunks list` shows them: index, type, type ID, known, version, chunk ID, byte order, offset and size; `type` (a name or `0x` ID) narrows it. No chunk data is returned |
| `get_model_info` | A model Entry (`path`) summarised as `p4kx model info --json`: geometry, material library and IDs, levels of detail, and the number of materials, nodes, meshes, bones, animations and chunks |
| `list_model_items` | One `section` of a model Entry, paged: `materials`, `nodes`, `meshes`, `bones`, `animations`, `unread_animations` or `chunks`, each item shaped as in `p4kx model info --json` |
| `search_audio_triggers` | The audio triggers whose name or Wwise event names match `search` (a substring or a glob), as `p4kx wwise events`: events, the soundbanks holding them, why a trigger leads to none, and, with `entities` above 0 (the default is 0, because the lookup reads every Entity), the Entities naming it; complete event lists, names and Entity identifiers share the existing 256 KiB response budget, with explicit refusal of an item that cannot fit first Per-field origins identify the matched ATL names, joined soundbanks and inspected Entity Records. Incomplete search evidence is marked when a complete inventory does not fit. |
| `get_entity_sounds` | The audio triggers an Entity (`entity`: GUID, record path or class name) names, each with its ATL definition, events and soundbanks, as `p4kx entity audio`; complete event lists, original field origins and their shared source inventory count toward the response budget. When the complete search evidence does not fit, the page retains a search witness and marks that search evidence incomplete |
| `resolve_audio_trigger` | The sound variants reached for a trigger (`trigger`, `lang`, `fallback_lang`), with soundbank, WEM ID, source kind, location and object path. Optional `max_visits` limits the same traversal work as `--max-visits` and must match across pages. Broken links appear on the first page, including any visit-budget cutoff. `truncated_by_limits` reports the cutoff on every page and counts cover the variants reached. The response budget includes original field evidence for ATL, HIRC paths, failed targets and selected WEM metadata. Large result sets can carry explicitly incomplete aggregate witnesses. Oversized individual results are refused. |
| `list_soundbank_wems` | The WEMs a soundbank (`soundbank`) embeds, paged, as `p4kx bnk list`: ID, size, codec, channels, sample rate, frames, duration, prefetch. No audio |
| `list_soundbank_objects` | The `HIRC` objects of a soundbank (`soundbank`) in bank order, paged with a cursor, as `p4kx bnk objects --json` lists them: type, ID, parent, children, how far the reader decodes the object, and the fields of sounds, actions, containers, ActorMixers and music objects. Type-specific source fields, including Play Action properties, standalone State and version-154 bus routing and ducking, and shared version-154 node fields carry per-value receipts within the whole-object response budget. `type` (as `p4kx bnk objects --type`) and `id` narrow it; `matched` counts the objects that pass, `total` and `layouts` the whole bank. Objects the reader does not decode are listed and counted. No audio |
| `get_wem_info` | One WEM by `wem_id` or loose Entry `path`: every indexed place that holds it and, from the first complete candidate that parses, its codec, channels, sample rate, duration and loop; the search is independent of location paging. No audio |
| `get_audio_excerpt` | A short decoded excerpt from the first indexed candidate that can decode one WEM (`wem_id` or `path`, `start_seconds`, `duration_seconds`) as an `audio/wav` content block next to its metadata; at most 10 seconds and 1 MiB, see [ADR-0131](adr/0131-the-mcp-audio-excerpt-is-a-bounded-wav-and-the-only-tool-that-returns-audio.md) |
| `image_preview` | A DDS texture (`path`) as one PNG image content block of at most 1 MiB, with its format, size and mip count as structured content: the mip chosen by `mip` or the largest that fits `max_side` (512 by default, at most 2048), a cubemap as a cross or one `face`, an array or volume as a sheet |
| `mtl_summary` | A `.mtl` Entry (`path`), paged by sub-material: name, shader, surface type, flags, colours, opacity, glow, complete admitted texture-slot, shader-parameter and layer lists; retained strings are complete, paging observes the 256 KiB response budget, and an item that cannot fit alone is explicitly refused |
| `entity_loadout` | The default Loadout of an Entity (`entity`: class name, record path or GUID) as a list of ports, parents first: path, depth, source, what the port takes, the Entity attached and for each unresolved port the reason; each Entity states its `issues` and, only when it has any, its `notes` (all admitted undecidable spawn requirements, such as an `assortment_requirement`, as in the CLI JSON); `max_depth` (16 by default, at most 32) and a cursor bound it; the root and each attached Entity on the page carry per-member DataForge identity origins in `fieldOrigins` and `provenance`. Each returned port name identifies its selected Record field or XML attribute. The port's path and depth also use the selected names of its containing ports, even when those ports occur on a different page. The origin reports incomplete evidence when a name's original source cannot be established. The response budget of 256 KiB includes that evidence and explicitly refuses an item that cannot fit first |


For `search_entries`, `fieldOrigins` covers each returned directory field and its original
physical Entry, including repeated paths and ZIP or v2 header facts. Leaf encryption
and the enclosing directory's encryption are separate facts. An encrypted containing
Entry contributes to its decoded child directory, including a zero-match count.
`total` and `next_cursor` use the entire consulted directory independently of the returned page.
A root Archive uses one original directory receipt with half-open admitted path positions,
including an empty range for an empty Archive.


For `list_entries`, a returned folder's path retains the physical Entry that supplies its
spelling. Its `entry_count` refers to the half-open range of descendants in path order.
`total` and `next_cursor` retain the relevant directory range and the folder names actually
compared during lookup. The echoed `folder` value uses the request spelling and, for a
container, its observed prefix. An empty folder selection has a directory receipt and an
empty list of returned items.

For `run_query`, every successful page has a `failed` array. It is empty when the page has
no unreadable Records. `fieldOrigins` addresses the actual JSON columns and list elements. Scalar
payloads, followed Reference slots and selected instances identify their original decoded DCB
positions. The total retains the WHERE inputs actually read, including short-circuit evaluation.
Pages charge provenance to the 256 KiB response budget. A selection survey that cannot fit retains
an original source witness and marks its contributor set incomplete. The referencing lookup
retains actual target Record fields and incoming edges. Edge coordinates are
[sourceRecord, valueOrdinal, targetRecord], with the value position in original canonical
preorder excluding the root. Unread indexed positions keep the selection evidence incomplete.

For `get_record`, `fieldOrigins` follows the exact canonical Record JSON, including reserved or
duplicate field wrappers, nested array elements and Reference members. `dataforgeDecodedBytes`
uses `[start, endExclusive]` within the decoded DCB. Links identify the selecting slot and the
actual target Record or owned instance. Cursor evidence includes the original Record slots
examined for the page budget. Provenance counts toward the 256 KiB response budget.

For `search_records`, `fieldOrigins` addresses the existing Record fields in each returned
row. Record coordinates are the original DCB definition positions. A type name also identifies
the Struct definition selected by that Record. The total and cursor use the original Record
count, path survey and applicable type checks. The survey's index runs are pairs of original
start and end-exclusive definition positions. Provenance is part of the 256 KiB response
budget. When the complete survey cannot fit, the original Record count retains its encryption
proof and the navigation contributor set is marked incomplete. A standalone DCB supplies its
own physical evidence and has unknown P4K encryption.

For `list_structs` and `list_enums`, the same field-origin carrier identifies the original
definition, property and option table positions. Parent, Struct target and Enum target
names retain both the selecting declaration and the selected name. Definition totals and
cursors use the original table count and the names consulted by filtering or sorting.
The page budget includes provenance and a declaration that cannot fit is explicitly refused.

For `list_model_items` with `section: "materials"`, `fieldOrigins` addresses material values
at page-local positions while retaining original library and XML positions in `provenance`.
The selected model contributes its material-library selector. The library contributes the
decoded values and the declared material count. The page includes only source uses needed for
the emitted values, count and cursor, and provenance counts toward the response budget.

For `list_model_items` with `section: "bones"`, `fieldOrigins` addresses the returned bone fields,
including each rotation and translation component. `cryEngineSkeleton` coordinates on a bone
field are `[chunkOrdinal, boneOrdinal, start, endExclusive]` in the original decoded model Entry.
The model's primary skeleton supplies the bone list and its stored poses. The chunk-table
selector records the exact type-word prefix examined for that skeleton. A `CrCh` bone list is
empty under the selected reader layout. Provenance counts toward the existing response budget,
and the cursor resumes after the last returned bone.

For `list_model_items` with `section: "nodes"`, `fieldOrigins` addresses the returned node fields
and matrix, scale and property members. The recorded byte ranges locate the original IVO fields
or the versioned `CrCh` node words, including the resolved parent ID and the transposed matrix
cells. The parser's default selectors account for identity matrices and the synthetic root.
The generated root name also uses the selected model's directory path. The same response budget
and cursor apply to node pages.

For `list_model_items` with `section: "meshes"`, submesh field origins use the
returned mesh and submesh positions. The source ranges identify the original
IVO material ID and index-count words in the selected geometry Entry. The mesh's
`triangles` origin identifies all original count words for its retained submeshes when
they cover the emitted index list. Its contributor set remains incomplete because it
depends on geometry and submesh selection. The rebuilt `first_index` and fields
with unproved inputs use the unknown marker. Provenance
counts toward the response budget, and the cursor resumes after the last returned mesh.

For `get_model_info`, `fieldOrigins` addresses summary values and `provenance`
resolves their source references. `model-submesh-words` records the exact retained IVO
`indexCount` and `materialId` words as
`[chunkOrdinal, firstStart, firstEndExclusive, stride, count]`. A run describes
`count` half-open ranges with both endpoints advanced by `stride` per
occurrence. Runs preserve gaps and physical Entry boundaries. The generated
CrCh material ID records its original format selector. CrCh LOD counts record
the primitive selector and original count words from the physics chunks that
supplied emitted meshes. Mesh and LOD selection
can leave these origin sets incomplete. A loaded material library contributes
its original Entry to `counts.materials`, `library.single`,
`library.default_palette` and the decoded fields in `library.authored`.
The 256 KiB response limit includes the full evidence. A summary that exceeds
the limit returns a size error.

For `list_model_items` with `section: "chunks"`, field origins for `type_id`,
`type`, `index`, `file` and `usage` use the returned row position. The original type word and container
signature identify the name or null. The original row count and table offset identify
the per-file ordinal. These facts come from the Archive Entry that supplies the chunk,
including geometry companions. File role evidence identifies the original Entry lookup and
table header, including the primary Entry path used to derive a companion lookup. The usage
marker identifies the chunk kind and container selectors and carries an incomplete contributor
set. A row with an unbound file uses the unknown marker. The total, cursor and
`get_model_info` chunk count cite the original table header of each admitted file, including
readable companions that declare zero rows. These counts carry incomplete file-selection
evidence. An item page aggregates the origins of its returned chunk rows. An empty page
uses the observed table-count inputs that bound its range.

For `list_model_items` with `section: "animations"`, each row has source and encryption
markers for its values. CAF names use the selected directory path. DBA names use the original
database name bytes. Timing and counts use the admitted chunk and controller records.
The duration also identifies the original encoded frame if it extends past the stored end.
The bound track count includes the selected skeleton's controller IDs. The item collection
aggregates the returned rows. The total and cursor use the original database count and clip
admission flags actually evaluated, including flags that exclude an additive clip. A readable
empty database contributes its authored zero count. Unread files and databases with only failed
clips appear in the unread list.
Each `clipFlags` range is `[chunkOrdinal, firstClipOrdinal, start, endExclusive, stride, count]`.
When the full navigation evidence cannot fit in the existing response budget, the total and
cursor report incomplete provenance and retain a proved encrypted contribution when one exists.
The cursor resumes after the last returned animation.

For `list_model_items` with `section: "unread_animations"`, the source field uses the
selected Entry's directory path. CAF names use the same path. DBA names use the original
name bytes, including names of clips whose tracks failed to decode. The additive reason
identifies the evaluated flag word. Decode and read error reasons and navigation have
incomplete origins. The provenance counts toward the response budget.

For `mtl_summary`, `fieldOrigins` addresses the fields of the returned page, including each
admitted texture, parameter and layer. `materialXmlElement` locations are zero-based element
child ordinals from the original XML root. `materialXmlAttribute` appends the original attribute
ordinal. The selected Entry supplies the material values and authored references. Its directory
path uses the names in its actual containing Archive chain. Source-use IDs resolve within that
response's `provenance` inventory. Provenance is part of the 256 KiB response budget, and the
cursor resumes after the last returned material.

For `list_chunks`, `fieldOrigins` uses JSON Pointers such as
`/structuredContent/chunks/0/offset` into the current response. Its `provenance` records the
original table ordinal and the half-open byte range in the decoded Entry. Filtered totals and
pagination use the type column with coordinates `[firstStart, firstEndExclusive, stride, count]`.
The Entry name uses directory metadata, which has a
separate encryption marker from the chunk table. Provenance counts toward the response budget.
The cursor resumes after the last returned row.

For `image_preview`, `fieldOrigins` uses JSON Pointers into the complete MCP tool result. For example,
`/structuredContent/texture_width` addresses the decoded header width and `/content/1/data` addresses
the unchanged PNG image block. Each origin gives the encryption marker, actual use references and
contributor completeness. The `provenance` inventory identifies the original Entries and their
containing Entries. DDS header uses carry `ddsHeader` coordinates `[offset, length]`. DDS mip uses
carry `ddsMipPayload` coordinates `[level, offset, length, stride, count]` for the exact decoded Entry
byte spans. A single selected cubemap face contributes only its own color and alpha mip bytes.
Offsets are relative to the uncompressed Entry. Stored path lookups use Archive directory metadata.

For `get_audio_excerpt`, `fieldOrigins` addresses the structured metadata and the WAV data at
`/content/1/data`. A PCM excerpt identifies the retained samples by their original half-open byte
range in the decoded WEM. Other decoders identify the selected encoded data chunk.
Embedded WEM coordinates begin with the ID, DATA-relative offset and size of the selected media
in the original soundbank. The WAV bytes and existing playback-window fields keep their format.

For `list_soundbank_wems`, `fieldOrigins` addresses the bank fields, returned WEM metadata and
page navigation. The bank path uses Archive directory metadata. The version and bank ID identify
the original BKHD words. WEM IDs and sizes identify their original DIDX words, and the WEM parser
uses refer to the selected DATA range followed by WEM-relative coordinates. Prefetch and plug-in
results retain the original controls for their disposition. When a malformed WEM prevents exact
field coordinates, its source and the missing coordinates are reported. Origin records count toward
the response budget. The cursor continues at the first unreturned WEM.

For `list_soundbank_objects`, `fieldOrigins` addresses the bank fields, counts, page navigation
and returned HIRC object fields. The bank version and ID cite the original BKHD words.
HIRC membership and filters cite the admitted section and the original version-aware type and ID
scans. Returned object IDs, type codes, and Event action IDs cite their decoded soundbank
byte ranges. The existing nested source fields retain their type-specific receipts. Legacy
values whose decoder does not supply exact field coordinates report incomplete contributor
sets. The page budget includes both the object data and provenance. The cursor resumes at the
first matching object outside the returned page.

For `get_wem_info`, the origins of `locations` describe the individual indexed locations. The
codec, channel count and other decoded fields identify the WEM that supplied their values. The
tool keeps the same preferred description across location pages, and the page budget includes
the origin records. A listed location outside that source does not contribute to a decoded field.
For a WEM ID lookup, the location count and page navigation carry unknown aggregate origin when
the audio index has no complete membership receipt. Individual location fields can still cite
their directory metadata or the indexed DIDX words.

For `read_entry_text`, `fieldOrigins` identifies the inputs of each result field. UTF-8 pages keep
their original decoded Entry byte range after the byte order mark and character alignment.
UTF-16 and CryXml use the original converter input, while result offsets count UTF-8 bytes.
CryXml pages also identify the original node or attribute fields intersecting the returned text.

For `read_entry_bytes`, each `fieldOrigins` key addresses the complete MCP tool result.
The `archiveEntryDecodedBytes` coordinates on `/structuredContent/data` give the half-open
byte range `[start, endExclusive)` before base64 encoding. The path and Entry size use Archive
directory metadata, including the origin of enclosing containers. A page at EOF has no payload use.

`list_entries`, `search_entries` (with `container`), `read_entry_text`, `read_entry_bytes`,
`image_preview` and `mtl_summary` open socpak containers with `::`: `outer.socpak::inner.socpak::path`
reads an Entry of a container inside a container, and `outer.socpak::` lists a container's top level
([ADR-0129](adr/0129-container-paths-in-mcp-tools-join-containers-with-a-double-colon.md)).
The paths a listing returns carry their containers and work as they are in the other tools.

Every tool except `list_channels` takes `archive`: a Channel name such as `LIVE` (ignoring case)
or the absolute path of a `.p4k` file on a local drive; the DataForge tools (`get_record`,
`search_records`, `list_structs`, `list_enums`, `run_query`) also take a `.dcb` DataForge file
such as `Game2.dcb` (ADR-0249). UNC, device, relative and `..` paths, a
`:` after the drive (an alternate data stream) and a path that resolves to a network drive or
device are refused. Without it the tools use the Archive given with `--archive` when the server
was started. Opened Archives stay open between calls and are opened again when their file
changes. Listings page: `limit` sets the page size (100 by default, at most 1000), and a result
with `next_cursor` has a next page that `cursor` asks for; a cursor only continues the listing
that returned it, on the same version of the Archive. The DataForge tools read the Archive's DataForge once, keep it
open with its indexes while the Archive stays open, and hold at most 256 KiB of items in one result:
a larger page ends early with `next_cursor`, and a single Record or row larger than that is an
error. `list_entries` lists folders as
[ADR-0023](adr/0023-entry-folders-fold-case-and-separators.md) defines them. `--config-dir`, `--launcher-dir` and
`--default-library` (or `P4KX_CONFIG_DIR`, `P4KX_LAUNCHER_DIR`, `P4KX_DEFAULT_LIBRARY`) work as
for `p4kx channels`.

The server reads encrypted Entries with the Archive key from its `--key <hex>` option, the
`P4KX_ARCHIVE_KEY` variable of its configuration or the key stored with `p4kx key set` or in the
window, in that order; the stored key is read on each call, so one stored while the server runs
applies to the next call. A tool that reads an encrypted Entry without a key fails with an error
that says how to give it. A tool that works around the gap and returns a result without the
Entries it could not read adds a text block that says how many and how to give the key, and sets
`_meta.archive_key` (`missing` or `wrong`) and `_meta.encrypted_entries_unread` on the result. With
a key set, a result of a tool that read an Archive carries `_meta.archive_key` `given` and no text.
Physical Entries are identified by their directory position and complete containing Entry chain.
Identical paths at different positions count separately; one Entry encountered under both a missing
and a wrong key contributes once to the distinct total.
The count is of the distinct Entries asked for while that call ran, so it does not repeat an
earlier call's; a call running at the same time on the same Archive counts into it too. A result
the server keeps across calls (the audio index, the Loadout trees) remembers how the key served
its build: a call that reuses it reports that, so it says the same as the call that built it, and
such a result built with encrypted Entries unread is built again on next use once the Archive has
another key. `--key-file` (or `P4KX_KEY_FILE`) names another file for the stored key.

The MSI installs `p4kx-mcp.exe` next to `p4kx.exe` in
`%LOCALAPPDATA%\Programs\P4KX`, and the portable ZIP holds it too. Add it to the AI
client with its full path. Claude Code:

```powershell
claude mcp add p4kx -- "$env:LOCALAPPDATA\Programs\P4KX\p4kx-mcp.exe" --archive LIVE
```

Claude Desktop and other clients that read an `mcpServers` file, with `<user>` your Windows user
name:

```json
{
  "mcpServers": {
    "p4kx": {
      "command": "C:\\Users\\<user>\\AppData\\Local\\Programs\\P4KX\\p4kx-mcp.exe",
      "args": ["--archive", "LIVE"]
    }
  }
}
```

On macOS, set the MCP client command to `/Applications/P4KX.app/Contents/MacOS/p4kx-mcp` or the
corresponding path inside the installed app bundle. The arguments are the same as on Windows.

## Related documents

- [README](../README.md): what P4KX is, install, quick start.
- [user-help.md](user-help.md): using the window.
- [CONTRIBUTING.md](../CONTRIBUTING.md): building, testing and the real-Archive suite.
