# Native platforms and release verification

The v0.5.0 contract requires native CLI, GUI and MCP releases. The table lists the required build and release targets. The [macOS specification](macos-support.md) defines Apple Silicon acceptance.
[The platform contract](../.config/platforms.json) is authoritative for target identities,
runner labels, package spellings and asset suffixes.

| OS | CPU | Rust target | Native CI runner | Required packages |
| --- | --- | --- | --- | --- |
| Windows | AMD64 | `x86_64-pc-windows-msvc` | `windows-2025` | MSI, portable ZIP |
| Windows | ARM64 | `aarch64-pc-windows-msvc` | `windows-11-arm` | MSI, portable ZIP |
| Linux | AMD64 | `x86_64-unknown-linux-gnu` | `ubuntu-24.04` | tar.gz, AppImage, deb, Flatpak |
| Linux | ARM64 | `aarch64-unknown-linux-gnu` | `ubuntu-24.04-arm` | tar.gz, AppImage, deb, Flatpak |
| macOS 26+ | Apple Silicon | `aarch64-apple-darwin` | `macos-26` | DMG |

Runner labels describe verification environments. A successful compile or an emulated executable
does not establish native runtime support. Required application behavior is checked on a matching
OS and CPU. The architecture-neutral Blender add-on ZIP and the availability of third-party bpy
wheels are separate from the native application matrix. [Blender package exchange](media-fixture-selection.md#native-package-exchange-in-ci)
lists the native consumer environments and the Linux ARM64 Blender version boundary.

## System memory

The complete unfiltered Catalog v3 producer must use less than 40 GB of
application memory. The reduced Basetool catalog producer may use up to 40 GB.
Individual API and SDK queries must use less than 2 GB. Measure on an available
host and estimate headroom on 64 GiB systems for generation and 16 GiB systems
for queries.
Verify both LIVE and current PTU with the packaged full producer. Record
memory and temporary storage separately.
[Catalog memory acceptance](catalog-partitioning.md#system-memory-acceptance)

## Build and test contract

The matrix job validates the five explicit rows and publishes them to lint, doctest, schema,
concurrency and test jobs. Each job selects the exact compiler and nextest pins and an explicit
native host toolchain. Native Windows linker variables include the complete target. Linux mold
selects the running CPU's binary; the pinned nextest installer uses the runner architecture.

Test producers build all three applications and native test binaries. PE, ELF and Mach-O machine fields,
compiler/nextest hosts, source commit, application version and SHA-256 digests identify the
archive. The artifact and cache identities include the complete Rust target. Test execution
validates the sidecar and archive hash before extracting or running tests. Windows and Linux
download their target's archive on native partition runners. Apple Silicon validates and runs
the complete archive on its native build runner, with one partition.

The synthetic suite retains nextest process isolation on all five targets. Explicit smoke steps require
non-empty selections for CLI Archive listing, extraction and conversion; MCP initialization,
tool listing and a read-only request; and GUI frames followed by exit. Windows and Linux check a
software adapter. Linux uses native lavapipe for both the X11 window under Xvfb and the Wayland
window under isolated Weston. The Wayland check disables X11 for that process and requires the
viewport to report native 2× scaling. The packaged Linux smoke uses Xvfb. macOS checks native
Metal. Actual step outcomes populate the native runtime artifact only after successful execution.
The native CI runtime artifact records the injected missing audio device check as `runtime.no_audio_device`.
Earlier runtime artifacts and packaged runtime receipts can omit this field. Physical playback
continues to use the separate desktop observations.

GUI and package smoke processes set an absolute `P4KX_FOLDERS_ROOT` to isolate settings, keys,
cache and application data through the production folder resolver. Merely replacing `APPDATA`
does not isolate Windows known folders. [Profile folders](profile-folders.md) defines the override.

The workspace checks exercise native dependency paths including AES/CBC, CRC, SHA-2, flate2,
ruzstd, ring, zstd-sys/cc, tiny-skia, wgpu, rodio/cpal, rfd and Windows resource compilation.
Missing setup tools, graphics capabilities or native libraries fail their required checks.
All five targets require hosted native verification. Physical audio, clipboard, file dialogs
and hardware GPU checks are optional. Keep unobserved capabilities marked `not_checked`.
A successful hosted check establishes only the behavior it exercised.

### Five-target verification for v0.5.0

The [package verification record](release-0.5.0-verification.md#native-packages-and-physical-desktop)
covers all five targets at `c3b62dab4`, including independent assembly and checksum
verification. The following runs document individual platform checks.

[CI on PR head `4da76c4ee`](https://github.com/p4kx-org/p4kx/actions/runs/47099511941)
passed 36 jobs on tested merge `f050ea677`, including every native Blender exchange.
The [Apple Silicon build](https://github.com/p4kx-org/p4kx/actions/runs/47099511941/job/144229679664)
ran its full suite, so CI skipped the separate Apple test archive consumer.
The [five runtime receipts](https://github.com/p4kx-org/p4kx/issues/1113#issuecomment-7379196480)
confirm native CLI, GUI and MCP execution. Their physical device fields remain unchecked.

The [Linux package checks](https://github.com/p4kx-org/p4kx/issues/1022#issuecomment-7379199119)
passed for all four formats on each CPU. Both Apple Silicon guests mounted and
ran the same DMG on macOS 26.7.2 and 27.0.1. Windows installer verification
and the tagged candidate's desktop receipt have separate acceptance checks.

### Earlier verification runs

On PR head `8a58c8d2f`, all five native test suites, lint jobs and doctest jobs
passed. The Linux AMD64 focused job stopped in setup when an unrelated APT
source returned HTTP 403. The focused jobs for the other four targets passed.
The Blender add-on exchange job requires every focused job and did not run.
[CI run](https://github.com/p4kx-org/p4kx/actions/runs/45993359457) ·
[Linux AMD64 setup](https://github.com/p4kx-org/p4kx/actions/runs/45993359457/job/140486861647)

Linux CI installs its ALSA, native fixture, desktop validation and Blender
dependencies from the runner's Ubuntu sources. The refresh preserves cached
indexes for the other repositories. A local Ubuntu 24.04 AMD64 check excluded
an unrelated fixture source and resolved all four package lists with APT
simulation. The [Linux package jobs](linux-packages.md) use the same helper for
their initial dependencies. It retries failed or incomplete index refreshes
and starts installation only after a successful refresh.

A local Windows AMD64 Blender 5.2.5 LTS process ran the repository add-on
smoke test and independently verified all four native fixture artifacts
published by the CI run above. Each artifact matched its published digest,
its producer receipt and merge `127366f76ca889b4d90b380a613d37a90c872cd5`.
The verifier compared manifests across the four sources and imported all
12 assembly, character and livery scenes. The Linux AMD64 producer and
the hosted exchange for all five targets remain separate acceptance checks.

On PR head `9499f7d58`, both Linux focused jobs completed with the Ubuntu-only
APT helper. The Linux AMD64 Blender consumer also installed its libraries
and completed. All five native Blender exchange jobs passed for tested merge
`8e2ab5df97cf7c08bd6378606ed232930875586e`. The overall CI workflow passed
with 39 successful jobs. The separate Apple Silicon archive-consumer
job was skipped because its complete native suite ran inside its build job.
[CI run](https://github.com/p4kx-org/p4kx/actions/runs/46008246929) ·
[Linux AMD64 producer](https://github.com/p4kx-org/p4kx/actions/runs/46008246929/job/140537163639) ·
[Linux AMD64 consumer](https://github.com/p4kx-org/p4kx/actions/runs/46008246929/job/140543764753)

The Windows ARM64 Nextest archive in CI run 46489459479 was built from merge
`19f1206aa1d09089fd467f9d8c536a834cb1d6cd` on drive C:. Partition 2 of 2
validated and extracted the archive on drive D:. Nextest used
`--workspace-remap .` and Insta used the consuming workspace. All 6,435
tests in the partition passed. An earlier C:-to-D: run failed 283 tests
because fixture and binary lookups retained producer paths.
[Producer](https://github.com/p4kx-org/p4kx/actions/runs/46489459479/job/142098270905) ·
[Consumer](https://github.com/p4kx-org/p4kx/actions/runs/46489459479/job/142114605106) ·
[Earlier failure](https://github.com/p4kx-org/p4kx/actions/runs/46449577243/job/141970004504)

The Apple Silicon test and quality job on tested merge `f80e9a92d` ran
on macOS 26.7.2 (`25G332`). One hosted job executed all 12,933 scheduled
native Nextest tests, then passed formatting, Clippy, repository checks,
doctests, schema and concurrency checks and Blender fixture generation.
[Native Apple Silicon job](https://github.com/p4kx-org/p4kx/actions/runs/46528081328/job/142234819465)

## Package identity and update links

Each package carries `p4kx-distribution.json` to identify its target and format.

```json
{"target":"aarch64-unknown-linux-gnu","package":"app-image"}
```

Package kinds are `msi`, `portable-zip`, `tar-gz`, `app-image`, `deb`, `flatpak` and `dmg`.
All three applications in one distribution use the same identity. Linux packages may keep real
executables in a private application directory and expose symlinks on PATH; the identity belongs
beside the real executables. The relocatable macOS bundle places it in `Contents/Resources`.

The update service bounds this optional metadata to 4 KiB and validates its target against the
running binary's compile-time OS and CPU. Host emulation does not change the selected binary
architecture. Missing, malformed, incompatible or oversized identity selects the Release page.

Public downloads use `P4KX-{version}-{os}-{cpu}{package-suffix}` from v0.5.2 onward.
The OS is `windows`, `linux` or `macos`. The CPU is `x86_64` or `aarch64` as supported
in the platform matrix. Evidence and distribution identities retain the full Rust target.
The update checker prefers the short name. If absent, it checks the full Rust target
filename, then the earlier Windows AMD64 name on that platform. An older client can
still open the Release page if it cannot recognise the filename. The shared
`asset_filename` API and `Get-P4kxAssetName` helper consume the same contract. Only a unique
matching GitHub asset with its expected download URL is selected. Ambiguous, missing or malformed asset
metadata selects the Release page. The check remains opt-in, anonymous and link-only.

`Release.page` retains its Release-page meaning. `Release.asset` carries the optional compatible
package, and `Release::link()` returns the selected link or page. The GUI, CLI and MCP use that shared result.

## Release preflight and evidence

Keep the JSON types when copying native receipts. A successful runtime check is the
string `"success"`. An empty array, a list containing that string or a boolean fails
validation. Each receipt is a single object. Collections such as `binaries` and
`package_smokes` stay arrays even for a single entry. Both macOS hosts must identify
the same signing receipt and pass the isolated GUI profile check.

Windows and Linux read the software adapter result from an object bound to the
target and revision. On Linux, the package check also compares the declared ELF
transformations with the format, verifies the Flatpak refs and permissions, and
checks the portal session evidence. The Debian and Flatpak lifecycle records
must each identify their baseline and the exact candidate that ran. The validator
checks these records before writing the Linux runtime receipt.

A new push to a pull request supersedes its earlier CI, release-validation, MSI probe and
workflow-lint runs. Main-branch, merge-queue, manual and tag-triggered runs retain independent
groups.

Manual Release workflow runs can select `linux-only` or `windows-only` to validate both native
CPUs and package formats for that OS without external scans or publication. The options are
mutually exclusive. These scoped checks do not replace the final full release matrix from one
source commit.

On Windows AMD64 and ARM64, the producer compiles `p4kx-msi-path.exe` with a static CRT
and the locked shared PATH library. The MSI embeds this executable in its `Binary` table.
The [Registry fixture](msi-native-fixture.md) uses the same library version and installer
identity. It runs only in the verification jobs and stays outside both release packages.

[Windows package verification](windows-packages.md#normal-windows-verification) requires
both native builds. Each CPU then requires four independent hosts for synthetic controls,
portable execution, MSI PATH cases and the MSI product lifecycle. Both installer jobs
must return successfully with closed journals and verified cleanup. Product replays the
Path evidence against the same package inventories and portable receipt. For failed runs,
see [evidence and retries](windows-packages.md#reading-failures-and-retrying).

Pull requests run synthetic Windows process controls on an isolated host for each CPU.
The manual Release option `windows-observation-control-only` runs process observation and
[intentional timeout controls](windows-packages.md#manual-windows-timeout-controls) on both native CPUs.
Set `$releaseCandidateRef` to the candidate branch before dispatching the controls.

```powershell
gh workflow run release.yml --ref $releaseCandidateRef -f windows-observation-control-only=true
```

The observation control verifies a source-bound worker across separate workflow steps, uploads its active
phase checkpoint, and requires a closed journal after release or a failed terminal on deadline
expiry. Receipts bind the original request, PID and start time, target, source hashes and
unchanged runner tracking fingerprint. Their scope is process observation and owned cleanup.
MSI package acceptance still requires the original installation and runtime proofs.
The control's checkpoint and completion artifacts retain `native_completion_unproven: true`.

The manual comparison and deferred Finish dispatches exercise extra observation
processes. Their checkpoint and relay artifacts describe those runs. A detached
observer's terminal receipt cannot replace the ordinary package jobs.
[Manual MSI diagnostics](windows-packages.md#manual-native-finish-timing-diagnostic)

Before checksums and release notes are assembled, `check-release-matrix.ps1` requires:

- Thirteen non-empty native packages, comprising four for Windows, eight for Linux and one DMG for macOS.
- Fifteen CycloneDX SBOMs, one per target/application, with the actual version and explicit
  `p4kx:target`, `p4kx:binary` and `p4kx:role` metadata properties. Each must occur
  exactly once. The component name must match the application. The embedded MSI helper
  has its own SBOM with role `embedded-msi-helper` and its executable digest.
- Five native runtime artifacts identifying the same source commit and pinned tools, all three
  native application machine identities, and successful required smoke steps.

The filenames are `P4KX-{version}-{os}-{cpu}-{binary}.cdx.json` and
`P4KX-{version}-{os}-{cpu}-runtime.json`. Runtime artifacts state their `native-synthetic` scope
and preserve device-verification states. A missing target/package/binary fails preflight.
The top-level archive digest must match the actual portable ZIP on Windows, tar.gz on Linux or DMG on macOS.
Each package's execution proof carries its own digest. On macOS it includes the signed executable
hashes, Mach-O deployment target and signing receipt for the final DMG. Hosted Apple Silicon
consumers verify the exact DMG on macOS 26 and the approved macOS 27 runner.
Tagged assembly compares the observed runner version with the release pin in
[macOS host evidence](../.github/scripts/macos-host-evidence.ps1). The current approval
covers the `xcode-27` guest running macOS 27.0.1. Dry runs record the actual macOS
version and build. Update the pin when GitHub supplies and verifies the newer guest.
For PR merge `2b4434893ea7092853f24eaf04950e8c3fedb9c8`, both native
guest lanes mounted the original DMG read-only and ran the relocated app.
They also verified the exact add-on ZIP in Blender 5.2.4. The minimum
guest reported macOS 26.7.2 (25G332). The current guest reported macOS
27.0.1 (26A434). The assembly job verified both receipts before
publishing the tested PR artifact.
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/140019115224) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/140019115170) ·
[Native assembly](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/140020239754)

Windows runtime evidence additionally covers both the portable ZIP and installed MSI payload,
with package hashes and the exact release EXE hashes. Missing, skipped or mismatched packaged
runtime evidence fails preflight. [Windows packages](windows-packages.md) describes lifecycle,
rollback and CPU replacement verification.
Linux runtime evidence covers all four actual package launchers and retains post-transformation
ELF hashes with unchanged source `.text` hashes, plus Flatpak runtime/app OSTree identity and
Documents-portal grants. Both native Linux records include the observed distribution, kernel
and glibc, with runner image fields when available. The two runs also require deb and Flatpak in-place
upgrades from separately installed workflow fixtures, launch of the candidate version,
removal and profile preservation. [Linux packages](linux-packages.md) defines the Ubuntu 24.04 / glibc 2.39
host baseline, separate Freedesktop 25.08 runtime, source/relink artifacts and permission policy.
Flatpak additionally requires host Documents API 5 or later with `GetHostPaths`.
An older Documents service fails the startup prerequisite and must be recorded as a runtime failure.
Packaging checks, signatures, scans, provenance and the complete export audit remain required
parts of the final release gate. Tag publication requires a completed VirusTotal report for the
exact SHA-256 of each of the thirteen native packages. The assembly job compares the scan receipt
against the package bytes, source revision, version and workflow run. The receipt stays with the
workflow evidence and the release notes link the reports. Pending, missing or failed reports
prevent publication. Tagged assembly also requires the exact native and add-on asset inventory.
It verifies each build provenance and SBOM bundle against the expected signing workflow
and run. The verified subject names and SHA-256 values must match the assembled files.
Each CycloneDX 1.5 predicate must match its published SBOM. The package rehearsal
and signing job check the format, target, binary, version and distribution role.
Reproducible Linux builds can omit the optional serial number. Both checksum files
cover the assembled assets and are excluded from their own input lists.
Pull requests and operating-system-specific dry runs do not contact VirusTotal.
A full manual branch run records scan availability in its notes.

The scan job reserves 130 of its 150 minutes for preparation and requests.
A single worker looks up each package by digest, submits unknown files once and
checks pending analyses while other files are being processed. A known file
with absent, empty or all-zero statistics stays pending. Incomplete or malformed
counts fail validation. The worker defers requests that could exhaust an earlier
pending report's deadline. Uploads need the full five-minute request allowance.
After an upload the worker requires the matching completed analysis and the
digest report. The ten-minute polling
window for each pending package shares the overall deadline. Rate limits can
still prevent completion. The worker honors server delays, retries transient
reads up to three times and leaves an uncertain upload for the next run.

For an incomplete run, inspect the attempt's `virustotal-note-<attempt>`
artifact and the scan log for the affected package, phase and remaining time.
A rejected upload leaves the package unscanned. Check the HTTP status and
any recognised service error code before retrying. Keep raw error responses
and one-time upload URLs out of logs and release notes.
Resolve credential or quota errors before retrying failed jobs. Assembly uses
the producing job's exact artifact ID. On a tag it regenerates the public table
from validated evidence. A partial note can explain a failure but cannot
authorize publication.

All hosted checks use synthetic data. Real Archive tests stay ignored/local or explicitly
private, and no game assets, keys or confidential values enter CI artifacts or releases.

## Windows AMD64 desktop verification

This optional test records what the packaged GUI does on the owner's Windows AMD64 desktop.
The first successful tag run can publish without a desktop receipt. If you skip the test,
leave physical observations unchecked. Never reuse observations from another package.
Use an absolute `P4KX_FOLDERS_ROOT` for the application profile and separate fixture and export
directories. Use a disposable desktop session if the current clipboard must be preserved.
Launch the GUI normally so it remains open for interaction. [Profile folders](profile-folders.md)

Use the original tag-triggered Release run to obtain the package. Download
`release-x86_64-pc-windows-msvc` and `windows-desktop-device-runtime-x86_64-pc-windows-msvc` from
that run's Actions artifacts. Use the MSI or extract the portable ZIP from the package artifact.
In the runtime receipt, select the matching entry in `package_smokes` and verify the SHA-256 of the package and
the `p4kx-gui.exe` you will launch. [Native package workflow](../.github/workflows/release-windows-native.yml)
[Signed runtime artifact](../.github/workflows/release-attest.yml)

Generate the fixtures from the candidate's source revision. Use two new absolute directories.
The examples write synthetic Archives and the text reference.

```text
cargo run --locked -p p4kx-testkit --example native_fixture -- <absolute-smoke-fixture-directory>
cargo run --locked -p p4kx-testkit --example material_reference_fixture -- <absolute-model-fixture-directory>
```

1. **File dialogs.** Open `native-smoke.p4k` through the native Archive picker. Cancel a second
   open and confirm the selected Archive stays open. Select `Data/hello.txt` for extraction,
   cancel the first output-folder selection, and check that the export directory stays empty.
   Complete the selection in a writable directory with a Unicode name. Compare the extracted
   file's SHA-256 with the generated `hello.txt` and record both hashes.
2. **Clipboard.** Copy `Data/hello.txt` using **Copy** in the Text preview and paste it into a
   separate native text editor. Compare it with the generated `hello.txt`, checking Unicode,
   the combining character, line breaks and tab. Record any editor newline conversion. In
   `virtual-root.p4k`, use the multiline Query editor for the reverse direction. Copy from
   the external editor, paste into P4KX and compare the resulting text without running the
   Query. Exercise copying the empty `Data/empty.txt` preview and pasting with an empty
   clipboard into the Query editor. Record the observed result of each operation.
3. **Viewer and GPU.** Open `virtual-root.p4k` and select `Data/Objects/Test/cube.cgf`. Open
   the Model tab and confirm that the cube draws and responds to orbit and zoom. Record
   observed process-attributed GPU activity separately from the viewer outcome. On Windows,
   Task Manager's GPU Engine column can identify the adapter and engine used by `p4kx-gui`.
   Record activity before and after moving the model, the desktop session, adapter and driver.
   [Windows GPU observation](https://devblogs.microsoft.com/directx/gpus-in-the-task-manager/)
4. **Audio.** Run the packaged GUI procedure below on the native default audio output.
   Include the result of `a_missing_device_is_reported_to_the_player_and_does_not_panic`
   from the matching native CI run or a native execution of that test.
   [Desktop audio verification](#desktop-audio-verification)

Record the exact candidate package and observed results in the release audit. Keep the
hosted runtime receipt as its own evidence.

| Field | What to retain |
| --- | --- |
| Candidate | Version, full source revision from the target's runtime receipt, and native package workflow run and attempt. |
| Package and GUI | Target, package filename and SHA-256, and SHA-256 of the executable actually launched. Match these against the corresponding package smoke receipt. |
| Host | OS version and build or kernel, native CPU, desktop session, GPU and driver, and audio backend. |
| Observations | Test date, fixture source revision, and per-check outcome for dialogs, clipboard, viewer, hardware GPU, audio start/pause/seek/stop, and no-device behavior. Retain the observed result, a log or comparison where available, or the reason a check could not run. |

Record `success` only for an observed check. Use `failed` for a broken outcome, `unavailable`
for a missing capability and `not_checked` for a deferred check. A submitted receipt must
cover every required check successfully. Record hardware GPU activity separately, including
the reason if unavailable. Keep personal paths and clipboard contents out of public evidence.

### Submit the Windows desktop receipt

Use a JSON array of observations with schema 1, scope native-device, the
x86_64-pc-windows-msvc target and host OS windows with architecture amd64. Match
the version, revision, workflow run and attempt, package SHA-256 and GUI SHA-256
to the runtime evidence. Use the same revision for the fixtures and record
each outcome and observation in the checks object. The
[receipt validator](../.github/scripts/windows-desktop-device-evidence.ps1)
defines the exact fields and required checks.

Use PowerShell 7.5 or later to prepare a draft. Set `$runtime` to the Windows AMD64
runtime JSON from the original tag run, `$package` to its MSI or portable ZIP and
`$gui` to the executable you will launch. Supply the release version without the
leading `v`, the full commit and the original run ID. Choose a new private output path.

```powershell
$draft = & ./.github/scripts/new-windows-desktop-receipt.ps1 -RuntimePath $runtime -PackagePath $package -GuiPath $gui -Version $version -Revision $revision -ReleaseRunId $runId
$draft | Out-File -LiteralPath $output -Encoding utf8NoBOM -NoClobber
```

The script checks the two local file hashes against the supplied runtime receipt.
The intake workflow independently checks the runtime attestation. Keep the outer
array and fill in the host, test date (`yyyy-MM-dd`) and observations. Use fixtures
from the recorded revision. Supply both text file hashes for a successful dialog
check. Every outcome starts as `not_checked`. Record a reason for any unavailable
GPU observation. Review the file for private data before submission. Duplicate
JSON properties, including escaped spellings of the same name, invalidate a receipt.

To submit evidence after the original tag-triggered Release run finishes, run
[Validate Windows AMD64 desktop device evidence](../.github/workflows/windows-desktop-device-evidence.yml)
on the same release tag. The workflow must be present on the default branch. Supply the original
Release run ID and the receipt JSON array. Use the attempt from the selected runtime receipt.
The workflow validates the observations against that package and retains a signed binding.
It does not republish a release. If release assembly runs again and finds a signed receipt,
it verifies the binding and observations before accepting them. Invalid evidence fails validation.

## Desktop audio verification

For the optional Windows playback check, use the default WASAPI output on the owner's
AMD64 desktop. The ignored test opens the production audio output and checks sample consumption
after start and seek, the position while paused, and consumption stopping when the player closes.
The same fixture can supply optional playback observations with ALSA or CoreAudio.

```text
cargo test --locked -p p4kx-gui --lib -- audio::player::native_tests::native_output_consumes_samples_after_start_and_seek_and_stops_when_closed --ignored --exact
```

For the packaged GUI verification, generate the fixture in a disposable absolute directory.

```text
cargo run --locked -p p4kx-testkit --example native_fixture -- <absolute-output-directory>
```

Launch the native candidate with an absolute `P4KX_FOLDERS_ROOT` to isolate its profile. Set
a low preview volume, open `native-desktop-audio.p4k` and play `Data/Sounds/tone.wem` in
the Audio tab. Pause and confirm the sound and playhead stop. Resume, seek to the middle
and confirm playback resumes from there. Select `Data/readme.txt`
and confirm that closing the preview stops playback. Record the OS version, CPU, source
commit, GUI binary and package hashes, audio device or session backend, and observed results.
[Profile folders](profile-folders.md)

An unavailable output is recorded separately. The ordinary synthetic test injects
`NoDevice` and verifies that the player reports the failure and stops.
