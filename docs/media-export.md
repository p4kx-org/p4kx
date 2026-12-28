# Versioned media export

Providers can write unknown-length encoded output through `MediaWriter::converted_artifact`.
Its callback receives only a bounded protected `Write` sink; every actual output byte shares
the generation's `output_bytes` budget. `ArtifactExtension` accepts a lower-case ASCII
alphanumeric suffix without a dot, bounded by the existing portable filename limit together
with the SHA-256 name. Returned paths are `chunks/<sha256>.<extension>`; an `Artifact` is
returned only after verified placement, manifest admission and converted-output accounting.
Repeated content still charges actual writes and records a converted skip when its exact
output already exists. Typed chunks remain converted outputs; retained metadata chunks do not.
Any sink failure is sticky even when the encoder ignores it. Independent encoder, output,
post-operation source-check and cleanup failures retain their typed causes. A checkpoint
observes cancellation and Archive changes before and after actual output I/O; the operation
does not claim an adversarial immutable snapshot or an encoder processing/memory bound.

`p4kx media export ARCHIVE --out DIR` writes a versioned, streaming media export. Its format is
`p4kx-media`, `format_version: "1.0"`; catalog schema versions do not apply.

```powershell
p4kx media export 'D:\Games\StarCitizen\PTU\Data.p4k' --out 'D:\Exports\media' --kind archive
p4kx media export 'D:\Games\StarCitizen\PTU\Data.p4k' --out 'D:\Exports\selected' --kind audio --filter '*.wem'
p4kx media schema
p4kx media schema --record
p4kx media schema --reference
p4kx media schema --source
```

Repeat `--kind` for an explicit selection. The known names are `archive`, `model`, `material`,
`texture`, `shader`, `animation`, `animation-definition`, `audio` and `audio-control`. Omission
selects every registered provider. The built-in providers are `archive`, `shader`, `material`, `texture`, `model`,
`animation`, `animation-definition`, `audio` and `audio-control`. An explicitly requested kind without an available provider returns a typed
capability failure and a non-zero exit status, even when the selection is empty.

`--kind shader` exports nested `.ext` declarations and ordered Property fields, with exact raw
source ranges and lossless mask strings. Selected `.cfib`, `.cfxb` and `.shcb` caches are inventoried
with explicitly unsupported semantic decoding. Material-to-definition links are separate work;
the provider does not compile or execute shaders. [Shader projection](media-shader-backend.md)
defines its precise typed fields, statuses and counting units.

`--kind material` exports standalone/unused .mtl libraries, original material-set roots,
ordered authored fields, layer/texture references and existing interpreted surfaces without
geometry conversion. [Material source metadata](media-material-metadata.md) defines raw
preservation, physical candidate resolution, bounds and the separate target-readability contract.

`--kind texture` emits a `texture.dds-header` row for each selected colour or alpha DDS
header. The payload shares `texture info --json`'s `source_metadata` fields and adds
the declared header role, available image decoder and expected split count when the stored
length and topology establish it. The fields retain exact original header byte ranges or
Entry directory metadata in the common field-origin receipts. A malformed header produces
a diagnosed row in diagnostic output. Structurally readable words survive normalization
failure. Raw source preservation includes selected split parts.

`texture info --json` exposes the same DDS metadata for the selected header and any readable
alpha header, with field-addressed origins and a physical source-use inventory. Standalone DDS
files retain an observed file binding when available. Original P4K encryption is unknown for
standalone input.

Each selected physical header owns one family graph. `texture.dds-member` identifies every
directory candidate by its original Entry index, with its role, declared size, selection
and key availability. Duplicate paths and unproved raw paths remain separate occurrences.
`texture.dds-expected-part` reports the mip, expected size and physical-match disposition
for each split number established by that header's topology. Missing or mismatched parts
remain explicit. A matching size describes the directory declaration. `texture.dds-family`
records directory completeness and whether all matched path spellings were lossless.
The graph reads the owning Archive directory.

`--texture-mip <MIP>` requests zero-based mip conversion. The default exports texture metadata
and retains selected originals. With a mip requested, `texture.dds-conversion` reports the
outcome for the selected physical header. Each `texture.dds-image` row identifies the exact
layer, face and slice, source and output dimensions, shared image suffix, channel treatment,
and verified PNG or OpenEXR digest. The placement distinguishes a newly written artifact
from an identical artifact already placed in this generation. PNG merges the selected DDS
alpha or smoothness tail into the alpha channel when present. High-range sources use linear
floating-point OpenEXR and retain any authored channels of the high-range mip. Per-image
field origins record the exact original surface byte spans. Converted image rows distinguish
the source declaration from the actual RGB encoding in `source_transfer` and `output_transfer`.
For PNG, `png_transform` identifies how DDS samples became the encoded channels. Known RGB
transfer is tagged. A directly selected DDS alpha tail carries no RGB transfer tag.
`alpha_association` comes from the selected DDS header. For BC1, BC2 and BC3,
`alpha_coverage` counts the original in-bounds zero, partial and full alpha samples
of each image. `alpha_transform` records RGB unassociation when PNG colour requires
it. A separate alpha tail supplies output alpha. The header declaration, block counts,
transformation choice and written artifact each carry their own source origins.
Required siblings are read only
when the immediate owning directory proves a unique lossless Entry. An excluded required
sibling remains private while still contributing its source evidence.

For installed texture verification, set `P4KX_DATA_P4K` and run
`cargo test --release -p p4kx-media --test real_archive texture_headers_and_stratified_media_outputs_match_original_reads -- --ignored`.
Repeat with the LIVE and PTU installations. The test inventories all root DDS header Entries,
verifies the selected families against their original stored payload checks, and compares the
private replay’s Media images byte for byte with ordinary conversion from the installed source.
Set `P4KX_TEXTURE_ORIGINAL_ROOT=1` to also compare one selection directly through the original
root Media export. That option reads and hashes the complete installed Archive.

`--kind model` inventories selected CGF, CGA, CHR and SKIN files and their geometry companion
formats. Each `model-entry` row describes the original container and chunk table. Each
`model-chunk` row preserves the original physical slot, chunk type, version, byte order,
declared ID when present and range within the retained decoded Entry. The IVO range reaches the
next physical boundary and can include padding. Unknown chunk types retain their exact words
and payloads. The chunk rows reference the same hashed raw file as the Entry. Their ranges
do not carry separate digests.

The optional `semantic_record` gives the namespace of the typed disposition row for
the same physical source and chunk ordinal. Follow it to distinguish measured,
unsupported, unmeasured and malformed layouts. Unknown types and recognized types
without a semantic reader omit it. The raw directory classification in `projection`
remains `known-opaque` or `unknown-type`. Actual conversion use depends on the
selected model and LOD. The consumer-side `p4kx model info --json` reports that
context's `read`, `skipped` and `unknown` usage from the model it read.

The provider reads the original header and table from retained bytes and charges the validated
row count to the common metadata work budget before allocating the table. A malformed table
is diagnosed in diagnostic output with its original Entry bytes.

`model-companion` rows link a base model to physical geometry and LOD sibling candidates in
its immediately owning Archive. Original observed path spelling wins over a derived candidate
name. A model announcing a geometry companion can report its absence. An observed LOD sibling
can likewise supply the lookup name for its missing counterpart. Each lookup reports its
selected, unselected, missing, ambiguous or unavailable state. A resolved identity establishes
the directory match. Target payload reads and semantic use are separate.

`model-material-library` rows retain original material-name declarations in measured IVO
and CrCh chunk layouts. The source chunk ordinal and token range identify the original bytes
in the hashed Model Entry. The `primary_model_reader_selector` flag identifies the original
selector chosen by the conversion reader. Other occurrences, empty names, non-UTF-8 names
and unsupported CrCh versions each retain their own disposition.

A named material declaration provides a physical reference in the immediately owning Archive.
An admitted bare name tries the model folder, then `Data` after a complete absence there.
Rooted and multi-component references use the applicable virtual Data path. Duplicate matches
remain ambiguous. The model provider reports physical targets even when the material provider
is unselected, and never reads target material contents to resolve these references. The
material provider owns the separate library payload and its status.

For a bounded installed check, set `P4KX_DATA_P4K` and optionally
`P4KX_DATA_P4K_B`, then run
`cargo test --release -p p4kx-media --test real_archive installed_model_material_references_match_original_paths_and_field_origins -- --ignored --nocapture`.
The test probes at most 96 decoded Entries per family and reads at most 512 KiB per
Entry. It seeks one packed model and one CDF with a verified authored reference.
The original archive reader verifies each selected payload. A private replay keeps
the original file paths, source bytes, encryption state and proved target identities
while substituting unread target payloads. The normal Media export is compared with
the original independently parsed names, paths and per-field coordinates. Only
aggregate counts and failure stages leave the test. A bounded miss does not establish
absence from the installed Archive. The test does not hash or export the full Archive.

The original decimal LOD suffix survives even when it exceeds the numeric range. The
`canonical_reader_candidate` flag describes whether the existing model reader would
construct that name under its supported naming and LOD range. Additional discovered siblings
remain visible. The directory is indexed once per owning Archive and uses the shared metadata
work and reference budgets.

The model provider also reads selected CDF Entries. A `model-character-definition` row
identifies the authored XML encoding and root, and retains valid alternate roots as opaque.
A malformed document or repaired binary strings are recorded in a partial diagnostic export.
A `model-character-skeleton` row uses the zero-based root child index of each Model
declaration. A `model-character-attachment` row uses the zero-based root child index of its
AttachmentList and the zero-based child index within that list. Nonattachment siblings still
count toward the index. The records share the CDF Entry's retained raw data.

Skeleton File and attachment Binding keep the exact authored path and the owning Archive's
candidate identities. The lookup uses the existing Data-prefixed path convention and falls back
to the exact relative path after a complete miss. Absent attributes, authored empty or invalid
paths, missing targets, duplicate targets and unselected physical targets stay distinguishable.
The directory lookup establishes each reference from metadata. Join it to model collision or
skeleton facts by the root Archive and physical Entry identity.

An authored attachment Material attribute also has a `material_reference` alongside its
unchanged original spelling. A mapped sibling lookup requires Binding to identify one physical
model Entry, including when that Entry is outside the current selection. The material lookup
uses the bound model's folder and only falls back to Data after complete sibling absence.
If the required Binding scope is unavailable or ambiguous, the material reference is unavailable.
A material request without a sibling lookup uses its virtual Data path independently.
This establishes only authored references and directory identity. Both target payloads may
remain unread and neither claims that an attachment was used during assembly.

Bone attachments carry the authored bone name, material override, relative position in metres
and relative quaternion in WXYZ order. Authored `Position` and `Rotation` appear as
`model_position` and `model_rotation_wxyz`, with the same units and order in the model frame.
Malformed values retain their original spelling and have a null decoded value. Nonbone
attachments retain their source strings without decoding them. Each field retains its original
text attribute span or CryXml node and attribute table coordinates and its source encryption state.

The optional `rig_placement` on a `CA_BONE` attachment connects the authored offsets to the
declared rig. Its `rig` reference keeps the original Model File spelling and the resolution
in the immediately owning Archive directory. It is independent of the attachment's geometry
Binding. A unique selected Model Entry supplies the preferred skeleton chunk. The loader uses
the retained Entry and the existing Media work and byte budgets. Skeleton selection prefers
the first `CompiledBones2` chunk, then the first `CompiledBones` chunk if no `CompiledBones2`
exists. `skeleton_chunk` and `bone_ordinals` identify the original table positions. Bone names
match ignoring ASCII case, and multiple matching bones retain their ordinals in source order.

`disposition` distinguishes declaration and archive lookup results, unavailable or unsupported
rigs, missing or ambiguous bones, unavailable bind frames and invalid authored offsets.
A `bound` result includes `rig_from_attachment`, a row-major 3 × 4 affine in the declared
rig's Z-up space with translation in metres. Each authored relative component takes precedence
over its model-space counterpart. Relative components use the bone's bind pose. A missing
component defaults to zero translation or identity orientation in the bone frame when both
model-space attributes are absent, or in the model frame otherwise. Other dispositions leave
the matrix null. An unselected rig retains its physical directory identity.

Placement field origins cite the selected CDF transform attributes and the rig selection.
When the projected frame uses the bone pose it cites each original relative pose on the
parent route, with its chunk and bone ordinal and half-open decoded byte range. The encryption
marker reflects the contributing CDF and rig inputs.

The model provider reads vehicle physics-grid declarations when the physical DataForge Entry
is selected. It uses the Archive's preferred DataForge Entry and the authored
`Components[VehicleComponentParams].physicsGrid.physicsProxy.path` field. The vehicle-grid
record indices identify the original Record and the original slot in its complete Components
array. Repeated declarations remain separate even when they use the same target.

The record keeps the physical DataForge owner, original Record GUID and filename when readable,
and each exact authored path with the owning Archive's target-resolution state. Empty paths,
missing targets, ambiguous matches and unselected physical targets remain distinct. Only a unique selected
Model target contributes bytes to the collision inventory. The reader uses the existing retained
payload and the caller's work and byte budgets. Unselected, missing, ambiguous and unavailable
targets retain their separate outcomes and have no shape links.

The grid row's `collision_state` describes that inventory. `model-vehicle-grid-collision-table`
rows append the original collision chunk ordinal to the Record and Components indices and link
to the canonical `model-physics-table`. Such a table can be unreadable or a version the reader
does not support. `model-vehicle-grid-collision-slot` rows append the original slot ordinal and
link to the canonical `model-physics-slot` and `model-physics-frame` for the same target. To
follow either link, use the grid row's resolved target Entry and the link's subresource key.
Repeated grid declarations point to shared original geometry and frames. A proven NMC affine
is in the proxy model's frame, with scale and parent composition preserved. The model-to-vehicle
placement has an explicit `unavailable` state because the authored path supplies no such
transform. Whole-object or unresolved slot frames keep their canonical dispositions.

Original DCB byte and selector coordinates and the exact target chunk and slot words carry
their source encryption markers. A record can remain diagnostic while readable sibling
declarations are retained.

IVO Skin and Skin2 chunks at version 0x900 emit a positioned model mesh inventory.
A `model-mesh` row records the authored counts and the two original bounding boxes. Each box
contains the min and max XYZ triples as unsigned binary32 words. A `model-mesh-stream` row
uses the chunk and physical stream ordinals. It preserves the tag, stride, count basis,
and half-open intervals for payload and available alignment padding in the decoded Entry.
The known index tag takes the mesh index count. Other stream extents use the vertex count
under the IVO stream walk. Unclassified trailing bytes have an opaque disposition and a
retained interval. A truncated recognised stream or unreadable header has a partial diagnostic.

Float-position streams store XYZ directly. For quantised positions, the model reader
decodes signed little-endian 16-bit words per axis as
``(word / 32767) × max((max - min) / 2, 1) + midpoint(min, max)``.
The normal standalone read selects the scaling box. SOC placements can specify the model box.
Both exported boxes are stored facts. See [mesh bounding boxes](mesh-bounding-boxes.md).

A `model-mesh-submesh` row uses the chunk and physical submesh ordinals. It identifies the
original material and node or skin-zone IDs, first index, count, and vertex page base.
For a `stored-indices` mapping, read little-endian unsigned index words of the indicated
stride from the retained interval and add the page base to find source-stream vertex
ordinals. Those ordinals identify source vertices before any renderer grouping or
deduplication. Missing, ambiguous or invalid inputs have their own mapping dispositions.
All records use the original model's raw artifact and each field carries its source evidence.

<a id="ivo-table-offsets"></a>

IVO NodeMeshCombo v0x900 stores the first companion matrix at byte 32 or 64 and
the local matrix 48 bytes later. Both layouts advance 208 bytes per node. CompiledBones
v0x901 has the same optional 32-byte block before its records. Neither version number
alone distinguishes the two starts. The shorter layout requires all declared tables
to fit with fewer than 32 bytes left over. Each name slot needs a NUL terminator,
at least one name must be nonempty, and remaining name bytes must be zero.
Non-whitespace ASCII controls disqualify a name.

CompiledBones requires both pose arrays. If the longer layout cannot hold them,
bytes inside a pose that resemble a second name table do not affect selection.
NodeMeshCombo permits a clipped property table, so plausible names at both offsets
keep the longer layout. At the longer offset the last name may lack its final NUL
if a separator precedes it. A single run of property text gives no such evidence.
Short tables with truncated properties or at least 32 trailing
bytes cannot be identified reliably. Damage that itself forms a valid shorter layout
is indistinguishable from that layout. Invalid parents do not trigger a second
interpretation. Synthetic fixtures cover both starts and their physical field ranges.

Measured IVO NodeMeshCombo v0x900 chunks emit a `model-node-table` row and use the chunk
and physical node ordinals for `model-node` rows. Nodes retain the stored identifier,
packed parent and geometry type words, both 3×4 matrix bit patterns, and the three scale
words. Helper classification uses the same geometry types as the model reader. These
are the stored words before model defaults, parent resolution or coordinate conversion.

Name rows distinguish an absent name slot, a zero-length slot, and invalid UTF-8. They
retain the whole slot's range and NUL termination along with a UTF-8 first line for
display. A `model-node-property` row adds the physical line ordinal, preserving duplicate,
empty and unparsed lines. It exposes trimmed key and value projections when a line
has an assignment and keeps the exact original range, including any carriage return.
`model-node-material-index` rows retain the physical order and unsigned word of each
material index. All intervals refer to decoded bytes of the retained physical Entry.
The source evidence addresses individual matrix and scale words and parsed property
values. Unsupported versions keep the original bytes with an explicit disposition.
A truncated property table has a partial diagnostic and retains readable rows.

Measured IVO LodDistances chunks emit one `model-lod-distance-words` row per physical
chunk. The v0x900 layout with a 48-byte inferred range carries twelve ordered original
little-endian words. Each word has its unsigned bits and, when finite, its binary32
interpretation. The projection keeps the complete range, including trailing words. It
assigns no switch thresholds, distance units or companion levels to individual words.
Other versions and extents keep their original bytes and an explicit opaque disposition.

IVO StatObjPhysics table version 0x900 additionally emits `model-physics-table` and
`model-physics-slot` rows. The chunk ordinal locates the table. A second ordinal locates each
slot, including duplicate packed keys and the whole-object sentinel. Declared and available
ranges refer to the same retained model Entry. Unsupported versions, damage, signed-distance
fields and unfamiliar markers or shape selectors keep their bytes with explicit dispositions.
Malformed or truncated collision data produces partial diagnostic rows and keeps readable
siblings in that diagnostic generation.

IVO skeleton chunks expose one model-skeleton-chunk row per original CompiledBones2
(version 0x900) or CompiledBones (version 0x901) occurrence, including unsupported
versions and malformed data. Each admitted model-skeleton-bone row uses the
physical chunk and original bone ordinals. It carries the authored name with a
UTF-8 repair indicator, controller ID, parent and optional driven node, and the
stored relative and model-space bind poses as XYZW quaternions and Z-up metres.
Each rotation and translation component in the source receipt addresses its own
four-byte span. The pose and vector fields retain their full original spans.

Model collision Media additionally retains each supported NodeMeshCombo row, including helper
nodes and nodes with no rendered mesh. The `model-physics-node` record carries its original
chunk and physical row positions, the separate stored ID, parent and geometry words, both
matrix fields and scale as exact binary32 words. The packed collision key names the physical
row ordinal. It is independent of the stored node ID.

Each collision slot has a `model-physics-frame` sidecar at the same chunk and slot positions.
Valid node chains have local and entity 3-by-4 row-major affine matrices in CryEngine Z-up
metres. Scale is applied along the authored node-local axes before composing the parent chain.
Consumers transform source geometry with the affine, preserving nonuniform scale and shear.
Whole-object keys carry their own explicit disposition without guessing a geometry node.
Absent or ambiguous tables and missing, cyclic, singular or nonfinite routes remain explicit.
The original shape facts and raw bytes stay available for every disposition.
The ignored installed-source witness is
`cargo test -p p4kx-media --test real_archive installed_collision_frames_follow_original_unfiltered_node_words -- --ignored`.

Validated version-2 box, sphere, cylinder and capsule shapes carry original float bits and
finite values. Source-node geometry uses metres and a Z-up frame. A triangle mesh adds
`model-physics-vertex` and `model-physics-triangle` rows keyed by chunk, slot and original element
ordinal. Their fields carry original float words, u16 vertex indices and per-triangle material
bytes. The shared per-field origin receipts identify the exact source bytes. Model material
dependencies and converted geometry have separate coverage.

The installed collision replay checks representative CRC-verified CGF and CGA Entries
against an independent byte reader. It reconciles blob ranges, typed dispositions, vertices
and triangle indices with schema-validated Model Media records in small temporary replay
Archives. Run it separately for each Build with `P4KX_DATA_P4K` and the normal Archive key
configuration.

```powershell
cargo test --locked -p p4kx-media --test real_archive -- model_collision_replay::installed_collision_slots_match_original_bytes_and_model_media_replay --ignored --exact --nocapture
```

`--kind animation` retains CAF, DBA and AIM sources with chunk and clip inventory, original
metadata and controller words, and typed decoded frame and key chunks. The same provider
retains both global animation images and writes the ordered CAF image records.
[Animation source export](media-animation-source.md) describes the layouts and dispositions.

`--kind audio` exports standalone and complete embedded WEM summaries, ordered RIFF chunks,
cue and LIST annotations, physical soundbank sections, original DIDX and HIRC occurrences,
and typed Action and Event fields with immediate origins.
[WEM source metadata](media-audio-metadata.md) and [Soundbank metadata](media-bank-metadata.md)
define the available fields and diagnostic publication.

`--kind audio-control` exports original ATL XML and CryXml syntax, typed control families and
source-scoped reference rows. [ATL audio controls](media-audio-control.md) describes the exact
physical keys, per-field origins and optional Wwise Event links.

The include and exclusion expressions use the existing search Filter syntax. A nested source
can also be matched through `outer.socpak!inner.pak!path`. Excluding a container excludes its
descendants without opening it. A split texture header exclusion also excludes its part Entries.
The pipeline walks physical directory order and traverses `.pak` and `.socpak` containers within
the configured depth and the Archive reader's hard size/depth limits.

Archive Entry rows include `data.metadata` from the shared
[`EntryMetadataInfo` projection](archive-entry-metadata.md#shared-export-representation):
the exact physical metadata owner, raw unsigned16 DOS words and a separate timezone-free
calendar-validity view. Invalid calendar words remain complete raw metadata; they do not
change CRC/SHA or installation/recovery status. Other Archive-layout enrichment remains
outside this timestamp projection.

The Archive provider also emits [source-layout metadata](media-archive-layout.md) for the root and
each traversed nested Archive. Original directory records, signatures, unknown extras and
installation/free tables refer to bounded, verified raw sidecars. These metadata records do not
add physical Entries or claim that an entire Archive file has been retained.

## Files and identities

The root `media-index.json` identifies one complete generation under `generations/<sha256>/`.
That directory holds `<kind>.jsonl` streams, `sources.jsonl`, `artifacts.jsonl`, `raw/<sha256>` payloads and any
`chunks/<sha256>` typed outputs. Artifact references are relative to the index's `artifact_base`.
The artifact manifest itself streams individual artifact names, byte lengths and hashes, so the
index does not collect one entry per source payload in memory.

The independent source inventory has one exact identity and usable raw reference for every
selected retained Entry. Even when every selected domain provider skips an unsupported payload,
this source mapping and its bytes remain available without inventing a successful typed projection.

Actual required inputs outside the include selection may also have retained source rows. These
additional rows do not change normal traversal selection, physical/provider callback order or
`source_entries.written/skipped` meanings. Source-manifest row count therefore need not equal the
normal written tally. Each such RawReference still has actual verified bytes and an artifact-manifest
entry; repeated input use and its later normal visit share one source receipt. Excluded private inputs
have explicit use receipts instead and never gain a retained-source row. Existing source/record and
artifact admission bounds apply to these outputs, including during validated skip.

Every metadata record contains `kind`, `source`, `subresource`, `status`, `data` and `issues`.
`media schema --record` validates built-in payloads within their owned namespaces; custom provider
namespaces retain the generic record data contract. The library's `record_schema()` remains the
generic envelope; `builtin_record_schema()` supplies the fallible built-in composite schema.
Source identity includes the root SHA-256 and ordered physical container and leaf Entry indices.
Duplicate names and duplicate format-specific short IDs retain their original order and distinct
ordinal identities. A display path is the existing reader's exposed path; its separators can
already be normalised. Original non-UTF-8 name bytes are included only where the public API
provides them. The implementation does not label normalised display text as original path bytes.

Providers classify actual domain reference candidates through the same writer interface. Each
reference preserves the exact source path, GUID spelling or namespaced identifier. Signed and
unsigned numeric identifiers record their declared bit width and decimal text, including all 64
bits without assuming JSON consumers can represent them as floating-point numbers. The shared
states are `resolved`, `missing`, `ambiguous`, `not-selected` and `unavailable`. Filter exclusion,
unrequested kinds, absent providers and unread targets retain separate reasons. A resolved target
proves identity, independently of its projected field coverage or retained raw bytes.

Candidate order and duplicate declarations are retained with full container/physical identities.
Only a complete enumeration can prove a missing or unique target. Count or byte limits instead
produce `unavailable`, with observed candidate counts and an explicitly incomplete bounded list;
counts are lower bounds when iteration stops early. Classification performs no Archive path
lookup or additional read. The provider context exposes the retained source and source-bound physical candidate lookup.
`lookup_input` additionally lends a token only for a complete, unique, lossless candidate.
`SourceContext::with_required_input` uses that token through a checked Read/Seek callback under the
same physical source admission, source-byte/work limits, ArchiveWatch and actual cancellation.

Required access does not select the target or create its provider callback. Selected Entry sources
still retain complete usable raw bytes independently of projection. Necessary include-unmatched
inputs may be retained without selection promotion. An individually excluded part of a selected
texture remains readable for Conversion, but receives no own published RawReference. Its receipt
names the measured decoded-payload digest, exact physical identity and an explicit omission reason;
a digest-only receipt does not claim usable raw preservation. Private input bytes are cleaned
before callback return and never enter a published generation. Excluded containers and descendants
remain unopened; excluded texture header families remain unselected.

Retained input payloads are reused; every actual reader pass and Seek consumes shared work, and
actual read bytes consume the source-byte allowance. Reusing a released excluded input requires
another charged materialisation. Input slots are fallible and their simultaneously live count is
bounded by `--max-sources`; this is an input-bookkeeping bound, not image working-memory capacity.
This interface does not add image conversion, an encoded-artifact sink or durable I/O-failure
diagnostics. Source/Extraction I/O remains a typed terminal failure even with `--diagnostic`.

The root SHA-256 covers every byte read from the root Archive file, including when a Filter selects
only a few Entries. It is a computed fingerprint, not a checksum supplied by the game or a
cryptographic identity inferred from timestamps. ArchiveWatch checks source size, modification
time and Build during the operation; it does not provide an immutable snapshot against an
adversarial writer that preserves this metadata.

Raw sidecars retain the exact decrypted and decompressed selected Entry payloads. The writer uses
one exact physical `&Entry` per unique Extraction destination and validates the actual report,
size and hash. A fixed portable staging filename keeps original directory-like or undecodable
source names out of destination selection while retaining their physical identities and bytes.
This uses the shared raw-payload extraction kernel, including verification and write protection.
CRC-32, CRC-32C and SHA-256 declarations retain their algorithms and byte scopes;
`not-available`, `not-performed` and `verified` comparisons are distinct from digest computation.
Selected Entry retention does not claim stored ciphertext or compressed representations.
The Archive provider separately retains established metadata sections, including opaque signatures
and unknown metadata bytes; absent or unavailable declarations are explicit. Unproved gaps outside
those sections do not receive a raw-preservation claim.

## Values, coverage and counting

`complete` records successfully project every field group their provider claims as projected.
Explicitly unsupported groups remain in its capability declaration. `partial` retains useful
data with diagnosed loss; `failed` diagnoses unusable projection. Every issue has a non-empty,
namespaced stable code, source-local location, severity and technical detail. Requested unsupported
providers cannot produce an apparently successful empty stream.

Source floats use `Float32` or `Float64`: a finite `value` and fixed-width hexadecimal `raw_bits`.
Non-finite values have explicit `value: null` and their original bits, including NaN payloads.
The central serializer rejects unwrapped NaN and infinity before publication. Missing, explicit
zero, unknown, inherited and format-default values use separate origins. Typed chunks declare
dtype, byte order, source order, count, first index, exclusive end, available offset basis and
explicit units/coordinate/frame/sample conventions. Unknown offsets remain absent.

The index counts physical Entries once for traversal and retention; excluded subtree descendants
are not guessed or added to observed totals. Each provider separately counts physical Entry
callbacks, metadata/subresource records and actual converted artifacts. Reused content-addressed
converted chunks count as enumerated/skipped; only a newly materialised artifact counts as written.
Root metadata is a record but not an Entry. Raw payload retention is not conversion. Every tally distinguishes enumerated,
written, partial, failed and skipped units; zero and an unavailable provider are not interchangeable.

## Bounds and cancellation

The default synchronous queue holds one source. No complete Archive payload, all animation samples
or archive-wide output list is accumulated in memory. Defaults are deliberately large enough for
real Archives and can be lowered or raised explicitly:

| Option | Default | Scope |
| --- | ---: | --- |
| `--max-root-bytes` | 4 TiB | Entire root file fingerprint |
| `--max-sources` | 10,000,000 | Observed physical Entries, including filtered Entries |
| `--max-source-bytes` | 8 TiB | Retention, container-opening decoded work and actual metadata-read bytes across sources |
| `--max-metadata-work` | 100,000,000 | Shared metadata cursor/read work items across owning sources and providers |
| `--max-entry-bytes` | 8 GiB | One retained payload or opened container |
| `--max-records` | 10,000,000 | All metadata and subresource records |
| `--max-record-bytes` | 1 MiB | One JSONL line or index |
| `--max-chunk-bytes` | 64 MiB | One typed binary chunk or required source chunk read |
| `--max-output-bytes` | 8 TiB | Generation artifact output work; each independent artifact-verification phase uses the same bound; the index uses its separate record bound |
| `--max-container-depth` | 8 | Ordered physical container chain |
| `--max-value-depth` | 128 | JSON value nesting including its envelope; maximum 512 |
| `--max-references` | 10,000,000 | Reference queries across all provider callbacks |
| `--max-reference-candidates` | 128 | Candidate identities retained in one inline reference result; metadata bytes also use the record bound |

Byte and count limits must be positive; depth cannot exceed the reader's hard limit. A selected
container payload and its subsequent container-opening work are charged separately. The artifact
manifest can hold several rows per Entry or provider record, including repeated converted outputs.
Its lines and total size use the record-byte and output-byte limits. Container
decoding also retains the existing 512 MiB chain budget, entry-count and expansion-ratio checks.
Sizes are checked before Extraction or container allocation. Hashing and copy loops check
cancellation and ArchiveWatch between bounded chunks, and reports are checked before continuing.
First Ctrl+C cancels safely; a second uses the CLI's immediate-interruption convention.

The normative `metadata_work` default is 100,000,000. Its default value is omitted canonically
from serialized index limits; a nondefault value is explicit. Omission on read means that same
bound, preserving the generation fingerprint of supported older indexes without the field.

## Publication and recovery

`--conflict skip` keeps an existing complete index after verifying its artifacts. `overwrite`
publishes another complete generation. `if-changed` compares deterministic content generation
SHA-256, including source identity, provider contracts, bounds, counts and artifact hashes, rather
than CRC or file size alone. Existing or newly staged artifacts are verified under the caller's
budgets. Returning an unchanged generation still requires the final cancellation and Archive
change checks. An unrelated or invalid index is refused instead of overwritten as an export.

Normal export refuses an inventory already known to be recovered or truncated before hashing the
entire Archive or retaining payloads. `--diagnostic` explicitly permits retaining an incomplete
generation. Global uncertainty has no invented Entry index or lost-Entry count. A later partial
projection in normal mode also stops without publishing; use `--diagnostic` to retain its report.

The writer stages on the output filesystem, flushes and synchronises artifacts, verifies their
hashes, places an immutable generation and replaces `media-index.json` last. Projection loss writes
`diagnostics/<sha256>/media-index.json` with `complete: false` and `artifact_base: "."` when
`--diagnostic` was requested; it never
replaces a previous complete root index. Fatal failures or cancellation return non-success and
preserve that previous index. The output guard also refuses installation writes and output links.
Windows output paths and their ancestors also refuse junctions and other reparse points; ordinary
input aliases remain supported by the Archive reader. Path checks do not claim protection from an
adversarial process replacing directory entries between filesystem operations.

Writers hold an exclusive OS lock on the persistent `.media.lock` file. Kernel handle lifetime
releases the lock after a crash; do not delete or replace that pathname while a writer can run.
Unreferenced staged or generation directories after an interrupted process do not hide the last
valid root index. Inspect them after all writers stop before removing them. The exporter does
not automatically remove older complete generations.

File synchronisation and same-volume index replacement protect process-level failure on supported
local Windows/Linux filesystems. Linux also synchronises directories. Power-loss guarantees vary
on Windows, network and virtual filesystems; universal transactional durability is not claimed.

## Verification

The synthetic suite injects two independent providers through the public registry and checks
physical duplicates, ordered nested containers, exact raw and chunk bytes, hashes, finite/raw-bit
floats, capability refusal, honest counts, budgets, cancellation, corruption and generation-boundary
failures. A real two-process test verifies exclusion and recovery after a killed writer.

A second fixture uses all nine production providers in one mixed generation.
Two fresh exports validate the Index schema and produce byte-identical Index,
provider streams, manifests, field-origin streams and artifacts. The test
checks the digests, distinct payloads with the same path in different
containers, a compiled shader cache with explicit unsupported decoding, and
the converted texture and audio payloads. An `IfChanged` run retains the
verified generation.

The ignored real-Archive test reads `P4KX_DATA_P4K` and deterministically selects small unencrypted
root Entries, refusing more than 64 Entries or 8 MiB of decoded data. It injects a verification-only
provider through the public registry: the shared service retains the selected raw payloads and the
provider emits no typed records or converted outputs. It excludes container traversal and checks
physical source identities, both manifests, artifact hashes, exact sidecar bytes and schema validity
under ArchiveWatch. Each manifest is bounded to 1 MiB and checked artifacts together to 16 MiB;
the generation's output limit is also 16 MiB. Temporary output is removed after successful
verification. Results expose a static failure category rather than source errors.

The reader still inventories the root directory, traversal examines all physical root Entries, and
the root fingerprint reads the entire Archive. The 8 MiB bound covers retained decoded payloads,
not those root operations. A synthetic regression uses a directory larger than that bound to
distinguish the focused probe from the permanent Archive provider's full-directory metadata reads.
Run the optimised test once for LIVE and again for PTU:

```powershell
$env:P4KX_DATA_P4K = '<absolute installed Data.p4k path>'
$env:TMP = '<absolute verification scratch directory>'
$env:TEMP = $env:TMP
New-Item -ItemType Directory -Force -Path $env:TMP | Out-Null
cargo test --locked --release -p p4kx-media --test real_archive -- `
  selected_real_payloads_match_physical_entries_manifests_and_sidecar_hashes --exact --ignored
```

This verifies foundation raw preservation and accounting through the injectable provider contract.
The permanent Archive provider's default-registry CLI and full-directory metadata projection have
separate synthetic/native checks; this focused probe does not exercise them. Domain providers,
encrypted payloads, nested real containers and full-Archive semantic coverage require their own checks.
No game files or keys are fixtures; source assets and generated real-Archive output must stay private.

## Field origins

Each current generation additionally commits `origin-sources.jsonl`, `origin-uses.jsonl`,
`origin-use-sets.jsonl` and `field-origins.jsonl`. The optional index group `field_origins` identifies their hashes and
the independent capability `p4kx.field-origins/2`. Catalog schema versions do not apply.
The first two files use the original shared PhysicalSource and SourceUseDescription serializers;
they supplement the existing Media `sources.jsonl` and `artifacts.jsonl`.

The field stream addresses every actual JSON node in each emitted record, source row and artifact
row, plus the nullable Build and installation flags projections in the Index.
Record/source/artifact occurrence headers
supply their closed stream kind, contiguous decimal-string ordinal, producer profile and SHA-256
of the original payload line including its newline. The Index Build projection has the separate
hash domain defined below. Field rows carry
absolute escaped RFC 6901 pointers and the immediate shared FieldOrigin:
`containsEncryptedSource`, `sourceUsesRefs` and `sourceSetComplete`. A field may
also carry `sourceUseSetRef`. Its actual contributors are the sorted unique
union of the referenced shared set and the field-local `sourceUsesRefs`.
The immediate marker and completeness describe that union.

The `sets` descriptor in `field_origins` binds `origin-use-sets.jsonl`. A `set` row
carries a contiguous decimal-string `id` and `members` count. Ordered `member`
rows carry a `sourceUseRef` from the same generation's `origin-uses.jsonl`.
An `end` row repeats the set ID. The terminal `eof` stores `sets` and `members`
totals as decimal strings. This format streams membership without a list-sized
record. Explicit end coverage
counts and the terminal EOF preserve row and field multiplicities. Repeated equal artifacts may
share their bytes while retaining different origins for each actual manifest occurrence.

Original observed Entry ownership and encryption proof are retained before optional paths,
declaration details or logical coordinates are copied. Local capture cuts are listed on the
affected field. An opaque use retains its actual source owner, domain, role and known encrypted
witness. A cut cannot turn a known encrypted contributor into an unknown or plain marker or
consume later independent fields' optional-capture allowance. Attempts and untouched reference
targets remain inventory observations and do not taint the contributing field set.

The built-in Archive Entry/layout and decoded Shader profiles map their own data domains.
A shader filename comes from directory metadata; its parsed content comes from the payload.
Containing encrypted Entries influence both domains, while a leaf's own encryption does not
change its directory metadata. Computed intrinsic hash values use their actual bytes,
independently of relationship selectors. Their fixed algorithm and scope labels have no source
inputs. A directory-declared checksum and its interpretation still use directory metadata. Public custom-provider records remain explicitly
`unmigrated`, even if they reuse a built-in kind, capability spelling or namespace.

Shader failure origins distinguish the early directory-size check from a diagnostic formed after
content inspection. The format owner's canonical configuration check also identifies unsupported
reader configuration before UTF-8 or lexical inspection. Its failure and zero-range controls are
independent of content, while filenames retain metadata origins. Actual parsed depth, token and
syntax failures keep their consumed payload contributions. Literal configuration bounds and null
counts do not acquire contributions from unused retained bytes.

Compiled cache inventory uses the `shaderCacheInventory` profile within `field-origins/2`.
The selected physical Entry path contributes to the cache family and inventory count.
Compiled payload decoding remains unsupported. Its decoder status and zero counters have
complete empty contribution sets. Raw digest provenance continues to follow the actual bytes.
The profile adds one vocabulary value with the same occurrence shape and reference rules.
Readers with this vocabulary also accept older `unmigrated` rows. Readers with an older
closed profile vocabulary need the updated vocabulary for new cache inventory rows.

Other RootSource and Index fields, compiled shader-cache semantics and other provider
carriers retain explicitly incomplete or unknown coverage in this slice. A profile name and
per-occurrence coverage are separate from existing payload health and record status.
The field writer walks the already-admitted original JSON line without constructing a JSON value
tree, retains shared address prefixes and immutable contribution sets, and writes one field at a
time. Provenance bytes do not spend or enlarge the original record/source/artifact payload budgets.

Descriptive validation checks each captured use against its physical kind and byte domain,
retained raw declaration words/bytes and ZIP facts where available, and the complete transitive
ancestor state. Known encrypted or unknown outer witnesses cannot disappear through a shortened
leaf ancestor list. Missing optional details retain existing minimal proof; legacy alias text is
not treated as a new physical identity rule. Validation does not restore original input handles.

The existing staged generation and index replacement commit all four receipts atomically.
Reuse checks the receipts, payload-line hashes, exact addresses and ordinals, source/use closure,
coverage totals and EOF. Historical index files without this capability have unknown provenance;
they cannot be reported as a freshly migrated current skip. The consumer's finite metadata
policy is separate from producer admission and never changes the original payload bytes.

### Build declaration origins

A fresh generation emits an `indexBuild` occurrence even when the Archive provider
is unselected. With the Archive provider selected, its root record also addresses
the Build under `/data/build`; the Index carrier uses `/source/build`. Each has its
own immediate field origins. Corresponding fields reuse the same original logical
source-use references.

The closed producer profiles are `archiveBuild` for the Archive-root record and
`indexBuild` for the Index projection. The latter stream has exactly one
occurrence with ordinal `"0"`. Its SHA-256 domain is the compact serialization of
the nullable typed `Index.source.build` value, without a trailing newline.
It does not certify the whole Index or its other metadata. Existing generation
integrity separately binds the committed Index and companion receipts.

| Actual Build value | Addressed nodes |
| --- | --- |
| Object | Six: `/source/build` and its `branch`, `version`, `change_number`, `build_id`, `public_patch` children. |
| Explicit null | One: `/source/build`, without invented children. |

The Archive-root placement uses the same child names below `/data/build`.
The original adjacent manifest supplies `Data.Branch`, `Data.Version`,
`Data.RequestedP4ChangeNum` and `Data.BuildId` in the `build-manifest` logical
namespace. Each value retains its own Payload and JSON interpretation Conversion,
plus the successful `required-shape` Selector. These coordinates name logical
parser facts, not raw byte offsets. The Archive reader defaults `public_patch` to null as an independent
tool value; a supplied value without its own binding remains unknown.

The shared [Build-manifest observation](source-contributions.md#build-manifest-observations)
retains the original completed read and byte count. Its wire source kind is
`file`, with unknown original P4K lineage. Equal bytes, a matching path or a
serialized Build cannot establish that original handle. A private coherence token
only checks an already-bound value. Missing or unreadable manifests retain
Attempted observations without contributing a completed File. Malformed completed
reads retain their parse-outcome Selector and Conversion for the generated null,
without inventing a stored-null Payload.

The Archive-root occurrence can also carry an independent `/data/installation_flags`
cell. An admitted v2 trailer supplies the exact one-byte Payload in the root
Archive directory metadata. The cell cites that original byte range and does not
inherit the Build manifest's lineage or a leaf Entry's encryption. A v1 result
or a value without a matching original binding has unknown origin. The
`archiveBuild` profile and the existing verification of actual field paths also
accept historical occurrences where this cell's origin was unknown.

Every fresh Index includes an `indexInstallationFlags` stream and profile at
ordinal `"0"`, independently of provider selection and Entry filters. It
addresses `/source/installation_flags` and hashes the compact original projection
as a nullable byte without a newline. A bound v2 trailer shares the same original
directory-byte Payload use as the Archive-root record. A null or unbound value
has unknown origin. The verifier requires the actual nullable field and exactly
one addressed node when this scope is declared. Historical scopes without the
receipt leave the flags origin unknown. Media stays at `1.0` and field-origin
transport stays at `p4kx.field-origins/2`. Readers using the earlier closed
stream and profile vocabulary need the new variant to validate this scope.

The Archive-root `/data/size` field and its `/source/size` envelope field use
the same measured byte count from the completed root file read. Both cite the
original `archiveFile` source's `byteLength` use in the file metadata domain.
The contributing use set is complete and whole-file encryption is unknown.
The payload size origin requires the live read binding and its measured value.
An Archive Entry envelope continues to cite its own original uncompressed
size declaration.

The reader verifies this projection's hash, ordinal, full field paths, node count,
single occurrence, completion and EOF against the committed receipts. A declared
`indexBuild` scope requires the actual canonical object/null: missing `build` or
`public_patch`, unknown Build members and a sequence-shaped Build are refused.
Historical receipts without this particular scope retain unknown Build coverage;
a verified historical skip preserves that absence, while regeneration emits the
current carrier. Missing the entire origin capability still follows the existing
historical-generation upgrade rule.

This extends the unreleased `p4kx.field-origins/2` contract. Media stays at
`p4kx-media` `1.0`; the catalog writer for 0.5.0 emits only schema `3`.
The projection uses the existing Index/record bound: its compact nullable Build
bytes are part of the Index base payload. It introduces no additional manifest
input limit or payload-output allowance.

### Animation definition source

`--kind animation-definition` retains selected `.chrparams`, `.animevents`,
`.adb`, `.bspace` and `.comb` entries in their original bytes. Their JSONL rows
give ordered XML elements, declarations, text, comments and processing instructions.
Parent and sibling positions reconstruct the source tree. Text XML positions are
half-open byte ranges. CryXml positions address the original node, attribute or
content slot. Unknown XML remains available with the same coordinates.

File-link rows interpret authored character parameter includes, track and event database paths, Mannequin
sub-database paths, root `AnimDB` tag/fragment definition paths and combined
blend-space references. The XML tag and fragment definition targets are
physical directory edges without a typed target provider. Directory matching is
case-insensitive within the owning Archive and can report every physical match.
The link keeps the original path and the separately normalized lookup path.
Missing, unselected, ambiguous and unsupported paths retain explicit outcomes.
A reference is an edge. Its target contents remain independently selected sources.
Malformed documents are diagnosed with retained original bytes in diagnostic exports.

Use explicit `--kind animation-definition` with `--animation-entity <entity>`
or `--animation-model <entry>` to select definitions from one root Archive
Entity or an exact CDF/CHR Entry. A CDF uses its authored Model File. The scope
selects the associated character parameters, their authored event databases,
and uniquely matched, rooted `$Include` character parameter files. An include
uses the ordered AnimationList of its own file. Each list establishes its own
`#Filepath` directives. Wildcard matches for BSPACE and COMB add physical
definition sources to the scope. Verified COMB files also select uniquely
matched targets of direct `BlendSpaces/BlendSpace@AName` declarations. Each
physical definition remains a single scope member even when referenced more
than once. Explicit exclusions
apply to these dependencies.
The Entity selector uses class, GUID or Record path in the preferred root
DataForge. Explicit exclusions can leave a scope with no selected documents.
An unavailable CDF or parameter payload can prevent a complete scoped index.
The other requested providers
retain their own Entry filters. An Animation-only export with
`--animation-entity` uses the independent clip inventory selection. For selected root-Archive
XML in that inventory, Media measures the verified decoded Entry stream and checks its length
and SHA-256 against the staged file before publishing the raw reference. The proof binds the
physical Entry and uses the existing staged-file digest. The clip inventory follows XML and CryXml
Loadouts only when each resolved path identifies a unique included physical Entry with a completed
retention receipt. It checks the staged payload against the original decoded proof before replay.
Missing, ambiguous, unselected, malformed and refused Include routes produce explicit issues on the
Entity catalogue row. Placement origins retain each observed selector and mark incomplete routes.
A failure to read or verify an included payload prevents complete publication.

The scoped Animation Definition export follows external XML and CryXml Loadouts and their
authored Includes in the root Archive. A required dependency can fall outside
`--include`. An explicit `--exclude` still blocks the read. Each required path
must match one physical Entry in a complete directory inventory. A successful
read verifies the declared decoded length and available CRC. Missing, ambiguous,
excluded and unreadable targets have distinct errors. An unresolved required
dependency prevents publication of a complete index. Placement origins retain the original
DataForge `loadoutPath` selector for an observed XML root. Each selector identifies the
physical Record and Value that the resolver used. The source set is incomplete when the full
root, Include and class route cannot be established.

An Entity scope also selects Mannequin ADBs from `animDatabase3P` on animated
character components and `AnimationDatabase` on controller components of the
root and its attached Entities. `entity-database-binding` rows retain each
placement, original component slot and path spelling. The port path is present
for attachments. The binding uses the original DataForge field for its path
origin and links to the physical database Entry. Repeated component and port
occurrences have distinct rows even when they select the same database.

The Entity scope follows direct same-Archive `SubADB@File` declarations and
emits each selected physical ADB once. Authored TagDef and FragDef sources and
their imports can supply branch-selector metadata even outside `--include`.
Explicit exclusions still apply. Missing and ambiguous targets retain their
link status. Unreadable tag or fragment definitions have a selector scope
diagnostic. A failed verification of a required ADB payload prevents complete
publication. The Animation provider is optional for the source graph export.

The Assembly Loadout reader applies a 16 MiB limit per XML document. The ordered Include
walk uses the full reachable set by default and detects cycles on its active path. A library
caller can choose a read-attempt budget per XML resolution with
`LoadoutResolver::with_xml_include_read_budget`. The root and
cached Includes consume no attempts. A failed provider read consumes one attempt.
Exhaustion refuses the XML result with a typed error for the first omitted Include.
Media input limits also apply.

Scoped exports write one directory `scope-receipt` record per resolved rig
occurrence using its ordinal in loadout traversal order. The receipt identifies
the physical model or DataForge Entry and, for an observed Entity placement,
its actual owner Record index. A `selected` outcome addresses the exact retained
parameter Entry. `no-companion` means the derived path was absent from a complete
directory inventory. `no-rig` means the resolved occurrence had no applicable rig.
`excluded` identifies the physical Entry blocked by an explicit exclusion.
An excluded DataForge produces a single input receipt without an owner Record.
Repeated placements keep separate receipts when they share a parameter Entry.
Blocked required inputs and incomplete Loadouts still prevent publication.

Entity attachment and landing-gear receipts also carry `placement_detail`.
An `attachment` gives the resolved `port_path` with slash-separated port names.
A `landing-gear` gives the owning `owner_path`, the original zero-based `ordinal`
in the landing-system Record, and `bone` when the Record supplies it. An empty
`owner_path` means the root Entity owns the gear. The receipt's `placement` and
subresource indices retain their occurrence identity.

Field origins for port paths cite known original port names. If a route segment
lacks its original coordinate, its path has `sourceSetComplete: false` and can
still cite other observed segments. If there is no known contributor, the path's
`containsEncryptedSource` is `null`. The gear ordinal and bone cite the original
array element and bone field in the DataForge respectively.

The existing receipt schema and field-origin streams carry external Loadout
evidence. Each observed XML port-name selector cites its physical Entry, original
decoder node index, attribute ordinal and attribute name. The `port_path` uses
that name evidence. The owner and selection outcome carry the observed class and
Include selectors separately and mark an incomplete source set when additional
coordinates are unavailable.

Within a character parameter `AnimationList`, `named-caf` and `named-aim` link rows keep each
concrete animation declaration at the original path attribute's coordinates,
including repetitions. For relative paths the latest preceding `#filepath`
in the same list supplies the directory. An empty directive resets that
scope. A directive with an absent or ambiguous name or path suspends relative
lookup until a usable directive follows and retains its original XML evidence.
Explicit `Animations/` or `Data/` paths address the Archive root.
The row keeps the original name, path and directory text, separately from the
normalized lookup path and candidate identities. The origin of a relative
lookup includes the active directive and its directory attribute. Each link looks up
physical loose Entries of its own extension without reading their payload. It does not
identify matches inside a tracks database or establish the clip used at runtime.

`wildcard` rows retain ordered declarations whose unambiguous animation name or
path contains an authored `*` or `?`. Each row shares the original path
declaration's indices and keeps both attribute spellings, values and positions.
`preceding_filepath` identifies the last same-list directive as `authored`,
`reset`, `malformed` or `missing`, with its source position and original path
where available. The original declaration row has the state `unexpanded`.
The ordered XML retains every declaration.

Starting with animation-definition provider 1.11.0, `wildcard-expansion` rows
report directory expansion for supported CAF, BSPACE and COMB patterns.
Provider 1.13.0 also resolves loose AIM patterns such as `*/*.aim` and named AIM links.
The name template and filename stem each end in one `*`. The filename portion
matched by that star replaces the name template's star, retaining the original
case of the filename. Literal folder components match that directory. A `*`
folder immediately before the filename includes the base directory and its
descendants. Relative patterns use the latest usable `#Filepath` in the same
list. Unsupported patterns, unavailable folders, repaired selector strings and
incomplete directory inventories have explicit states. [Crytek CHRPARAMS](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/23307999) ·
[Crytek alias example](https://www.cryengine.com/docs/static/engines/cryengine-3/categories/1114113/pages/1048712)

`wildcard-candidate` rows use the original selector's indices plus a
zero-based candidate ordinal. Each row retains the derived alias, original
directory path, physical Entry index, file family and selection state. Results
are ordered by folded directory path and original Entry order within each
directory. Alias collisions retain each physical occurrence. Alias provenance
includes the contributing selector, active folder and original directory path.
Match rows describe loose Archive entries. The runtime alias choice and DBA
clip inventory require their own evidence.

Selecting both `animation-definition` and `animation`, or using scoped
animation-definition selection, also writes
`named-dba-binding` rows for concrete CAF paths in lists with a
`$TracksDatabase` declaration. The new row has the same original indices as
its `named-caf` row. It reports each authored database in order and matches
its declared CAF path to full DBA metadata names. The physical Entry, clip
ordinal, name interval and metadata interval identify each candidate.
Matching ignores case and slash direction. Duplicate names and declarations
retain each observed candidate in order. A completed all-bank miss allows
the separate loose lookup. Missing database Entries, filtered inputs and
unavailable metadata have distinct states. Incomplete bank coverage cannot
prove a loose fallback. In a scoped Definition export an exact normalized CAF
selector activates the bank search for its own `AnimationList`. A list without
such a selector keeps its original file links and wildcard declarations without
reading the DBA payloads. A whole-Archive Definition-only export keeps the links
without searching the banks.

Animation-event rows give each direct `animation` timeline and `event`
its own source element identity. Event attributes have separate ordered rows
with the authored name, value and location. Known timing, attachment and
flag fields receive a field name. Values remain source strings, including
empty fields, repeated attribute slots and unrecognised declarations.
Timeline targets keep the source selector and its attribute position.
Conventional rooted CAF paths resolve against the archive directory. Missing
and repeated timeline names and unsupported paths have explicit states.
The source strings carry no inferred timing units or coordinate conversions.

`event-binding` rows pair a named CAF declaration with an equal rooted CAF
path in a selected event database authored in the same `AnimationList`.
Matching ignores case and slash direction. The row keeps the physical
parameter and database Entry indices and the original CAF, database declaration
and timeline coordinates. Each authored occurrence stays separate. The join
uses complete projected documents in the owning Archive. The database file
link and document rows retain selection and read outcomes. A binding is an
authored path correspondence and carries no playback or clip precedence.
The join does not read a separate event database payload.

The optional installed Archive replay checks each event document against its original
Entry and SHA-256 receipt. It independently compares timeline selectors, event and
attribute coordinates, source order, decoded values and text XML lexemes. Both source
formats and nested physical identity are exercised by the synthetic fixture.
The installed replay at source revision `2796853dd` also passed and
reconciled every selected event document, including nested archive sources.
The model/entity binding scope is verified separately.

The installed `.chrparams` source census can run without producing Media artifacts.
It traverses physical root and nested archives, CRC-checks each parameter Entry,
reconciles lexical declarations against the parsed attribute view and compares
the ordered scoped target plan against an independent syntax-based inventory.
The receipt records Build identity and aggregate counts. This verifies source
coverage and selector planning. Selected model/entity export verification also
checks emitted records and field origins.

On PTU change 13189690 the census checked all 4,286 parameter Entries and
51,362 original attributes. It opened 10,623 containers and found all parameter
Entries in the root Archive. The ordered scope plans contained 14,233 exact
targets. No candidate default-pose spelling matched this Build.

```powershell
cargo test -p p4kx-media --lib installed_chrparams_source_census_reconciles_ordered_declarations_and_scope_targets -- --ignored --nocapture
```

The installed scope publication witness takes one local exact model Entry in
`P4KX_ANIMATION_SCOPE_MODEL` and one Entity selector in `P4KX_ANIMATION_SCOPE_ENTITY`.
Set `P4KX_DATA_P4K` and the normal real-Archive key configuration. Both selectors
refer to the root Archive and both scopes must select parameter data.

With `P4KX_ANIMATION_SCOPE_PREFLIGHT=1`, the witness resolves both scopes,
including the original Entity Loadout, and verifies their definition closures.
It reports the selected Entry counts by definition family, placement and
database binding counts, verified decoded definition bytes, event timeline
availability and Build identity. The preflight returns before creating an
export generation or hashing the Archive.

```powershell
$env:P4KX_ANIMATION_SCOPE_PREFLIGHT = '1'
cargo test --locked -p p4kx-media --test real_archive -- animation_scope_accounting::installed_animation_scopes_match_verified_source_and_placement_closures --ignored --exact --nocapture
```

Unset `P4KX_ANIMATION_SCOPE_PREFLIGHT` to run the same command for publication
verification. Set the process temporary directory to the approved scratch
location. At least one scope must have an authored event database with
timelines. The Entity scope must produce a verified clip-contributor tied to
an ADB binding. The witness reports verified contributor counts for both
scopes, the Entity count tied to an ADB binding and the Build identity.
The fixture excludes PAK and SOCPAK traversal and limits counted artifact
writes to the real-Archive
test allowance for each generation. The index and field-origin companion streams
are outside that allowance. Each generation is removed after inspection. The
exporter hashes the root Archive for each generation. The witness shares Assembly
rig discovery and checks the Media publication against verified source bytes,
independently derived event-file references and source-local record identities.
For XML Loadouts it also matches placement fields to the physical port, class
and Include attributes and checks their direct encryption markers.
For Mannequin it checks the positioned root and attachment selectors against
the original DataForge components and reconciles the reachable ADB documents.
With preflight unset, omitting both selectors skips the fixture.

The Assembly witness can obtain the root model selector from the same exact
`P4KX_ANIMATION_SCOPE_ENTITY`. In preflight mode, set
`P4KX_ANIMATION_SCOPE_MODEL_OUT` to a new absolute file in the task's scratch
directory. The verifier checks the Archive, Loadout and model and writes one
private selector line for `P4KX_ANIMATION_SCOPE_MODEL`. In regular mode the
same test checks the animated GLB in memory and requires positive clip counts.

```powershell
cargo test -p p4kx-assembly --test real_archive -- real_creature_animations::selected_creature_writes_an_observed_animated_glb --ignored --exact --nocapture
```

The standalone graph witness accepts a narrow Media Include filter in
`P4KX_ANIMATION_GRAPH_FILTER` with ADB, BSPACE and COMB Entries in the root
Archive. It reports the Entry counts and verifies the size of all selected raw
payloads before publication.
It reconciles the original Entries with the schema-validated graph and checks that
physical file targets outside the selection keep their `not-selected` disposition.
Use `P4KX_DATA_P4K` and the normal real-Archive key configuration. The filtered
witness excludes PAK and SOCPAK traversal and AIM, CAF and DBA payloads.
The retained inputs must fit the installed test write allowance. The exporter
hashes the root Archive once per selected Build. Unset
`P4KX_ANIMATION_GRAPH_FILTER` to verify graphs recursively across the Archive.

```powershell
cargo test --locked -p p4kx-media --test real_archive -- animation_graph_accounting::standalone_animation_graphs_reconcile_with_original_archive_sources --ignored --exact --nocapture
```

The `graph-node` and `graph-attribute` rows identify Mannequin fragment
alternatives, transitions, layers, sub-databases, blend-space examples,
parameters, pseudo examples and blend faces. Source element ordinals identify
nodes and parent links. Duplicate names and attribute occurrences retain
their positions. Attribute roles describe known declarations and preserve the
original values. Unknown procedural subtrees remain in the ordered XML
stream. Alias names remain declarations until a separately observed reference
establishes a target. Direct `SubADB/FragmentID` children have the
`sub-database-fragment` role and each authored `Name` has the `name` field
role. Follow the source parent ordinal to the owning `SubADB`. Repeated
declarations and an empty `Name` remain visible. An element with an absent
`Name` still has a node row.

Starting with animation-definition provider 1.10.0, each Mannequin layer's
`Animation@name` and each blend-space `Example@AName` in a source without
repaired strings has a `clip-reference` row keyed by its source element and
declaration ordinals.
The row keeps the original name and selector position. Mannequin rows identify
the fragment, its layer and its parent fragment group or transition option.
The fragment's `graph-attribute` rows retain its tag selectors. Blend-space
rows identify the example. All element ordinals are local to the same source
Entry. Repeated names and empty declarations retain separate rows.

The row's status describes the captured declaration. Its `resolution` reports
`empty-selector` for an empty name, `no-owning-scope` for a standalone
declaration, and `placement-scoped` when candidates depend on a selected rig.
Use the separate Entity database binding rows for original placement evidence.
Each field retains the provenance of the original XML element or declaration
that supplies it.

In provider 1.12.0, `clip-contributor` rows link a declaration to each observed
alias candidate in its rig placement. The root record's indices contain the
`scope-receipt` ordinal and a zero-based sequence within the placement. An ADB
row also names the original `entity-database-binding` ordinal. Physical source
Entry, element and declaration ordinals identify the clip and CHRPARAMS alias.
The alias kind and candidate ordinal identify the corresponding named CAF or AIM
reference, DBA match or wildcard candidate. Loose clips and blend spaces carry
physical Entry identities. A DBA target also carries the observed clip ordinal.

ADB membership follows readable SubADB links. Alias membership follows readable
CHRPARAMS includes from that placement. BSPACE examples inherit placement from
an observed BSPACE alias target or a reachable COMB child. Exact spellings and
ASCII case variants are reported separately. Repeated mounts and multiple alias
declarations retain their distinct occurrences. The candidates are source
observations. Runtime priority remains unspecified.

`sub-database-selector` rows distinguish absent, empty, repeated and single
attributes. A single nonempty `SubADB@Tags` is split on the original plus
signs, retaining repeated and empty tokens. A single nonempty `FragmentID@Name`
is one selector. The token rows independently compare authored ASCII names
with the physical definitions reached through the owning ADB's `TagDef` or
`FragDef` and their same-archive imports. They distinguish missing targets,
unselected or unavailable scopes, observed ambiguity and incomplete imports.
Candidate rows retain the original definition Entry and its name coordinate;
their indices extend the original element, declaration and token indices.
Two branches reaching the same child remain independent. These rows identify
authored matches and have no runtime selection semantics.

Mannequin SubADB edges join a direct `AnimDB/SubADBs/SubADB` declaration with
a unique selected, readable database in the same owning archive. The closing
`sub-database-edge` rows link physical source and target entry ordinals to the
original link's element and declaration ordinals. Repeated links are retained.
`sub-database-cycle` rows summarize each observed cyclic strongly connected
component with its lowest physical entry ordinal and the counts of its members
and internal edges. Reconstruct membership from the corresponding edge rows
in the same owning archive. A selected projection with a missing or repeated
`File` attribute, an unsupported target root or malformed target has an
explicit `sub-database-frontier` row. Lookup failure, ambiguity and selection
remain visible in the corresponding original `link` rows. A reported cycle
proves the edges that close it, including when other branches are unresolved.
The absence of a cycle row carries no claim about edges outside the observed
graph.

Each `p*` attribute on a blend-space face or pseudo example has a
`blend-space-reference` row. Its declaration and position remain intact.
For the documented table layout, face ordinals index the real examples
followed by the pseudo examples. Pseudo input ordinals index only real
examples. Exact local `Alias` matches and case variants have distinct states.
Their candidate rows cite the original example and alias positions.
A numeric alias and an ordinal can identify different nodes. In that case
both candidates remain available with `conflict` as their interpretation.
Candidate rows use the source element and attribute ordinals plus a
zero-based candidate sequence, with ordinal evidence before authored alias
occurrences. Missing, unsupported and case-variant data remain explicit.
These local references make no assertion about the runtime's choice of a
candidate or about animation file resolution.
See [Crytek's numeric blend-space example](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/26873847).
