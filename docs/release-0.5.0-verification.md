# P4KX 0.5.0 release verification

Use the [implementation plan #1115](https://github.com/p4kx-org/p4kx/issues/1115) for scope and the
[release gate #1116](https://github.com/p4kx-org/p4kx/issues/1116) for results. The [issue map](#issue-map)
links each work area to code, checks and the contract they exercise. Record each check’s
outcome, revision and inputs before counting it as evidence.

## Plan coverage

The 12 December 2026 [milestone inventory](https://github.com/p4kx-org/p4kx/milestone/17)
contains 175 issues and 19 pull requests. The plan names all 174 other issues. Of the 175
issues, 170 are closed. The plan, the release gate, the three
prerequisites below and the [draft integration PR](https://github.com/p4kx-org/p4kx/pull/1117)
remain open. The two declined Record dialects,
[#269](https://github.com/p4kx-org/p4kx/issues/269) and
[#284](https://github.com/p4kx-org/p4kx/issues/284), remain outside delivery.

The 76 prerequisite links formed an acyclic graph. The only prerequisite outside the milestone
was [#318](https://github.com/p4kx-org/p4kx/issues/318), already complete and required by
[#1144](https://github.com/p4kx-org/p4kx/issues/1144). Twelve of the gate's 15 direct prerequisites have supporting results
([#827](https://github.com/p4kx-org/p4kx/issues/827),
[#1030](https://github.com/p4kx-org/p4kx/issues/1030),
[#1040](https://github.com/p4kx-org/p4kx/issues/1040),
[#1042](https://github.com/p4kx-org/p4kx/issues/1042),
[#1048](https://github.com/p4kx-org/p4kx/issues/1048),
[#1088](https://github.com/p4kx-org/p4kx/issues/1088),
[#1103](https://github.com/p4kx-org/p4kx/issues/1103),
[#1113](https://github.com/p4kx-org/p4kx/issues/1113),
[#1125](https://github.com/p4kx-org/p4kx/issues/1125),
[#1151](https://github.com/p4kx-org/p4kx/issues/1151),
[#1165](https://github.com/p4kx-org/p4kx/issues/1165) and
[#1169](https://github.com/p4kx-org/p4kx/issues/1169)).
The [field inventory](catalog-partitioning.md#field-coverage-and-profile-parity-on-ptu-13350365)
maps 45 field-origin families and seven additional groups to declarations, schema fields
and fixture tests for #1125. The paired LIVE and PTU exports agree on retained values and
markers. Full evidence replay uses each exported document without reopening the Archive.
The [field verification report](catalog-field-verification.md) records reader and consumer coverage.

| Prerequisite | Remaining evidence to reconcile |
| --- | --- |
| [#1114](https://github.com/p4kx-org/p4kx/issues/1114) | Both Windows architectures passed the [package rehearsal](#native-packages-and-physical-desktop) at `c3b62dab4`. Verify the tagged packages against their checksums, scans and attestations, then complete the physical desktop check. |
| [#1166](https://github.com/p4kx-org/p4kx/issues/1166) | Run the [selective comparisons](catalog-sdk-comparisons.md) and memory checks against the same candidate as the complete export. Reconcile stable lookups and joins. Both schemas intentionally omit the [v2 crafting station issue codes](catalog-v2-migration.md#crafting-station-issue-codes). Check the per-field diagnostics. |
| [#1177](https://github.com/p4kx-org/p4kx/issues/1177) | Check every [selected collection](catalog-basetool-scope.md), dependency and diagnosis against the complete export and the SDK. The consumer verifies its importer after release. |

This table tracks evidence independently of issue closure. The plan and release gate remain open.
The [SDK timing comparison](https://github.com/p4kx-org/p4kx/issues/1185) is complete.
The [P4KX refresh harness](catalog-resource-optimization.md#live-13220821-and-ptu-13350365-at-48d26ceaf) passed the cache checks. External application timings are optional.

To refresh this snapshot, page through the milestone's issues in all states, excluding pull requests.
Compare their numbers with the plan and map, including both declined decisions and the two coordination
issues. Follow each issue’s GitHub `blockedBy` links to their leaves, including outside prerequisites.
For each connection, compare the combined count with `totalCount`. Check for cycles and investigate
any completed issue with an open prerequisite. Record differences in the gate. The phases in the plan
indicate preferred order.

## Candidate evidence

Record the revision, package and executable hashes, run and attempt, target, inputs and observed result
for each check. Give a reason for omissions. A skipped or failed required check leaves the gate open.
Publish synthetic or structural results only. Keep installed fixtures, capability manifests, private
paths, assets and keys local.

At [`1f7afe765`](https://github.com/p4kx-org/p4kx/commit/1f7afe76524c7a4884dc4556cf9ff3a02dfdc199),
the local Rust 1.100.1 workspace run passed 13,386 tests across 109 test binaries.
It used `cargo test --frozen --workspace --all-targets --no-fail-fast` and skipped 894
ignored tests. Of these totals, six audio, media and extraction reference test
binaries account for 1,137 passes and 32 ignored cases. The latter comprise
25 installed media checks, three reference comparisons, two manual preparation
tasks, one Opus vector check and a subprocess invoked by its passing lock test.
Keep installed results and physical playback evidence separate.

### Opus reference decoding

Verify the 36 input files against the checksums in RFC 8251 and set
`P4KX_OPUS_VECTORS` to their directory. Run the explicit comparison and
retain all twelve numbered reports with the candidate evidence.

```text
cargo test --frozen -p p4kx-audio --test it -- --ignored --exact rfc8251_vectors::wav_decoding_matches_the_rfc_8251_test_vectors --nocapture
```

Each case wraps the encoded packets in a synthetic WEM and compares the WAV
samples with both reference streams. Both streams must contain the complete
stereo frames. At least one must meet the project tolerance of one sample
unit maximum error or a signal-to-noise ratio of at least 90 dB. The explicit
test fails if the input directory is missing.

On Windows x64 with Rust 1.100.1, all twelve cases passed. Three matched
the `.dec` samples exactly. The other nine differed by at most one unit and
measured at least 99.42 dB. The negative check rejected a missing input
directory. This comparison covers decoding. Verify physical playback on
the candidate desktop separately.

### Installed Archives and exports

Four additional tests at that revision compared mining replacements, carryable interactions
and headwear against LIVE 13220821 and PTU 13359551. They reproduced the results at
`8e140f74c`. The rebuilt model library also matched all 978 attachment and placement
observations in five saved PTU freight elevator samples, including absent fields.
The [installed SOC comparison](nyx-asset-queries.md#check-installed-soc-attachments)
reproduced all 978 observations directly from PTU 13359551. Four of those
containers also exist on LIVE 13220821. All 888 observations there matched
the rendered XML. The fifth container is absent on LIVE and was excluded
from that count. These fields describe placement. Player access to storage
requires separate evidence.

- Run the ignored checks against installed LIVE and current PTU. Bind each comparison to its Build
  and available capabilities. Check [reference manifests](differential-verification.md), nonempty
  coverage, path and case collisions, missing, extra and unreadable entries, narrow zero-tail allowances,
  Archive v2 extensions, installation completeness and signature trust.
- Use the packaged producer for a complete, unfiltered Normal Full schema-v3 document with all
  installed languages per Build.
  Verify schema, health, source and omission counts, order, identities, units, presence and derived
  failures. Check raw and compressed replay, lengths, hashes and reference closure. Exercise refusal
  of incomplete Normal output, explicit diagnostic partial output and preservation of previous
  files on cancellation or I/O failure. See the [version contract](adr/0339-catalog-v3-and-serialization-schema.md).
- Trace each registered provider through its supported entry points to the shared reader. Check for
  duplicate decoding, unavailable inputs reported as empty and disagreement between consumers.
- Compare default marker values and classifications with supported Full outputs. Check immediate
  `containsEncryptedSource` (true, false or unknown), game text and game media, including translations.
  Distinguish actual contributors, attempted reads, references and key status. Verify Full
  `sourceUsesRefs` and `sourceSetComplete`, unknown historical values and unchanged asset bytes.
  The selective SDK uses markers.
- Record elapsed time, process and helper peaks, minimum free RAM, paging and scratch writes.
  Estimate desktop headroom on 64 GiB for generation and 16 GiB for queries. GB limits below are decimal.

The [Windows AMD64 package](https://github.com/p4kx-org/p4kx/actions/runs/47481736793)
at merge `b2412319f` has the tree of `1f7afe765`. Independent replay and the ordered
comparison of retained values, encryption states and schema markers passed on both
Builds. The producer stayed below 40 GB of private memory in each run.

| Build | Mode | Seconds | Private peak | Compressed |
| --- | --- | ---: | ---: | ---: |
| LIVE 13220821 | Full | 1,621.48 | 36.03 GB | 1,599.12 MB |
| LIVE 13220821 | Markers | 441.41 | 8.13 GB | 84.13 MB |
| PTU 13359551 | Full | 1,840.06 | 37.45 GB | 1,727.64 MB |
| PTU 13359551 | Markers | 450.46 | 8.45 GB | 93.25 MB |

For the [reduced LIVE export](https://github.com/p4kx-org/p4kx/issues/1177), the same producer
matched all 67 selected collections against Full, including referenced texts. The separate
pledge header matched. Peak memory including helpers was 1.59 GB. The document used
5,919,819 compressed and 548,976,674 decoded bytes. Recheck the respective limits of
64,000,000 and 1,000,000,000 bytes. The SDK comparison must also verify the joins.
For each mapped query, compare values and markers as well as row identity.
The [LIVE relationship checks](catalog-basetool-scope.md#paired-live-readback-at-1f7afe765)
cover both directions of the contract reward links and the outstanding Shop identifiers.

The original isolated launcher profile gave a null public patch on LIVE.
A second Full run with matching logs and a separate SDK lookup both returned
`4.10.3` for Build 13220821. That Full run took 1,662.078 s and peaked at 36.061 GB
of private memory. The SDK check took 0.852 s and stayed below 0.964 GB including
helpers. This additional comparison covers the public patch field only.

Run complete-catalog text verification against each same-Build Full catalog with the
selected localization inputs. Compare the canonical tables with their text sources.
Record the verifier revision and measure its processes separately from SDK cold queries.

Keep each marker API and SDK query below 2 GB including helpers. Time expensive calls
separately. Check cold, changed-Build and warm caches, cancellation and failure recovery.
The [installed SDK comparisons](https://github.com/p4kx-org/p4kx/issues/1166) distinguish
the producer revision from the verifier. Keep that distinction when repeating a check.

- Compare the selected SDK datasets against ordered rows from the same-Build Normal Full
  catalog. Repeat the marker queries in fresh processes and include helpers in the memory
  bound. Cover facilities, inventory exclusions, resource topology, crafting stations and
  equipment. [Installed SDK comparison procedure](catalog-sdk-comparisons.md#comparison-and-process-peaks)
- At `489c93e62`, the Loot container and Shop comparisons matched the Full documents above.
  Fresh lookups reproduced one physical container and one inventory path per Build.
  The four individual calls stayed below 1.19 GB including helpers.
- At `1f7afe765`, the [location checks](catalog-sdk-comparisons.md#installed-location-results)
  matched both ordered tables and a physical grid on each Build. LIVE had an available table
  with zero typed locations and 517 grids. PTU had 3,211 typed locations and 536 grids.
  All six cold queries stayed below 1 GB. Three missing container references on LIVE and
  six on PTU limit those conclusions to reachable rows.
- At verifier `b2ebbaa3a`, mission context routes matched both Full documents
  from `1f7afe765`. An empty array contributes no element origins. The first
  LIVE comparison required such origins and failed. Keep that failed receipt
  separate from the corrected comparisons. Five isolated queries per Build
  passed with peak bounds of 1,787,834,368 bytes on LIVE and 1,835,978,752
  bytes on PTU. The two comparisons also read the reference catalog and exceeded
  2 GB. Only the isolated processes measure the SDK memory requirement.

### Selective game data

Use the same Archive, language selection and physical Record identities on both sides
of each comparison. The following checks distinguish authored settings from runtime
outcomes.

| Query | Candidate check |
| --- | --- |
| [Board candidates](catalog-contract-queries.md) | Run the [summary and board link comparisons](../crates/p4kx-export/tests/real_archive/real_archive_contract_summary_projection.rs) on both Builds. Preserve independent release flags, prerequisite sharing and missing slots even when the Build has no boards. |
| [Contract conditions](catalog-contract-queries.md) | Compare mixed and exclusion-only groups, dangling tag GUIDs and linked hauling options in the summary and detail projections. |
| [Arena Commander presets](catalog-sdk.md#arena-commander-spawn-loadout-presets) | Verify the physical mode and layer join, ordered preset slots, localized labels, media references and the `absent` state for fields missing in older Builds. [SDK regression](../crates/p4kx-export/tests/it/arena_loadout_presets.rs) |
| [Placed assets](nyx-asset-queries.md) | Check independent navigation polygons, local child and entity coordinates, multiple targets, material slots and texture candidates. |
| [Shared styles](cli-json.md#shared-style-declarations) | Compare declarations and markers in both provenance modes. Check the effect of selected and unselected broken brands on completeness. |
| [Record streams](record-json.md) | Check ordered bytes and companion addresses across flushes, cancellation and peak private memory with a large multi-Record selection. |
| [Navigation](catalog-location-navigation.md) | Check [target resolution](../crates/p4kx-export/tests/catalog_schema/sdk_starmap_navigation.rs) including missing identities and preset object types. |
| [Item storage](catalog-inventory-storage.md) | Compare [joined items](../crates/p4kx-export/tests/catalog_schema/sdk_item_storage.rs) and [fit decisions](../crates/p4kx-export/src/equipment_storage_fit_tests.rs). Keep unknown restrictions distinct from rejection. |
| [Location inventories](catalog-location-inventories.md) | Check [localization fallback](../crates/p4kx-extraction/tests/it/localization_lookup.rs) independently of inventory access. |
| [Ship facilities](catalog-ship-facilities.md) | Compare [room occurrences](../crates/p4kx-export/tests/real_archive/real_archive_facility_interior_sdk.rs) and mounted placements. Preserve repeated physical occurrences. |
| [Vehicle data](ship-base-data.md) | Check [variant running gear](../crates/p4kx-assembly/src/vehicle/running_gear_tests.rs) and [shared paints](../crates/p4kx-export/tests/it/catalog_paints_shared_family.rs). |
| [Screen bindings](cli-json.md) | Check [physical canvas selection and output](../crates/p4kx/tests/it/ui_bindings.rs). Preserve the underlying value when a widget changes its presentation. |

Run the selected PTU board and item reward probe with
`P4KX_PTU_CONTRACT_WITNESSES` and the localized pool census with
`P4KX_BLUEPRINT_POOL_WITNESS_GUID`. Bind both to the matching installed Build through
`P4KX_NEW_SDK_BUILD`. Keep the nominated physical Records and expected values in
the private test inputs. Measure each SDK probe in a separate process.

### Media and conversion

The XML reference check at `1f7afe765` compared one CDF and one CHRPARAMS
tree on each installed Build. Both matched on LIVE 13220821 and PTU 13359551,
with seven verified artifacts per Build and no allowances. The selected
inputs had identical bytes across Builds. These are two distinct examples
among 5,985 LIVE and 6,041 PTU candidates.

Check deterministic provider selection, missing targets, retained bytes and hashes, expected texture
outputs and recovery after conflict, cancellation or I/O failure. Count opaque chunks separately from
decoded fields. Exercise synthetic audio routing, selection, curves, transitions and unknown objects.
Record any limits on playback equivalence.

The rehearsed Windows x64 executable at merge `b2412319f` produced three synthetic
packages that passed local import with two renders in Blender 5.3.0. On copies of these
packages, the [Character check](../blender_addon/tests/verify_character_skin.py) verified
three joints and 72 vertices at rest, at seven animation times and during an independent
head turn. All position errors stayed below 0.00001 m. This local check covers rigid
weights with a neutral expression.

The [native exchange](https://github.com/p4kx-org/p4kx/actions/runs/47509246389)
at merge `50754a40d` imported Assembly, Livery and Character packages from each of
five producers. Linux ARM64 used Blender 5.2.2. The other four targets each used
5.2.3 and 5.3.0. All 135 imports passed without rendering. The 45 Character
reports agreed on scene, mesh, receipt and importer hashes. The largest measured
position error was below 0.00000763 m. Repeat the exchange for the release build.

Run the repository [import checks](../blender_addon/tests/verify_exported_package.py) in a disposable
Blender process. Record versions, settings, level of detail and fixture identity. Compare hierarchy,
helpers, topology, bounds, bind poses, textures, material channels and animation samples with source
and GLB data. Keep reference limits explicit for face rotations, additive composition, animated
`noRotation`, runtime screens, emblem placement, stencil overlap and tint flags. For example, the
Ursa observation establishes red over blue. It leaves green overlap unresolved. Preserve that limit
when reporting agreement between GLB and Blender.

### Native packages and physical desktop

[Workspace CI](https://github.com/p4kx-org/p4kx/actions/runs/48961824923)
passed 36 jobs at `c3b62dab4`, including all five native Blender add-on checks.
The [Apple Silicon build](https://github.com/p4kx-org/p4kx/actions/runs/48961824923/job/150593046961)
ran the full test suite, so the separate test partition was skipped.

The [five-target rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/48961825101)
passed on the first attempt at signed PR head `c3b62dab4` and merge `9b78efe35`.
The two revisions have the same source tree. Independent verification matched all 48
[assembled files](https://github.com/p4kx-org/p4kx/actions/runs/48961825101/artifacts/16614170410)
to six producer artifacts and both checksum lists. The set includes 13 native packages,
15 binary SBOMs and five native runtime records.

Both Windows targets passed the portable and installed checks. The four MSI journals
contain 1,744 events. The Product checks confirmed all six
[AMD64 transitions](https://github.com/p4kx-org/p4kx/actions/runs/48961825101/job/150605803155)
and seven [ARM64 transitions](https://github.com/p4kx-org/p4kx/actions/runs/48961825101/job/150605329846).
Both [AMD64 PATH](https://github.com/p4kx-org/p4kx/actions/runs/48961825101/job/150605323843)
and [ARM64 PATH](https://github.com/p4kx-org/p4kx/actions/runs/48961825101/job/150604917040)
checks passed with the matching installers.

[macOS 26.7.3 (25G342)](https://github.com/p4kx-org/p4kx/actions/runs/48961825101/job/150608972336)
and [macOS 27.0.1 (26A434)](https://github.com/p4kx-org/p4kx/actions/runs/48961825101/job/150608972383)
mounted the same ad hoc signed DMG read-only and ran the relocated bundle.
Both imported the packaged add-on in native Blender 5.2.4.
Verify the tag's signing mode, scans and attestations separately. The physical
Windows AMD64 desktop check requires the actual tag package.

#### Earlier rehearsals

Workspace CI and the five-target package rehearsal passed at signed PR head
`2e8301f5d` and package merge `5d0e392e`. The Apple Silicon job ran the native test
suite, doctests and schema tests.
[Workspace CI](https://github.com/p4kx-org/p4kx/actions/runs/48014950819) ·
[Package rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/48014950862) ·
[Apple Silicon test steps](https://github.com/p4kx-org/p4kx/actions/runs/48014950819/job/147302337098)

Both Windows architectures passed the portable checks. The four MSI PATH and Product
workers returned successfully after cleanup and validated the admitted input digests
across 1,744 journal events.
[Windows package jobs](https://github.com/p4kx-org/p4kx/actions/runs/48014950862)

The minimum guest ran macOS 26.7.2 (25G332), and the current guest ran macOS 27.0.1
(26A434). Both verified the same DMG and imported the packaged add-on with native
Blender 5.2.4.
[macOS 26 guest](https://github.com/p4kx-org/p4kx/actions/runs/48014950862/job/147332682801) ·
[macOS 27 guest](https://github.com/p4kx-org/p4kx/actions/runs/48014950862/job/147332682785)

[Workspace CI](https://github.com/p4kx-org/p4kx/actions/runs/47901477883) passed 36 jobs
at signed head `a40a214fb`. The [package rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47901478606)
passed on attempt 3 with the same source tree. The independent replay matched 48
checksum subjects over both digest lists, 13 packages, 15 binary SBOMs and five native
runtime receipts. The Windows installer results cover 1,744 journal events and all
13 Product transitions. The [minimum Apple Silicon guest](https://github.com/p4kx-org/p4kx/actions/runs/47901478606/job/146973548997)
ran macOS 26.7.2 (25G332) and verified the producer DMG and Blender add-on.

[Workspace CI](https://github.com/p4kx-org/p4kx/actions/runs/47776342364) and the
[native package rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47776342482)
passed at `8978ee941`. Both Windows CPU variants ran the package lifecycle tests.

At `942b0f0ef`, the [package rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47675996292)
passed on retry. The first Windows x64 Product job stopped reporting during the
upgrade and timed out. A second runner using the same image and nine identical
input files completed the job in 146 seconds. The interruption remains unexplained.

The [five-target rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47668771822)
at `27388bb5e` (merge `e75807d2d`) passed on the first attempt. Independent
verification matched 48 checksum subjects, including 13 packages, 15 binary
SBOMs and five runtime receipts. Both macOS hosts verified the disk image.
Replay covered 1,744 Windows Installer events across four journals.

[Workspace CI](https://github.com/p4kx-org/p4kx/actions/runs/47538934184)
passed at `0b9fc79e7` (merge `c89eb12a9`). The five native receipts matched
their jobs and recorded successful execution without an audio device. All
five leave physical playback unchecked.

At `0b9fc79e7`, both Windows architectures passed the
[package jobs](https://github.com/p4kx-org/p4kx/actions/runs/47538934254)
on the first attempt. All 56 progress samples, four returns and nine pre-launch
confirmations matched. A separate replay checked 1,744 worker events in that run
and another 1,744 in the [previous rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47533405838).
The [macOS producer](https://github.com/p4kx-org/p4kx/actions/runs/47538934254/job/145732749842)
failed to open its signed image for verification. No combined package resulted.
Repeat the [two-host image checks](macos-support.md#dmg-signing-and-updates)
and require both verified image digests at assembly.

The previous rehearsal at `64ecded83` passed. Its
[assembled files](https://github.com/p4kx-org/p4kx/actions/runs/47533405838/artifacts/15940321946)
matched all 48 checksum subjects, 13 packages, 15 binary SBOMs and five runtime
receipts under the checks at `0b9fc79e7`. Those receipts predate the separate
verified image digests.

At `75e35978e`, the [package rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47517333678)
passed on the first attempt. All 54 Windows progress samples and four returns matched
their jobs. The complete Product journals confirmed all four x64 and five ARM64
observations requested before process launch. A pre-launch observation establishes
which operation was about to run. Only its result proves completion.

An independent check matched all 48 [assembled subjects](https://github.com/p4kx-org/p4kx/actions/runs/47517333678/artifacts/15932944258)
to the tree of `75e35978e`. They include 13 native packages, 15 binary SBOMs
and five runtime receipts. Repeat signature and scan checks on the tag artifacts.

The [native CI receipts](https://github.com/p4kx-org/p4kx/actions/runs/47517333528)
at merge `433175a12` report a successful no-device test on Windows and Linux
for both architectures and on Apple Silicon. All five leave physical audio unchecked.
The Windows desktop check below still requires the actual tag package.

#### Earlier package comparison

[CI](https://github.com/p4kx-org/p4kx/actions/runs/47481736852) and the
[five-target rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47481736793)
passed at `1f7afe765`. The tested merge `b2412319f` has the same tree.
Independent verification matched the [assembled files](https://github.com/p4kx-org/p4kx/actions/runs/47481736793/artifacts/15918826530)
to the signed revision. The 48 subjects include 13 native packages, 15 binary SBOMs
and five runtime receipts. Reassembly reproduced the SHA-256 and SHA3-512 lists and
[both release texts](https://github.com/p4kx-org/p4kx/actions/runs/47481736793/artifacts/15918751932)
byte for byte. The local Blender build reproduced the 44-member ZIP.

Both [Windows package checks](windows-packages.md#native-verification-and-supported-windows-evidence)
passed on the first attempt. Both Product journals matched their runtime records.
The four MSI jobs produced 46 progress samples and four successful returns. The local
blocked-transfer test exercised the standby helper. None of the four hosted logs
reported a switch to it. The [intermittent loss of contact](https://github.com/p4kx-org/p4kx/issues/1114)
remains unexplained.

The [minimum](https://github.com/p4kx-org/p4kx/actions/runs/47481736793/job/145564790007)
and [current](https://github.com/p4kx-org/p4kx/actions/runs/47481736793/job/145564790005)
Apple Silicon guests ran macOS 26.7.2 (25G332) and 27.0.1 (26A434). Both verified relocation,
symlink execution and Blender 5.2.4. The rehearsal used ad-hoc signatures. Check the
tag's actual distribution mode and bytes separately.

#### Release procedure

1. Follow [CI](../.github/workflows/ci.yml) with the pinned compiler and test runner. Record synthetic
   tests, doctests, Clippy, layers and native no-device audio coverage. Exercise the packaged CLI, GUI
   and MCP on each [native target](supported-platforms.md#five-target-verification-for-v050).
   Record runner and OS versions, CPU and binary hashes. Cross-builds and emulation cannot establish
   native execution.
2. Verify Windows MSI and ZIP and Linux tar.gz, AppImage, deb and Flatpak on both AMD64 and ARM64.
   Exercise the applicable launchers, installation, upgrade, rollback, removal and profile preservation.
   Mount the same Apple Silicon DMG read-only on macOS 26 and the approved current hosted runner.
   Follow the [macOS checks](macos-support.md) for relocation, symlinks, deployment targets, discovery,
   Guard, Blender and signing. Record the reason and first-launch steps for permitted ad-hoc signing.
   A failure of configured signing or notarization blocks release.
3. Use the original tag-triggered [Release](../.github/workflows/release.yml) run's Windows AMD64 MSI
   or ZIP on the maintainer's physical desktop. Match package and GUI hashes. Record host details,
   picker cancellation and file hashes, clipboard round trips, viewer, GPU observation, audio playback,
   pause, seek, stop and the matching no-device test. Follow the [desktop procedure](supported-platforms.md#windows-amd64-desktop-verification)
   and [receipt intake](../.github/workflows/windows-desktop-device-evidence.yml). Mark unobserved
   physical behavior elsewhere as unverified. Hosted runs cover a separate scope.
4. Check [release assembly](../.github/scripts/assemble-release.ps1) against five runtime records,
   thirteen packages and fifteen target/application SBOMs. Match update links, notices, licenses,
   checksums, signing policy, scan results and attestations to the exact bytes. Verify the Blender
   extension separately. Reconcile installation, schema, export and reference docs and the
   [changelog](../CHANGELOG.md) before closing the gate.

Before tagging, [fold the pending fragments](../CONTRIBUTING.md#preparing-the-changelog)
using the intended release date and check the generated notes. After the approved merge,
verify that the [desktop receipt workflow](../.github/workflows/windows-desktop-device-evidence.yml)
offers **Run workflow** on the default branch `main`. Confirm approval for the production
tag on that merge commit, including possible package uploads to VirusTotal.

The original tag run supplies the exact package and runtime receipt for the Windows desktop
check. Once that run finishes,
[submit the receipt](supported-platforms.md#submit-the-windows-desktop-receipt) on the same tag.
Wait for both successful validation and approval to publish before rerunning the failed jobs
of the original run. The workflow publishes automatically after successful assembly. Keep
the gate open until the tagged assembly verifies the receipt, scans and attestations.

## Issue map

Each row gives representative entry points. Follow the linked issue for its full acceptance criteria.
When a reader or test moves, update its link here. Keep detailed procedures in the linked contracts.

### Platforms and delivery

| Scope | Issues | Source | Checks | Contract |
| --- | --- | --- | --- | --- |
| Toolchain pins and test shards | [#1042](https://github.com/p4kx-org/p4kx/issues/1042), [#1126](https://github.com/p4kx-org/p4kx/issues/1126) | [Toolchain](../xtask/src/toolchain.rs) | [Native Rust checks](../.github/actions/check-native-rust/action.yml) | [Supported platforms](supported-platforms.md) |
| Native matrix and update targets | [#1113](https://github.com/p4kx-org/p4kx/issues/1113) | [Target matrix](../.github/scripts/read-platform-matrix.ps1) | [Matrix checks](../.github/scripts/test-release-matrix.ps1) | [Supported platforms](supported-platforms.md), [macOS support](macos-support.md) |
| Windows packages and upgrades | [#1114](https://github.com/p4kx-org/p4kx/issues/1114) | [Package workflow](../.github/workflows/release-windows-native.yml) | [Runtime receipts](../.github/scripts/record-windows-release-runtime.ps1), [MSI completion](../.github/scripts/test-msi-foreground.ps1) | [Windows packages](windows-packages.md), [MSI fixture](msi-native-fixture.md) |
| Clipboard and desktop receipt | [#1040](https://github.com/p4kx-org/p4kx/issues/1040) | [GUI features](../crates/p4kx-gui/Cargo.toml) | [GUI platform](../crates/p4kx-gui/tests/it/linux_platform.rs), [Receipt validation](../.github/scripts/test-windows-desktop-device-evidence.ps1) | [Windows clipboard](windows-clipboard.md) |
| Linux packages, smoke and installation | [#827](https://github.com/p4kx-org/p4kx/issues/827), [#1022](https://github.com/p4kx-org/p4kx/issues/1022), [#1023](https://github.com/p4kx-org/p4kx/issues/1023), [#1024](https://github.com/p4kx-org/p4kx/issues/1024) | [Package workflow](../.github/workflows/release-linux.yml) | [Package contract](../.github/scripts/test-linux-package-contract.ps1) | [Linux packages](linux-packages.md) |
| Linux profile paths, GUI, audio and Blender | [#1015](https://github.com/p4kx-org/p4kx/issues/1015), [#1019](https://github.com/p4kx-org/p4kx/issues/1019), [#1020](https://github.com/p4kx-org/p4kx/issues/1020), [#1021](https://github.com/p4kx-org/p4kx/issues/1021) | [Platform folders](../crates/p4kx-foundation/src/platform_folders.rs), [Audio device](../crates/p4kx-gui/src/audio/device.rs) | [GUI platform](../crates/p4kx-gui/tests/it/linux_platform.rs), [Audio device](../crates/p4kx-gui/tests/it/audio_device.rs) | [Profile folders](profile-folders.md), [Blender package](blender-package.md) |
| Prefix discovery, launcher logs and process checks | [#1016](https://github.com/p4kx-org/p4kx/issues/1016), [#1017](https://github.com/p4kx-org/p4kx/issues/1017), [#1030](https://github.com/p4kx-org/p4kx/issues/1030), [#1037](https://github.com/p4kx-org/p4kx/issues/1037), [#1038](https://github.com/p4kx-org/p4kx/issues/1038) | [Wine discovery](../crates/p4kx-channels/src/wine.rs), [Process tree](../crates/p4kx-guard/src/proc_tree.rs) | [Wine context](../crates/p4kx-channels/src/wine_context_tests.rs), [Process list](../crates/p4kx-guard/src/proc_tree/tests.rs) | [Channel discovery](channel-discovery.md), [Game process check](game-process-check.md) |
| Case-sensitive paths and texture parts | [#1018](https://github.com/p4kx-org/p4kx/issues/1018), [#1035](https://github.com/p4kx-org/p4kx/issues/1035) | [Directory index](../crates/p4kx-media/src/directory_index.rs) | [Directory texture lookup](../crates/p4kx-media/src/directory_texture_lookup_tests.rs) | [Disk textures](disk-textures.md) |

### Archive and shared output contracts

| Scope | Issues | Source | Checks | Contract |
| --- | --- | --- | --- | --- |
| Independent reference manifests and byte comparisons | [#1103](https://github.com/p4kx-org/p4kx/issues/1103), [#1104](https://github.com/p4kx-org/p4kx/issues/1104), [#1105](https://github.com/p4kx-org/p4kx/issues/1105) | [Reference manifest](../crates/p4kx-extraction/tests/reference/reference_manifest.rs) | [Byte comparison](../crates/p4kx-extraction/tests/reference/bytes.rs), [Manifest coverage](../crates/p4kx-extraction/tests/reference/mutation_manifest_coverage.rs) | [Differential verification](differential-verification.md) |
| Archive membership, extensions and installation | [#1106](https://github.com/p4kx-org/p4kx/issues/1106), [#1107](https://github.com/p4kx-org/p4kx/issues/1107), [#1168](https://github.com/p4kx-org/p4kx/issues/1168) | [End records](../crates/p4kx-archive/src/end_records.rs), [Installation](../crates/p4kx-archive/src/installation.rs) | [End record selection](../crates/p4kx-archive/tests/it/end_record_selection.rs), [Layout v2 extensions](../crates/p4kx-archive/tests/it/layout_v2_extensions.rs), [Installation v2](../crates/p4kx-archive/tests/it/installation_v2.rs) | [Archive v2 directory](archive-v2-directory.md), [Archive installation status](archive-installation-status.md) |
| Archive layout and signatures | [#1108](https://github.com/p4kx-org/p4kx/issues/1108) | [Archive provider](../crates/p4kx-media/src/archive_provider.rs) | [Archive layout](../crates/p4kx-media/tests/it/archive_layout.rs) | [Archive source metadata](archive-source-metadata.md), [Media archive layout](media-archive-layout.md) |
| Archive key status and cached results | [#1118](https://github.com/p4kx-org/p4kx/issues/1118), [#1121](https://github.com/p4kx-org/p4kx/issues/1121), [#1123](https://github.com/p4kx-org/p4kx/issues/1123) | [Archive key state](../crates/p4kx-export/src/archive_key_use.rs), [Key report](../crates/p4kx-mcp/src/key_report.rs), [Key stamp](../crates/p4kx-mcp/src/key_stamp.rs) | [CLI key status](../crates/p4kx/tests/it/catalog_key.rs), [Archive key cache](../crates/p4kx-mcp/tests/server/archive_key_cache.rs) | [ADR 0353](adr/0353-exports-state-whether-the-archive-key-was-there.md) |
| MCP query output schema | [#1127](https://github.com/p4kx-org/p4kx/issues/1127) | [Query](../crates/p4kx-mcp/src/query.rs) | [Query output schema](../crates/p4kx-mcp/tests/server/query_output_schema.rs) | [Query](query.md), [ADR 0358](adr/0358-query-selection-is-complete-or-explicitly-failed.md) |
| Field origins and markers | [#1125](https://github.com/p4kx-org/p4kx/issues/1125) | [Field origin](../crates/p4kx-extraction/src/field_origin.rs) | [Source value field origins](../crates/p4kx-export/tests/it/source_value_field_origins.rs), [Consumer parity](../crates/p4kx-export/tests/it/catalog_provenance_consumer.rs), [Mixed media origin oracle](../crates/p4kx-media/tests/it/mixed_media_origin_oracle.rs) | [ADR 0357](adr/0357-source-encryption-provenance-is-explicit-per-data-value.md), [Source origin](source-origin.md) |

### Catalog publication and consumers

| Scope | Issues | Source | Checks | Contract |
| --- | --- | --- | --- | --- |
| Schema, health and safe publication | [#1048](https://github.com/p4kx-org/p4kx/issues/1048), [#1049](https://github.com/p4kx-org/p4kx/issues/1049) | [Catalog build](../crates/p4kx-export/src/build.rs), [Export health](../crates/p4kx-export/src/export_health.rs) | [Export health](../crates/p4kx-export/tests/it/export_health.rs), [File publication](../crates/p4kx-export/tests/it/catalog_file.rs) | [Export health](catalog-export-health.md), [ADR 0356](adr/0356-catalog-v3-uses-canonical-source-typed-tables.md) |
| Field coverage and installed Build deltas | [#1050](https://github.com/p4kx-org/p4kx/issues/1050), [#1145](https://github.com/p4kx-org/p4kx/issues/1145) | [Field inventory](../crates/p4kx-export/tests/field_verification/main.rs) | [Dataset owners](../crates/p4kx-export/tests/catalog_schema/dataset_owners.rs), [Ownership tests](../crates/p4kx-export/tests/catalog_schema/dataset_ownership.rs) | [Field verification](catalog-field-verification.md), [PTU export compatibility audit](ptu-export-compatibility-audit.md) |
| Complete packaged exports | [#1151](https://github.com/p4kx-org/p4kx/issues/1151) | [File writer](../crates/p4kx-export/src/catalog_file_write.rs) | [Installed preflight](../crates/p4kx-export/tests/real_archive/real_archive_catalog_preflight.rs), [Stream parity](../crates/p4kx-export/tests/real_archive/real_archive_catalog_stream_parity.rs) | [Partitioning](catalog-partitioning.md) |
| Selective SDK access and refresh | [#1165](https://github.com/p4kx-org/p4kx/issues/1165), [#1166](https://github.com/p4kx-org/p4kx/issues/1166) | [Queries](../crates/p4kx-export/src/catalog_queries.rs) | [SDK dataset coverage](../crates/p4kx-export/tests/catalog_schema/sdk_dataset_coverage.rs), [Refresh cache](../crates/p4kx-export/tests/it/catalog_consumer_refresh_cache.rs), [Installed refresh](../crates/p4kx-export/tests/real_archive/consumer_refresh_routes.rs) | [Catalog SDK](catalog-sdk.md), [VerseKit integration](versekit-integration.md) |
| Contract and loadout timing | [#1185](https://github.com/p4kx-org/p4kx/issues/1185) | [Summaries](../crates/p4kx-export/src/contract_summary_query.rs), [Loadout visitor](../crates/p4kx-export/src/equipment_loadout_visit.rs) | [Summary parity](../crates/p4kx-export/tests/it/catalog_contract_query_summaries.rs), [Installed visitor](../crates/p4kx-export/tests/real_archive/real_archive_loadout_visitor_sdk.rs) | [ADR 0401](adr/0401-contract-sdk-selection-retains-global-join-dependencies.md), [ADR 0410](adr/0410-equipment-sdk-shares-original-family-readers-and-canonical-variant-choices.md) |
| Reduced export and links | [#1177](https://github.com/p4kx-org/p4kx/issues/1177) | [Reduced export](../crates/p4kx-export/src/reduced_basetool/api.rs) | [CLI output](../crates/p4kx/tests/it/catalog_basetool.rs) | [Basetool scope](catalog-basetool-scope.md) |
| All languages and text classification | [#1041](https://github.com/p4kx-org/p4kx/issues/1041), [#1079](https://github.com/p4kx-org/p4kx/issues/1079) | [Language sources](../crates/p4kx-export/src/catalog_language_sources.rs) | [Language sources](../crates/p4kx-export/tests/it/catalog_language_sources.rs), [Installed item texts](../crates/p4kx-export/tests/real_archive/real_archive_installed_all_item_texts.rs) | [Text forms](catalog-text-forms.md), [ADR 0346](adr/0346-localisation-verification-reads-source-lines-and-keeps-per-kind-baselines.md) |
| Purchase names and attachment short names | [#1160](https://github.com/p4kx-org/p4kx/issues/1160), [#1186](https://github.com/p4kx-org/p4kx/issues/1186) | [Item definition](../crates/p4kx-export/src/item_definition.rs) | [Item definitions](../crates/p4kx-export/tests/it/catalog_item_definitions.rs), [Installed LIVE item texts](../crates/p4kx-export/tests/real_archive/real_archive_live_item_texts.rs) | [Item definitions](catalog-item-definitions.md) |
| Physical variants, manufacturers and exosuits | [#1167](https://github.com/p4kx-org/p4kx/issues/1167), [#1169](https://github.com/p4kx-org/p4kx/issues/1169), [#1182](https://github.com/p4kx-org/p4kx/issues/1182) | [Equipment ship variants](../crates/p4kx-export/src/equipment_ship_variants.rs) | [Ship manufacturers](../crates/p4kx-export/tests/it/catalog_ship_manufacturers.rs), [Physical identity](../crates/p4kx-export/tests/it/catalog_ship_physical_identity.rs), [Exosuit parity](../crates/p4kx-export/tests/it/catalog_ship_exosuit_parity.rs) | [Ship base data](ship-base-data.md) |
| Store identities and non-flight-ready pledges | [#1183](https://github.com/p4kx-org/p4kx/issues/1183), [#1184](https://github.com/p4kx-org/p4kx/issues/1184) | [Equipment ship store slug query](../crates/p4kx-export/src/equipment_ship_store_slug_query.rs), [Ship store pledge](../crates/p4kx-export/src/ship_store_pledge.rs) | [Installed store slugs](../crates/p4kx-export/tests/real_archive/real_archive_store_slugs.rs), [SDK ship store pledge route](../crates/p4kx-export/tests/catalog_schema/sdk_ship_store_pledge_route.rs) | [ADR 0117](adr/0117-the-rsi-store-slugs-are-curated-data-in-p4kx-and-the-catalog-exports-them-as-the-kind-shipstoreslugs.md) |
| Port axes, fitting rules and mount editing | [#1087](https://github.com/p4kx-org/p4kx/issues/1087), [#1188](https://github.com/p4kx-org/p4kx/issues/1188) | [Default mount editability](../crates/p4kx-export/src/default_mount_editability.rs) | [Item alignment links](../crates/p4kx-export/tests/it/catalog_item_alignment_links.rs), [Editability](../crates/p4kx-export/tests/it/catalog_default_mount_editability.rs) | [Item port alignment](catalog-item-port-alignment.md), [Item definitions](catalog-item-definitions.md) |

### Catalog domains

| Scope | Issues | Source | Checks | Contract |
| --- | --- | --- | --- | --- |
| Commodity identities, packaging and quality | [#1044](https://github.com/p4kx-org/p4kx/issues/1044), [#1069](https://github.com/p4kx-org/p4kx/issues/1069) | [Commodity](../crates/p4kx-export/src/commodity.rs) | [Commodity sources](../crates/p4kx-export/tests/it/commodity_v3_source.rs), [Packaging](../crates/p4kx-export/tests/it/catalog_resource_1069_packaging.rs) | [Commodity types](catalog-commodity-types.md) |
| Shops, loot themes and tables | [#847](https://github.com/p4kx-org/p4kx/issues/847), [#1070](https://github.com/p4kx-org/p4kx/issues/1070), [#1178](https://github.com/p4kx-org/p4kx/issues/1178) | [Shop inventory resolution](../crates/p4kx-export/src/shop_inventory_resolution.rs), [Loot definition catalog](../crates/p4kx-export/src/loot_definition_catalog.rs) | [Shop inventory resolution](../crates/p4kx-export/tests/it/catalog_shop_inventory_resolution.rs), [Export complete loot source](../crates/p4kx-export/tests/it/export_complete_loot_source.rs) | [Shops and terminals](shops-and-terminals.md), [Loot source](catalog-loot-source.md) |
| Consumables, inventory bounds and recovery | [#1057](https://github.com/p4kx-org/p4kx/issues/1057), [#1071](https://github.com/p4kx-org/p4kx/issues/1071), [#1080](https://github.com/p4kx-org/p4kx/issues/1080) | [Consumable tables](../crates/p4kx-export/src/consumable_tables.rs), [Recovery](../crates/p4kx-export/src/recovery.rs) | [Inventory bounds staging](../crates/p4kx-export/tests/it/catalog_inventory_bounds_staging.rs), [Consumables](../crates/p4kx-export/tests/it/catalog_consumables.rs), [Recovery nested](../crates/p4kx-export/tests/it/catalog_recovery_nested.rs) | [Consumables](catalog-consumables.md), [Inventory interactions](catalog-inventory-interactions.md) |
| Research, quality and crafting positions | [#1076](https://github.com/p4kx-org/p4kx/issues/1076), [#1144](https://github.com/p4kx-org/p4kx/issues/1144) | [Crafting](../crates/p4kx-export/src/crafting.rs) | [Crafting research graph](../crates/p4kx-export/tests/it/crafting_research_graph.rs), [Crafting quality positions](../crates/p4kx-export/tests/it/catalog_crafting_quality_positions.rs) | [Blueprints](catalog-blueprints.md), [Quality](catalog-quality.md) |
| Item durability, shields and vehicle armor | [#1054](https://github.com/p4kx-org/p4kx/issues/1054), [#1058](https://github.com/p4kx-org/p4kx/issues/1058), [#1062](https://github.com/p4kx-org/p4kx/issues/1062) | [Durability](../crates/p4kx-export/src/catalog_durability.rs), [Vehicle armor](../crates/p4kx-export/src/catalog_vehicle_armor.rs) | [Durability lifecycle](../crates/p4kx-export/tests/it/catalog_durability_lifecycle.rs), [Shield](../crates/p4kx-export/tests/it/catalog_shield.rs), [Vehicle armor](../crates/p4kx-export/tests/it/catalog_vehicle_armor.rs) | [Durability](catalog-durability.md), [Shield generators](catalog-shield-generators.md), [Vehicle armor](catalog-vehicle-armor.md) |
| Authored item actions and operating data | [#1051](https://github.com/p4kx-org/p4kx/issues/1051), [#1052](https://github.com/p4kx-org/p4kx/issues/1052), [#1053](https://github.com/p4kx-org/p4kx/issues/1053) | [Ammo definition](../crates/p4kx-export/src/ammo_definition.rs), [Weapon action](../crates/p4kx-export/src/weapon_action.rs) | [Ammo definitions](../crates/p4kx-export/tests/it/catalog_ammo_definitions.rs), [Weapon action wrappers](../crates/p4kx-export/tests/it/catalog_weapon_action_wrappers.rs), [Weapon operating](../crates/p4kx-export/tests/it/catalog_weapon_operating.rs) | [Ammo definitions](catalog-ammo-definitions.md) |
| Equipment configuration and effects | [#1056](https://github.com/p4kx-org/p4kx/issues/1056), [#1077](https://github.com/p4kx-org/p4kx/issues/1077), [#1078](https://github.com/p4kx-org/p4kx/issues/1078) | [Equipment query](../crates/p4kx-export/src/equipment_query.rs), [Missile configuration](../crates/p4kx-export/src/catalog_missile_configuration.rs) | [Missile configuration](../crates/p4kx-export/tests/it/catalog_missile_configuration.rs), [EMP](../crates/p4kx-export/tests/it/catalog_emp.rs), [Hacking SDK](../crates/p4kx-export/tests/it/catalog_hacking_sdk.rs) | [Missiles](catalog-missiles.md), [EMP](catalog-emp.md), [Countermeasure emitters](catalog-countermeasure-emitters.md) |
| Drive, flight and fuel definitions | [#1055](https://github.com/p4kx-org/p4kx/issues/1055), [#1060](https://github.com/p4kx-org/p4kx/issues/1060), [#1061](https://github.com/p4kx-org/p4kx/issues/1061) | [Flight configuration tables](../crates/p4kx-export/src/flight_configuration_tables.rs) | [Quantum](../crates/p4kx-export/tests/it/catalog_quantum.rs), [Fuel capacity](../crates/p4kx-export/tests/it/catalog_fuel_capacity.rs), [Installed flight digests](../crates/p4kx-export/tests/real_archive/real_archive_installed_flight_digests.rs) | [Quantum drives](catalog-quantum-drives.md), [Flight configurations](catalog-flight-configurations.md), [Fuel capacity](catalog-fuel-capacity.md) |
| Resource states and installed network topology | [#1059](https://github.com/p4kx-org/p4kx/issues/1059), [#1064](https://github.com/p4kx-org/p4kx/issues/1064) | [Resource network read](../crates/p4kx-export/src/catalog_resource_network_read.rs) | [Resource network](../crates/p4kx-export/tests/it/catalog_resource_network.rs), [Installed topology](../crates/p4kx-export/tests/it/catalog_resource_topology_physical_loadout.rs) | [Resource components](catalog-resource-components.md), [Resource topology](catalog-resource-topology.md) |
| Facilities, cargo capacity and loading | [#1063](https://github.com/p4kx-org/p4kx/issues/1063), [#1152](https://github.com/p4kx-org/p4kx/issues/1152), [#1153](https://github.com/p4kx-org/p4kx/issues/1153) | [Cargo settings](../crates/p4kx-export/src/catalog_v3/cargo_globals.rs), [Facility](../crates/p4kx-export/src/catalog_facility.rs) | [Facility instances](../crates/p4kx-export/tests/it/catalog_facility_instances.rs), [Ship cargo mixed mounts](../crates/p4kx-export/tests/it/catalog_ship_cargo_mixed_mounts.rs), [Cargo globals](../crates/p4kx-export/tests/it/catalog_cargo_globals.rs) | [Ship facilities](catalog-ship-facilities.md), [Cargo loading](catalog-cargo-loading.md) |
| Mining globals, definitions and locations | [#846](https://github.com/p4kx-org/p4kx/issues/846), [#1164](https://github.com/p4kx-org/p4kx/issues/1164), [#1170](https://github.com/p4kx-org/p4kx/issues/1170) | [Mining](../crates/p4kx-export/src/mining.rs) | [Mining configurations](../crates/p4kx-export/tests/it/catalog_mining_configurations.rs), [Mineable SDK](../crates/p4kx-export/tests/it/catalog_mineable_sdk.rs), [Consumer refresh mining](../crates/p4kx-export/tests/it/catalog_consumer_refresh_mining.rs) | [Mining configurations](catalog-mining-configurations.md), [Mining resource queries](catalog-mining-resource-queries.md) |
| Planet resources, terrain and ecosystems | [#848](https://github.com/p4kx-org/p4kx/issues/848), [#849](https://github.com/p4kx-org/p4kx/issues/849), [#1083](https://github.com/p4kx-org/p4kx/issues/1083) | [Planet resource](../crates/p4kx-export/src/planet_resource.rs) | [SDK planet resource route](../crates/p4kx-export/tests/catalog_schema/sdk_planet_resource_route.rs), [Installed terrain parity](../crates/p4kx-export/tests/real_archive/real_archive_terrain_definition_sdk_parity.rs) | [Planet resources](catalog-planet-resources.md), [Terrain definitions](catalog-terrain-definitions.md) |
| Surface harvesting and system placements | [#844](https://github.com/p4kx-org/p4kx/issues/844), [#845](https://github.com/p4kx-org/p4kx/issues/845) | [Starmap](../crates/p4kx-export/src/starmap.rs) | [Harvest](../crates/p4kx-export/tests/it/catalog_harvest.rs), [Starmap container placement visit](../crates/p4kx-export/tests/it/starmap_container_placement_visit.rs) | [Starmap definitions](catalog-starmap-definitions.md), [Planet assets](catalog-planet-assets.md) |
| Navigation metadata and jump endpoints | [#1067](https://github.com/p4kx-org/p4kx/issues/1067), [#1068](https://github.com/p4kx-org/p4kx/issues/1068), [#1154](https://github.com/p4kx-org/p4kx/issues/1154) | [Jump point](../crates/p4kx-export/src/catalog_jump_point.rs) | [Starmap definitions contract](../crates/p4kx-export/tests/it/starmap_definitions_contract.rs), [Jump endpoints](../crates/p4kx-export/tests/it/catalog_jump_endpoints.rs) | [Starmap definitions](catalog-starmap-definitions.md), [Jump points](catalog-jump-points.md) |
| Tags, factions, jurisdiction and progression | [#1065](https://github.com/p4kx-org/p4kx/issues/1065), [#1066](https://github.com/p4kx-org/p4kx/issues/1066), [#1072](https://github.com/p4kx-org/p4kx/issues/1072), [#1073](https://github.com/p4kx-org/p4kx/issues/1073), [#1085](https://github.com/p4kx-org/p4kx/issues/1085) | [Faction identity definition](../crates/p4kx-export/src/faction_identity_definition.rs) | [Tags v3](../crates/p4kx-export/tests/it/catalog_tags_v3.rs), [Faction identity](../crates/p4kx-export/tests/it/catalog_faction_identity.rs), [Infractions](../crates/p4kx-export/tests/it/catalog_infractions.rs), [Reputation perks](../crates/p4kx-export/tests/it/reputation_perks.rs) | [Tags](catalog-tags.md), [Faction identities](catalog-faction-identities.md), [Law](catalog-law.md) |
| Location templates, entities and slots | [#816](https://github.com/p4kx-org/p4kx/issues/816), [#1074](https://github.com/p4kx-org/p4kx/issues/1074), [#1146](https://github.com/p4kx-org/p4kx/issues/1146), [#1171](https://github.com/p4kx-org/p4kx/issues/1171) | [Location template](../crates/p4kx-export/src/location_template.rs) | [Location configuration](../crates/p4kx-export/tests/it/catalog_location_configuration.rs), [Location entities](../crates/p4kx-export/tests/it/catalog_location_entities.rs), [Slots](../crates/p4kx-export/tests/it/catalog_location_resource_slots.rs) | [Location configuration](catalog-location-configuration.md), [Location vocabulary](catalog-location-vocabulary.md) |
| Positioned location physics grids | [#1180](https://github.com/p4kx-org/p4kx/issues/1180) | [Location physics](../crates/p4kx-export/src/location_physics.rs) | [Starmap location physics query](../crates/p4kx-export/tests/it/starmap_location_physics_query.rs) | [Location physics grids](catalog-location-physics-grids.md) |
| Location conditions and scoped properties | [#1011](https://github.com/p4kx-org/p4kx/issues/1011), [#1047](https://github.com/p4kx-org/p4kx/issues/1047) | [Mission property value read](../crates/p4kx-export/src/mission_property_value_read.rs) | [Scoped location failures](../crates/p4kx-export/tests/it/scoped_location_failures.rs), [Contract query places](../crates/p4kx-export/tests/it/catalog_contract_query_places.rs) | [Scoped locations](scoped-locations.md), [Mission property values](mission-property-values.md) |
| NPC spawns, encounters and mission properties | [#1082](https://github.com/p4kx-org/p4kx/issues/1082), [#1084](https://github.com/p4kx-org/p4kx/issues/1084) | [NPC spawn definition](../crates/p4kx-export/src/npc_spawn_definition.rs) | [Auto spawn definitions](../crates/p4kx-export/tests/it/catalog_auto_spawn_definitions.rs), [NPC spawn cycles](../crates/p4kx-export/tests/it/catalog_npc_spawn_cycles.rs) | [NPC spawn definitions](catalog-npc-spawn-definitions.md) |
| Boards, flow wrappers and events | [#1081](https://github.com/p4kx-org/p4kx/issues/1081), [#1086](https://github.com/p4kx-org/p4kx/issues/1086), [#1179](https://github.com/p4kx-org/p4kx/issues/1179) | [Subsumption event](../crates/p4kx-export/src/subsumption_event.rs), [Mission board](../crates/p4kx-export/src/catalog_mission_board.rs) | [Boards](../crates/p4kx-export/tests/it/catalog_mission_boards.rs), [Flow wrappers](../crates/p4kx-export/tests/it/flow_wrapper_tests.rs), [Subsumption event](../crates/p4kx-export/src/subsumption_event_tests.rs) | [Contract queries](catalog-contract-queries.md), [Subsumption events](catalog-subsumption-events.md) |
| Mission items, completion tags and rewards | [#1075](https://github.com/p4kx-org/p4kx/issues/1075), [#1148](https://github.com/p4kx-org/p4kx/issues/1148), [#1158](https://github.com/p4kx-org/p4kx/issues/1158) | [Mission item definition](../crates/p4kx-export/src/mission_item_definition.rs), [Contract reward](../crates/p4kx-export/src/contract_reward.rs) | [Mission item definitions](../crates/p4kx-export/tests/it/catalog_mission_item_definitions.rs), [Contract completion tag results](../crates/p4kx-export/tests/it/catalog_contract_completion_tag_results.rs), [Contract item rewards](../crates/p4kx-export/tests/it/catalog_contract_item_rewards.rs) | [Mission items](catalog-mission-items.md), [Contract generators](catalog-contract-generators.md) |
| Client profiles and radar options | [#1147](https://github.com/p4kx-org/p4kx/issues/1147), [#1157](https://github.com/p4kx-org/p4kx/issues/1157) | [Client profile settings](../crates/p4kx-export/src/client_profile_settings.rs), [Radar options](../crates/p4kx-export/src/catalog_radar_options.rs) | [Radar options SDK](../crates/p4kx-export/tests/it/catalog_radar_options_sdk.rs), [SDK client profile route](../crates/p4kx-export/tests/catalog_schema/sdk_client_profile_route.rs) | [Client profile settings](client-profile-settings.md) |
| Planet and radar audio | [#1149](https://github.com/p4kx-org/p4kx/issues/1149), [#1173](https://github.com/p4kx-org/p4kx/issues/1173) | [Procedural planet audio](../crates/p4kx-export/src/procedural_planet_audio.rs) | [Procedural planet audio](../crates/p4kx-export/tests/it/catalog_procedural_planet_audio.rs), [Audio control radar](../crates/p4kx-media/tests/it/audio_control_radar.rs) | [Procedural planet audio](catalog-procedural-planet-audio.md), [Radar audio](catalog-radar-audio.md) |
| Particle and flare libraries | [#1150](https://github.com/p4kx-org/p4kx/issues/1150), [#1172](https://github.com/p4kx-org/p4kx/issues/1172) | [Particle library](../crates/p4kx-export/src/particle_library.rs), [Flare library](../crates/p4kx-export/src/flare_library.rs) | [Particle library](../crates/p4kx-export/src/particle_library_tests.rs), [Installed flare library SDK](../crates/p4kx-export/tests/real_archive/real_archive_flare_library_sdk.rs) | [Particle libraries](catalog-particle-libraries.md), [Flare libraries](catalog-flare-libraries.md) |

### Media, conversion and reference limits

| Scope | Issues | Source | Checks | Contract |
| --- | --- | --- | --- | --- |
| Provider selection, source retention and recovery | [#1088](https://github.com/p4kx-org/p4kx/issues/1088), [#1089](https://github.com/p4kx-org/p4kx/issues/1089), [#1090](https://github.com/p4kx-org/p4kx/issues/1090) | [Provider](../crates/p4kx-media/src/provider.rs), [Publication](../crates/p4kx-media/src/publication.rs) | [Capabilities](../crates/p4kx-media/tests/it/capabilities.rs), [Recovery](../crates/p4kx-media/tests/it/recovery.rs) | [Media export](media-export.md), [Media fixture selection](media-fixture-selection.md), [PTU media compatibility audit](ptu-media-compatibility-audit.md) |
| Model chunks, collision and grid metadata | [#1092](https://github.com/p4kx-org/p4kx/issues/1092), [#1128](https://github.com/p4kx-org/p4kx/issues/1128) | [Model source](../crates/p4kx-media/src/model_source.rs) | [Model semantic chunks](../crates/p4kx-media/tests/it/model_semantic_chunks.rs), [Model vehicle grid collision](../crates/p4kx-media/tests/it/model_vehicle_grid_collision.rs) | [Model source chunks](model-source-chunks.md) |
| Material resolution and default slots | [#1091](https://github.com/p4kx-org/p4kx/issues/1091), [#1136](https://github.com/p4kx-org/p4kx/issues/1136) | [Material reference](../crates/p4kx-media/src/material_reference.rs) | [Model material library reference](../crates/p4kx-media/tests/it/model_material_library_reference.rs) | [Model materials](model-materials.md) |
| Libraries, emission and shader declarations | [#1097](https://github.com/p4kx-org/p4kx/issues/1097), [#1109](https://github.com/p4kx-org/p4kx/issues/1109), [#1133](https://github.com/p4kx-org/p4kx/issues/1133) | [Material provider](../crates/p4kx-media/src/material_provider.rs), [Shader provider](../crates/p4kx-media/src/shader_provider.rs) | [Material provider sources](../crates/p4kx-media/tests/it/material_provider_sources.rs), [Shader provider sources](../crates/p4kx-media/tests/it/shader_provider_sources.rs) | [Media material metadata](media-material-metadata.md), [Media shader backend](media-shader-backend.md) |
| Texture topology, transfer and alpha | [#1096](https://github.com/p4kx-org/p4kx/issues/1096), [#1098](https://github.com/p4kx-org/p4kx/issues/1098), [#1132](https://github.com/p4kx-org/p4kx/issues/1132), [#1137](https://github.com/p4kx-org/p4kx/issues/1137) | [Texture provider](../crates/p4kx-media/src/texture_provider.rs) | [Texture conversion topology](../crates/p4kx-media/tests/it/texture_conversion_topology.rs), [Texture provider](../crates/p4kx-media/tests/it/texture_provider.rs) | [DDS source metadata](dds-source-metadata.md) |
| Clip inventory, bindings, events and blend graphs | [#1093](https://github.com/p4kx-org/p4kx/issues/1093), [#1094](https://github.com/p4kx-org/p4kx/issues/1094), [#1095](https://github.com/p4kx-org/p4kx/issues/1095), [#1141](https://github.com/p4kx-org/p4kx/issues/1141) | [Animation](../crates/p4kx-media/src/animation.rs), [Animation definition](../crates/p4kx-media/src/animation_definition.rs) | [Animation event timeline](../crates/p4kx-media/tests/it/animation_event_timeline.rs), [Animation graph source](../crates/p4kx-media/tests/it/animation_graph_source.rs), [Animation image banks](../crates/p4kx-media/tests/it/animation_image_banks.rs) | [Media animation source](media-animation-source.md) |
| Player loadouts and motion sets | [#1131](https://github.com/p4kx-org/p4kx/issues/1131) | [Player source](../crates/p4kx-blender/src/player_source.rs) | [Player source](../crates/p4kx-blender/tests/it/player_source.rs), [Weapon player animation evidence](../crates/p4kx-export/tests/it/weapon_player_animation_evidence.rs) | [Player source](player-source.md) |
| Rooms, light states and placed objects | [#1129](https://github.com/p4kx-org/p4kx/issues/1129), [#1130](https://github.com/p4kx-org/p4kx/issues/1130), [#1143](https://github.com/p4kx-org/p4kx/issues/1143) | [Interior assembly](../crates/p4kx-assembly/src/interior/build.rs) | [SOC room source](../crates/p4kx-model/tests/it/soc_room_source.rs), [SOC light source](../crates/p4kx-model/tests/it/soc_light_source.rs), [Interior included objects](../crates/p4kx/tests/it/interior_included_objects.rs) | [SOC scene](soc-scene.md) |
| Room mappings and spawn overrides | [#1159](https://github.com/p4kx-org/p4kx/issues/1159), [#1161](https://github.com/p4kx-org/p4kx/issues/1161) | [SOC scene room companions](../crates/p4kx-blender/src/soc_scene_room_companions.rs), [SOC scene entity reference overrides](../crates/p4kx-blender/src/soc_scene_entity_reference_overrides.rs) | [SOC scene room companions](../crates/p4kx-blender/tests/it/soc_scene_room_companions.rs), [SOC scene entity reference overrides](../crates/p4kx-blender/tests/it/soc_scene_entity_reference_overrides.rs) | [SOC scene](soc-scene.md) |
| Bank and stream metadata, routing and selection | [#1099](https://github.com/p4kx-org/p4kx/issues/1099), [#1100](https://github.com/p4kx-org/p4kx/issues/1100), [#1101](https://github.com/p4kx-org/p4kx/issues/1101), [#1110](https://github.com/p4kx-org/p4kx/issues/1110) | [Audio bank projection](../crates/p4kx-media/src/audio_bank_projection.rs) | [Audio bank RTPC provider](../crates/p4kx-media/tests/it/audio_bank_rtpc_provider.rs), [Audio bank bus provider](../crates/p4kx-media/tests/it/audio_bank_bus_provider.rs), [Audio bank music transition rules provider](../crates/p4kx-media/tests/it/audio_bank_music_transition_rules_provider.rs) | [Media bank metadata](media-bank-metadata.md), [Media audio metadata](media-audio-metadata.md) |
| Attenuation, effects and audio controls | [#1102](https://github.com/p4kx-org/p4kx/issues/1102), [#1111](https://github.com/p4kx-org/p4kx/issues/1111), [#1112](https://github.com/p4kx-org/p4kx/issues/1112) | [Audio control provider](../crates/p4kx-media/src/audio_control_provider.rs) | [Audio bank attenuation provider](../crates/p4kx-media/tests/it/audio_bank_attenuation_provider.rs), [Audio bank effect metadata provider](../crates/p4kx-media/tests/it/audio_bank_effect_metadata_provider.rs), [Audio control graph](../crates/p4kx-media/tests/it/audio_control_graph.rs) | [Audio attenuation](audio-attenuation.md), [Audio effect metadata](audio-effect-metadata.md), [Media audio control](media-audio-control.md) |
| Package structure, scene receipts and node identity | [#1134](https://github.com/p4kx-org/p4kx/issues/1134), [#1138](https://github.com/p4kx-org/p4kx/issues/1138), [#1139](https://github.com/p4kx-org/p4kx/issues/1139), [#1142](https://github.com/p4kx-org/p4kx/issues/1142) | [GLB validation](../blender_addon/p4kx_importer/glb_preflight.py), [Package SOC scene](../crates/p4kx-blender/src/package_soc_scene.rs) | [GLB fixtures](../blender_addon/tests/test_glb_preflight.py), [Manifest checks](../blender_addon/tests/test_validate_package.py) | [Blender package](blender-package.md) |
| DDS assets and separate normal and smoothness channels | [#1135](https://github.com/p4kx-org/p4kx/issues/1135), [#1140](https://github.com/p4kx-org/p4kx/issues/1140) | [Texture DDS](../crates/p4kx-blender/src/texture_dds.rs), [Texture DDNA](../crates/p4kx-blender/src/texture_ddna.rs) | [Package DDS fallback](../crates/p4kx-blender/tests/it/package_dds_fallback.rs), [Blender DDNA pair](../blender_addon/tests/blender_ddna_pair.py) | [Blender package](blender-package.md) |
| Face rotation, additive clips and helper orientation | [#627](https://github.com/p4kx-org/p4kx/issues/627), [#668](https://github.com/p4kx-org/p4kx/issues/668), [#1006](https://github.com/p4kx-org/p4kx/issues/1006) | [Face rotation verification](../crates/p4kx-assembly/src/armour/face_rotation_verification.rs), [Port transforms](../crates/p4kx-assembly/src/port.rs) | [Face rotation verification](../crates/p4kx-assembly/tests/it/face_rotation_verification.rs), [Animation header](../crates/p4kx-model/tests/it/animation_header.rs), [Entity loadout rotation origin](../crates/p4kx/tests/it/entity_loadout_rotation_origin_tests.rs) | [Face verification standalone](face-verification-standalone.md), [Model animations](model-animations.md), [ADR 0157](adr/0157-model-info-lists-animations-from-their-headers-and-additive-ones-stay-uncomposed.md) |
| Authored screen layout, styles and static values | [#972](https://github.com/p4kx-org/p4kx/issues/972), [#992](https://github.com/p4kx-org/p4kx/issues/992), [#993](https://github.com/p4kx-org/p4kx/issues/993), [#994](https://github.com/p4kx-org/p4kx/issues/994), [#995](https://github.com/p4kx-org/p4kx/issues/995) | [Screen renderer](../crates/p4kx/src/ui_screen_render.rs), [Button component](../crates/p4kx-screens/src/button_component.rs) | [UI screens](../crates/p4kx/tests/it/ui_screens.rs), [Standard button general](../crates/p4kx-screens/tests/it/standard_button_general.rs) | [ADR 0089](adr/0089-ship-screens-are-building-blocks-canvases-laid-out-and-drawn-through-the-gfx-scene.md), [ADR 0393](adr/0393-screen-omissions-identify-the-authored-widget-and-binding.md) |
| Character heads, worn palettes and rigid attachments | [#999](https://github.com/p4kx-org/p4kx/issues/999), [#1000](https://github.com/p4kx-org/p4kx/issues/1000), [#1174](https://github.com/p4kx-org/p4kx/issues/1174), [#1176](https://github.com/p4kx-org/p4kx/issues/1176) | [Head](../crates/p4kx-assembly/src/armour/head.rs), [Mount](../crates/p4kx-assembly/src/armour/mount.rs) | [Armour build](../crates/p4kx-assembly/tests/it/armour_build.rs), [Armour palette](../crates/p4kx-assembly/tests/it/armour_palette.rs), [Armour mount](../crates/p4kx-assembly/tests/it/armour_mount.rs) | [ADR 0214](adr/0214-armour-takes-the-tint-palette-of-each-worn-piece.md), [ADR 0297](adr/0297-a-rigid-prop-on-an-item-port-of-a-character-hangs-on-the-bone-its-port-names.md), [Worn helper placement](media-fixture-selection.md#worn-helper-placement-in-blender) |
| Equipped paint, authored emblems and stencil ordering | [#775](https://github.com/p4kx-org/p4kx/issues/775), [#979](https://github.com/p4kx-org/p4kx/issues/979), [#1175](https://github.com/p4kx-org/p4kx/issues/1175) | [Stencil](../crates/p4kx-model/src/mtl_stencil.rs) | [Entity GLB livery](../crates/p4kx/tests/it/entity_glb_livery.rs), [Installed Ursa decals](../crates/p4kx-assembly/tests/real_archive/real_ursa_decals.rs) | [ADR 0310](adr/0310-a-stencil-decal-with-a-tint-override-of-2-paints-its-three-masks-with-the-decal-colours-of-the-livery.md), [Material reference verification](material-reference-verification.md), [Stencil overlap](media-fixture-selection.md#stencil-palette-colour-and-coverage) |
| HardSurface finish and unresolved tint flags | [#1162](https://github.com/p4kx-org/p4kx/issues/1162), [#1163](https://github.com/p4kx-org/p4kx/issues/1163), [#1181](https://github.com/p4kx-org/p4kx/issues/1181) | [Materials](../crates/p4kx-model/src/mtl.rs) | [Palette gloss](../crates/p4kx-blender/tests/it/package_palette_gloss_layers.rs), [Layer tint modes](../crates/p4kx-blender/tests/it/package_layer_tint_modes.rs) | [Material reference verification](material-reference-verification.md), [ADR 0400](adr/0400-selected-hardsurface-palettes-multiply-sampled-smoothness.md), [Gloss](media-fixture-selection.md#palette-gloss-and-packed-normal-alpha), [bow comparison](media-fixture-selection.md#installed-factory-painted-bow-comparison), [tint limits](media-fixture-selection.md#layerblend-palette-tint-modes) |
