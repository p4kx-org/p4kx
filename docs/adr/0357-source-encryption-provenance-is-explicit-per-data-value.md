# Source encryption provenance is explicit per data value

The marker describes stored original input origin, not encryption of the exported output bytes. Implementation owner: #1125, coordinated by #1115.
It does not change key policy, decryption policy, filtering, file contents or public game-text rules.

[ADR 0418](0418-paired-zip-flags-in-containers.md) defines the separate positive
header evidence for ordinary ZIP members inside Containers.

## Request-local evidence

SDK, CLI and MCP clients can request values without optional field attribution or
dependency checks on an individual read. The default remains checked. The
shared SDK policy uses `EvidenceMode` and a separate skipped result in
`Assessment`. A skipped assessment records `unassessed`. It cannot establish
a complete source set or the absence of encrypted input. Where there is no
game data to assess, the existing applicability statement stands.

Keep the choice local to each request and separate the corresponding cursors
and cached projections. Preserve physical input selection, access rules,
limits, read failures, cancellation and content restrictions in either mode.
This exception gives no permission to skip mandatory artifact validation,
issue a receipt from an unassessed read or change a versioned export format.

The five read-only Catalog CLI queries use version 1 for checked marker
responses and a distinct version 2 report for explicitly unassessed reads.
Each query stages its result until the final Archive and cancellation checks.
The version 2 report retains physical selection failures and omits optional
field and dependency assessments. Catalog publication and schema commands
require checked evidence.

Field producers can use `SourceUses::for_field_projection` to choose between
checked markers and explicitly unassessed fields. For a values-only read,
`value_at_with` skips optional coordinates. It retains mandatory attempts,
input ownership checks and value states. A serialized unassessed field uses
`evidence: "unassessed"` and omits the encryption marker. A checked reader
rejects this status even if a marker is also present. Neither such a field nor
its capture can supply an origin companion or an inventory receipt.

## Physical observations and actual contributions

Each physical source retains identity, ordered container ancestry and storedEncryption with closed
states encrypted, unencrypted or unknown. Capture raw declaration kind/word/length and precise
coordinates at parsing; source evidence must survive the 1024-sample issue cap. Keep the existing
is_encrypted decoder-policy bool unchanged. Missing/malformed/conflicting CIG/v2 declarations do
not become plain evidence. Standard ZIP flags and unsupported schemes remain separately visible;
contradictory/unsupported observations cannot produce a false unencrypted conclusion.

Every container ancestor must be retained even when it is traversed but not selected for output.
Archive metadata and read/parse/decrypt/verification outcomes remain independent. A known encrypted
source stays known encrypted after a failed read; its retained metadata can describe that source.
This alone does not make that failed payload a contribution to some other emitted value.

A contribution is an actual retained payload fact, authored selector used to choose that result, or
input used in its conversion. Untouched reference targets, merely planned dependencies, completely
failed reads and read bytes discarded without use are separately recorded as reference/attempted
observations; they do not taint the emitted data's origin. A retained/used prefix does contribute.
Subject origins in Entry listings/failures remain visible independently of payload contributions.
Equal decoded bytes or equal artifact digests never merge distinct encrypted/plain source uses.

Intrinsic copied Record-header facts retain their own original header contribution.
Resolved target metadata also retains the actual caller-field Selector that chose that
target, alongside the authentic target-header fact. A stored Reference GUID remains its
own body Payload; a pointer-derived GUID retains the selected header and actual pointer
selection/conversion. Matching descriptors or a later target lookup cannot supply these
contributions. The original target admission and field declaration must be retained at
the actual read; source value equality does not establish that authority.

For direct localization metadata the Archive values view preserves the
original paths, decoding facts, malformed-line counts and notes. It skips
optional source registration and supplies no source inventory. The report
and each language field are unassessed, including absent language rows.

## Filter index

For a precisely named data/result scope, containsEncryptedSource is:

- true if any actual contribution or one of its ancestors is proven encrypted;
- false only if the contributor inventory is complete, every ancestor is known, and all contributors
  and ancestors are proven unencrypted;
- null otherwise, including missing old metadata and external files without original byte-bound proof.

An explicitly tool-authored value with no physical input may be false with a complete empty input
set. An incomplete empty set is unknown. Completeness of this contributor set is separate from
Filter completeness, source read health and catalog health. The index is derived from authoritative
source/use references, never from Archive-wide encrypted counts or ArchiveKeyState::Given.

Original-provenance receipts must bind exact bytes and length before restoring proof to disk inputs;
name, path, mtime, successful parsing or plaintext are insufficient. Reuse existing hashes where
available; no full-Archive hash on every preview merely to label encryption. Mismatched receipts
cannot retain their asserted origin. Never store Archive keys in provenance.

## Carriers and versions

Service wrappers carry neutral owned metadata; format crates acquire no Archive dependency.
Archive owns physical declaration capture; extraction owns the common serializable source/use
contract consumed by export, media, assembly, Blender, CLI, GUI and MCP. Extend existing source
and container identities, not a second traversal/registry system.

The default Catalog and selective SDK queries retain the immediate
`containsEncryptedSource` marker for each source-backed value. The default SDK
profile is MarkersOnly. These queries expose typed game values, value states, text and media
references, and the marker. Protected text and typed media roles remain explicit
in the result schema. Field source-use references, source-set completeness and
physical proof inventories belong to the Full Catalog export.

A caller may explicitly choose the values-only view for resolved slots,
standalone Store slugs, the Ship index and Ship sources with or without Store
slugs, the part index, physical equipment components and their related
definition queries, equipment records, equipment owner visits, facilities,
cargo grids and Contract
details and summaries on a parsed SDK session. The view also supports
manufacturer names and definitions.
The view also supports reputation families, faction triggers, reward amounts,
mission localities, medical item tiers and cargo manifests. Physical selection
diagnostics and rank lookups remain available without certifying completeness.
It preserves physical selection, language and ordering. Both Ship views report
observed cargo, unresolved branches and root failures without certifying
storage totals. Ship source values include insurance, descriptive texts,
vehicle measurements and physical grid positions. These fields cannot
supply evidence for publication.
Component and definition reads retain typed fields and declaration availability.
Definitions keep local texts and the discovery needed for row selection. Both
paths skip the configuration audit and inventory receipt. The result and its
field origins explicitly report `unassessed`. For rejected fields, the reader
validates the original input and parent, preserves the field state and records
unreadable attempts without constructing diagnostic examples.
Facility and cargo grid rows retain the inventory inputs for capacity and
report physical failures separately from any claim of dependency coverage.

The values-only SDK view covers gameplay properties, law and security
definitions and the five NPC spawn families. It retains original Record
identity, typed field states, physical selection failures and the attempts
needed for unreadable inputs. Referenced texts keep their original domains.
Field attribution, field coverage and the inventory receipt are skipped.
A selected family with no matching rows still reports unassessed evidence.
The checked methods remain available on the same parsed session.

Values-only location vocabulary, entity declarations and inventories use the
same physical selection, nominal type checks and target resolution as checked
reads. They retain unreadable attempts, original slot order and protected
delivery texts. They skip field attribution, field coverage assessment and
inventory finalization. Each sourced cell and the query result report
`unassessed`, including header-only definitions and empty selections.

Values-only facility queries use the same physical Loadout links, room
declarations, Archive ancestry checks, class selection and model transform
validation. They retain attempted reads, unresolved targets and traversal
findings. They skip field attribution, dependency assessments and source
inventory finalization. A room occurrence identifies an observed position.
Its presence or an empty list of findings cannot establish complete coverage.
The SDK labels each owner and fleet summary as unassessed and reserves the
version 1 Ship placement response for checked queries.

The same opt-in applies to board candidates, contract scenarios, Template
contexts and Broker contexts. Candidate links use all canonical summaries
even for a narrow board selection. Scenario rows retain the reached Faction
reputation reference. Context queries retain original owners, required
interpretation failures, reached rewards and on-demand Tag ancestry. They
skip optional source inspection and dependency assessments. Only the checked
queries expose incomplete-field lists or coverage.

Values-only Paint compatibility retains typed owner selection, Tag ancestry
matching, effective vehicle ports and physical aliases. It reports observed
Record and file failures. Physical indices identify unreadable Paint inputs
even for rejected owners and unreadable vehicle selectors even when other
ports yield a match. An empty match list cannot establish absence or complete
fleet coverage. Exact lookups still require a unique readable owner.

Crafting station, ship mount, global configuration, dismantle and harvestable
provider queries allow the same explicit opt-in. The view retains physical
aliases, nested mount ordinals, duration conversions and the actual entity
selectors used to reach mining parameters. Resolver and dependency coverage
remain unassessed, including on an empty resolved Loadout.

The opt-in also covers canonical Item visits, fleet-backed default mounts
and Item storage. The reader retains physical variant candidates, mount
occurrences, resolver failures and storage links. Derived storage fields
report `unassessed` when a contributing input skipped assessment. A checked
call on the same parsed session still collects its usual markers.

Resource group definitions, parent choices, commodities, quality distributions,
quantizations and inverse memberships support the values-only view. Physical
selection failures remain visible. Parent selection, resource fallback and
quantizer eligibility still use the original ordering and candidate rules.
The view skips evidence for these decisions and cannot certify missing links.

The values-only view supports Entity tags, Tag definitions, root arrays and
canonical tag paths. Authored references retain their original order and
physical targets. The path query builds the full graph to resolve winners,
retains graph issues and original read failures, and skips lineage receipts.
Only a checked query can report graph completeness.

Values-only mission location templates resolve Tag operands and protected
name variants from the admitted input. They retain failed reads during owner
selection and report observed Tag graph issues alongside physical selection
failures. These observations cannot establish dependency completeness.
Only the checked query collects field diagnostics and Tag path evidence.

Values-only Loot reads retain physical owner selection, ancestor ambiguity,
path repair, weighted entries and preset resolution. They omit the source
survey for entity links and the individual contributors to aggregate tag
counts. Observed read failures and traversal limits remain visible. Only a
checked traversal can certify absence or complete reachability.

For weapon action recoil, procedural animations and clips, and actor recoil
configurations and modifiers, the values-only view selects each definition
by its own physical Record type. A resolved clip or modifier link identifies
a target. It does not certify that the target body is readable.

Contract queries retain the owner survey needed to resolve duplicate rows,
intro grants and property aliases. They follow actual dependencies and retain
read failures, shadowed candidates and diagnostics. The combined summary and
Ship view derives links and pools from the same winning rows. Values-only
Contract queries keep the field diagnostics exposed by the SDK, including
the original examples for rejected declarations. They skip optional field
inspections, relative origin maps and dependency coverage lists. A contract's
completion requirement state remains independent of source-set completeness.

Mining location previews retain physical occurrence keys, parent links,
selected translations and observed failures. They skip route attribution,
directory absence proofs and the inventory receipt. An unresolved external
target stays unavailable. Only a checked read can certify that a missing
target is absent from an intact directory.

Values-only Loadout queries resolve each physical owner without a source
observer. They still read the selected port declarations and configuration
placements to preserve field states, aliases and links. Unassessed XML types
retain the distinction between absent and explicitly empty subtypes.
Owner visits report observed issues and root failures, including owners with
no row. Neither those outcomes nor the terminal counts certify dependencies.
The checked view keeps its source observations and coverage checks.

Values-only resource topology uses the resolved physical attachment and
the resolver's docking decision to place vehicle boundaries. Named and weak
endpoints still need the declaring port inventory. They skip origin unions
and dependency certification. Even an unoccupied node carries the explicit
unassessed status. The harvestable placement join verifies each selected
member before parsing it and skips combining encryption markers. Starmap
definitions and navigation targets retain field diagnostics, physical GUID
aliases and direct type links. Their unassessed rows cannot issue a receipt.

The part index can use the full decoder to resolve
ambiguous declarations. The view omits optional field attribution and
dependency assessment from its contract. Its distinct result types carry
selection diagnostics and, for slots and Ships, root failures. Neither the presence of
values nor an empty list of failures establishes a complete or unencrypted
source set.
The choice is local to the view. Archive binding, change detection, access rules,
cancellation and protected-content policy still apply. The view cannot supply an
origin receipt, a publication check or a replacement for a checked Catalog.

The [Blueprint queries](../catalog-sdk.md#blueprint-categories-and-gameplay-properties)
keep physical category aliases, pool membership, authored choices, weights
and protected text domains. Membership in crafting defaults and exclusions
and the selected dismantle process determine values even when evidence is
skipped. A values-only inverse reward lookup still scans the required owner
bodies and reports failed records separately from failed pool dependencies.

The seven [mining and resource queries](../catalog-sdk.md#mining-and-resource-values)
retain inputs that determine values. An entity's scan signature depends on the
unique radar layout. A resource's memberships depend on the readable direct
group lists. The values-only view skips radar field inspections, group parent
discovery and membership source positions. An empty group list cannot prove
absence of membership. Original numeric representations and protected text
domains remain part of the values.

The [Archive XML queries](../catalog-sdk.md#archive-values-for-xml-documents-and-materials)
can omit source coordinates and optional inventory registration. Subsumption
Event ID queries return matching documents without a uniqueness assessment.
Material reads verify the selected original Entry and payload in both modes.
Only checked material results expose the document encryption classification.

For authored mission location queries the values-only view projects each
occurrence directly to its source ordinal and plain content GUID. Computing
the GUID still requires the original operands and tag resolution. Single-owner
reads and visits keep physical admission, observed failures and demand for
tag ancestry. They skip contributor binding and inventory finalization.
The same session can continue to issue checked reads.

The [planet and creature values](../catalog-sdk.md#planet-and-creature-values)
view retains checksum verification, duplicate JSON members, physical owner
selection and the candidate reads that determine link outcomes. It skips
optional token and directory attribution and omits the coverage report.
Observed owner failures, including failed GUID candidates, remain distinct
from readable rows with field diagnostics. The same parsed session can still
return a checked snapshot.

The [Archive values view](../catalog-sdk.md#archive-values-for-terrain-and-particles)
reads soil, terrain and particle definitions without requiring DataForge. Each
call verifies the selected payloads and preserves physical GUID candidates,
texture directory links, ordered XML content and observed failures. It skips
optional token and XML attribution, directory proofs and inventory finalization.
An empty result carries the same unassessed status as a populated one.

The Catalog file uses `format: "p4kx-catalog-markers"`
and `formatVersion: 1`, with the version 3 dataset inside `catalog`. Each sourced value carries
`state`, `value` and `containsEncryptedSource`. Consumers can use this marker directly on nested
fields, list members, localized variants, identities and links.

Explicit Full provenance writes the standalone Catalog v3 with its complete inventory and
source-use references. Proof acceptance and mixed-input verification use Full to resolve the
actual data, selector and conversion contributors for each field. A row or catalog summary is
additional. `x-gameText` protection remains a separate axis, and encryption metadata alone grants
no public publication permission.

Full Catalog v3 carries shared sources, actual contribution sets and row/fact references plus the derived
index. Localized values reference their actual language Entry, not every loaded locale. A standalone
DCB and a localization Archive are separate actual origins; never claim the DCB came from whichever
Archive was supplied for enrichment.

Catalog source-use IDs are opaque strings scoped to one document. The producer derives compact
IDs from physical source identity, input scope, contributor role and original location. With the
physical inputs registered in fixed order, parallel observations produce the same references.
The `provenance.uses` rows remain authoritative for the coordinates and selectors.

Other structured tool outputs have the same immediate per-field obligation. Existing compatible
JSON wrappers may use a typed fieldOrigins map at exact field paths, with the already materialized
containsEncryptedSource marker, actual sourceUsesRefs and sourceSetComplete. Row-only origin is
insufficient. GUI details/previews and MCP structured results reuse these wrappers. Historical
readers treat absent old metadata as unknown; current writers must emit the applicable carrier.

Preserve raw stdout payloads and existing binary/Record XML/JSON/CSV dialects. A portable companion
addresses each typed field, cell or subresource and carries its immediate marker and exact source
uses. An opaque payload is one explicitly opaque data value, not a fabricated byte/pixel EAV table.
Do not inject reserved keys, columns, XML comments or GLB chunks, or prefix raw bytes. Companions
bind committed relative artifact paths, lengths and digests, and remain usable after files move.
Raw/table stdout has a versioned metadata side channel and an explicit durable companion option;
document that retaining only raw stdout discards that separate metadata.

Reuse existing bounded generation commits for Media/packages; failures preserve their previous
complete generation. Ordinary Extraction/standalone adapters retain their per-file publication
semantics. Before replacing a file, invalidate its old origin receipt, including when replacement
bytes could be identical but originate elsewhere. Publish a new trusted receipt only after that
file commits. A crash or companion failure may leave a published file with unknown origin, never
an apparently trusted stale receipt. Do not claim cross-file atomicity from a single rename.
Current run completion requires all applicable receipts; receipt/read integrity and failure before,
between and after artifact/receipt publication are tested. Missing artifacts, binding mismatch,
interrupted receipts and skipped bytes without matching proof cannot acquire trusted origin.

Media Source/InputReceipt/Artifact use existing full physical identities and bounded JSONL writer.
The verifier parses complete rows from its fixed-size input buffer. Rows crossing the buffer
boundary keep an incremental decoder. Both paths enforce the same byte policies, terminal
newline, complete JSON value and digest over original stream bytes.
Blender packages distinguish per-node/mesh/material/texture/rig/animation contributions. Standalone
and comparative tools retain old/new provenance independently. Existing independent version rules
remain binding: additive metadata with old-document defaults-to-unknown is not an automatic v3 bump;
Blender's own minor-version rule still applies. Keys/settings/discovery/static schemas are not game
payload and receive no fabricated Entry flag.

### Media Build carrier

The original adjacent manifest is an external File with unknown P4K lineage.
Archive caches its eager read outcome separately from Build value equality and
public read errors. Only completed Parsed/Malformed reads create an opaque
original-read owner with the observed basename and byte count; containers share
that owner. Missing/Unreadable reads retain Attempted observations without a
completed payload contributor. Equal paths, bytes, values or serialized metadata
cannot create that runtime owner.

Media binds the original observation before callbacks. A private inventory/root
binding and bounded projection token check coherence of the already-bound value;
the token cannot restore authority. Parsed members retain their own logical
manifest Payload/Conversion plus the successful parse-shape Selector. Generated
malformed null retains its actual parse Selector/Conversion without a fabricated
stored-null Payload.

An independently bound v2 installation flags byte supplies the optional exact
`/data/installation_flags` cell in the Archive-root `archiveBuild` occurrence.
The byte is original root directory metadata. Missing or detached evidence
stays unknown. Index coverage remains confined to the nullable Build projection.

The Archive-root placement addresses `/data/build` under profile `archiveBuild`.
Every fresh generation also emits stream/profile `indexBuild`, independently of
Archive kind selection, at ordinal decimal string `"0"`. The latter addresses
`/source/build` and hashes only the compact nullable typed Build value without a
newline. An object has six nodes (root plus its five members); null has one.
Both placements reuse original logical source uses. This projection digest is
separate from whole-Index generation integrity.

Declared indexBuild receipts require canonical actual object/null shape and exact
hash, paths, node coverage, single occurrence, completion and EOF. Missing Build
keys, missing nullable patch keys, unknown members and sequence-shaped objects
cannot be normalized into certified current coverage. Historical absence of this
scope stays unknown and can be reused as such or regenerated; it grants no missing
proof. The existing Index base bound already includes the Build projection, so
there is no new manifest input cap or payload-output budget.

This extends the `p4kx.field-origins/2` capability while Media stays
`1.0`. The 0.5.0 catalog writer emits schema `3` only. These three version
contracts are independent. [Media export](../media-export.md#build-declaration-origins)
and [shared observations](../source-contributions.md#build-manifest-observations)
define the concrete carrier and runtime API.

## Catalog Health Record subjects

Failed Record index, GUID, filename and technical type, plus diagnostic Record subject index,
GUID and filename, retain immediate source cells from the original admitted Record before a tree
failure. Private header receipts defer Payload contribution registration until a datum is retained.
Merge and finish validate the actual inventory and bound physical input independently of equal
header descriptors. Accounting observations never mint an original binding.

The owning Health report seals one exact-text store for human failures and Record subjects.
Report-local text indices are structural links; private paired text handles provide infallible
borrowed views without arbitrary pool/cell mixing. The direct semantic occurrence controls
per-field filtering. A shared atom's aggregate marker does not transfer an encrypted occurrence's
membership to a plain occurrence with the same spelling. Public context-bound row collections are
borrowed; whole-report clones preserve their immutable context.

## Resolved Loadout port names

The resolved port's `name` is the shared typed sourced-value cell, using the actual same-read
name receipt. Copied spelling and resolver order are unchanged. DCB names retain original
value/ancestry inputs; XML names retain their exact observed node/attribute and decoder inputs.
The intrinsic name receipt does not replace the separate contextual membership or winner survey.
A missing receipt preserves the present resolved spelling with incomplete, unknown origin.
No filename match, row GUID or enclosing Archive supplies missing proof.

## Proof required

A synthetic Basetool consumer, another structured tool output and a field-addressed companion each prove immediate plain/encrypted/unknown fields in one row without global/row/provenanceRef recomputation. Synthetic cases cover v1/v2 recognized/missing/short/invalid-length/unknown/conflicting declarations,
issue-cap independence, duplicate paths, encrypted ancestors with plain children, unselected traversed
ancestors, disk unknown, byte-bound receipt mismatch, mixed field/language inputs, deduplicated
artifacts with different origins, failed/unused target isolation, retained prefixes and empty source
sets. Test actual shared CLI/GUI/MCP paths and persistent companion carriers, schemas/defaults,
streaming bounds, source changes and cancellation/output failure. Installed-Archive evidence stays
private and subject to the existing user deferral. This document is a target contract, not a claim
that all carriers already implement it.
