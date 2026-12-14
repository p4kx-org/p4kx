# Windows packages

Starting with v0.5.2, choose `P4KX-<version>-windows-<cpu>.msi` or
`P4KX-<version>-windows-<cpu>-portable.zip`. Use `x86_64` for AMD64 or `aarch64` for ARM64.
The update checker also recognises previous releases with `x86_64-pc-windows-msvc` or
`aarch64-pc-windows-msvc` in the filename. These full Rust targets remain in the metadata.

On Windows AMD64, the update selector also accepts the historical
`P4KX-<version>-x86_64.msi` and `P4KX-<version>-x86_64-portable.zip` filenames.
[v0.4.2 assets](https://github.com/p4kx-org/p4kx/releases/tag/v0.4.2)

For releases that offer only the earlier `P4K-Extractor` package names, the update check
links to the Release page. The native AMD64 installer verification uses the exact
v0.2.0 MSI for calibration and the historical rename-upgrade case.
[v0.2.0 assets](https://github.com/p4kx-org/p4kx/releases/tag/v0.2.0) ·
[Native verification](#native-verification-and-supported-windows-evidence)

Choose ARM64 on a Windows ARM64 device and AMD64 on an AMD64 device. Both packages contain the
GUI, CLI and MCP server, licence files, third-party notices, a distribution identity sidecar,
`windows-runtime.json` and `MICROSOFT-REDISTRIBUTABLE-NOTICE.txt`. Any app-local Microsoft runtime
DLL has its target PE machine, SHA-256 and Visual Studio redistributable source recorded.
Windows system DLLs and Universal CRT are operating-system prerequisites, not copied files.

Runtime selection reads the newest stable three-component version below the selected Visual
Studio installation's `VC/Redist/MSVC`, then the exact target `x64` or `arm64` directory. That
directory must contain exactly one regular `Microsoft.VC<digits>.CRT` directory. Debug CRT,
`onecore`, foreign CPUs, missing targets and ambiguous CRT families are not fallbacks. The host
import analyzer follows the applications' actual dependency graph; copied DLLs retain their PE
machine and SHA-256 checks. Inventory source paths record the selected version and actual CRT
family, including VC143 and VC145. The notice links the applicable Microsoft terms and official
[2022](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution) and
[2026](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution) lists.

Before native compilation, each Windows producer runs `test-windows-runtime.ps1`. Synthetic PE
headers and controlled import results exercise both CPU choices and CRT families through the real
copy/inventory validation path, including rejection cases. This establishes packaging logic, not
native runtime execution; the packaged application checks below remain required.

## Installation and replacement

The MSI installs for the current user without administrator rights in
`%LOCALAPPDATA%\Programs\P4KX`, with one Start menu shortcut and one user PATH entry.
The package uses the basic Windows Installer interface. The initial native
package check leaves the UI level to the MSI and checks the order and return
codes of reservation, search, capture and sealing. Diagnostics report only
those action names and return codes from the trace. Maintenance and failure cases
run silently so that an expected error cannot block on a dialog.

If the v0.5.0 installer reports `P4KX PATH invocation binding was not captured.`,
extract the matching portable ZIP to a separate folder and open `p4kx-gui.exe`
from there. Leave the PATH and Installer registry state intact.

An interrupted installation can leave a reservation. Error 1722 at
`P4kxPathReserve` with helper status `0x50000001` in v0.5.2 identifies that case.
Keep the reservation for a checked recovery and use the portable ZIP meanwhile.
Keep the full installer log private. In the support request include the package
version, CPU, action name and status. Wait for a check of the product, package and exact
reservation before recovery. Never delete ownership entries by hand.

In v0.5.1 a failed desktop notification during `P4kxPathApply` can undo a
successful PATH write. In v0.5.2 the helper runs without a console and reports
notification problems separately after commit or rollback. The installer still
checks PATH ownership and all transaction results. If a new terminal cannot
find `p4kx` after a successful installation, close the terminal application
completely and reopen it. If necessary, sign out of Windows and sign in again.

A private Rust helper preserves that entry's ownership and the original PATH existence,
Registry string type and bytes. A unique pre-existing matching entry is borrowed rather
than removed on uninstall; ambiguous duplicates refuse the change. Foreign PATH edits
are retained. [ADR-0354](adr/0354-msi-path-ownership-and-bounded-environment-notification.md)
defines the transaction, invocation binding and bounded Environment notification.
There is one installed product across CPU choices. Newer versions upgrade it; lower versions
are rejected. Choosing another CPU package explicitly at the same version replaces the current
product on Windows ARM64, including when replacing an emulated AMD64 installation with ARM64.
The same-version replacement is intentional; it does not create a second PATH installation.

Settings and `%APPDATA%\P4KX\archive.key` are user data, never MSI-owned files. Installation,
upgrade, rollback, CPU replacement and uninstall preserve them. Portable packages run from an
extracted folder and use the same default profile. An isolated profile is available through
`P4KX_FOLDERS_ROOT`, described in [profile folders](profile-folders.md).

Update checks are opt-in and link-only. The common selector reads the target/package sidecar
next to the running EXE and selects its CPU/package asset; unavailable or inconsistent identity
falls back to the Release page. It never downloads, installs or switches CPU automatically.

## Native verification and supported Windows evidence

The [five-target verification record](release-0.5.0-verification.md#native-packages-and-physical-desktop)
links the portable and MSI results for `c3b62dab4` to the verified release files.

[Package rehearsal 47449352261](https://github.com/p4kx-org/p4kx/actions/runs/47449352261)
passed on both hosted systems in attempt 1. The runtime records identify the tested merge
as `c9d6106c4faa5badfcef69a5e6b41b357f844f2d`.

| Native CPU | Hosted Windows system | Recorded OS version | Packages exercised |
| --- | --- | --- | --- |
| AMD64 | Windows Server 2025 (`windows-2025`) | `10.0.26100.0` | MSI and portable ZIP |
| ARM64 | Windows 11 (`windows-11-arm`) | `10.0.26200.0` | MSI and portable ZIP |

These builds identify the tested environments. Compatibility with Windows 10 remains
unverified. Check the runtime JSON distributed with a release for that package's actual
OS build, source revision, executable hashes and native tool identities.

Each release run must execute the packaged release EXEs from both the portable ZIP and the MSI:

- CLI lists the synthetic Archive, extracts Unicode text byte-for-byte and converts compressed CryXml.
- MCP negotiates the protocol, lists tools and reads that synthetic text using a read-only tool.
- GUI draws three frames and exits within 120 seconds with an isolated process profile.
- The native renderer names a required software adapter. Device checks remain explicit.
- MSI lifecycle verifies machine/template/component metadata, install, repair, upgrade, blocked downgrade,
  transactional rollback with restored product/file hashes/PATH, profile/key preservation and uninstall.
- ARM64 verifies deliberate same-version CPU replacement in both directions. Its AMD64 compatibility
  payload is not counted as native execution. AMD64 verifies rejection of the ARM64 MSI.
- Historical upgrade uses only `P4K-Extractor-0.2.0-x86_64.msi` and checks its MSI identity; ARM64
  does not use this AMD64-only predecessor.

Installer lifecycle scripts refuse non-disposable local execution and pre-existing P4KX ownership.
Tests seed synthetic `settings.toml`/`archive.key` markers only on a clean hosted runner. Runtime
processes use `P4KX_FOLDERS_ROOT`, so no test GUI writes into that marker profile or the user's data.
The producer's `test-windows-package-contract.ps1` builds synthetic, non-executable MSI payloads
for both CPUs and checks database/rollback-probe authoring without installing either MSI.

The target runtime artifact includes both package hashes and executed binary hashes. Final
assembly rejects missing, skipped or mismatched package evidence and requires the complete
[five-target release matrix](supported-platforms.md). Both hosted records above mark hardware GPU,
dialogs, clipboard and physical audio as `not_checked`. ARM64 device behavior remains unverified.
Maintainers can [test the packaged GUI on a Windows AMD64 desktop](supported-platforms.md#windows-amd64-desktop-verification)
to observe these four functions, including WASAPI playback. Publication can proceed without
a desktop receipt.

## Release integration

The private [raw Registry fixture](msi-native-fixture.md) is an opt-in verification example,
separate from all application and installer payloads. Its raw observations and fixture resets
cannot satisfy installer-preservation evidence by themselves.

### Normal Windows verification

GitHub supplies Node 24 to run the JavaScript actions that supervise MSI checks and
report progress. CI also selects Node 24 for the GLB validator. Node 26 appears in
local comparison results only. Installing or using P4KX and its Rust SDK requires
neither runtime.

Use the [Release workflow](../.github/workflows/release.yml) with `windows-only=true`
on a branch to rehearse both CPUs without publishing. Leave the comparison, control-only
and deferred Finish inputs off. Pull requests and release tags use this same package path.
Set `$releaseCandidateRef` to the candidate branch.

```powershell
gh workflow run release.yml --ref $releaseCandidateRef -f windows-only=true
```

Each native producer seals `windows-build-<target>` with `windows-package-inputs.json`.
The inventory binds the run, attempt, revision, target, version and SHA-256 of every
other file. It covers the current and next MSI, portable ZIP, smoke inputs, application
and helper evidence, the private Registry fixture and, on AMD64, the historical MSI.
Both producer bundles must be available because each installer tests the other CPU's
package. The consumers check the file sets and digests before executing package code.

The [native verification workflow](../.github/workflows/release-windows-native.yml)
uses four disposable Windows hosts per target after the two native builds.
Controls runs independently. Portable supplies the receipt for both installer hosts.

| Job | Work and required evidence |
| --- | --- |
| Controls | Exercises synthetic failures, process supervision and receipt rejection. |
| Portable | Runs the CLI, MCP and GUI from the ZIP, checks existing MSI folders and uploads the combined receipt. |
| MSI Path | Exercises eight exact user PATH cases and rollback with a foreign edit. Checks the original profile and final restoration, then passes the artifact ID and proof digest to Product. |
| MSI Product | Verifies the Path receipt against fresh inputs before installation. Runs the entire product chain and checks the two independent results before uploading `release-<target>`. |

Both installer hosts check the two sealed inventories, pinned build metadata and
[portable receipt](../.github/scripts/windows-portable-proof.ps1). Neither rebuilds the
fixture. Each [foreground worker](../.github/scripts/msi-foreground.ps1) must return
successfully with a closed journal and verified cleanup. The product chain keeps installation,
repair, rollback, upgrades, downgrade refusal and removal on one machine. Historical
calibration and migration also share one baseline.

The Product record includes `installed_states` in transition order. Each
observation checks the MSI file list, the build's native binaries, runtime
DLLs, distribution identity, Start menu target, working directory and
arguments. The worker compares file hashes and hashes of owner, group and
access permissions on the same host. It repeats that check after each runtime
exercise. On the ARM64 host, both CPU replacements must preserve the installation
directory permissions of the immediately preceding installation. Assembly also
compares x64 file contents across the native and ARM64 compatibility hosts.
Permission hashes are specific to each host.

The journal brackets these observations with `state/<phase>/check` and,
when programs run, `state/<phase>/after-runtime`. An unfinished observation
cannot establish a successful transition. The final receipt distinguishes
three kinds of checks.

| Transition | Required application checks | Recorded scope |
| --- | --- | --- |
| Fresh native MSI installation | CLI, MCP and a three-frame GUI start | `cli-mcp-gui` |
| Historical x64 upgrade, repair, restored rollback, upgrade and ARM64 native replacement | CLI and MCP | `cli-mcp` |
| Maintenance with no component changes, refusal with rollback disabled, blocked downgrade and both x64 compatibility states on ARM64 | Installed state and profile | `state-only` |

The portable ZIP also runs all three applications on its own native host.
The installed GUI runs once per CPU in the Product job. Repeated starts
belong to the separate [GUI diagnostic](windows-gui-repeat.md). A matched
installation does not establish GUI execution after a particular transition.

The [folder ownership requirements](adr/0348-windows-cpu-packages-replace-one-per-user-installation-transactionally.md)
cover rollback permissions and cleanup of pre-existing directories. If permissions
change, the job identifies the affected object and security fields. Account names,
security identifiers and full access rules stay out of that diagnostic. An older
cached installer executes the removal rules embedded in its own package.

Before the portable job issues its receipt, the same disposable host exercises
two existing directories. An empty product directory starts with a known owner
and an explicit access rule. The test checks permissions across installation,
repair, a forced rollback and upgrade, then requires removal on uninstall. A
second installation starts with unrelated content. Uninstall must preserve
that file and a sibling in the shared parent. These checks model existing
local directories. They do not exercise domain profile synchronization.

The internal `portable-proof.json` schema 2 carries the ordered successful
checks in `existing_folder.stages`. Each entry follows its native assertions.
The receipt binds these checks to the target, revision, run, portable attempt
and both admitted input manifests. The runner verifies the manifests again
before writing the receipt. No local paths or account identities enter this
record. Both installer jobs verify the same receipt. Offline assembly checks
the embedded copy against its original SHA-256, requires matching manifests
across CPUs and rejects a portable attempt newer than the Path job. A rerun
can reuse a matching earlier receipt without changing its attempt.

WiX runs the full installer validation. The build recognizes two specific ICE64
messages about `UserPrograms` and `APPLICATIONFOLDER` after verifying their conditional
cleanup paths in the compiled MSI. The messages remain visible. An additional error,
a different directory or an incomplete pair fails validation. The native tests are
mandatory even if the validator accepts the package without those messages.

For each exercised state, `runtime_sha256` binds the exact `runtime.json`.
The verifier checks its `msi_phase`, target, executable hashes and individual
results again before assembling the release record. The GUI field is
`not-run` on CLI and MCP repetitions. State-only entries have a null digest.
Missing CLI or MCP results, a missing initial GUI success or an unexpected
claim of a later GUI start fail verification.

The release record identifies the Product host. Its version 2 `path_contract` preserves
separate Registry roots, original images, attempts and final resets under `path` and
`product`. The [handoff verifier](../.github/scripts/msi-path-handoff.ps1) checks the original
invocation digest, replays the Path journal and compares both source and input inventories
using locally staged files. Paths from the other machine are evidence only.
`windows_verification` retains both installer artifact IDs and proof digests alongside
the portable receipt. Assembly requires all four jobs on each CPU.

### Reading failures and retrying

The verifier checks the JSON types before accepting a worker return. For
example, `worker.exited` must be the Boolean `true`, `worker.timed_out` must be
the Boolean `false` and `worker.exit_code` must be the integer zero. A missing
timeout field leaves completion unproven. An error naming `result.completed_success`
or `worker.exited` points into `installer-check/diagnostics/diagnostic-result.json`.
Keep the original file, the matching start record and the phase journal together.
A digest match alone cannot establish that a result has the required fields.

A repeated JSON property makes a receipt or phase ambiguous, even when the
second spelling uses a Unicode escape. Check the original bytes before opening
the file in a viewer that keeps only the last value. A nonzero CLI or MCP exit
in a completed runtime phase also rules out success. Check installer exit codes
against the individual MSI scenario, since rollback tests deliberately induce
installation failures.

If observations stop during a GUI launch, use the
[portable GUI comparison](windows-gui-repeat.md) to repeat the starts on
separate native hosts without an installer. Keep the original run and attempt
IDs when comparing the last observation.

Open **Summarize native Windows package jobs** in the Release run. This Ubuntu summary
uses the job records and artifact list even when Windows stops reporting. Compare the
attempt and CPU before opening a receipt. Run-wide build and package names omit the
attempt. The summary is diagnostic and can itself be incomplete.

For a failed or interrupted job, copy its job ID, numeric runner ID and UTC
interval from the matching attempt when asking GitHub Support to check host
contact. Each reported step has its own interval. A missing step end stays
unknown even when GitHub closed the job. The job end gives no timestamp for
the last runner contact. Compare the final independent snapshot below.

When the small uploads are available and match
the run, revision, attempt, architecture and scenario, its summary shows the
observation time, last journal transition and the age of that event **when
sampled**. When the active phases identify the sampled MSI log, the summary
also shows its byte count and the recognized events from its last three
event records, in order. These can include folder creation and removal,
cleanup property assignments, action returns and engine exits. An action
start alone leaves its outcome unknown. An action return belongs to that
action. The return diagnostic records whether the original shell exited.
If a download fails or the time budget expires, follow the surviving artifact
links. Missing observations leave the outcome unknown.

Progress and return samples can include `sampling`. The observer uses a monotonic
clock to measure milliseconds from its start to dispatch. The transfer worker
samples available **host** RAM in whole MiB alongside the journal. Each sample
can report the last settled progress request, its duration including worker
startup, and the cumulative number without an acknowledgement through that
sequence. A timeout leaves delivery uncertain. Acknowledgement concerns the
upload only, even when the journal was unreadable. A transfer cancelled at shell
exit is excluded. Older samples and records near the 8 KiB limit can omit these
details. A sudden loss still requires the provider's host records.

| Last available evidence | What to check |
| --- | --- |
| Build admission or progress | Inspect the producer step, Cargo exit and sealed bundle upload. An installer may never have started. |
| Portable receipt | Check the downstream artifact ID, both sealed inventories and MSI admission. |
| `windows-msi-ready-<attempt>-<target>-<scenario>` | The host reached the pre-install checkpoint. Compare `installer-check/feedback/runner-host.json` across attempts for the Windows, Installer and PowerShell versions, architecture and available runner image identifiers. Installation and cleanup still need their own evidence. |
| `windows-msi-progress-<attempt>-<target>-<scenario>-<sequence>` | Inspect the last acknowledged sample. The open phase identifies the last observation. Its duration and outcome can remain unknown. |
| `windows-msi-return-<attempt>-<target>-<scenario>` | Inspect `return.json` for the PowerShell exit code or signal, the last readable journal state and whether a proof file was present. Only the subsequent verifier checks the proof. |
| `windows-msi-foreground-<attempt>-<target>-<scenario>` | Inspect the worker result and journal. Require a successful return, closed phases and successful final cleanup. This upload also runs on failure. |
| Release record | Check verification of both receipts, the package upload, Controls and the other CPU before considering publication. |

The scenario is `Path` or `Product`. Ready and final uploads are required.
The [observer](../.github/actions/msi-foreground/observe.mjs) samples the local
journal during execution and sends bounded diagnostic records to separate artifacts.
Before launching the installer, the action starts a progress helper, one standby
and a separate shell return helper. Each must prepare the staged artifact client
within ten seconds. The action starts no further helper processes during installation.

Each transfer runs in a worker thread with private output streams. After ten
seconds the observer requests cancellation and counts the sample as unconfirmed.
If the helper confirms worker exit before the next sample, it stays in service.
Otherwise the observer retires it and sends the next sequence through the standby.
A disconnected helper also consumes its slot. The observer never retries an
uncertain upload. Sequence numbers can have gaps and a late artifact can exist
even when the observer timed out.

If both progress helpers become unavailable, the action warns that sampling
cannot deliver more records. Shell return reporting remains independent. At
shell exit the action closes both progress helpers.

Compare sequence numbers, elapsed time and open phases across samples. A missing
terminal result leaves the scenario unverified, even when the last sample reports
cleanup.

For CLI commands and MCP help, inspect the events below `runtime/<scope>/cli/<command>`
or `runtime/<scope>/mcp/help`. A `launched` event confirms process creation.
`process-wait/begin` identifies the child by PID and creation time. Its matching
successful end records the exit code. An open `output-eof` means the child
exited and the reader still needs to finish collecting redirected output.
Conversion also checks the extracted XML in `xml-validate`. The interactive
MCP check keeps its own request and response phases.

For a packaged GUI check, `runtime/<scope>/gui/launched` confirms process start.
`gui/process-wait` tracks the wait for exit. `gui/output-eof` starts after exit
and tracks completion of both redirected reads. They share the 120-second budget.
A sample ending at `launched` alone leaves both outcomes unknown. Check the
enclosing `gui` result for acceptance of the exit code.

In a progress artifact, `journal.engine` describes the selected MSI log.
Product uses the open lifecycle operation. A raw PATH case must identify both
the fixture and its `path-client/install` or `path-client/uninstall` scope.
For example, `raw/expand-leading` during uninstall selects
`expand_leading-uninstall.log`. A wait without a unique operation, including
an unlabelled cleanup wait, reports `ambiguous`. The observer never picks a
log by timestamp. Outside an identified operation or wait the field is null.

An `observed` sample gives the file size in `log_bytes` and up to three
recognized events from complete lines in the last 64 KiB. An empty event list
can mean the file is empty or contains no recognized complete lines in that
window. Missing, redirected and unreadable logs have distinct statuses and a
null size. Compare sizes and events for the same operation across samples.
A stationary size or a final `InstallValidate` event alone cannot establish
a hang, Restart Manager intervention or successful completion.

The first sample starts immediately. After each completed or timed-out sample,
Product waits three seconds for the first two minutes. It then spreads the
remaining periodic samples across the ten-minute worker window, with at least
fifteen seconds between transfers. Upload time adds to these gaps. Path waits
three seconds in the first minute and fifteen thereafter. The limit remains
64 samples including early requests. Product reserves room for pending
signals, up to six on x64 or seven on ARM64. Early requests can interrupt a
periodic delay. The lifecycle step has a 12-minute limit. The internal 22-minute deadline
also covers preparation and other work outside that step. GitHub enforces
a separate 30-minute job limit. A job can remain visible while cancellation
is being processed.

Both targets request an early sample before the clean installation
(`lifecycle/install`), rollback, upgrade and blocked downgrade attempt.
On x64, the first request precedes
`historical-uninstall` after the migrated CLI and MCP checks. ARM64 also samples
both same-version CPU replacements.

Before launch, Product finishes the Registry snapshot and journals
`msiexec/start`. The event alone cannot establish that the installer launched.
After the upgrade client returns zero, both targets request another sample at
the end of `msiexec/wait`, before the Registry and installed-state checks.
A boundary with `client_exit_code: 0` records that exit. The later downgrade
request shows the worker advanced past the upgrade checks. Only the complete
lifecycle receipt establishes acceptance.

Each request can wait up to 5.5 seconds for acknowledgement of the exact
event when the original deadline leaves room. Product computes each client
budget after its pre-launch wait. Cleanup never requests a sample.

Progress and return artifacts can include `journal.boundaries`. Each entry
preserves the validated journal sequence, event time in UTC milliseconds,
active phases and recent transitions. A busy uploader can recover this history
from the journal on its next pass, even after the worker advances. The enclosing
`observed_utc` records the later sample time. The 8 KiB limit still applies.
Older boundary entries can be omitted to fit.

The worker records its decision time for each request. Only `confirmed` identifies
the sample whose acknowledgement it saw in time. `expired` means the wait
ended, `skipped-budget` protects the full client, post-capture and cleanup
allowances, and `unavailable` means signalling was unavailable. A late upload
cannot change this decision. A missing decision leaves the outcome unknown.
If the runner disappears before another upload, the last decision may be
unavailable remotely. These diagnostics have no authority over MSI acceptance.

The foreground action drains both shell streams independently of the runner
console. A separate writer forwards the streams in order. It keeps one write
in flight and queues up to 256 messages or 512 KiB, dropping the oldest queued
output on overflow. A blocked writer gets one second to finish at shutdown.
Check the step summary for an interruption or truncation warning. If a descendant
keeps a shell stream open after PowerShell exits, the action closes that reader
after one second. The phase journal remains the detailed local record.

On shell exit the observer stops periodic transfers and gives a separate
return upload at most ten seconds, overlapping the stream drain. Its snapshot
and proof presence check are diagnostic. A missing upload, a zero exit in this
file or a visible proof filename cannot replace the required original return,
verified proof, complete journal, cleanup and final evidence.

A regression test holds both runner streams unread while the shell emits
4 MiB on each stream and exits with code 17. It checks that the action can
finish with that code and retain the return diagnostic while output is blocked.
This reproduces a console dependency under controlled pressure. It leaves the
cause of earlier hosted interruptions open.

A second regression runs the action under a .NET parent with redirected
standard streams. It sends 520 synthetic phase lines and waits for the
original return before reading either stream. This exercises the smaller
buffers encountered on Windows.

A local comparison replayed 520 phase lines (44,284 bytes) from the successful
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/47320090029/job/145025558558)
at their journal times. Both revisions exited with a paused Node parent. With
the .NET parent deliberately withholding reads, `682059c41` was still waiting
when the harness drained the pipes after 82 seconds. Revision `bb287d9d3`
returned after 67.5 seconds with the expected synthetic exit code 17 and a
truncated console stream. This comparison assumes a reader that stops draining.
The hosted jobs provide no evidence that their readers actually stopped.

In the [five-target rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47367827545)
at `bb287d9d3`, all four native MSI jobs passed on the first attempt. Independent
readback matched 46 progress samples, four zero exit codes, the final journal counts
and all 38 file digests in the completion records. The times below cover the foreground
lifecycle on each clean runner. They exclude compilation and queue time.

| CPU | PATH | Product |
| --- | ---: | ---: |
| AMD64 | [46.11 s](https://github.com/p4kx-org/p4kx/actions/runs/47367827545/job/145192475326) | [77.80 s](https://github.com/p4kx-org/p4kx/actions/runs/47367827545/job/145193625852) |
| ARM64 | [44.80 s](https://github.com/p4kx-org/p4kx/actions/runs/47367827545/job/145193123084) | [63.99 s](https://github.com/p4kx-org/p4kx/actions/runs/47367827545/job/145194942894) |

In [a cancelled rehearsal](#regular-lifecycle-cancellation-on-revision-96ede0277),
the last uploads showed different operations on the two CPUs. Both jobs later received
the same timeout annotation. That annotation identifies the outer limit. It says
nothing about time spent in either operation. A missing final upload leaves a gap
between the last observation and cancellation, even with a shorter worker deadline.

The [x64 Product rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47320090029/job/145025701267)
illustrates this limit. The final snapshot recorded entry into a CLI wait 84 ms earlier.
The job timed out and its log was absent from the run archive. The
[retry](https://github.com/p4kx-org/p4kx/actions/runs/47320090029/job/145044511050)
matched all nine input digests and the portable proof. Its foreground check passed in
58 seconds on a fresh runner with debug logging. These observations leave the cause open.

The [ARM64 Product job](https://github.com/p4kx-org/p4kx/actions/runs/47495403789/job/145612331123)
last reported event 284, 23 ms into the restored-state check after rollback.
The service reported the 30-minute job limit. The job log returned HTTP 404
and the first attempt archive omitted that job. The
[debug retry](https://github.com/p4kx-org/p4kx/actions/runs/47495403789/job/145621867521)
matched all eight input digests, the diagnostic sources, portable proof and
runner image version. Its worker completed 642 events in 61.35 seconds.
The same check took 332 ms and the upgrade began 2.311 seconds after the
check started. Both transitions can therefore fit between periodic samples.
The last visible phase alone cannot identify where the first job stopped.

For a transient runner loss, choose **Re-run failed jobs** on the same run or use
`gh run rerun $runId --failed` with the affected Release run ID. Keep the
original revision and inputs. A matching producer, portable receipt or verified Path
result may come from an earlier attempt of the same run. Each retried scenario starts
on a clean native VM and repeats its complete chain. Never combine partial attempts.

Investigate a reproducible assertion failure before retrying. If inputs expired, changed
or cannot be matched, start a fresh run and verify both targets together.

If fresh hosted runners repeatedly stop reporting, retain the run, job IDs, UTC interval
and last uploaded evidence for the runner provider. An alternative would be single-use
native Windows VMs with host-side lifecycle records. That would require provisioning,
image maintenance, isolation for pull requests, destruction after every job and an
explicit replacement for the GitHub-hosted guard. Persistent desktops and shared
Registry profiles are unsuitable for these destructive fixture cases.

### Native installer checks

MSI inputs resolve to native absolute paths before metadata and lifecycle checks. Related products
are enumerated without a synthetic empty product, and a cleanup failure preserves any original
verification exception. The invocation regression uses synthetic paths and mocked COM enumeration;
it never installs software on the development machine.

Installer logs retain `original-path.json`, one `<transaction>.log.path.json` per completed MSI
operation and `final-path.json` after cleanup for managed PATH observations. The raw Registry
fixture separately records exact value existence, Registry type and bytes, including termination,
plus the production-decoded ownership and journal state. Managed strings alone cannot prove raw
preservation. `installer.json` includes a mandatory `path_contract` bound to the source, CPU,
current MSI hash and helper/fixture hashes. Missing or failed evidence blocks release assembly.

`check-msi.ps1` runs the modern lifecycle against the host's exact original PATH, then eight
install/uninstall cases: plain, leading, trailing and doubled separators in `ExpandString`;
a plain `String`; both string kinds explicitly empty; and an absent value. Each case proves
its seeded baseline, active installed prefix and exact post-uninstall value. The prefix includes
the helper's actual trailing backslash. Comparisons do not normalise empty segments, case,
variable references or terminator bytes. Additional raw encodings have pure codec coverage;
they are not claimed as extra executed native cases.

Ownership cleanup must succeed before any separate fixture reset. Reset evidence does not count
as installer preservation. A failure permits later cases only after proved cleanup. Unconfirmed
process completion stops every further helper, seed and restore mutation; killing an MSI client
does not prove that the Windows Installer server has stopped its transaction. A completed nonzero
exit preserves the original failure while permitting the existing ownership-aware cleanup.

AMD64 first calibrates the exact historical 0.2.0 MSI with install/uninstall and records its observed
cleanup rest. The historical rename-upgrade case compares against that rest. Any difference between
the pre-legacy original and the calibration rest is separately reported as a legacy prior mutation;
it is never relabelled as preservation by the current MSI. The modern lifecycle still compares with
its own exact original baseline. Restoring a closed fixture between scenarios is a separately logged
test action, after all current and historical ownership has gone.
If calibration is unavailable or fails, its original failure remains in the report and final
aggregate; only the dependent historical upgrade is skipped. The modern lifecycle and all eight
raw-value cases still run after successful ownership cleanup and fixture reset. Unresolved
ownership aborts further mutation.

One source-bound native helper probe also reserves an identity, seals the resolved intent, prepares and applies a real insertion, adds
a controlled foreign prefix, and rolls back with that exact captured binding. The foreign edit
must survive. The MSI lifecycle itself must execute the production notifier. A separate C#
message receiver is optional diagnostic infrastructure; neither individual-window delivery nor
hung-recipient behavior is inferred from lifecycle success.

Pure tests cover invocation uncertainty, raw observations, cleanup, evidence rejection and helper
provenance. The compiled package contract inspects the actual MSI action/search/sequence tables,
real SummaryInformation PackageCode and embedded helper digest. The helper is an embedded Type-2
EXE with a static CRT, independent of installed applications or DLLs. Its private SBOM, target,
imports, compiler, lockfile and notice hashes are retained inside the MSI. It adds no application
to the portable ZIP and no .NET runtime dependency. Native hosted execution remains required.

`release-windows.yml` consumes the Windows rows of `.config/platforms.json`. Each native producer
builds three release applications and a next-version MSI, generates target-filtered CycloneDX
SBOMs including any Microsoft runtime files, and uploads the sealed inputs for
[normal verification](#normal-windows-verification).

Each release artifact contains two packages, three `P4KX-<version>-windows-<cpu>-<binary>.cdx.json`
SBOMs, `P4KX-<version>-windows-<cpu>-runtime.json` and a host-tool-role inventory. Host CycloneDX is
pinned 0.5.9 AMD64 and explicitly analyzes `--target <target>`, including on an ARM64 runner;
its compatibility execution is dependency analysis, never native app evidence. WiX is pinned
7.0.0. Native compiler and nextest pins come from the common setup.

Release preflight verifies thirteen native packages, fifteen target/application SBOMs and five
native runtime records across Windows, Linux and macOS. For a tagged release, the workflow
verifies the scan result for each exact package, attests target packages and metadata, and
assembles SHA-256 and SHA3-512 checksums. Windows-only runs validate both native Windows targets
and upload package evidence. Publication uses the full
[release preflight](supported-platforms.md#release-preflight-and-evidence).

The Windows recorder checks both the portable and installed applications. It passes their
metadata in memory and writes one target-specific runtime receipt. The two architectures share
a flat release directory. The workflow validates each input directory against its producer
before combining files. It rejects duplicate names, even when the bytes match. Assembly
checks the complete file set before computing checksums.

MSI transport keeps its single execute AppSearch before CostInitialize. Early Reserve carries only
ProductCode, actual PackageCode and a fresh nonce; after costing and InstallValidate, Seal binds
one immutable goal and resolved path before InstallInitialize. All deferred and cleanup callbacks
use the same captured token. A genuine maintenance component noop cancels Neutral; disabled rollback
is refused before Seal. A blocked downgrade does not reserve or mutate helper metadata. The native
consumer validates those paths as part of the existing per-CPU lifecycle, not through a separate test framework.

## Native lifecycle diagnostics

`check-msi.ps1` runs one native PowerShell worker, preserving both the original PowerShell
location and the separate native process directory. The worker has at most ten minutes
within the enclosing deadline. Its parent drains the worker output and bounds the wait
for termination. Native process startup, termination and filesystem availability can
still affect when evidence reaches the runner.

The MSI client gets at most five minutes of the original worker allowance.
Admission after the pre-capture reserves time for client cleanup and for
the post-capture Registry proof. The wait and termination calls debit
elapsed time from that allowance. Insufficient time before launch produces
a start error before any client invocation.

The native release jobs allow 15 minutes for Controls, 20 for Portable and 30 per MSI scenario.
Each MSI host sets its internal deadline 22 minutes after the first step starts to leave
time for evidence and packaging. The lifecycle step gets at most 12 whole minutes
within that deadline. The console samples phase events while the worker runs. Use the
persisted journal for the complete sequence. Runner or service failure can prevent
delivery of local logs. Use the [normal package summary](#reading-failures-and-retrying)
for a release run. The separate manual observer has its own step and collection limits.

`installer-check/diagnostics` retains source/input identities, bounded UTC-millisecond phase
rows in `phase-journal.jsonl`, captured worker output and `diagnostic-result.json`. Phase rows
identify actual preamble, lifecycle, runtime, restore and cleanup boundaries. Every MSI runtime
inventory records four nested phases for setup, runtime DLL validation, distribution identity and
executable validation. The journal distinguishes a completed operation from a later
cleanup failure. Diagnostic persistence failures preserve the original
operation failure and retain required profile cleanup.

A timeout or incomplete journal leaves native completion unproven. The parent does not uninstall,
restore Registry values, kill a process tree or infer that the Windows Installer service has
finished. Diagnostics cannot replace the source-bound native runtime and exact-PATH release
proofs. The infrastructure tests execute synthetic PowerShell children and mocked native
adapters; they are not a reproduction of an installer timeout.

### Observer diagnostics

Use the following controls to investigate the detached observer. Their timing and
artifact names apply to that diagnostic path. For a release rehearsal use
[normal Windows verification](#normal-windows-verification).

The [observed caller](../.github/workflows/release-windows-execute.yml)
records the original Finish supervisor launch and its
exact digest. The hosted Wait shell observes the original supervisor receipt
under the collection cutoff and writes the request-bound `wait-result.json`.
CollectFinish verifies that digest, the original receipt chain and the closed journal.
The detached observer controls exercise startup and timeout paths with harmless workers.

The `windows-observation-control-only` dispatch exercises the bound hosted Finish
wait and the production relay together on both Windows CPUs. The fixture has a
frozen, source-bound journal and deliberately provides no terminal result. The
control verifies both first-probe boundaries, an unchanged relay heartbeat
emitted during the wait, and a negative receipt at the original collection
deadline. The downloaded artifacts are checked against the original marker
fields and exact staged bytes. This control uses no installer.

The local AMD64 loopback exercised the real watchdog and relay with file copies
as the upload transport. Both probe boundaries and the heartbeat were retained,
the watchdog refused the missing result at the bound deadline, and the verifier
rejected a substituted downloaded marker. The private control result SHA-256
was `8bf98f36f3474d9a0d91520eba35af1f12477e47e4e8ece0e59a1ddce97adb5a`.
The hosted dispatch and native installer lifecycle have separate acceptance.

The `46818581151` dispatch used signed head
`0674629665fada034cfacd21a348fca4a75065bb`. Both native controls passed.
The independently retained artifacts match their first-probe begin and end
markers, their unchanged heartbeat and their request-bound negative Wait
receipt. The waits took 115.371 s on AMD64 and 116.209 s on ARM64. The negative
receipts were written 9.41 ms and 20.12 ms after their bound collection
cutoffs, respectively. Both results retain `native_completion_unproven` and
`mutation_authority=false`. The native package lifecycle is checked separately.

[AMD64 control result](https://github.com/p4kx-org/p4kx/actions/runs/46818581151/artifacts/15574416997) ·
[AMD64 original Wait evidence](https://github.com/p4kx-org/p4kx/actions/runs/46818581151/artifacts/15574561649) ·
[ARM64 control result](https://github.com/p4kx-org/p4kx/actions/runs/46818581151/artifacts/15574701877) ·
[ARM64 original Wait evidence](https://github.com/p4kx-org/p4kx/actions/runs/46818581151/artifacts/15574946606)

### Manual native Finish timing diagnostic

A manual Windows-only comparison runs the full native MSI lifecycle twice on
each CPU. One fresh runner executes the detached observer. The other
calls `check-msi.ps1` synchronously from its workflow step. Both retain the
worker deadline, cleanup and native checks. The synchronous comparison adds a
separate publisher and waits for selected checkpoint acknowledgements. Normal
release verification omits both. A successful direct call requires a
closed lifecycle journal and a successful worker result. Each leg publishes its
input manifest before executing the packages. The two manifests for one CPU
must have identical digests for both targets. Compare the host image versions
in the admission records when interpreting a difference. The independent
comparison summary lists both inventory hashes per CPU and flags any missing
admission, differing hash or changed runner image.

```powershell
$branch = git branch --show-current
gh workflow run release.yml --ref $branch -f windows-only=true -f windows-msi-comparison=true
```

With a compatible existing producer, append `-f windows-msi-source-run=<run-id>`.
It must be a Windows package-producing Release dispatch from the same
repository, branch and exact revision. Without a run ID the comparison builds
one common package set. The per-CPU input stage includes both callers' native
Registry fixture and the AMD64 historical predecessor. Both callers recompute
all input hashes, including the current and next MSI, opposite-architecture MSI
and portable ZIP. Results are diagnostic and carry the caller name. A missing
terminal receipt leaves that caller's outcome unresolved. Release publication
continues to require the regular native job and its execution evidence.

To isolate the order of the checks, first run the comparison above. Replay its
run ID on the same branch and revision with the following command.

```powershell
$baselineRun = Read-Host 'Run ID of the baseline comparison'
gh workflow run release.yml --ref $branch -f windows-only=true -f windows-msi-comparison=true `
    -f "windows-msi-source-run=$baselineRun" -f windows-msi-prelude-last=true
```

The replay requires both `msi-comparison-admission-<attempt>-synchronous-<target>`
artifacts from the latest baseline attempt. Each `comparison-inputs.json` must
record `prelude_last=false`. A missing field or a missing CPU requires a fresh
baseline. Each CPU checks its sealed package inventory against both admissions,
including the original producer run. Both checks must pass before either caller
executes the packages. Resealing changes the manifest hash because it records
the new run. The observed caller keeps its order. Only
the synchronous caller moves the portable smoke checks, process tests and
observer and PATH fixtures after a successful MSI lifecycle. They still have
to pass. All deadlines and publication rules stay unchanged.

Compare synchronous runs per CPU using the admission image versions, available
MSI budget, last acknowledged phase and final evidence. Moving earlier checks
can change the time left before the same deadline. Repeat on matching runner images before
attributing a difference to the order. A stopped lifecycle leaves the later
checks unverified. A successful replay alone cannot identify which check mattered.

The synchronous comparison publishes an `armed` artifact before starting its
worker. It binds the admission and input-inventory digests, the worker source
hash, the current MSI and the Registry fixture. The worker requests entry and
return markers for the initial install, installed state, installed applications,
installed Registry capture, feature no-op and upgrade. Between the no-op and
upgrade it records the reserved-state check and the MSI log check separately,
then rollback-disabled execution and assertions, repair and its assertions,
rollback-probe preparation, rollback execution and its assertions. These
15 scopes produce 38 ordered markers, including client launch and exit waits
on the no-op and upgrade. The wait markers include
the process ID. A failed acknowledgement after launch preserves supervision
of that owned client and charges the delay to its existing allowance.
The publisher accepts the expected marker order and waits for GitHub to
finalize each raw file. It reads back the artifact name, ID, size and digest
from the service. Its acknowledgement contains the provider artifact ID
and the exact content digest. Marker names begin with `msi-sync-` and contain
the run, attempt, CPU, sequence, operation and status.

After writing the last acknowledgement (normally marker 38, upgrade return),
the detached publisher follows the original worker journal through cleanup.
Look for `msi-sync-activity-<run>-<attempt>-<target>-NNN.json`. Each sample
reports the last event, recent activity, active phases and any bound worker
result. A repeat after 60 seconds means the publisher still sees the same
state. Changes can generate a sample every 15 seconds. A worker result
triggers an immediate final attempt. Each sample upload runs in a separate
process for up to 20 seconds within the original deadline. No worker phase
waits for delivery. Samples cannot establish successful cleanup or authorize
publication.

In the manual comparison, open **Verify the native comparison inputs** on
Ubuntu for one row per CPU and caller. The diagnostic step runs even when
an input comparison fails. It reports the native job conclusion, the last
reported workflow step, linked observations and elapsed seconds. The gap
runs from the latest verified observation to the recorded job end. A gap
can include lost reporting. Its duration cannot identify a stalled action.

For the observed caller the report also considers pre-Finish checkpoints
and Wait receipts. For the synchronous caller it checks up to three recent
markers and three recent activity samples. It verifies artifact size and
digest, then binds the records to the run, attempt, revision, CPU, downloaded
admission, package inventory and worker. A missing or mismatched admission
leaves those observations unavailable. A worker report describes that sample
only. The native job conclusion and required release receipts remain separate.
The optional report has a two-minute step limit and writes each row as it
finishes.

At feature-noop/end the publisher also reports when the local acknowledgement
was written. The worker atomically renames that acknowledgement after validating
it. A separate observer checks its exact bytes and reports consumption,
a mismatch, or absence at the observation deadline. These optional receipts
bind the original artifact ID and digest. They run alongside the next operation
and do not gate it. A missing receipt leaves local delivery unresolved.

A missing or mismatched entry acknowledgement prevents the marked operation
from starting. The publisher limits each required marker upload to 12 seconds. The worker
waits up to 15 seconds within its original deadline. An entry without a return
shows the last confirmed boundary. The existing worker result and closed
journal determine native success. A retained wait-entry marker records the
observed client PID. Measuring its remaining lifetime requires a later sample or process result.

A Windows-only branch dispatch can set `windows-msi-deferred-finish=true`
along with `windows-only=true`. The real installer and its early Finish
supervisor start first. The diagnostic observes them for 75 seconds within
the original deadlines before the outer Finish Wait begins. The pre-Finish
artifact includes the original request-bound `delays/02/delay-start.json`
and `delays/02/delay-result.json` receipts.

Compare the receipt timestamps with independent relay heartbeats and MSI
phase events. An interruption before the outer wait begins establishes that
the outer wait is unnecessary for that interruption. If the relay stops
while the diagnostic finishes and publishes its receipts, the upload
provides a later observation of the original runner. This dispatch tests the
observer and cannot substitute for normal release verification.

The installer launch step starts the Finish supervisor after writing the original
request and process handle. The launcher records the exact supervisor receipt
digest. On both native Windows targets, a best-effort upload preserves the original
phase checkpoints, their caller results, the early launch stamps and the supervisor
launch receipt before the Finish shell. The upload has a one-minute limit inside
the diagnostic job budget.

The hosted Finish step binds the original supervisor launch before waiting for
its receipt. The independent relay preserves bound phase transitions as they
arrive. The final lifecycle artifact includes the original launch binding,
terminal checkpoint, Finish caller receipt and observer verdict.

The separate diagnostic sample can capture the live launch binding, bounded
journal, process identities, observed receipt hashes and runner image values.
On AMD64 it can follow the historical uninstall for up to 15 seconds and
record its transaction and client wait. Its observations describe progress.

The hosted Wait shell emits an entry notice before calling the canonical
receipt check. Its unwind notice reports whether the check returned or raised
an error. Received notices provide shell execution evidence. Runner or service
failure can leave either notice unavailable. Native success requires the
original bound receipts and CollectFinish.

#### Manual Windows timeout controls

The Release dispatch with `windows-observation-control-only=true` runs the observation
control and two intentional timeout experiments on both Windows architectures. Use this
entry point for branches where the probe workflows are absent from the default branch.
Once available on the default branch, each probe also accepts a direct manual dispatch.
Pull requests and normal release builds skip both timeout experiments.

Expect the `timeout` and `outer-runner` steps to time out. Inspect the verifier jobs and
the `msi-feedback-verdict-*` and `msi-chain-verdict-*` artifacts for the outcome.
The verifier checks the exact direct or Release-prefixed job name, workflow path,
run, attempt, service annotation and downloaded evidence. Missing proof fails the
experiment. Neither verdict qualifies a package for release.

The diagnostic-only `MSI feedback runner-fuse probe` workflow runs native AMD64 and ARM64
complete/timeout controls through the same phase writer. Its separate verifier downloads the
actual artifacts and checks the service's failed-step and timeout annotations, source revision,
run/attempt, CPU, original source hashes and phase closure. Only the expected timeout probe may
tolerate failure; the verifier and real installer jobs retain strict failure gating. The dynamic
parent-chain probe also checks both native CPUs with deliberately blocked replay. Its synthetic
witness requires process exit and captured logs before replay begins. Installer correctness
remains owned by the real MSI lifecycle. Both capture readers use one bounded byte reader and
strict UTF-8 decoding; only
a UTF-8 byte order mark is accepted. The journal keeps its 1-MiB bound and diagnostic JSON its
64-KiB bound. The diagnostic JSON reader requires PowerShell 7.5 or newer and preserves timestamp
strings with `ConvertFrom-Json -DateKind String`; original precision and offsets reach the strict
budget parser unchanged under every culture. This requirement belongs to the CI diagnostic
scripts; the released Rust applications do not require PowerShell. Their contract tests preserve
exact-limit inputs, incomplete journal rows and original writer output while rejecting invalid
UTF-8 and UTF-16 byte order marks.


## Recorded runs and observer details

The examples below refer to the workflows at their recorded revisions. Earlier
release runs used detached Finish and its activity relay. See the
[current runbook](#reading-failures-and-retrying) for ordinary release jobs.

### MSI package evidence

The AMD64 MSI from producer `0e1da3f4a` in Release run `43813424470` passed the
native read-only MSI metadata and transport assertions. Its SHA-256 is
`61f2ff3f48722db3da1e5cd2003ad1fb103977328a8573310ad2268fe47658ae`.
The embedded helper digest matched the corresponding `windows-build-x86_64-pc-windows-msvc`
payload. The local probe used the same metadata and helper-digest readers as the hosted
installer step. Installation, rollback and profile preservation require the separate hosted
lifecycle result. [Release producer](https://github.com/p4kx-org/p4kx/actions/runs/43813424470/job/133122281746)

The native ARM64 execution job for merge `867e6b9d9` passed the MSI lifecycle,
runtime and preservation checks. Its result is bound to that producer and architecture.
[Native ARM64 execution](https://github.com/p4kx-org/p4kx/actions/runs/43826004006/job/133175698510)

A read-only Windows check opened both exact AMD64 MSI inputs prepared by the
same run. Both SHA-256 hashes matched the diagnostic input receipt. The
v0.2.0 predecessor had template `x64;1033`, one expected per-user Registry
key and the same UpgradeCode as the produced MSI. The hosted historical
install, upgrade and removal remain the lifecycle checks for this pair.
[Earlier AMD64 execution](https://github.com/p4kx-org/p4kx/actions/runs/43826004006/job/133175698571)

Release merge `bcd39e238` passed native AMD64 verification in run `43837672769`.
The phase journal records the legacy v0.2.0 calibration, rename upgrade, runtime
checks and uninstall. It also records the current install, repair, rollback,
upgrade, downgrade refusal, wrong-CPU refusal, PATH cases and cleanup with the
original state restored. The same job ran the portable CLI, MCP and bounded GUI
with isolated folders. [Native AMD64 execution](https://github.com/p4kx-org/p4kx/actions/runs/43837672769/job/133219150212)

Release run `44226543671` on `b33c4cbc18fa844e93db3c3630073c9ecab8826d` passed
native Windows AMD64 and ARM64 package execution in the same run. Both original MSI journals
closed successfully. Each architecture produced six successful installed and portable runtime
receipts with matching PE architecture, CLI and MCP execution, and software-rendered GUI frames.
The run also checked repair, rollback, profile preservation and architecture-specific
package handling. [Native AMD64](https://github.com/p4kx-org/p4kx/actions/runs/44226543671/job/134560610488) ·
[Native ARM64](https://github.com/p4kx-org/p4kx/actions/runs/44226543671/job/134560610521)

At PR merge `5d3d917f424657990fd775b8fae8ac843a3fd528`, each native job uploaded
checkpoint 03 and the original Finish supervisor launch. AMD64 had completed the
predecessor installation and entered rename upgrade. ARM64 had completed the
current installation and entered the installed runtime checks. GitHub marked both
jobs cancelled around 55 minutes after they started, with checkpoint 04 still in
progress. The last available receipts establish the original phase boundary and
supervisor launch. The specific stalled operation and final installer result remain
unresolved.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45315878218/job/138200239367) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45315878218/job/138200239372)

At PR merge `3dcb12e6cae223d2594ebac549b601d43a84e7ef`, the native ARM64 package
job passed in 4 minutes 23 seconds. It uploaded the Finish observations and watchdog
receipts for checkpoints 04 and 05, collected the terminal MSI lifecycle receipt and
recorded installed and portable runtime evidence. The AMD64 job verified its own package
digest. A connection reset while requesting the other package's signed download URL stopped
that job before MSI execution.
[Native ARM64](https://github.com/p4kx-org/p4kx/actions/runs/45327821298/job/138241903869) ·
[Checkpoint 04](https://github.com/p4kx-org/p4kx/actions/runs/45327821298/artifacts/14893021939) ·
[Checkpoint 05](https://github.com/p4kx-org/p4kx/actions/runs/45327821298/artifacts/14894095084) ·
[Terminal MSI receipt](https://github.com/p4kx-org/p4kx/actions/runs/45327821298/artifacts/14893786316) ·
[AMD64 download failure](https://github.com/p4kx-org/p4kx/actions/runs/45327821298/job/138241903849)

The targeted AMD64 retry downloaded both inputs and preserved checkpoint 03 and the
Finish supervisor launch. Checkpoint 03 recorded a successful predecessor install and
an open rename-upgrade wait. GitHub still reported checkpoint 04's observation step
in progress after its one-minute step allowance and the original Finish collection
cutoff. The blocking operation remains unknown.
[AMD64 retry](https://github.com/p4kx-org/p4kx/actions/runs/45327821298/job/138250078993) ·
[Checkpoint 03](https://github.com/p4kx-org/p4kx/actions/runs/45327821298/artifacts/14893049565) ·
[Finish launch](https://github.com/p4kx-org/p4kx/actions/runs/45327821298/artifacts/14894530139)

Release merge `8b6032a9d` finished the native AMD64 job in 4 minutes 51 seconds.
The original terminal journal has 200 events, a completed worker with exit 0 and
no active event. The ARM64 job captured and published checkpoint 03 after the
first install. GitHub still reported that upload step as in progress after its
one-minute allowance and the original observer deadline. The next Finish launch
step remained pending.
[Native AMD64](https://github.com/p4kx-org/p4kx/actions/runs/45338631037/job/138277997319) ·
[Terminal AMD64 receipt](https://github.com/p4kx-org/p4kx/actions/runs/45338631037/artifacts/14898410480) ·
[Native ARM64](https://github.com/p4kx-org/p4kx/actions/runs/45338631037/job/138277997254) ·
[ARM64 checkpoint 03](https://github.com/p4kx-org/p4kx/actions/runs/45338631037/artifacts/14897991980)

Release run `45425645716` for PR head `1ea6a27fa` reached `CollectFinish` on native
AMD64 and `WaitFinish` on native ARM64. GitHub reported the 45-minute maximum and recorded
both jobs as cancelled about 55 minutes after their start. The terminal installer results were
unavailable. The operation responsible for the stall remains undetermined.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45425645716/job/138594799181) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45425645716/job/138594799037)

Release run `45447246086` for PR head `e0cf389cf` passed both native Windows jobs.
AMD64 finished in 3 minutes 49 seconds and ARM64 in 4 minutes 42 seconds.
Both verified terminal Lifecycle receipts bind attempt 1 to the merge revision
`5b0f5f8b044f1df7cc1cc35500eb8acfd71c2984`. Both original workers exited with code 0,
with 200 journal events on AMD64 and 174 on ARM64. The native jobs recorded their
installed and portable execution evidence and uploaded both executed release payloads.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45447246086/job/138657917218) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45447246086/job/138657917270) ·
[AMD64 terminal receipt](https://github.com/p4kx-org/p4kx/actions/runs/45447246086/artifacts/14949192760) ·
[ARM64 terminal receipt](https://github.com/p4kx-org/p4kx/actions/runs/45447246086/artifacts/14951115024)

Release run `45530796171` for PR head `ac572e896` bound both target builds to
merge revision `27da392284eed8c67cf58c15ea473089d6c0a20c`. The second ARM64
attempt passed the original installer lifecycle and uploaded the executed package.
AMD64 attempts two and three remained in `WaitFinish` until cancellation. GitHub
reported a 45-minute maximum and recorded both cancellations after 55 minutes.
The third attempt enabled runner diagnostics. Its ordinary job-log endpoint returned
HTTP 404, and collection did not produce a terminal MSI receipt. The blocking operation
remains undetermined.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/job/138968074349) ·
[ARM64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/artifacts/14990526867) ·
[AMD64 diagnostic job](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/job/138990048543)

Release run `45557170432` for PR head `a8f48d4ea` started the original Finish
supervisor on both native Windows targets. Both jobs were cancelled with
`WaitFinish` still reported in progress. `CollectFinish` and executed-payload
recording remained pending. The ordinary job-log endpoint returned HTTP 404
(`BlobNotFound`) for each job after cancellation. The local synthetic Finish
test covered positive and negative receipts and expiration during probe setup.
The operation that blocked the hosted runs remains undetermined.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45557170432/job/139031674324) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45557170432/job/139031674357)

Release run `45611267510`, attempt 1, checked merge
`7b08ee65fea2e0bd08ea8e244f2bbc14c17f5d7e` for signed PR head `a4723c395`.
The Windows ARM64 job completed `WaitFinish` in 87 seconds and collected the
successful original MSI result. It published the original Finish receipt and
the executed MSI and portable ZIP evidence.
[ARM64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45611267510/job/139217186721) ·
[Original Finish receipt](https://github.com/p4kx-org/p4kx/actions/runs/45611267510/artifacts/15023990683) ·
[Executed ARM64 packages](https://github.com/p4kx-org/p4kx/actions/runs/45611267510/artifacts/15023861004)

The native AMD64 job passed portable execution and launched the Finish
supervisor. GitHub marked `WaitFinish` cancelled after 41 seconds, before its
configured limit. The collection and executed-payload steps were skipped.
The ordinary logs were unavailable and the cancellation cause is undetermined.
[AMD64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45611267510/job/139217186742)

Release run `45633605773`, attempt 1, checked merge
`e59c7410f6411302e8101f180751177dd0d6adfb` for signed PR head `fe054ccf9`.
Both Windows build jobs completed. AMD64 completed the original Finish,
collected its lifecycle receipt and published the executed packages.
[AMD64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45633605773/job/139302848720)

On ARM64, the Build and Finish supervisor start succeeded. At the GitHub API
response time `2026-11-25T15:55:56Z`, the native job had been active for
46 minutes 13 seconds and the Finish wait for 43 minutes 20 seconds. Both
remained in progress after the configured deadlines. The original final
artifact and job log were unavailable at that observation. The underlying
cause remains unresolved.
[ARM64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45633605773/job/139302848822)

Release run `45650794879`, attempt 1, checked merge
`3ac8351b831f99a3b79f9d2b544e3531b42df258` for signed PR head `7ca457080`.
AMD64 completed the original lifecycle and published the executed packages.
On ARM64, the early original checkpoints verified the raw Registry capture,
the first install returning code 0, and entry into the installed runtime
checks. All three snapshot callers exited successfully.
[AMD64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45650794879/job/139353629226)
[ARM64 phase checkpoints](https://github.com/p4kx-org/p4kx/actions/runs/45650794879/artifacts/15043871004)

At the GitHub API response time 2026-11-25 17:24:56 UTC, the original ARM64
job remained in progress after 45 minutes 26 seconds, with Finish waiting
for 41 minutes 58 seconds. GitHub concluded the job `cancelled` at 17:34:30 UTC,
55 minutes after it started. The PR head stayed unchanged and GitHub continued
to show Finish as in progress. Its Check Run annotation records that the job
exceeded its maximum execution time of 45 minutes. The job log returned HTTP 404 after cancellation,
and the final receipt remained absent. Subsequent original lifecycle phases
and the blocking operation remain unresolved.
[ARM64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45650794879/job/139353629186)

Packaged command checks share one monotonic allowance for the child process and
its redirected stdout and stderr. A Windows synthetic test holds an inherited
writer open after the command exits and verifies that collection returns a
timeout while the writer is still alive. It also verifies success output,
the combined UTF-8 log, the original nonzero exit code and process cleanup.
The package GUI check uses the same rule for its 120-second allowance. The
MCP check keeps the JSON-RPC response deadlines and bounds process exit and
stderr capture within ten seconds after closing stdin.

For release acceptance, repeat the native lifecycle checks with the actual release candidate
and bind both its MSI and portable ZIP to the candidate revision and run attempt. Record any
optional Windows AMD64 desktop and WASAPI observations separately from hosted package evidence.

### Dynamic parent-chain feedback experiment

The separate `MSI dynamic parent-chain probe` workflow exercises the actual preparation output,
`fromJSON` step limit, unchanged admission and hidden parent/Portal path on native AMD64 and ARM64.
It runs no installer or Registry adapter. Its complete, inner-watchdog and outer-runner cases are
separate from the literal runner-fuse probe and from real MSI release acceptance.

Each case prepares a 90-second absolute fixture deadline, yielding one whole minute for the
runner step. The original prepared receipt and exact source hashes upload before the risky step.
Admission still rejects a preparation made stale by upload latency; a refused case cannot count
as a successful timeout experiment. The complete and outer cases retain that original deadline.
Only the inner fixture subcase explicitly uses a new three-second child deadline after admission,
records both deadlines and restores the original environment; the production budget helper and
`check-msi.ps1` have no override. The outer fixture waits longer than the admitted runner step and
requires the parent-start receipt to prove an inner budget greater than one minute.

The independent verifier requires each successful control, the exact one-minute service annotation
for the failed dynamic outer step, original early/late receipt equality, source/run/revision/CPU
bindings, valid admission and original phase closure or active scopes. A job-level timeout, stale
admission, absent active phase or invented start-receipt success is refused. It also rejects targeted
mutations of the actual downloaded artifacts. Any outer interruption leaves native completion
unproven, whether a final parent result exists or not. The fixture can establish cancellation and
feedback behavior; it cannot establish the cause of an MSI timeout or permit external cleanup.

For PR #1117 head `a61eb3de5`, both independent verifier jobs passed. They confirmed
the native AMD64 and ARM64 runner annotations and original downloaded feedback for
the deliberate timeout cases alongside both complete controls and the chain's
inner-watchdog cases. The detached observer controls also passed on
both architectures in the corresponding Release workflow.
[Runner fuse verification](https://github.com/p4kx-org/p4kx/actions/runs/45576709279/job/139077396882) ·
[Dynamic chain verification](https://github.com/p4kx-org/p4kx/actions/runs/45576709270/job/139077413013) ·
[Detached observer controls](https://github.com/p4kx-org/p4kx/actions/runs/45576709479)

The matching AMD64 original consumer passed native MSI lifecycle and
portable/installed execution on merge `4d334e716cbc87e27525e8e095410a19103c51f5`.
The detached Finish caller returned in 99,910 ms and exited zero under
its supervisor. The original replay worker exited zero and completed all
200 journal events with no active phase. The final observer receipt
records native Lifecycle success. The candidate published its executed
Windows AMD64 payload.
[Native consumer](https://github.com/p4kx-org/p4kx/actions/runs/45576709479/job/139102930100) ·
[Original Finish evidence](https://github.com/p4kx-org/p4kx/actions/runs/45576709479/artifacts/15008347409) ·
[Executed payload](https://github.com/p4kx-org/p4kx/actions/runs/45576709479/artifacts/15008217762)

The matching ARM64 job was cancelled 55 minutes after GitHub started it. The last
reported step was WaitFinish. The native portable checks and Finish supervisor
launch completed. GitHub reported its 45-minute limit. Its job-log endpoint
returned HTTP 404 and the run produced no original terminal MSI receipt or
executed ARM64 payload. The last reported step alone cannot establish the
installer's outcome or the operation that stalled.
[Native ARM64 consumer](https://github.com/p4kx-org/p4kx/actions/runs/45576709479/job/139102930087)

For PR #1117 head fd3160449, both native consumers passed the bounded output tests with
inherited CLI and GUI writers and inherited MCP stderr. Both also completed the original
portable execution and Windows Installer lifecycle. WaitFinish took 75 seconds on AMD64 and
86 seconds on ARM64. The final observer and executed payload uploads succeeded for both.
The operation responsible for the earlier hosted cancellation remains unknown.
[AMD64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45669055539/job/139426076930) ·
[ARM64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45669055539/job/139426076867)

For PR #1117 head `db162ecba`, both native consumers observed the initial
install outcome and uploaded their pre-Finish diagnostics. The last AMD64
checkpoint placed the original worker in the upgrade's `msiexec` wait. The
last ARM64 checkpoint placed it in installed runtime verification. GitHub
recorded cancellation after 55 minutes 1 second on both jobs and cited the
45-minute job limit. The recorded step remained WaitFinish. The job logs
returned HTTP 404, and final lifecycle receipts were absent.
[AMD64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45697517932/artifacts/15064902733) ·
[ARM64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45697517932/artifacts/15065830796) ·
[Release run](https://github.com/p4kx-org/p4kx/actions/runs/45697517932)

For PR #1117 head `36181deeb`, AMD64 completed the exact native lifecycle.
WaitFinish took 92 seconds. The job published the final original MSI receipt
and the executed portable and installer payloads. The ARM64 job retained the
initial install and pre-Finish checkpoint. GitHub cancelled it while the reported
step was WaitFinish. The recorded duration was 55 minutes and the job annotation
cited its 45-minute limit. The final receipt and executed ARM64 payload were absent.
[AMD64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45714089604/job/139572874737) ·
[ARM64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45714089604/job/139572874813) ·
[ARM64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45714089604/artifacts/15072330016)

For PR #1117 head `a839b2adad`, AMD64 completed the original MSI lifecycle and
published its final receipt. The last available ARM64 checkpoint recorded 44 events
and placed its worker in installed runtime verification. GitHub cancelled the job
after 55 minutes and cited the 45-minute job limit. It still reported WaitFinish as
active. The job log and the final original ARM64 receipt were unavailable.
[AMD64 receipt](https://github.com/p4kx-org/p4kx/actions/runs/45747658169/artifacts/15085849753) ·
[ARM64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45747658169/artifacts/15086685851)

On head `f301ec7e8`, the ARM64 runner-fuse and dynamic parent-chain controls reached
their deliberately imposed 60-second step deadlines. Both uploaded diagnostics one
second later. This confirms that ordinary step timeouts can preserve evidence on
the hosted ARM64 runner.
[Runner-fuse job](https://github.com/p4kx-org/p4kx/actions/runs/45758595624/job/139703109461) ·
[Parent-chain job](https://github.com/p4kx-org/p4kx/actions/runs/45758595630/job/139703108446)

On PR #1117 head `194592a2a`, both native Windows controls verified the
WaitFinish entrypoint's refusal of stale and foreign launch receipts. The outer
host accepted a timely original observation and stopped only its owned child
in the separate timeout case.
The real ARM64 consumer also completed the original MSI lifecycle. Its outer host,
supervisor and Finish caller exited zero. Its terminal journal contains 174 events
and closes all active phases. The original terminal receipt and executed package
were published for merge `4e2e192e8733aef7300dd6f048807b92ac180e86`.
[Control and release run](https://github.com/p4kx-org/p4kx/actions/runs/45762183499) ·
[ARM64 terminal receipt](https://github.com/p4kx-org/p4kx/actions/runs/45762183499/artifacts/15092710377) ·
[ARM64 executed package](https://github.com/p4kx-org/p4kx/actions/runs/45762183499/artifacts/15091853493)

The real consumer records the prepared allowance, source hashes, checkpoints and parent controls
on the runner. It refreshes admission under the original deadline before launching the installer.
Before Finish starts, each native target uploads a checkpoint with the six allowed diagnostic
JSON receipts. The checkpoint records the last complete and validated phase row,
including its occurrence, parent, status and timestamp. A partial trailing line
does not replace that observation. The published JSON remains available if the
runner stops reporting during Finish. The workflow uploads the original Finish
launch binding, starts the read-only waiter in a separate bounded step and uploads its
readiness receipt before WaitFinish. The receipt binds the request, launch, collection
deadline and waiter and monitor process identities. It remains available after a later
job timeout if its upload completed.

The waiter polls the supervisor's atomic result using the original UTC cutoff and a
monotonic budget. Its phase markers and private logs help diagnose later failure.
WaitFinish verifies the bound waiter exit and wait receipt. If the terminal result is
absent or late, the wait receipt contains no result digest. Readiness and phase notices
establish progress only. CollectFinish still validates the cutoff, digest and original
native lifecycle evidence before publication.
The diagnostic runner-fuse fixture records whether GitHub retains the wait-start annotation
after a deliberate step timeout. Both observations leave native lifecycle completion unproven.
The hosted fuse run for `e2ec43eef` retained the `predicate-wait` start annotation
on AMD64 and ARM64 after the one-minute timeout. The completed controls contained
no such annotation. The independent verdict checked these cases against GitHub's
Check Run annotations. [Hosted timeout retention](https://github.com/p4kx-org/p4kx/actions/runs/45726436203)
The cancellation-aware diagnostic upload collects those local files after the terminal evidence
and package publication steps. A runner failure before the upload can prevent delivery.
The first install snapshot emits one bounded observation in its existing console stream after
validating the original phase journal. It reports the actual install phase and observed outcome
with a journal event count and terminal marker. The observation carries no lifecycle verdict.
`diagnostic-start.json` is written before worker launch, records the original worker source and
budget, and always declares completion unproven and no mutation authority. It is not evidence that
the child started, exited or left the Windows Installer service idle. All real installer cases,
45-minute job, 35-minute deadline and 600000-ms worker maximum remain required.

On Release run `45825321334`, merge `4c31057f8325235e54cb0305792560f78c7262e4`,
both Windows Builds and the native synthetic controls completed. The actual
AMD64 and ARM64 Installer jobs preserved their original pre-Finish checkpoints
and supervisor launch bindings. The last validated AMD64 phase was an active
`msiexec/wait` during legacy calibration. The ARM64 checkpoint was in
`runtime/installed`. Neither phase establishes a terminal outcome.

GitHub recorded both Windows execution jobs as cancelled at 14:47:02 UTC.
The recorded elapsed time was 55 minutes and the sole job annotation cited
the 45-minute limit. Both step records still showed `WaitFinish` in progress.
The hosted phase notices, final Finish receipts and Windows execution payloads
were absent. Individual job-log downloads returned BlobNotFound. The run-level
log archive also lacked the two Windows job logs. The published checkpoints
establish that the runner reported progress before Finish. The exact operation
where either runner stopped reporting remains unknown.

[Release run](https://github.com/p4kx-org/p4kx/actions/runs/45825321334) ·
[AMD64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/artifacts/15124615569) ·
[ARM64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/artifacts/15124860101)

Release run `45843748173` tested merge `2b4434893ea7092853f24eaf04950e8c3fedb9c8`.
The synthetic detached controls reached the supervisor's negative-result
fixture on both CPUs. Its failure injection still replaced the generic file
digest, while the supervisor called the bounded receipt digest. This left the
attempted caller-digest failure unexercised. The later harmless cleanup tried
to read the request from a skipped launch and reported a missing file.

The corrected synthetic checks inject the error at the bounded receipt reader
and verify the bound negative result and refusal to collect it. The harmless
cleanup requires an attempted launch. The original real Installer checks and
release evidence requirements are separate from these synthetic controls.

[AMD64 control log](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/139992136364) ·
[ARM64 control log](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/139992136557)

On the same run, both real Windows package consumers uploaded the pre-Finish
observations and the supervisor launch binding. At 16:04 UTC both remained in
WaitFinish beyond the collection deadline and the configured step limit. The
last captured AMD64 phase was `previous-install` waiting for `msiexec`. The ARM64
checkpoint had reached `runtime/installed`. The available evidence ends before
the blocking call or terminal installer outcome.

[AMD64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/140018890789) ·
[ARM64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/140018890780)

### Native ARM64 with detached Finish readiness

Windows-only run `45872703215`, attempt 1, used the packages built at
`bb2461a7754a042e331042a4ac78196b0041e5cc`. The native ARM64 consumer on Windows
11 build 26200 completed in 4 minutes 57 seconds. Its waiter published a bound
readiness receipt and exited zero before the original cutoff. CollectFinish
validated the original lifecycle. The journal closed all 174 events and recorded
one completed final cleanup. Install, repair, rollback, and profile preservation
passed. The MSI and portable ZIP both passed native CLI, MCP, and GUI frame
checks. Physical audio, clipboard, file-dialog, and hardware GPU checks remain
unobserved for this hosted ARM64 run.

The terminal evidence archive SHA-256 is
`08677dd39cc0656ce699857e2c35544ae2b4885ef1dd3ddc5c63dcb03d0a7f06`.
The executed package archive SHA-256 is
`74b0e6d8d71da44cdc54b4cc6d0a4323a1ded9e5f84694c64c2099029f0291f1`.
It contains the MSI with SHA-256
`5cb060db3d54ef7c744fc142b4a4ef2c1aa3feb99eec8b83555fda250e126d10`
and the portable ZIP with SHA-256
`a91c2de67eac754d98f04c5e5e2c57a5ddc057159d969baf76d0beaaf8f46d34`.
[ARM64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45872703215/job/140113609908) ·
[ARM64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/45872703215/artifacts/15145488138) ·
[ARM64 executed package](https://github.com/p4kx-org/p4kx/actions/runs/45872703215/artifacts/15146112691)

The separate AMD64 consumer uploaded its request-bound readiness receipt. At
19:06:49 UTC GitHub still reported WaitFinish in progress after the collection
cutoff at 19:06:01 UTC. The last validated original checkpoint had 63 events and
placed the worker in `previous-install` waiting for `msiexec`. The readiness
receipt establishes that the waiter bound to the original supervisor. The
public snapshot contains no waiter exit or terminal installer result.
GitHub cancelled the AMD64 job at 19:45:43 UTC after 55 minutes and recorded
"The job has exceeded the maximum execution time of 45m0s". WaitFinish still
showed in progress, and the CollectFinish and payload steps were pending. The
only AMD64 observer artifacts were the pre-Finish checkpoint, launch binding
and readiness receipt. The blocking operation and original installer outcome
remain unobserved.
[AMD64 execution](https://github.com/p4kx-org/p4kx/actions/runs/45872703215/job/140113609956) ·
[AMD64 readiness](https://github.com/p4kx-org/p4kx/actions/runs/45872703215/artifacts/15147036542)

### Native AMD64 diagnostic replay with live progress

The diagnostic job in run `45883443481`, attempt 1, used harness revision
`d809586729c72533289ae62e8d3bb01c836ceace` and the sealed native MSI packages
from production run `45872703215`, attempt 1, at revision
`bb2461a7754a042e331042a4ac78196b0041e5cc`. The replay verified each MSI and
helper hash and recorded the hash of the Registry fixture rebuilt from the
candidate revision.

The read-only checkpoint at 19:26:40 UTC recorded 129 events. The worker
had completed the previous install, rename upgrade, historical uninstall,
fresh install, feature no-op, and rollback-disabled phases. It was waiting
for `msiexec` in the repair phase, 35.43 seconds after worker start. The
request-bound supervisor, monitor, and waiter were all running 25.95 seconds
after readiness. The snapshot observer exited zero.

The diagnostic job succeeded in 3 minutes 28 seconds. Its Wait step took
86 seconds and accepted the readiness-bound zero-exit receipt before the
original cutoff. The job log retained the Wait invocation, and GitHub
records the successful step outcome.
The uploaded archives preserve readiness and the earlier live snapshot.
Production CollectFinish, final cleanup evidence, and package execution
remain separate checks on the original consumer.

The readiness archive SHA-256 is
`34bef927708b28925ff8c9809da809723cec143e67cc3c57a6395096514a14e5`.
The live archive SHA-256 is
`5e62891d43b87afe7686e29232e08f45ef547701389f0f8760b2c06cf9e73f77`.
[AMD64 diagnostic job](https://github.com/p4kx-org/p4kx/actions/runs/45883443481/job/140128182133) ·
[Readiness archive](https://github.com/p4kx-org/p4kx/actions/runs/45883443481/artifacts/15148063150) ·
[Live archive](https://github.com/p4kx-org/p4kx/actions/runs/45883443481/artifacts/15148846894)

### Native Windows lifecycle with a production live checkpoint

Windows-only run `45886906022`, attempt 1, exercised the native Windows
packages at `c5b1c79091a60d305b90f0018b2fd6c406fcb6e6`. The ARM64 consumer
on Windows 11 build 26200 completed in 4 minutes 47 seconds. Its production
live checkpoint captured 76 events at 20:32:41 UTC, 2.15 seconds after bound
readiness. The worker was in `runtime/repaired`, and the original parent,
supervisor, monitor and waiter were running.

The original Wait step completed in 68 seconds. CollectFinish verified the
same request, launch and readiness chain. The original journal closed all
174 events with one completed final cleanup. Both retained packages matched
their producer hashes and passed native CLI, MCP and GUI frame checks. The
software adapter, install, repair, rollback and profile preservation passed.
Physical audio, clipboard, file dialogs and hardware GPU remain unobserved.

The ARM64 live checkpoint archive SHA-256 is
`31b292129377e633b5c26f3fa8fafc268c016c0fa126352ee036a711a4112602`.
The terminal evidence archive SHA-256 is
`d5e6506477ab7bc3207a737347cc385fc3488b4b7e4d39477c293337533fffc5`.
The executed package archive SHA-256 is
`2c63a68a04e9076126829f93543cd178e417289d907ac2ccd3e7e64d3c2b3ba4`.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45886906022/job/140154656751) ·
[ARM64 live checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45886906022/artifacts/15152405389) ·
[ARM64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/45886906022/artifacts/15151841991) ·
[ARM64 executed packages](https://github.com/p4kx-org/p4kx/actions/runs/45886906022/artifacts/15152181505)

The native AMD64 consumer retained its live checkpoint at 20:32:26 UTC, 3.28
seconds after verified readiness. At sequence 85, 22.09 seconds into the
worker, `msiexec/wait` was active in `lifecycle/historical-uninstall`. The
legacy installer and rename upgrade had completed. The active operation was
uninstalling the current product after that upgrade. The original parent,
supervisor, monitor and waiter were all running at the sample.

Wait began at 20:32:27 UTC. GitHub still showed the step in progress after
the 20:44:58 UTC collection cutoff and cancelled the job at 21:24:21 UTC,
55 minutes after its start. The sole annotation reported a 45-minute job
maximum. The job log was unavailable, and the run retained no AMD64 terminal
installer evidence or executed package. The sample establishes the last
observed phase. The blocking operation and MSI outcome remain unobserved.

The AMD64 live checkpoint archive SHA-256 is
`216c17b3f6f811dfe9dff33f1f1431bb221bb073878839942df039a08feca514`.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45886906022/job/140154656694) ·
[AMD64 live checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45886906022/artifacts/15151148864)

### Native Windows execution on e0a9bdd

Both native Windows package producers succeeded. GitHub cancelled both execution
jobs at 23:31:11 UTC. The recorded durations were 55 minutes on AMD64 and
55 minutes 1 second on ARM64. Each job's sole annotation cited its 45-minute
maximum, and the final job logs returned HTTP 404. The workflow retained no
terminal installer receipt or executed-package evidence for either architecture.
[Release workflow](https://github.com/p4kx-org/p4kx/actions/runs/45900458773)

The AMD64 job preserved its launch binding, waiter readiness and live checkpoint.
That checkpoint recorded completion of the historical uninstall at 17.745 seconds
into the worker and showed the worker in restore. GitHub's last step status was
the wait for the original Finish receipt. The checkpoint establishes progress
through the uninstall. The subsequent blocking operation and terminal MSI result
remain unobserved.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45900458773/job/140202197327) ·
[AMD64 live checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45900458773/artifacts/15157054910)

The ARM64 job preserved its before-Finish diagnostics and original launch binding.
The worker had reached the installed runtime phase. GitHub's last step status was
the bound waiter start, and the job preserved neither waiter readiness nor a live
checkpoint. The terminal MSI result and the reason the hosted step did not return
remain unobserved.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45900458773/job/140202197290) ·
[ARM64 before-Finish evidence](https://github.com/p4kx-org/p4kx/actions/runs/45900458773/artifacts/15158350863) ·
[ARM64 launch evidence](https://github.com/p4kx-org/p4kx/actions/runs/45900458773/artifacts/15158053307)

### Native Windows execution on 2d26aa221

Windows-only run 45917796679, attempt 1, passed on both architectures at
revision 2d26aa221ef3b57d323b2ea4ebf72eab4fdf4206. Both jobs passed the
pre-installation mock checks, then completed the genuine installer lifecycle,
published its terminal evidence and recorded the executed packages. The
direct Wait step returned against the original launch binding, and
CollectFinish verified the bound receipt and original cleanup journal.
[Windows-only validation run](https://github.com/p4kx-org/p4kx/actions/runs/45917796679)

AMD64 completed in 4 minutes 54 seconds. Wait took 89 seconds and CollectFinish
took 1 second. The terminal evidence archive SHA-256 is
`563b5275b352d141ecab260ec553b689cc28aab29d6f0ba6b5917a6f7409448b`.
The executed package archive SHA-256 is
`1a7c86dd8e911fdc217fee7bfb26ef052c0b4aaa631256fe6cc022f60ddfec23`.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45917796679/job/140252990919) ·
[AMD64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/45917796679/artifacts/15164454873) ·
[AMD64 executed packages](https://github.com/p4kx-org/p4kx/actions/runs/45917796679/artifacts/15163714881)

ARM64 completed in 5 minutes 20 seconds. Wait took 85 seconds and CollectFinish
took 1 second. The terminal evidence archive SHA-256 is
`06659f451aa72e03879d256f2adbd43e988c6a91f610caf73e5382692a240d26`.
The executed package archive SHA-256 is
`e49acf0a79f4c022b9db2f42eba0f7e6b2de8fed6885629a609cb3ef12636df7`.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45917796679/job/140252990942) ·
[ARM64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/45917796679/artifacts/15165045583) ·
[ARM64 executed packages](https://github.com/p4kx-org/p4kx/actions/runs/45917796679/artifacts/15165405065)

Physical audio, clipboard, file dialogs and hardware GPU require separate
desktop device evidence.

### Native Windows execution on 3b2c90ab

Release run `45963862816` built both Windows packages and passed the two
detached control jobs. Both original native consumers executed the portable
runtime checks and uploaded byte-verified lifecycle checkpoints. AMD64
completed the legacy install and uninstall, rename upgrade, installed
runtime and historical uninstall. The checkpoint ended during baseline
restore. ARM64 completed the fresh install, installed runtime and feature
no-op. Its checkpoint ended at msiexec/pre-capture in the rollback-disabled phase.

Both jobs started at 09:04:02 UTC and GitHub cancelled them at 09:59:03 UTC.
The only job annotation on each cited the 45-minute job limit. GitHub still
listed the original Finish wait as in progress, and the per-job logs returned
HTTP 404 after cancellation. The terminal MSI receipts and Windows execution
payloads were absent. The outcome of the original installer remains
unverified.

The successful Windows-only run above used the same Windows executor and
Finish observer code. Its AMD64 image, `20261116.315.1`, also matches this
run's AMD64 consumer. This run's ARM64 consumer used `20261123.225.2`, the
same image as its successful ARM64 detached control. The available evidence
does not locate the blocking operation.

[Release run](https://github.com/p4kx-org/p4kx/actions/runs/45963862816) ·
[AMD64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/artifacts/15184917035) ·
[ARM64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/artifacts/15184922365)

### Native Windows execution on db093cc92

Release run 45978787079 built both Windows packages from PR head
db093cc92f1b643e5c738b9e70a930900b5a9f7e and the tested merge
ba3805738b40bb9e9a63ee08aea2793004ea25ab.

AMD64 passed the complete native lifecycle. The original Finish wait took
96 seconds, and CollectFinish verified the original request and terminal
receipt. The job uploaded the terminal evidence and the executed package
with SHA-256 digests
`1f9ddc62d6e01abb07f41be2df5e4a88e79576c0d1b040dec3d119482f296261`
and `a264e62834f351dc583b63f04e1ed92d060c05eb8e6e18fdd65c22b903ca2b76`.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/job/140456588445) ·
[Terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/artifacts/15191830708) ·
[Executed package](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/artifacts/15191122308)

On ARM64, the original worker reached the installed runtime phase at
10:47:01 UTC. GitHub marked the passive observation cancelled at 10:47:07
UTC after two seconds and skipped Wait and CollectFinish. GitHub ended the
job at 11:38:40 UTC, 55 minutes after it started. Its sole annotation
reported the 45-minute job limit. The final job log returned HTTP 404,
and the run retained no terminal receipt or executed ARM64 package. The
cause of the early observation cancellation and the original installer
outcome remain unknown.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/job/140456588362) ·
[Before-Finish evidence](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/artifacts/15190712078) ·
[Launch evidence](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/artifacts/15191555821)

### Native Windows checkpoints on 8a58c8d2f

Release run 45993359530 built both packages from PR head
`8a58c8d2ff2cabe73c8e5daf6e07f47a165a2956` and tested merge
`127366f76ca889b4d90b380a613d37a90c872cd5`. The two post-launch
checkpoints bind the original requests to native processes on each CPU.

- On AMD64, the journal closed the historical uninstall at sequence 89 and
  reached baseline restore at sequence 90, 22.259 seconds into the worker.
  The live archive SHA-256 is
  `9f0a8471481500864dce9d7e21c7ebc5ef20248b1351550eb5447f180b2f8888`.
  [Job](https://github.com/p4kx-org/p4kx/actions/runs/45993359530/job/140509389808) ·
  [Checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45993359530/artifacts/15197752889)
- On ARM64, the journal closed one native `msiexec/wait` and entered
  `msiexec/post-capture` at sequence 53, 11.955 seconds into the worker.
  The live archive SHA-256 is
  `ee4d4680f1a523b5b237fcce568814993df8abada527eb66dccfafa742a1db42`.
  [Job](https://github.com/p4kx-org/p4kx/actions/runs/45993359530/job/140509389802) ·
  [Checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45993359530/artifacts/15198485377)

At 12:53:44 UTC, both jobs still showed their original active step beyond
the collection cutoff. The ARM64 artifact was already available at 12:40:37
UTC while GitHub still reported the checkpoint upload in progress. AMD64
still reported the original Finish wait. Both checkpoints record lifecycle
progress.

Both jobs started at 12:37:10 UTC and GitHub cancelled both at 13:32:10 UTC.
The sole annotation for each job cited its 45-minute execution limit.
GitHub still listed the steps above as in progress. The per-job log
endpoints returned HTTP 404, and the run retained no original Finish
receipt or executed Windows release payload. The installer outcome and
the cause of the hosted stall remain unverified.

Local Windows AMD64 synthetic Finish checks passed the original launch
and receipt binding, timeout and negative-receipt cases, and the bounded
watchdog cleanup. They used harmless workers and a synthetic runner
identity.

### Native Windows execution on 9499f7d58

Release run 46008246999 tested merge
`8e2ab5df97cf7c08bd6378606ed232930875586e`. ARM64 completed the full native
lifecycle, and its final observer receipt binds success to the original
request and this merge.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/job/140561404015) ·
[Terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/artifacts/15206067925) ·
[Executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/artifacts/15206092989)

The AMD64 observation checkpoint reached sequence 90, entering baseline
restore 18.693 seconds into the worker. The verified interim artifact for
the successful AMD64 run 45978787079 stopped at the same phase and sequence.
Its terminal journal closes that restore 177 ms later and continues to
sequence 200. Sequence 90 alone locates the snapshot. The AMD64 terminal
receipt was still pending at the 14:35 UTC observation.

GitHub cancelled AMD64 at 15:18:27 UTC, 55 minutes after the job started.
The single annotation cited the configured 45-minute job limit. GitHub
still listed the original Finish receipt wait as in progress after
cancellation. Its raw log endpoint returned HTTP 404, and the first
attempt produced no AMD64 terminal observer or executed package evidence.
The AMD64-only debug retry passed on the same tested merge. The original
worker reached its terminal success event after 99.223 seconds.
The hosted Wait completed in 80 seconds and CollectFinish verified the
original request and terminal receipt. The successful worker used runner image
`win25-vs2026` version `20261123.321.1`.
The first attempt used `20261116.315.1`, also verified in the successful
AMD64 run 45978787079. The terminal artifact SHA-256 is
`69972bc207e614c8151d87b375298b5d0944802193b826a9340f260a3336ec05`.
[AMD64 retry](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/job/140590488746) ·
[AMD64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/artifacts/15212381041) ·
[AMD64 executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/artifacts/15211186405)

The pull-request Release workflow passed on attempt 2. Its aggregate
validated 13 packages, 15 target and binary SBOMs, and five native runtime
receipts. Tagged publication and the physical AMD64 desktop receipt have
their own checks.
[Release matrix](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/job/140592737824)
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/job/140561404014)
[Current AMD64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/artifacts/15205992619) ·
[Successful AMD64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/artifacts/15191246318) ·
[Successful AMD64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/artifacts/15191830708)

### Native Windows execution on bae8d5eb3

Release run 46042721274 tested merge
`dfb1a9873a21113015bfe80a1db111641f5bd8da`. AMD64 finished its native
lifecycle in the first attempt and transferred its terminal receipt and
executed package.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46042721274/job/140676544863) ·
[Terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/46042721274/artifacts/15224286231) ·
[Executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46042721274/artifacts/15224151392)

ARM64 began the optional live-checkpoint upload at 18:29:24 UTC. GitHub
created the 3,811 B artifact at 18:29:26 UTC with SHA-256
`b21f9bcccc8537bb13c81a7679c6f4512f7315efa37a6bfecb9b678fe9b20a7b`.
The verified snapshot was collected at 18:29:24.308 UTC on
`win11-vs2026-arm64` image `20261123.225.2`. Its original journal stops at
sequence 53, entering `msiexec/post-capture` 13.462 seconds into the worker.
The preceding `msiexec/wait` phase closed after 13.431 seconds.

The upload step remained in progress in GitHub's record. Wait, CollectFinish
and final transfer never started in that record. At 18:53:51 UTC the job was
cancelled by workflow concurrency when the updated PR run took priority.
The raw job logs returned HTTP 404 and no original ARM64 terminal receipt
was available. The live checkpoint was merged into the existing final
transfer to remove this separate action before terminal validation.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46042721274/job/140676544875) ·
[Verified checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46042721274/artifacts/15223294860) ·
[Replacement run](https://github.com/p4kx-org/p4kx/actions/runs/46052213476)

### Native Windows execution on b97e48894

The CI workflow for merge `96ab25990830b5f60c6017e3aac7c6b37b6c36e7`
completed with 39 successful jobs. The separately named Apple Silicon
archive-consumer job was skipped because its native suite ran inside the
Apple Silicon build job. Both Windows Release jobs completed the local
live checkpoint after removal of the intermediate upload.
[CI run](https://github.com/p4kx-org/p4kx/actions/runs/46052213247) ·
[Release run](https://github.com/p4kx-org/p4kx/actions/runs/46052213476)

AMD64's Wait step observed its bound receipt and completed at 19:38:19 UTC.
GitHub continued to report the one-minute CollectFinish step as active.
ARM64 entered Wait at 19:38:56 UTC and its step status stayed active past
the maximum configured Wait allowance. Both jobs started at 19:35:15 UTC
and GitHub cancelled them at 20:30:15 UTC. Each sole failure annotation
cited the 45-minute job limit. Both raw job logs returned HTTP 404 and
neither job uploaded its final original lifecycle evidence. The retained
launch artifacts verify the start of supervision. Installer completion
and the exact host operation remain unresolved for attempt 1.
[AMD64 attempt 1](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/job/140704240393) ·
[ARM64 attempt 1](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/job/140704240368)

The failed-jobs retry requested debug logging for the same PR source
and reusable Windows workflow. Its AMD64 and ARM64 execution jobs retain
separate completion receipts.
[AMD64 retry](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/job/140725255982) ·
[ARM64 retry](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/job/140725255992)

The AMD64 retry verified terminal success on the tested merge. Its original
worker closed sequence 200 after 114.650 seconds. The final artifact contains
the local sequence-04 checkpoint alongside sequence 09, the Wait receipt
and the successful observer result. The result binds the same original
request, merge, target and attempt. The final artifact SHA-256 is
`c1b7815e68b176bb0b9d4d05d5757eac43c8a9a79b3abf261b66d3d7eff3e9bd`.
[AMD64 final evidence](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/artifacts/15229624010) ·
[AMD64 executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/artifacts/15229574273)

The ARM64 retry reached Wait at 20:34:24 UTC. GitHub cancelled the job at
21:25:55 UTC, 55 minutes after its start, with the 45-minute job-limit
annotation. Its raw log endpoint returned HTTP 404. The original final
lifecycle evidence remains unverified for this attempt. The attempt 2 log
archive contains the successful AMD64 job and its runner diagnostics. It
contains no ARM64 job or runner diagnostic log.

The isolated ARM64 debug rerun on the same merge started at 21:27:35 UTC.
The live observation completed at 21:30:58 UTC. The launch receipt binds the
original request to a collection cutoff at 21:43:42.579 UTC. GitHub
cancelled the job at 22:22:35 UTC with the 45-minute job-limit annotation.
Wait stayed in progress in the job record and CollectFinish stayed pending.
The per-job log endpoint returned HTTP 404. The attempt 3 log ZIP is empty,
and the attempt retained only the pre-Finish observations and launch
receipt for ARM64. The installer outcome and the state of the runner
remain unverified.
[ARM64 attempt 3](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/job/140745809614) ·
[Launch binding](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/artifacts/15232502628) ·
[Pre-Finish observation](https://github.com/p4kx-org/p4kx/actions/runs/46052213476/artifacts/15232622584)

The bounded subprocess implementation in `946838c8c` also reached this
reporting boundary. Both native jobs finished supervisor launch and
preserved the launch binding. GitHub kept Wait active through job
cancellation and supplied no job logs or final receipts. The recurrence
across both wait implementations leaves the blocking operation unresolved.
[Bounded AMD64 wait](https://github.com/p4kx-org/p4kx/actions/runs/45857680191/job/140065082705) ·
[Bounded ARM64 wait](https://github.com/p4kx-org/p4kx/actions/runs/45857680191/job/140065082751)

### Native Windows execution on bc1465597

Release run 46076469309 tested merge
`3c2e867554916ad7e11235ba3413d9afc35fa734`. The CI run for this PR head
completed with 39 successful jobs. The native Apple Silicon suite ran in
its build job, with the separate archive-consumer job skipped.

The AMD64 execution job completed on attempt 1. Its final artifact binds
the original native Lifecycle result to the merge and target. The
journal closed sequence 200 after 112.772 seconds. Its result reports
native completion, and the archive retains the live checkpoint, terminal
checkpoint and Wait receipt. The verified artifact SHA-256 is
`7a410a27517055b3544311d5921d5ae329b3494c5143500da8f8d770bbe18fea`.
[CI](https://github.com/p4kx-org/p4kx/actions/runs/46076469352) ·
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46076469309/job/140779444723) ·
[AMD64 final evidence](https://github.com/p4kx-org/p4kx/actions/runs/46076469309/artifacts/15237442358)

ARM64 completed the local launch observation at 23:13:17 UTC on November 27.
The verified launch receipt binds the collection cutoff at 23:26:02.988 UTC.
GitHub still reported Wait as active when it cancelled the job at 00:05:00 UTC
on November 28. The sole annotation cited the 45-minute job limit. CollectFinish
and final evidence stayed pending, and the individual log endpoint returned
HTTP 404. Both native builds and the detached synthetic controls passed.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46076469309/job/140779444768) ·
[Launch binding](https://github.com/p4kx-org/p4kx/actions/runs/46076469309/artifacts/15237426579) ·
[Pre-Finish checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46076469309/artifacts/15236432698)

### Native Windows execution on c22fdc770

Release run 46268852356 tested merge
`ac8cc76dc49149f42330b32755eaa501f5f83d06`. AMD64 completed the native
MSI lifecycle at journal sequence 200 after 83.283 seconds and
published its tested packages. The final evidence SHA-256 is
`c018ae722646c50a9670827dd83b85f7fc1704858acad71b6f40c10bcbad4839`.
[AMD64 final evidence](https://github.com/p4kx-org/p4kx/actions/runs/46268852356/artifacts/15314599447) ·
[AMD64 tested packages](https://github.com/p4kx-org/p4kx/actions/runs/46268852356/artifacts/15315501316)

The verified ARM64 checkpoint entered installed runtime checks at
sequence 44 after 6.201 seconds. A successful comparison run entered
the same phase at sequence 44 after 6.164 seconds.
The checkpoint SHA-256 is
`5869c575ae528ef57a25ed017074a39bd90e50ec463394b726937556132c19c1`.
[ARM64 pre-Finish checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46268852356/artifacts/15314619385) ·
[Successful ARM64 comparison](https://github.com/p4kx-org/p4kx/actions/runs/46008246999/artifacts/15206067925)

GitHub cancelled ARM64 at 15:26:48 UTC on November 29 with a
45-minute job-limit annotation. The launch receipt set the collection
cutoff at 14:47:54.444 UTC. GitHub still showed Wait as active at
cancellation. The job log endpoint returned HTTP 404 and no original
terminal receipt or tested ARM64 package was available. The blocking
operation remains unresolved.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46268852356/job/141378884721) ·
[ARM64 launch binding](https://github.com/p4kx-org/p4kx/actions/runs/46268852356/artifacts/15314764111)

### Native Windows execution on 7a2b13e11

Release run 46278539085 tested merge
`4fe8d4700a3aed04aae6154a847ee929d359d961`. The portable and MSI payload
builds and the detached controls passed on both architectures.

The verified ARM64 pre-Finish artifact 15318287913 records the successful
CLI, MCP, GUI, runtime receipt and profile checks. The installed runtime
phase closed at sequence 57 after 11.021 seconds. The artifact SHA-256 is
`4771bda75e75a112325f43ef7d78027b41d27e301a2f07fce1750ec5bc1effde`.
GitHub kept the supervisor launch step active in job 141406295906. The launch
artifact was absent and the Wait step stayed pending.

AMD64 job 141406295871 completed the Wait step at 16:08:59 UTC on November
29. Its subsequent Finish receipt collection remained active in GitHub's
record. GitHub cancelled both jobs at 17:01:00 UTC, about 55 minutes after
their start, and annotated the 45-minute job limit. Both raw job log requests
returned HTTP 404. The final lifecycle and executed-package artifacts were
absent.

### Native Windows execution on 66c13d266

Release run 46289858912 tested merge
`be340955c4b07565936c649fced7873e56c109a5`. Both native producers built and
uploaded their portable ZIP and MSI inputs. Both native consumers published
the original Finish launch binding and completed the local observation
step before starting Wait.

The ARM64 pre-Finish artifact 15322513797 closed installed runtime at
sequence 57 after 10.172 seconds. Its SHA-256 is
`ef6b05d5f7be2d9397ec5eca48ad0c978e544f0c5f0a540699e999df473b8a28`.
AMD64 artifact 15323430908 recorded the previous-install client wait
entering at sequence 63 after 7.218 seconds. Its SHA-256 is
`25a31e80141b3b8c89dbd1bfca1c9dd5337c4e7a0b86198d44bb507aaa82880f`.

GitHub cancelled AMD64 job 141442201668 and ARM64 job 141442201660 at
19:03:29 UTC on November 29, 55 minutes after start. Each annotation cited
the 45-minute job limit. GitHub kept the Wait step active in both job
records past the original collection cutoff. Both raw log endpoints
returned HTTP 404. Neither final native lifecycle receipt nor the
executed-package artifacts were available.

### Native Windows execution on 2745c65bd

Release run 46364674558 tested merge
`b69111430413a2102276a08b251717b2ef27f7e3`. Both native producers uploaded
their MSI and portable ZIP inputs. The AMD64 execution job completed the
original MSI lifecycle at journal sequence 200 after 85.327 seconds.
Its verified final evidence ZIP contains the matching original request,
Wait receipt, terminal checkpoint and observer result. The ZIP SHA-256 is
`a40259f919adf9b9e2cdd3c38f4755965a1a899b5db2ae4ce2b71025bb4e4815`.
The job then uploaded its executed package payload.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/job/141685205792) ·
[AMD64 final evidence](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/artifacts/15354112477) ·
[AMD64 executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/artifacts/15353758875)

The verified ARM64 pre-Wait evidence from the same run records the start of
`runtime/repaired` at journal sequence 88, 16.774 seconds into the original
worker. Its supervisor and parent were running at the observation. The
original collection cutoff was 07:15:15.887 UTC on November 30. The ZIP
SHA-256 is `96c0e5b365721cc7fd39012c3a08852d9a2dbeef337b09d951ffd693123d0c96`.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/job/141685205802) ·
[ARM64 pre-Wait evidence](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/artifacts/15354232735)

GitHub cancelled the ARM64 execution at 07:53:55 UTC on November 30,
55 minutes and 1 second after job start. The only annotation cited the
45-minute execution limit. GitHub continued to show Wait as active past
the collection cutoff. The raw job log returned HTTP 404. The final
lifecycle and executed-package artifacts were absent for this target.
The operation that prevented completion remains unresolved.

### Native Windows execution on 2e14fa3e7

Release run 46377518713 tested merge
`4b3ae6bbcd7648e53356f5b992f2a3e63ebc320d`. Both native producers uploaded the
MSI and portable ZIP inputs. Both detached controls passed.

The last published original checkpoint showed AMD64 entering
`msiexec/pre-capture` after 24.181 seconds and ARM64 entering
`msiexec/post-capture` after 15.126 seconds. Both original workers and their
Finish supervisors were still running at their observations. The AMD64
launch archive SHA-256 is
`4c0af475ef0d41145d5383efebbc47f896acccff7d3bc961826067a756fd8e28`.
The ARM64 launch archive SHA-256 is
`c04289037751871e29afb7307b0f14b319688d82b9df01565fd48a73b568473e`.
[AMD64 launch observation](https://github.com/p4kx-org/p4kx/actions/runs/46377518713/artifacts/15360432616) ·
[ARM64 launch observation](https://github.com/p4kx-org/p4kx/actions/runs/46377518713/artifacts/15358944992)

The original collection cutoffs were 09:07:34.674 UTC for AMD64 and
09:08:03.391 UTC for ARM64 on November 30. GitHub cancelled both jobs at
09:46:32 UTC, 55 minutes after their recorded start. Each job's sole
annotation cited the 45-minute execution limit. GitHub kept Wait marked as
active with the Finish collection pending. Both raw job log requests
returned HTTP 404. The final lifecycle evidence and executed Windows
package artifacts were absent. The operation that prevented completion
remains unresolved.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46377518713/job/141733963757) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46377518713/job/141733963747)

### Native Windows execution on 27a3965f4

Release run 46395268504 tested merge
`1ac6eae8ae575b8e3243e56e35f3406162c00083`. Both native producers uploaded their
inputs, and both detached controls passed.

AMD64 closed the historical uninstall, including its MSI client wait,
then entered `restore/baseline` at event 90 and 19.827 seconds. ARM64
closed `lifecycle/repair` at event 87 and 16.181 seconds. The original
worker and Finish supervisor still ran at each observation. The launch
archives have SHA-256
`18f814a109b877b2e37524fb79ee5440de0dafed13cd4309e9762f9ec9d08c72` (AMD64)
and `e909042e59c9308dc086a3947c947127382777cd931fc8e8cc0fb9644d920443` (ARM64).
[AMD64 launch observation](https://github.com/p4kx-org/p4kx/actions/runs/46395268504/artifacts/15371551113) ·
[ARM64 launch observation](https://github.com/p4kx-org/p4kx/actions/runs/46395268504/artifacts/15371471412)

The original Finish collection cutoffs were 10:57:38.463 UTC for AMD64
and 10:58:37.176 UTC for ARM64 on November 30. GitHub cancelled both
jobs at 11:37:08 UTC, 55 minutes after their recorded start. Each job's
sole annotation cited the 45-minute execution limit. Wait remained
marked active and Finish collection stayed pending. Both raw logs
returned HTTP 404. Final lifecycle evidence and executed Windows
packages were absent. The operation that prevented completion remains
unresolved.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46395268504/job/141792111871) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46395268504/job/141792111953)

The pre-Wait artifact records two bounded observations of the original
journal, parent, and Finish supervisor on each architecture. A verified
append to the journal shows progress at capture time. Native completion
requires the original Finish receipt and collection evidence.

### Finish collection in one Actions step

The native MSI worker keeps its original admission and absolute deadline.
The installer step starts the detached Finish supervisor through an owned
PowerShell caller with a 15-second allowance. The supervisor observes the
original worker independently of the later Finish shell. Finish validates the
launch receipt digest produced by the installer step and then waits and
collects through its own PowerShell callers. The receipt deadline covers the
Wait caller's source binding, polling, hashing and writes. Cleanup signals
only the owned caller. The Finish step retains the original collection minute
after the receipt cutoff.

The independent relay starts before installer admission. Its Finish worker publishes a
separate small JSON artifact for each observed phase transition, named
`windows-msi-finish-relay-{run}-{attempt}-{target}-{sequence}.json`.
Each stamp binds the original request and uses the verified supervisor launch
digest once it is available. The installer step emits sequences 1 and 2 at
launch. The Finish step emits sequence 3 and sequences 6–9. The relay accepts
Sample stamps at sequences 4 and 5. It submits fixed individual files and
expires at the existing diagnostic deadline or collection allowance. A failed
upload leaves later stamps eligible for transfer. Both steps write local stamps
atomically and proceed independently of relay uploads.
The last retained stamp gives a lower bound on progress. Native execution
and package admission still require the original terminal receipts.

The relay sends the owned Wait worker's bound observations for launch
binding, receipt polling, the first receipt-file lookup, digest calculation
and Wait receipt writing. First-lookup markers distinguish entering the
polling code from the first filesystem call returning. Each marker follows
the original outer Wait entry and binds the same request and launch digests.
A rejected upload can be retried once within the existing deadline with the
same artifact name and bytes.

The stamp relay retries transient Windows sharing errors on the request, launch
receipt and individual phase files within the same deadline. It can transfer
other available phase files while retrying a blocked read.

The Actions step logs entry and return at the outer Finish boundaries before
writing the optional phase files. The entry for launch receipt binding also
precedes the original receipt read.

The foreground watchdog writes the receipt observer's PID, elapsed time and
remaining allowance to the Actions job log roughly every ten seconds while
the observer is active. It reports its deadline and any attempt to terminate
the owned observer. These observations describe progress. The original
receipts are required to establish native completion.

The relay also sends the six Finish supervisor boundaries for binding, its owned
caller and terminal receipt writing. Before publishing, it matches the original
request, process ID and exact process start time against the admitted launch
receipt and attaches that receipt digest. This preserves bound phases recorded
before the Wait caller starts.

### Installer activity artifacts

The producer diagnostics below cover Cargo. The Finish and relay instructions
apply to deferred Finish diagnostics and historical observed jobs. Ordinary MSI
jobs publish [ready and foreground artifacts](#reading-failures-and-retrying).

The native detached control publishes `test-results.tap` with its control artifacts.
The report preserves failing synthetic test names and results independently of the
console. The original process exit still governs the control job result.

The Release run's **Artifacts** list separates application build and MSI
execution diagnostics. A native application build has a 90-minute job limit.
Its `windows-build-diagnostics-{run}-{attempt}-{target}-admission` artifact
records the source revision, target and producer deadline before Cargo starts.
The build log and local `progress.jsonl` record the Cargo PID, elapsed time,
watchdog outcome and any observed exit code. The optional `-progress` artifact
is uploaded when the build step returns, including on build failure. A full
runner interruption may leave only the admission artifact. The watchdog uses
elapsed time from the original deadline, with two minutes reserved for
diagnostics and cleanup.

The observed MSI diagnostic uses a separate 45-minute job. The original phase journal records
the individual CLI version, help, list, extraction and conversion calls.
MCP records help, server launch, initialization, tool listing, the fixture
read, receipt write, input close and shutdown. A CLI `launched` event means
the child started and both redirected output reads were initialized. The
MCP server launch event follows successful process start. The activity
relay and off-runner summary preserve the permitted phase names.
The original journal records `runtime/<scope>/gui/launched` after a successful
GUI process start. The worker log records the PID. The enclosing `gui` phase
ends after the software-rendered smoke check returns successfully.

After `runtime/repaired`, `rollback-prepare/payload-hashes` scans the installed
files for the rollback comparison. `rollback-prepare/probe-database` then
creates the test MSI from the next candidate. The original journal, relay and
summary preserve each boundary and its outcome. The `lifecycle/rollback`
phase starts when the worker invokes the prepared MSI.

In the Release run's **Artifacts** list, select the last
`windows-msi-activity-{run}-{attempt}-{target}-{sequence}.json` for the
affected target. Sequence numbers order the available observations.
For deferred Finish, **Summarize native Windows MSI diagnostics** runs on Ubuntu after
both Windows consumers finish. Its job summary links the exact attempt's
native jobs and preserved artifacts. It checks up to three activity snapshots
per CPU, newest sequence first. The latest verified relay time measures
reporting activity. The summary gives the worker event number, phase,
runner UTC and age at that relay sample separately. A heartbeat can
therefore show the same event with a greater age.

If the newest sample lacks a usable journal, the summary can link an
earlier event from those same three snapshots. Historical and manual observed runs
require the same bound request digest. Synchronous comparisons require
the same verified admission and package inputs. An older event supplies
only the journal boundary. Job status and release checks remain independent.

Each artifact download has one eight-second deadline. On HTTP 500, 502,
503 or 504 the reader can retry once within that deadline. It checks the
exact byte count and SHA-256 before parsing. Failed downloads and rejected
bytes produce a warning with a numeric artifact ID when available. The
summary can still use other verified evidence within its sample limits.

The summary validates the original Wait entry and up to three candidate
worker phase receipts per CPU. It orders the verified relay snapshot, pre-Finish
observations and Wait worker phase by their recorded runner UTC. It lists
the producer steps and artifacts separately by CPU and works from published
evidence when the native job log is unavailable. For a cancelled or timed-out
job without final evidence, the interval starts at the newest verified
observation from these sources and ends at job completion. The interval
measures the gap in published evidence. Installer runtime remains unknown.

The `runner-host.json` receipt in the pre-Finish artifact preserves the Windows
build, Windows Installer and PowerShell versions, native process architecture
and the hosted image identifiers available on that runner. It is published
before the Finish wait begins. The same artifact can contain
`relay-status.json`, a fixed copy of the runner's latest local relay
status. It records startup or the last publication attempt and its
outcome. The Ubuntu summary identifies the validated pre-Finish observation
by time, phase, request status and upload result. Compare it with the most
recent published activity when the
native console and the relay stop reporting. The Finish step emits a
notice before loading its scripts, and the hosted watchdog reports the
observer PID when process creation returns. Package admission uses the
native consumer results and original terminal evidence.

`observed_utc` gives the runner's time for that snapshot. The
`finish_relay_status` describes the receipt reader. Check
`collect_return_observed` and the original receipt states for progress of
the installer verification.

If the list has no activity artifact, check the hosted job's **Stage the
optional MSI diagnostic relay** and **Start independent MSI diagnostics**
steps. The Start step confirms process creation. The first request-pending
artifact confirms that the observer can publish on that runner.

The diagnostic relay publishes an initial snapshot while the original request
is pending. It samples for changes every five seconds, limits changed
snapshots to one per 15 seconds, and publishes a heartbeat about once a
minute while the observed state stays the same. It can observe for up to
20 minutes beyond the original diagnostic deadline, subject to runner
lifetime. The installer, receipt wait and job retain their original limits.
Each target is bounded to 224 immutable activity artifacts of at most 16 KiB.
A dedicated child process receives each bounded snapshot through standard
input, stages it, and uploads it within a 20-second allowance. Slow reads in
the observing process can leave activity unknown while the uploader remains
available. At the deadline the relay stops its owned uploader and can attempt
a subsequent snapshot. Both the activity snapshots and the individual Finish
phase artifacts request 30 days of retention, subject to the repository limit.

The snapshots include the active installer phases, the last 32 admitted
journal events, and the states of the original worker, supervisor and Wait
receipts. The MSI client wait records its PID and available process start
timestamp. A normally returned wait records the observed client exit code.
A wait deadline records the entry and outcome of the attempt to stop the
owned client, including when termination itself fails. These events identify
the client and its wait independently of the Windows Installer service
messages. The Ubuntu summary displays these events and the most recent
admitted engine and helper actions separately, along with numeric errors and exit codes.
A passive process probe samples the currently active installer client using
the journal's PID and process start time. The `activity.native_client_sample`
field gives the matching process state and cumulative CPU milliseconds when
available. The relay can continue reporting the MSI journal while the
optional probe is pending or unavailable. The summary compares verified CPU
samples only for the same client. CPU progress concerns that process alone.
A client sample cannot establish the state of the Windows Installer service
or recover events after the runner stops reporting.

The native verification invokes Windows Installer with `/l*v!`
so it flushes each log line as it is written. When the log is readable, the
snapshot includes its byte count, recent known actions and numeric returns
from the bounded tail. Deferred helper scheduling, rollback execution and
fixed helper error codes have separate event types. The application checks
record inventory, CLI, MCP,
GUI, receipt and profile phases under their specific MSI lifecycle scope,
including after repair or rollback. File paths and free-form log messages
remain on the runner.
The publisher can report a bounded status when a read stalls or a snapshot
exceeds the byte limit. Use the activity timeline to locate the last
verified operation. Native package admission still requires the separate
terminal receipts and verification.

The `finish_launch_activity` field reports the original caller's binding,
supervisor start and launch receipt phases from bounded StartFinish progress.
It can record a partial phase sequence before `launch.json` is available. The
optional log read has its own sampler so lifecycle receipts remain observable
while the log read is pending.

If no later outer Finish stamp has been delivered 20 seconds after the
stamp reader observes `launch enter`, that reader attempts one direct
upload named `windows-msi-finish-relay-{run}-{attempt}-{target}-launch-observation.json`.
It records the original request digest, launch entry time, observation time
and whether the reader observed `launch return` locally. This path uses the
already-running stamp worker and needs no new uploader process. A complete
runner or shared artifact service interruption can prevent both publishers
from delivering evidence.

The staged relay from `c5b2dc167` exercised the pinned artifact client 6.3.1
against a loopback TLS server. Create, direct upload and finalize delivered
four byte-identical JSON files for the two Windows target identities. For
each target, a request-pending snapshot preceded the synthetic installer
trace. The second snapshot arrived 3.208 seconds after the test's native
cutoff and retained the active `msiexec/wait` and `InstallFinalize` action.
The service retained the same bytes after both owned relay processes stopped.
Release run `46528081267` verified the upload from both native Windows
package consumers. The downloaded startup snapshots match the hosted artifact
digests and identify PR #1117 merge `f80e9a92d`, attempt 1 and their native
CPU. The second snapshot on each runner recorded the active relay while the
original MSI request was still pending. Native package acceptance requires
subsequent lifecycle and terminal receipts.
[AMD64 startup snapshot](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/artifacts/15434760171) ·
[ARM64 startup snapshot](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/artifacts/15434235572)

Both native Windows detached controls in Release run 46471120720 passed the
seven relay tests. An isolated TLS fixture also exercised the pinned artifact
client's create, direct upload and finalize operations for both target labels.
The service received the exact JSON bytes under two distinct artifact names.
The real release consumer checks artifact delivery in the hosted runner
environment.
[AMD64 detached control](https://github.com/p4kx-org/p4kx/actions/runs/46471120720/job/142033116915) ·
[ARM64 detached control](https://github.com/p4kx-org/p4kx/actions/runs/46471120720/job/142033117002)

In Release run 46471120720 the original native installer jobs each
published six relay stamps through the hosted artifact service. The bytes
matched the artifact digests. The bound stamps record launch and sample
return, then Wait entry at 18:01:00 UTC on AMD64 and 18:03:30 UTC on ARM64.
This sample ends at Wait entry.
[AMD64 Wait entry](https://github.com/p4kx-org/p4kx/actions/runs/46471120720/artifacts/15405748948) ·
[ARM64 Wait entry](https://github.com/p4kx-org/p4kx/actions/runs/46471120720/artifacts/15405374495)

GitHub cancelled both jobs at 18:52:39 UTC after 55 minutes and 1 second.
Each job's annotation cited its 45-minute execution limit. Both log
downloads returned HTTP 404. The retained relay contains neither a Wait
outcome nor a Collect entry. The executed package receipts were absent.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46471120720/job/142060970392) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46471120720/job/142060970729)

The early checkpoint upload remains separate. The final evidence upload
carries the original launch and both checkpoint receipts along with the
terminal proof. A whole-job cancellation before final upload can leave
the later receipts on the runner. The release gate still requires the
bound terminal lifecycle, packaged runtime, and executed payload evidence.

### Grouped Finish execution on 3d9cb319a

Release run 46429621984 tested merge
`149878f54861f93cb0fcae85b8e31771249d8adc`. Both native producers and both
detached controls passed.

On November 30, ARM64 completed the original lifecycle in the grouped
Finish step from 14:29:59 to 14:31:19 UTC. The supervisor exited with code
0 and Wait observed its receipt at 14:31:18.647 UTC. The original
collection cutoff was 14:42:42.919 UTC. The final evidence binds the
launch, Wait receipt and observer result to the same native worker. Its
SHA-256 is
`a5d97b0efb79b08aca497afb6563039ecdd52bacfb960d5957d16cdcc7964f49`.
The execution job uploaded the verified ARM64 package payload.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/job/141918274847) ·
[ARM64 final evidence](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/artifacts/15387817987) ·
[ARM64 executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/artifacts/15388772662)

The AMD64 pre-Finish checkpoint at 14:28:33.399 UTC recorded the original
rename upgrade entering its MSI client wait at journal sequence 73.
The grouped Finish step stayed active past the collection cutoff derived
from that checkpoint. GitHub cancelled the job at 15:21:10 UTC, after 55
minutes, with an annotation citing its 45-minute execution limit. The
raw log returned HTTP 404. The final lifecycle and executed-package
artifacts were absent. The recorded checkpoint leaves both the final MSI
outcome and the blocked Finish operation unresolved.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/job/141918275174) ·
[AMD64 pre-Finish evidence](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/artifacts/15387334900)

### Owned Finish Wait execution on 3c07ccd06

Release run 46449576582 exercised PR merge
`82339ac9e75c3c56f87187a992f44868cd92c871` with the same source tree as
signed branch head `3c07ccd06`. Both synthetic detached controls passed.

On November 30, the ARM64 package job completed the original MSI lifecycle.
The bounded Wait caller exited with code 0 at 16:20:58.395 UTC and recorded
its receipt at 16:20:58.553 UTC. The original collection cutoff was
16:32:21.235 UTC. GitHub retained the final diagnostic archive with SHA-256
`ed2385966774e4ebb53c034c7f2abaeb76319fb0f97515b3b8e8c66e68f54c5e`.
Replaying the original collector against that archive verified the admitted
source revision and script hashes, original parent and worker identities,
launch and Wait bindings, and all 186 entries in the closed native journal.
The job uploaded the native ARM64 executed payload.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/job/141992797685) ·
[ARM64 final evidence](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/artifacts/15399860060) ·
[ARM64 executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/artifacts/15398611084)

The AMD64 pre-Finish evidence captured the original worker at 16:18:37.844 UTC
in `legacy-calibration-install`. Its last event was sequence 41, the start
of the client wait for the historical 0.2.0 MSI. The earlier successful AMD64
journal on `2745c65bd` closed the same wait 1.748 seconds later at sequence
42. The checkpoint captures a pending historical MSI result. It precedes
the installation of the candidate package and cannot locate a later blockage
in the worker or in Finish. The verified pre-Finish archive has SHA-256
`3b635a7fe49609e837122739a20cb73ac33b62e33e985b06244c9ce2f2f0491a`.
[Current AMD64 pre-Finish evidence](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/artifacts/15398251353) ·
[Previous AMD64 final evidence](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/artifacts/15354112477)

GitHub cancelled that AMD64 job at 17:10:59 UTC, 55 minutes and 1 second
after its recorded start, with a 45-minute execution-limit annotation.
The combined Finish step was still marked active and the next step had not
started. The raw log returned HTTP 404. The original final receipt and
executed package payload were absent. The exact blocked subphase is unknown.
[Cancelled AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/job/141992797512)

### Bound worker observations on d35bd1589

Release run 46489459522 exercised merge
`19f1206aa1d09089fd467f9d8c536a834cb1d6cd`. Both native package producers
passed. The validated AMD64 relay reached the bound worker's
`finishWaitPoll.begin` at 19:48:03.647 UTC. Its pre-Finish journal captured
the previous-version MSI client wait. The ARM64 relay retained outer
`Sample.enter`. Its original pre-Finish journal had already reached the
installed runtime inventory.

The collection cutoffs were 20:00:34.057 UTC on AMD64 and 20:00:37.160 UTC
on ARM64. At 20:02:53 UTC GitHub still reported both Finish steps active
and had retained no later relay stamp or terminal MSI result. The AMD64
sample establishes entry into receipt polling. The ARM64 sample establishes
entry into the optional observation. Neither establishes the final native
installer outcome or the operation responsible for the delay.
GitHub cancelled both jobs at 20:39:25 UTC after 55 minutes from job start.
The two annotations cite the configured 45-minute execution limit. The
workflow retained no terminal MSI receipt or executed Windows payload.
[AMD64 worker stamp](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/artifacts/15417545093) ·
[AMD64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/artifacts/15417330167) ·
[ARM64 Sample entry](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/artifacts/15415548414) ·
[ARM64 checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/artifacts/15415002714)

### Original ARM64 lifecycle on 6d44016f

Release run 46508754540 exercised PR #1117 merge
`fe5332e8e3db5698d5558763af54bd0cfd91618a`. Both package producers passed.
The native ARM64 installer completed and published its executed package
payload. The original caller returned exit 0 at 21:40:58.1379314 UTC, the
bound Wait observed its result at 21:40:58.1939993 UTC and Collect returned
at 21:40:59.3910489 UTC before the 21:52:27.4342694 UTC cutoff. The final
observer archive binds the native disposition and original receipts.

The AMD64 pre-Finish journal reached the second historical 0.2.0 MSI
installation's client wait. Its later independent stamps prove that the
original caller started and the Wait worker entered receipt polling.
GitHub cancelled the AMD64 job at 22:31:28 UTC, 55 minutes and 1 second
after its recorded start. The annotation states a 45-minute execution limit.
The log endpoint returned HTTP 404 `BlobNotFound`. Both the terminal MSI
receipt and executed AMD64 payload were absent. The native operation
responsible for the delay remains unconfirmed.
[ARM64 native job](https://github.com/p4kx-org/p4kx/actions/runs/46508754540/job/142200542031) ·
[ARM64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/46508754540/artifacts/15427360037) ·
[AMD64 pre-Finish evidence](https://github.com/p4kx-org/p4kx/actions/runs/46508754540/artifacts/15425119865) ·
[Cancelled AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46508754540/job/142200541933)

### Original AMD64 lifecycle on 5f20c3c6f

Release run `46528081267` exercised merge `f80e9a92d` from signed branch
head `5f20c3c6f`. The native AMD64 consumer completed the MSI lifecycle.
The original supervisor exited at 23:19:34.1616139 UTC, Wait observed the
bound receipt at 23:19:34.2757038 UTC, and Collect returned at
23:19:35.3923968 UTC. The collection cutoff was 23:30:54.4174533 UTC.

The hosted activity artifact recorded journal event 200 closing the
original worker and observed the bound terminal receipts. The final
observer archive separately verifies the original launch, supervisor
result, Wait receipt and native observer result. The AMD64 consumer
published its executed package payload and finished successfully.
[AMD64 native job](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/job/142258099986) ·
[AMD64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/artifacts/15434935650) ·
[AMD64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/artifacts/15432679295) ·
[AMD64 executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/artifacts/15435245131)

### ARM64 runtime checkpoint on 5f20c3c6f

The ARM64 consumer in Release run `46528081267` recorded exit code 0 for
both original MSI repairs. The last activity artifact was snapshot 006 at
23:18:50.719 UTC. It binds the original request and records event 88 at
`runtime/repaired.begin`. The independent Wait worker had entered receipt
polling, with a collection cutoff of 23:31:25.1086481 UTC. The available
evidence ends before the repaired application checks complete.

GitHub cancelled the job at 00:10:07 UTC on December 1, 2026, 55 minutes
and 1 second after its recorded start. The sole annotation cited the
configured 45-minute limit. GitHub still reported Finish as in progress,
with the final evidence and payload steps pending. The job log endpoint
returned HTTP 404 `BlobNotFound` after cancellation. The retained
artifacts contain no later activity, terminal observer result or executed
ARM64 payload. The blocking operation remains unconfirmed.
[ARM64 native job](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/job/142258099923) ·
[ARM64 last activity](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/artifacts/15433571804) ·
[ARM64 receipt polling](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/artifacts/15434400700)

### ARM64 Finish entry on b1023ec01

Release run `46543153302` tested merge
`8f3c46e9c93fbfad4e2e2a07575ffa1ff9f02ca7`. The AMD64 consumer completed
its original MSI lifecycle. Collect returned before its deadline, and the
job published its final observer archive and executed package payload.
The original activity snapshot includes the installed application checks.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/job/142302354192) ·
[AMD64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/artifacts/15440350434) ·
[AMD64 final observer](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/artifacts/15439886585) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/artifacts/15439671716)

The ARM64 pre-Finish journal reached `runtime/installed/inventory.begin`.
The independently published `launch enter` stamp binds the original request
at 00:47:19.651 UTC. Subsequent launch, supervisor and Wait evidence is
absent. The periodic activity relay's latest artifact is its pre-request
heartbeat. GitHub cancelled the job at 01:39:02 UTC, 55 minutes after job
start, with a 45-minute limit annotation. The job log endpoint returned
HTTP 404 `BlobNotFound`. The blocking operation remains unknown.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/job/142302354209) ·
[ARM64 pre-Finish checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/artifacts/15438953654) ·
[ARM64 launch entry](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/artifacts/15438983519) ·
[ARM64 last heartbeat](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/artifacts/15440530337)

### Original MSI wait on 0e8504136

Release run 46555175944 tested merge 4f59691eefbd485fd6b3179b39f4518d1963163c.
Both native package producers succeeded. Both consumers published the complete
Finish launch markers and the original Wait worker's receipt-poll entry.

On AMD64, activity 005 at 02:17:30.773 UTC recorded the fresh installation's
msiexec wait and the engine's InstallFinalize entry. On ARM64, activity 006
at 02:18:15.780 UTC recorded the forced rollback's msiexec wait after the
repaired application checks completed. The exact Wait collection cutoffs
were 02:30:04.321 UTC and 02:30:46.643 UTC, respectively. Neither stream
had published a later observation at 02:31:22 UTC. GitHub still listed both
consumers in Finish. The retained observations end before either installer
outcome or waiter exit can be established.

Both jobs ended as cancelled at 03:09:26 UTC. GitHub annotated the 45-minute
limit and still listed Finish as the active step. Both job-log downloads
returned HTTP 404 `BlobNotFound`. Neither job published a final lifecycle
receipt or executed payload.

[AMD64 last activity](https://github.com/p4kx-org/p4kx/actions/runs/46555175944/artifacts/15444513318) ·
[AMD64 receipt polling](https://github.com/p4kx-org/p4kx/actions/runs/46555175944/artifacts/15444568267) ·
[ARM64 last activity](https://github.com/p4kx-org/p4kx/actions/runs/46555175944/artifacts/15445302028) ·
[ARM64 receipt polling](https://github.com/p4kx-org/p4kx/actions/runs/46555175944/artifacts/15446130362)

### Native Finish observation on f4fabc04d

Release run 46566489977 tested merge 891044b501f39c4ad9e7f1d048d566c5b1a7656a.
Both hosted architecture jobs proved that their independent activity relay
could publish before there was an MSI request. Both then published the
original receipt wait's first probe entry and return.

AMD64 published repeated foreground watchdog heartbeats, then the bound
supervisor result, Wait receipt and Collect return. The native job passed at
04:04:05 UTC and published the executed release payload.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/job/142386402945) ·
[AMD64 final observer](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15451002692) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15449744718)

The last foreground ARM64 line reported the owned receipt watchdog running
after ten seconds. The independent ARM64 snapshot at 04:02:06.782 UTC records
the native rollback test entering the MSI wait, engine action
InstallExecute entering and P4kxPathRollback registration. Through the
original collection cutoff at 04:14:35.7140820 UTC, neither channel had
reported a later event and GitHub still listed Finish as in progress. The
first receipt probe had returned before the silence. GitHub cancelled the
ARM64 job at 04:53:32 UTC, 55 minutes after job start and more than 51 minutes
after the last observed MSI activity. Its only available annotation cites the
45-minute job limit. The job still lists Finish as active, the raw logs
returned HTTP 404, and no final lifecycle evidence was published. The cause
of the interrupted observations remains undetermined.
[ARM64 last live line](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/job/142386403007#step:25:62) ·
[ARM64 last activity](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15451580331) ·
[ARM64 first receipt probe return](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15450344728)

### Native Windows lifecycle on 8315866bd

Release run `46591718022` used merge `616481eee33678c901e55e15bdd5ac406d1d7846`
from signed branch head `8315866bd`. Both Windows package producers passed.
Both pre-Finish archives contain an independently published relay status after
upload attempt 4 with zero failed uploads. Each bound Wait observer published
the return of its first receipt probe.

| Target | Last bound relay snapshot | Original native operation |
| --- | --- | --- |
| AMD64 | Activity 007 at 07:24:06.492 UTC | Repair exited with code 0. Repaired application inventory began. |
| ARM64 | Activity 006 at 07:24:07.051 UTC | Forced rollback exited with its expected code 1603. Six restored runtime checks closed. The next upgrade entered the original MSI wait. |

Both streams end before their respective 07:36:19 and 07:36:31 UTC
collection cutoffs. The recorded boundary leaves host, transport and later
MSI outcomes unresolved. GitHub cancelled the native jobs after 55 minutes
and 1 second, with Finish still shown as active. The executed Windows
payloads and final lifecycle receipts were absent when the jobs ended.

[AMD64 last activity](https://github.com/p4kx-org/p4kx/actions/runs/46591718022/artifacts/15462147998) ·
[ARM64 last activity](https://github.com/p4kx-org/p4kx/actions/runs/46591718022/artifacts/15461822878) ·
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46591718022/job/142470219338) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46591718022/job/142470219326)

### Native Windows lifecycle on 8041d2d18

Release run `46605527714` used merge
`ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a` from signed head `8041d2d18`.
Both Windows producers passed. Both native consumers published independent
relay startup and first receipt-probe results from their original hosts.

The AMD64 consumer succeeded in 4 minutes 49 seconds. Its final archive
binds the original lifecycle, Wait receipt and caller. The journal closed
all spans across 260 events. The original process returned at
09:14:35.338613 UTC and the collector returned before its 09:25:45.227665 UTC
cutoff. The executed payload was published.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/job/142525378942) ·
[AMD64 final evidence](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15469419628) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15469469388)

The last ARM64 relay snapshot at 09:13:37.636 UTC recorded the forced
rollback's expected exit code 1603 and the beginning of the restored GUI
check. It establishes the entered phase. Actual GUI process creation and
the outcome of that check remain unobserved. Both reporting paths stopped
before the bound collection cutoff of 09:26:02.778590 UTC. GitHub cancelled
the job at 10:05:01 UTC, 55 minutes after admission. The annotation states
a 45-minute maximum. Finish remained active in the job report, the final
receipt and executed payload were absent, and the raw log request returned
HTTP 404 with `BlobNotFound`. The stop cause remains undetermined.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/job/142525379052) ·
[ARM64 last activity](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15469895842) ·
[ARM64 initial receipt probe](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15470785475)


### Native Windows lifecycle on a41a41b61

Release run `46623628285` used merge
`e885e220fbce164c24904ead35258f28a19c3c93`. Both native producers and the
synthetic detached controls passed. On AMD64, activity 005 at 11:00:53.371
UTC reported current package metadata. The pre-Finish journal at 11:00:55.639
UTC records `lifecycle/previous-install` with `msiexec/pre-capture` active.
An installer client launch was still unconfirmed. The first receipt probe of
the bound Wait returned at 11:01:04.780 UTC.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/job/142587677217) ·
[Activity](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15479725974) ·
[Pre-Finish journal](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15480280320) ·
[Wait probe](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15480190410)

On ARM64, activity 004 at 11:00:29.429 UTC preceded the bound request.
The pre-Finish journal at 11:00:38.164 UTC records `lifecycle/install`
ending. The next operation and the original Wait entry are unobserved.
The collection cutoffs passed at 11:13:43.682 UTC on AMD64 and 11:13:27.489
UTC on ARM64 without a terminal receipt.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/job/142587677002) ·
[Activity](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15477874751) ·
[Pre-Finish journal](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15477879903)

GitHub cancelled both jobs at 11:52:27 UTC, after 55 minutes on AMD64 and
55 minutes 1 second on ARM64. Both show Finish as active and report the
configured 45-minute maximum. Final lifecycle receipts, package log archives
and executed Windows payloads are absent. Both raw log requests returned
HTTP 404 `BlobNotFound`. The independent Ubuntu summary completed at
11:53:01 UTC and the Release was cancelled at 11:53:02 UTC. The cause of the
observation loss and the outcome of subsequent operations remain unknown.
[Ubuntu summary](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/job/142618548323)

### Native Windows lifecycle on b0e25ae5a

Release run `46641033155` used merge
`0ef8a0fe8233bd2e0af58706e1227691a4f2a644` for the `0.4.2` rehearsal.
ARM64 completed the original native MSI lifecycle in 5 minutes 13 seconds.
Its verified final journal contains 234 events and ends with all spans
closed. The native parent returned at 12:48:59.226712 UTC, the bound Wait
observed the return at 12:48:59.870843 UTC and Collect returned at
12:49:01.260255 UTC. These observations preceded the 13:00:20.406203 UTC
cutoff. The original job published its executed payload.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/job/142648055713) ·
[Final journal](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15489737159) ·
[Executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15490131936)

AMD64 activity 005 at 12:47:13.713 UTC captured the successful previous
installation, the historical rename-upgrade client entering Wait and the
engine entering `InstallFinalize`. The PATH action sequence returns and
rollback script registration identify scheduling. Actual deferred helper
execution, `InstallFinalize` completion and the client result were still
unobserved at the 12:59:55.059734 UTC collection cutoff. The job remained
in Finish at the first check after cutoff. GitHub cancelled it at 13:39:06
UTC, 55 minutes after admission. The annotation states a 45-minute
maximum. The raw job log request returned HTTP 404 `BlobNotFound`, and the
executed AMD64 payload and original terminal receipt were absent. The
independent Ubuntu summary succeeded at 13:39:40 UTC. Its verified activity
left a 52-minute gap before cancellation. The cause of the observation loss
remains open.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/job/142648055767) ·
[Last AMD64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15488942809) ·
[Ubuntu summary](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/job/142681728067)

### Native Windows lifecycle on 0b1af8255

Release run `46659099698` used merge
`fc0bcf02a65d2a3136e5fd274182693cd2ca1fb2` for the `0.4.2` rehearsal.
The AMD64 package producer completed, and the native Windows AMD64 consumer
verified the package inputs and the original MSI lifecycle. The consumer ran
for 5 minutes 56 seconds. Finish ran from 14:38:26 to 14:40:14 UTC, with the
bound Wait span ending at 14:40:13.024 UTC ahead of its 14:51:11.597831 UTC
collection cutoff. The final journal has 270 ordered events and 135 closed
spans on Windows Server 2025 x64. These include the previous installation,
rename upgrade, upgrade, uninstall, blocked downgrade, rollback and
wrong-CPU rejection. The installed CLI, GUI and MCP smoke checks completed.
The consumer published the final lifecycle evidence and executed AMD64 payload.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142718579774) ·
[Final lifecycle evidence](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/artifacts/15500787018) ·
[Wait receipt](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/artifacts/15501495350) ·
[Executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/artifacts/15500787043)

The ARM64 consumer returned from the original install command at
14:37:53.995 UTC. The installed-runtime checkpoint at 14:37:59.011 UTC
records entry into the installed-program check. Finish remained active from
14:38:00 UTC. At 15:21 UTC its live console showed lines 1–39 of the
echoed step script. The shell-entry notice appeared in that script text.
The emitted notice was absent from the ARM64 console. The successful AMD64
console showed the emitted shell-entry notice and the later Wait and Collect
returns. Shell entry, native completion and delivery of the missing notices
remain unverified on ARM64.
[ARM64 Finish console](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142718579778#step:25:1) ·
[AMD64 Finish console](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142718579774#step:25:74)

GitHub cancelled the ARM64 job at 15:29:36 UTC, 55 minutes after admission.
The annotation states a 45-minute maximum. The raw job log request returned
HTTP 404 `BlobNotFound` after job completion. The final lifecycle receipt
and executed ARM64 payload were absent. The independent Ubuntu summary
reported 52 minutes without a newer verified observation. Release attempt 1
ended in failure at 15:30:18 UTC.
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142718579778) ·
[Pre-Finish journal](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/artifacts/15500686464) ·
[Ubuntu summary](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142757432721)

The targeted ARM64 debug attempt used the same merge and package inputs.
Finish started at 15:35:43 UTC. The live console reached the runner's
PowerShell command diagnostic before the process invocation boundary.
It showed no emitted shell-entry notice, and the independent relay published
no newer observation. GitHub cancelled the job at 16:27:19 UTC, 55 minutes
after admission. The annotation states a 45-minute maximum.

The direct ARM64 job log again returned HTTP 404 `BlobNotFound`. The attempt
log archive held the independent summary's logs and debug files. The summary
found 52 minutes without a newer verified observation and no final evidence.
Release attempt 2 ended in failure at 16:28:00 UTC. Process creation and
the cause of the missing observations remain unverified.

The Finish step explicitly starts PowerShell with `-NoLogo -NoProfile
-NonInteractive -File`. The offline workflow contract and harmless
lifecycle checks verify that the deadline and receipt requirements remain
in force. The next hosted ARM64 execution must verify the live boundary.
[ARM64 debug job](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142759300284) ·
[Pre-Finish journal](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/artifacts/15504968766) ·
[Ubuntu summary](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142799404185)

### Direct Finish shell rehearsal

Release run `46691838697` used merge
`7fba1fd74413bd216ec52dbe5dbffeec90bcced4`. Both Windows application and
package producers completed. The Windows consumers started at 17:03:22 UTC.
The AMD64 Finish shell reached its first receipt probe and the final relay
observation recorded the historical uninstall wait. The ARM64 install
returned successfully and the last installed-runtime checkpoint entered
inventory. The ARM64 console printed the direct PowerShell invocation.
An emitted shell-entry notice remained unobserved on ARM64.

GitHub marked both consumers cancelled at 17:58:22 UTC, 55 minutes after
admission, with the configured 45-minute limit in the annotations.
Both jobs still showed Finish active at cancellation. Neither direct
job log was available. Both endpoints returned HTTP 404 `BlobNotFound`.
The attempt archive retained the independent Ubuntu summary and contained
neither Windows consumer log nor either consumer's runner diagnostics.
The release workflow completed in the cancelled state at 17:58:55 UTC.
Native execution and the cause of the last-observation cutoff remain
unproven on both Windows targets.

[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46691838697/job/142825417226) ·
[AMD64 last activity](https://github.com/p4kx-org/p4kx/actions/runs/46691838697/artifacts/15515061380) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46691838697/job/142825417008) ·
[ARM64 installed-runtime checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46691838697/artifacts/15516005256) ·
[Ubuntu summary](https://github.com/p4kx-org/p4kx/actions/runs/46691838697/job/142864180529)

### Early supervisor launch rehearsal

Release run `46714272427` used merge
`5970165589e83d6faabf2bd5f14ed6a1b752af85` for the `0.4.2` rehearsal. Both
Windows producers built the native inputs. The launch and return stamps for the
original MSI supervisor were independently available before the Finish step on
AMD64 and ARM64. ARM64 also published the bound Wait entry and a checkpoint
within the installed binary inventory scan.

The AMD64 package consumer completed in 4 minutes 33 seconds on Windows
Server 2025 x64. The original supervisor observed the worker exit at
19:15:55.404 UTC. The bound Wait receipt followed at 19:15:55.499 UTC, before
the 19:27:22.578 UTC collection cutoff. The final receipt retained 278 ordered
journal events and 139 closed phase pairs, all successful. The consumer
published the executed native payload after collecting the original result.

The ARM64 activity observation sampled at 19:15:17.855 UTC retained the
successful repair and installed program checks. Its last journal event was
`runtime/repaired/end` at 19:15:12.795 UTC. The observation establishes the
completed repair phase. GitHub cancelled the ARM64 job at 20:06:37 UTC, 55
minutes after it started, with an annotation citing the configured 45-minute
execution limit. The Finish step had no completion event in the job record.
The final run log archive omitted the ARM64 consumer and its runner worker log,
and no later ARM64 activity or original lifecycle receipt was available. The
first unfinished operation and the cause of the missing observations remain
unproven.

The manual Windows observation-only workflow has a separate ARM64 control for
this diagnostic path. It runs the production uploader against a frozen
synthetic journal across a held workflow step. It independently retains the
bounded local relay status and compares the heartbeat downloaded from GitHub
with the original bytes. The control checks the relay and artifact transport
without running an installer.

The ARM64 control passed on signed revision `e75604e38`, run `46734420499`
attempt 1. The frozen journal ended at `runtime/repaired/end` with its
synthetic worker still open. Heartbeat 3 was observed at 20:16:50.711 UTC.
The independent local status recorded a successful upload at 20:16:52.762 UTC,
with zero upload failures. The downloaded heartbeat matched the original
staged bytes at SHA-256
`699e1b1e1896a4c31cf627ec2d91dbbd47a6699636aee249937faa9f54cd870a`.
The verified result carries no native MSI completion claim.
[ARM64 control job](https://github.com/p4kx-org/p4kx/actions/runs/46734420499/job/142954583848) ·
[Heartbeat](https://github.com/p4kx-org/p4kx/actions/runs/46734420499/artifacts/15535676892) ·
[Local relay status](https://github.com/p4kx-org/p4kx/actions/runs/46734420499/artifacts/15536201235) ·
[Control result](https://github.com/p4kx-org/p4kx/actions/runs/46734420499/artifacts/15536206209)

[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/job/142914915830) ·
[AMD64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/artifacts/15528351174) ·
[AMD64 executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/artifacts/15529710630) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/job/142914915906) ·
[ARM64 supervisor binding](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/artifacts/15529821219) ·
[ARM64 repair observation](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/artifacts/15528486245)

### Rehearsal reaching ARM64 package replacement

Release run `46734375699` exercised merge
`ca28aff154f2cbd09bed480fe38cc98fa8999f87` for the `0.4.2` rehearsal.
The AMD64 package consumer completed and retained the original successful
worker result with 282 ordered journal events and 141 closed pairs.

ARM64 finished the same-version native replacement with MSI exit code 0.
The next journal event entered `runtime/native-replacement/inventory`
at 21:04:31.249 UTC. The relay retained it in activity 008. GitHub cancelled
the ARM64 job at 21:55:20 UTC, 55 minutes after admission. The annotation
cites the configured 45-minute limit. Finish has no terminal receipt and
the run archive omits the ARM64 consumer and its runner worker log. The
first unfinished inventory operation and the cause of the missing later
observations remain unproven.

[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46734375699/job/142988593494) ·
[AMD64 terminal evidence](https://github.com/p4kx-org/p4kx/actions/runs/46734375699/artifacts/15539506737) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46734375699/job/142988593427) ·
[Last ARM64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46734375699/artifacts/15540325865) ·
[Ubuntu summary](https://github.com/p4kx-org/p4kx/actions/runs/46734375699/job/143025150045)

### Rehearsal with per-inventory diagnostics

Release run `46754746341` exercised merge
`d38aafa65c5848a1f8f55593a747411c479629a1` for the `0.4.2` rehearsal.
Both native producers and both portable CLI, MCP and GUI smoke tests passed.
The MSI consumers started at 22:37:04 UTC and were cancelled at 23:32:04 UTC
on AMD64 and 23:32:05 UTC on ARM64. Both annotations cite the configured
45-minute limit.

The latest AMD64 activity contains `lifecycle/install/msiexec/pre-capture`
begin at 22:40:35.575 UTC after baseline restoration completed. The outer
Finish Wait probe had returned earlier. The latest ARM64 pre-Finish archive
contains `runtime/installed/inventory/binaries` begin at 22:40:12.980 UTC.
The upload published that archive while the runner still reported the upload
step as active. Direct job log retrieval returned HTTP 404 for both jobs.
These observations locate the last externally retained activity. The cause
of either cancellation beyond the runner limit remains unresolved.

[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46754746341/job/143051377464) ·
[AMD64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46754746341/artifacts/15548716333) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46754746341/job/143051377471) ·
[ARM64 pre-Finish archive](https://github.com/p4kx-org/p4kx/actions/runs/46754746341/artifacts/15547523668)

### Rehearsal on c8aeecbdb

Release run 46771034809 tested merge
`c7a8b1b9b31cba6bfa3bc43c96653c5ec68b2db3`. Both native producers passed
software rendering and built their MSI and portable ZIP. The portable CLI,
MCP and bounded GUI checks passed on both consumer hosts.

The AMD64 activity captured successful engine and client exit for the
historical rename upgrade. Its journal still showed entry into the client
wait, and the independent client probe timed out. The ARM64 checkpoint
recorded successful execution of the installed CLI, MCP and GUI and closed
`runtime/installed` at 00:10:01.769 UTC. These observations establish
completed substeps of their original installer lifecycle.

Both consumers started at 00:06:39 UTC and GitHub cancelled them at
01:01:39 UTC. The annotations cite the configured 45-minute limit. GitHub
still reported the Finish step as active and returned HTTP 404 for both
per-job log downloads after cancellation. Both final lifecycle receipts
and executed Windows release payloads are absent. The captured installer
operations passed. The first unfinished operation and the cause of the
observation loss remain unresolved.

[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/job/143101354476) ·
[AMD64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15554613913) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/job/143101354524) ·
[ARM64 installed-runtime checkpoint](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15554477051)

### Rehearsal on f2620acd5

Release run `46786757136` tested merge
`e4fc9d3c917ed27ade6888167d739b0ffabbd0c5`. Both native producers and both
portable consumers passed their CLI, MCP and GUI checks with egui 0.38.0.
CI run `46786757098` completed successfully for the same pull request head.

ARM64 completed its original MSI lifecycle. The archive binds 288 journal
events and 144 closed phase pairs to the original run, attempt and CPU.
Install, repair, rollback, upgrade, blocked downgrade, uninstall and both
same-version CPU replacements passed. The supervisor exited at 02:20:56.504
UTC and the bound Wait returned at 02:20:56.627 UTC, before the original
02:32:14.846 UTC collection cutoff. The terminal archive SHA-256 is
`9eba95f82a28b9c0ed22cf39b43f33c04225a1096a69e46beed8bf6efd24d3be`.
The executed package ZIP SHA-256 is
`874570c059394648165b5dc36c245b971cec7956b85f969720ddbe099e49d756`.

AMD64 entered the native repair client wait at 02:19:51.801 UTC. Activity 7
retained that open phase at 02:19:56.923 UTC with a client PID and no client
sample or exit evidence. The 02:29:16.064 UTC worker deadline and 02:32:12.816
UTC collection cutoff elapsed without a later retained activity. GitHub
cancelled the job at 03:11:09 UTC after 55 minutes. Its sole failure
annotation cites the configured 45-minute limit. Finish was the last active
step. Direct job log retrieval returned HTTP 404. The terminal MSI archive
and executed AMD64 payload are absent. The repair outcome and the reason
both observer paths stopped reporting remain unresolved.

[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/job/143162460032) ·
[ARM64 terminal archive](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15562922138) ·
[ARM64 executed payload](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15562907106) ·
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/job/143162460068) ·
[AMD64 latest activity](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15564105357) ·
[CI run](https://github.com/p4kx-org/p4kx/actions/runs/46786757098)

### Rehearsal on 7e7e463e8

Release run `46806669039` tested merge
`f7ae90ea25d7e1070e65d86121e62babba22afc5`. Both Windows package producers
passed. Both consumers entered the original MSI Finish step. The last
ARM64 activity at 04:44:40.418 UTC has 153 journal events and observes the
rollback-restored GUI launch. The last AMD64 activity at 04:44:54.465 UTC
has 173 events and reaches admission of the original repair client.

The independently uploaded Wait boundaries end near the first probe's
begin marker on both targets. No later observer or relay activity was
retained across the worker and collection deadlines. GitHub cancelled
both jobs at 05:36:04 UTC, 55 minutes after they started. Each annotation
cites the configured 45-minute job limit. Both final evidence upload
steps remain pending in the provider records. The native MSI outcomes
and the reason for the missing later diagnostics are still unresolved.

[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46806669039/job/143222971816) ·
[ARM64 latest activity](https://github.com/p4kx-org/p4kx/actions/runs/46806669039/artifacts/15571761732) ·
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46806669039/job/143222971845) ·
[AMD64 latest activity](https://github.com/p4kx-org/p4kx/actions/runs/46806669039/artifacts/15570758155) ·
[CI run](https://github.com/p4kx-org/p4kx/actions/runs/46806668831)

### Rehearsal on 067462966

Release run `46818543523` tested merge
`f02d20e15ee01d8c1a2fd513f61e495709ec17d6`. Both native Windows builds
and both portable consumer checks passed. Both original MSI Finish steps
started. The independent worker relay retained both boundaries of the
first completion-file probe on each architecture at about 06:36:28 UTC.

The last AMD64 activity, sampled at 06:36:32.590 UTC, has 89 journal events
and starts the historical-upgrade CLI runtime check. The last ARM64
activity, sampled at 06:36:19.653 UTC, has 24 journal events and starts the
installation-input binding phase. No further activity heartbeat or Wait
completion was retained across the worker and collection deadlines.

GitHub cancelled both jobs at 07:27:49 UTC, about 55 minutes after their
registered starts. The failure annotations cite the configured 45-minute
job limit. Both final evidence upload steps remained pending, neither
Windows execution payload was published, and both per-job log requests
returned HTTP 404. The independent workflow summary succeeded. The
original MSI outcomes and the reason observation ceased remain unknown.

[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46818543523/job/143269371519) ·
[AMD64 first probe end](https://github.com/p4kx-org/p4kx/actions/runs/46818543523/artifacts/15578196489) ·
[AMD64 latest activity](https://github.com/p4kx-org/p4kx/actions/runs/46818543523/artifacts/15576649571) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46818543523/job/143269371580) ·
[ARM64 first probe end](https://github.com/p4kx-org/p4kx/actions/runs/46818543523/artifacts/15577722913) ·
[ARM64 latest activity](https://github.com/p4kx-org/p4kx/actions/runs/46818543523/artifacts/15576129695) ·
[Workflow summary](https://github.com/p4kx-org/p4kx/actions/runs/46818543523/job/143293979278)

### Matched original Finish and deferred Finish on 4f796c5e7

The automatic and manual Windows-only release rehearsals used the same
product tree. Both native package producers and the portable consumers
passed. Each real MSI consumer was cancelled after approximately 55 minutes
of registered job time with GitHub's 45-minute job-limit annotation.

| Mode | CPU | Last recorded workflow step | Last independent MSI observation |
| --- | --- | --- | --- |
| Automatic | AMD64 | Original Finish | Finish preamble import began at 08:18:25.822 UTC |
| Automatic | ARM64 | Original Finish | The installed-runtime check ended at 08:19:14.737 UTC in the pre-Finish ZIP |
| Deferred | AMD64 | Delay before pre-Finish upload | Historical-upgrade client wait began at 08:24:35.371 UTC |
| Deferred | ARM64 | Delay before pre-Finish upload | Installer input binding began at 08:24:46.299 UTC |

In the deferred jobs the provider recorded the Delay step as active through
cancellation. The pre-Finish upload, outer Finish and final upload never
started. No request-bound Delay start or result reached the service. This
reproduces loss of observation before the outer Finish workflow step. The
records cannot establish whether the Delay script reached its timer or
where execution or delivery stopped. All four native per-job logs returned
HTTP 404. The independent Ubuntu summaries succeeded.

The native synthetic step-fuse and dynamic parent-chain controls kept their
expected evidence on both CPUs, including deliberate timeouts. Neither
control ran the original MSI lifecycle. The original installers' terminal
results and the cause of the observation loss are unresolved.

[Automatic run and summary](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/job/143346581893) ·
[Automatic ARM64 pre-Finish ZIP](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/artifacts/15583961247) ·
[Deferred run and summary](https://github.com/p4kx-org/p4kx/actions/runs/46833229658/job/143349579665) ·
[Deferred AMD64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46833229658/artifacts/15584767237) ·
[Deferred ARM64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46833229658/artifacts/15583617836) ·
[Step-fuse control](https://github.com/p4kx-org/p4kx/actions/runs/46833201104/artifacts/15579824803) ·
[Parent-chain control](https://github.com/p4kx-org/p4kx/actions/runs/46833201401/artifacts/15580453990)

### Rehearsal on cb6da00ef

Release run `46850434899` exercised merge
`e8e2dfb56ab5455b2a04fdbcbe7bc267bce0e562`. The original ARM64 MSI consumer
completed the installation, repair, rollback, uninstall, native and AMD64
replacement, and cleanup. The Finish caller exited zero at 10:24:26.530 UTC.
The detached observer verified 288 ordered journal events and no open
spans. The original worker exited zero after 87,962 ms within its deadline.

The terminal observer ZIP SHA-256 is
`f7dda10ba4fb4d7a1755eeb570158b9cd10ae53efe5cf2a8cc142d7ecb4f6906`.
The executed package artifact ZIP SHA-256 is
`f0ced075401ab70038e73ca6776128d97578cfbb50f1e6c87110616b54a14e3e`.

[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46850434899/job/143386651252) ·
[Terminal observer ZIP](https://github.com/p4kx-org/p4kx/actions/runs/46850434899/artifacts/15593094515) ·
[Executed package artifact](https://github.com/p4kx-org/p4kx/actions/runs/46850434899/artifacts/15594270101)

The AMD64 job was cancelled at 11:14:58 UTC, 55 minutes after admission. The
provider annotation cites the 45-minute job limit. The last independently
verified pre-Finish archive records checkpoint 3 at 10:22:45.602 UTC. Its
73 events end at the start of the historical rename-upgrade installer wait.
The package runtime receipt is absent. GitHub recorded the original Finish
step as active through cancellation. The final evidence step never started.
The terminal installer outcome remains unresolved.

[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46850434899/job/143386651184) ·
[AMD64 pre-Finish ZIP](https://github.com/p4kx-org/p4kx/actions/runs/46850434899/artifacts/15594810144)

### Manual off-host status observation on 0251e112e

The separate Windows-only run exercised the original installer on both native
CPUs with the deferred outer Finish. GitHub accepted each status-pulse
sender's admission and its first sample of the original journal.

| CPU | First journal status (UTC) | Last independently verified activity |
| --- | --- | --- |
| AMD64 | 11:35:18, 135 events | 11:35:27.259, 189 events. Repaired CLI validation began. |
| ARM64 | 11:35:38, 133 events | 11:35:36.423, 131 events. The rollback installer wait began with an active native client. |

Both REST contexts retained one admission and one sample after the run. GitHub
cancelled both consumers at 12:26:59 UTC and cited the 45-minute job limit.
Both had been registered at 11:31:59 UTC. The deferred Delay step was still
recorded as active beyond its own two-minute limit. The pre-Finish upload
and outer Finish did not start.

The Ubuntu status and artifact collectors completed independently at
12:27:25 UTC. The status report ZIP has SHA-256
`a9037e545f63e72d7ada2e846779ba57fc8c2924090f04d551464e063efe4446`.
The original Activity #6 archives are the final surviving MSI observations.
The loss of observable progress began before the outer Finish, and the
terminal installer state and cause of the loss remain unresolved.
[Independent status report](https://github.com/p4kx-org/p4kx/actions/runs/46864133712/artifacts/15603885434)

A local AMD64 control used the same detached sender and a synthetic HTTP
receiver with Node 26.12.1. The first and second pulses arrived 30,007 ms and
60,013 ms after the launcher exited. The control verifies the detached
sender's schedule on that host.

[Manual status run](https://github.com/p4kx-org/p4kx/actions/runs/46864133712) ·
[AMD64 final retained activity](https://github.com/p4kx-org/p4kx/actions/runs/46864133712/artifacts/15597014562) ·
[ARM64 final retained activity](https://github.com/p4kx-org/p4kx/actions/runs/46864133712/artifacts/15597239248)

### Regular Windows package rehearsal on 3919dd871

Release run `46870500137` built both native Windows packages from merge
`b9a179f1b42c9f64f9ef5f315ca5201cfa1f8337`. Both consumers began outer
Finish. Their final independently verified activity snapshots established
the following boundaries.

| CPU | Original event | Worker deadline (UTC) | Finish deadline (UTC) |
| --- | --- | --- | --- |
| AMD64 | 12:22:00.175, event 189. CLI validation began after successful MSI repair. | 12:31:23.174 | 12:34:16.968 |
| ARM64 | 12:21:52.533, event 149. MCP validation began after rollback and successful restored CLI validation. | 12:31:27.718 | 12:34:21.728 |

The AMD64 boundary matches the manual status rehearsal's final original
event. ARM64 reached runtime validation after the intentional rollback
and its restored-file comparisons. Both snapshots precede the original
worker and Finish deadlines and lack a terminal worker result or
application child launch proof.

Both native jobs were cancelled at 13:13:19 UTC. Each annotation cites
the 45-minute job limit. The terminal job metadata still showed Finish
as active. The original terminal MSI receipts and executed package
payloads were absent. The independent Ubuntu summary completed at
13:14:02 UTC using the retained artifacts.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46870500137/job/143455278843) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46870500137/job/143455278926) ·
[Independent diagnostic summary](https://github.com/p4kx-org/p4kx/actions/runs/46870500137/job/143488334523)

[AMD64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46870500137/artifacts/15601073515) ·
[ARM64 activity](https://github.com/p4kx-org/p4kx/actions/runs/46870500137/artifacts/15602242131)

### Regular Windows package rehearsal on e6c205131

Release run 46889644377 used merge 427f2cde9e1bb8d09f46c9ba54ca867c46bb0fe0.
Both native package producers and the portable CLI, MCP and GUI checks passed.
GitHub marked both MSI consumers cancelled and annotated a 45-minute job
limit. The provider recorded admission at 13:54:30 UTC and terminal job
timestamps at 14:49:30 UTC for AMD64 and 14:49:31 UTC for ARM64. Both native
per-job log downloads returned BlobNotFound. The independent Ubuntu
summary job completed.

| CPU | Last reported lifecycle step | Latest independently verified boundary |
| --- | --- | --- |
| AMD64 | Finish lifecycle active | At 13:58:25.913 UTC the original post-rollback runtime checks ended, including CLI, MCP shutdown and GUI. The next upgrade entered the original msiexec client wait at 13:58:26.020 UTC. Its engine log reached InstallFinalize and the InstallFiles script entry. Activity 008 was registered at 13:58:36 UTC. |
| ARM64 | Pre-Finish evidence upload active. Outer Finish pending. | The original installed-runtime scope ended at 13:58:04.686 UTC. The request-bound ZIP was registered at 13:58:06 UTC. GitHub did not record completion of that upload step. |

The ARM64 publication and step status report different boundaries.
Earlier ordinary runs lost observation during Finish, and the manual status
run lost it during the pre-Finish Delay. The verified initial runtime and
MSI engine entries establish the last surviving progress. The original
workers' terminal MSI results and the cause of the loss of observation
remain unresolved.

[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46889644377/job/143514418111) ·
[AMD64 activity 008](https://github.com/p4kx-org/p4kx/actions/runs/46889644377/artifacts/15615005111) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46889644377/job/143514417888) ·
[ARM64 pre-Finish ZIP](https://github.com/p4kx-org/p4kx/actions/runs/46889644377/artifacts/15614740127) ·
[Independent diagnostic summary](https://github.com/p4kx-org/p4kx/actions/runs/46889644377/job/143552325004)

### Hosted MSI caller comparison on 2026-12-02

[Manual run 46934902263](https://github.com/p4kx-org/p4kx/actions/runs/46934902263)
tested revision `73efb0be61740404574587d21ac9f8f57d199f75` on four fresh
Windows runners. All four callers verified both native file inventories before
execution. The [Linux input check](https://github.com/p4kx-org/p4kx/actions/runs/46934902263/job/143724924511)
passed. The x64 inventory SHA-256 was
`24e43bb871698a2e7449f6ea231247b5c1720ed276fbd4f5f8941969c7b75b6e`
and the ARM64 inventory SHA-256 was
`6224fa8ac8a804931089c99ff0bdadb9097ea542ba097958570a48131c6aed8f`.
Each covered its native MSI, portable ZIP, next-version MSI and raw Registry
fixture. The x64 inventory also covered the historical predecessor.

| Caller | Runner image | Hosted result | Retained native evidence |
| --- | --- | --- | --- |
| [x64 observed](https://github.com/p4kx-org/p4kx/actions/runs/46934902263/job/143685004327) | win25-vs2026 20261123.321.1 | Success | Worker exit 0 after 118.337 s, 524 events, closed journal |
| [x64 synchronous](https://github.com/p4kx-org/p4kx/actions/runs/46934902263/job/143685004418) | win25-vs2026 20261123.321.1 | Success | Worker exit 0 after 120.993 s, 524 events, closed journal |
| [ARM64 observed](https://github.com/p4kx-org/p4kx/actions/runs/46934902263/job/143685004668) | win11-vs2026-arm64 20261123.225.2 | Job timeout | First install and installed application checks completed. The pre-Finish upload began and produced a [readable artifact](https://github.com/p4kx-org/p4kx/actions/runs/46934902263/artifacts/15639674242). Finish has no recorded start. |
| [ARM64 synchronous](https://github.com/p4kx-org/p4kx/actions/runs/46934902263/job/143685004303) | win11-vs2026-arm64 20261127.230.1 | Job timeout | The direct lifecycle step began at 18:47:40 UTC. Its worker result and final log artifact are missing. |

The ARM64 installed-runtime observation contains 111 journal events and
records the end of `runtime/installed` at 18:47:51.819 UTC. Both ARM64
jobs received GitHub's 45-minute timeout annotation and reached their terminal
state 55 minutes after job start. Their job-log endpoints returned HTTP 404.
The synchronous caller also timed out with the outer Finish observer removed.
The last operation inside its worker remains unknown. The two ARM64 runner
image versions limit attribution to a specific image.

### Regular package rehearsal on the same pull request head

[Run 46936729954](https://github.com/p4kx-org/p4kx/actions/runs/46936729954)
executed the merge-test revision
`cf4685f7e05d531a4d8cc6ca137b59f506306622` for pull request head
`73efb0be61740404574587d21ac9f8f57d199f75`. Both pre-Finish uploads
succeeded. Both native jobs then entered Finish, and both received the hosted
45-minute timeout annotation.

| Job | Finish entry (UTC) | Last independently observed native operation |
| --- | --- | --- |
| [x64](https://github.com/p4kx-org/p4kx/actions/runs/46936729954/job/143695450242) | 19:04:14 | [Activity at 19:04:59.228](https://github.com/p4kx-org/p4kx/actions/runs/46936729954/artifacts/15642281510) contains 413 journal events. The rollback-restored runtime had finished. The upgrade was waiting for MSI client PID 7648. The service had reached InstallFiles after InstallFinalize. |
| [ARM64](https://github.com/p4kx-org/p4kx/actions/runs/46936729954/job/143695450364) | 19:04:11 | [Activity at 19:04:14.920](https://github.com/p4kx-org/p4kx/actions/runs/46936729954/artifacts/15641847216) contains 115 events. The installed runtime had finished. The feature no-op was waiting for MSI client PID 7296. The service had reached RegisterProduct and PublishProduct after InstallFinalize. |

The first Finish wait probe returned on
[x64](https://github.com/p4kx-org/p4kx/actions/runs/46936729954/artifacts/15643395200)
and [ARM64](https://github.com/p4kx-org/p4kx/actions/runs/46936729954/artifacts/15641892167).
The jobs reached their terminal state after 55:00 and 55:01 respectively.
The duration of either observed native wait after its last sample remains
unknown. Both terminal worker receipts are missing.

### First synchronous checkpoint comparison

[Run 46959491011](https://github.com/p4kx-org/p4kx/actions/runs/46959491011)
built revision `eaec5ee713594229a56f06f8ed0bff2a0db7f2d2`. Both callers
on both CPUs admitted the same pair of input manifests. Their SHA-256 values
start with `f6526b1667b6a1e7` (x64) and `f02a30f31961c52a` (ARM64).
The worker digest starts with `a12e0b8f79367ce1` on both CPUs. The input
manifests bind the per-CPU Registry fixtures and the AMD64 predecessor MSI
(`0d9acc29eab4c95d…`). Each pair used different hosted image revisions.

| Caller | Image version | Retained evidence (UTC) |
| --- | --- | --- |
| x64 synchronous | win25-vs2026 20261129.326.1 | [Marker 14 at 20:51:39.363](https://github.com/p4kx-org/p4kx/actions/runs/46959491011/artifacts/15653692936) records `feature-noop/end`. |
| ARM64 synchronous | win11-vs2026-arm64 20261127.230.1 | [Marker 14 at 20:52:03.620](https://github.com/p4kx-org/p4kx/actions/runs/46959491011/artifacts/15653257806) records `feature-noop/end`. |
| x64 observed | win25-vs2026 20261123.321.1 | [Activity at 20:51:03.583](https://github.com/p4kx-org/p4kx/actions/runs/46959491011/artifacts/15653692793) records 73 events and the historical rename-upgrade waiting for MSI client PID 8328. |
| ARM64 observed | win11-vs2026-arm64 20261123.225.2 | [Activity at 20:50:54.184](https://github.com/p4kx-org/p4kx/actions/runs/46959491011/artifacts/15654517371) reports that the worker activity file was absent at sampling. |

All four native consumers reached GitHub's 45-minute job limit. Their Jobs
API end times are exactly 55 minutes after their recorded starts.
[Input verification](https://github.com/p4kx-org/p4kx/actions/runs/46959491011/job/143808295912)
passed. Each synchronous caller published 14 ordered phase markers. The
run contains no native terminal result from any of the four consumers.
Individual log requests for the cancelled jobs returned HTTP 404. The run
log archive contains the build, admission and comparison-verification jobs.

In this version, the next scheduled synchronous marker was `upgrade/begin`.
The interval included local acknowledgement of marker 14, the no-op state
and log checks, rollback-disabled MSI, repair, rollback-probe preparation,
rollback and the associated postconditions. The time of the last retained
event does not establish how long any one operation ran.

[Regular run 46959519076](https://github.com/p4kx-org/p4kx/actions/runs/46959519076)
used the same PR head on merge-test revision `60ba8e3f16e1e70d4431e34ed2cb1bd785c985d6`.
The [regular x64 job](https://github.com/p4kx-org/p4kx/actions/runs/46959519076/job/143771540763)
completed in 6 min 29 s. Its [installer result and journal](https://github.com/p4kx-org/p4kx/actions/runs/46959519076/artifacts/15651803364)
record exit 0, lifecycle success and 524 events ending after 135.880 s.
The [ARM64 snapshot at 20:51:17.473 UTC](https://github.com/p4kx-org/p4kx/actions/runs/46959519076/artifacts/15653787693)
records completed repair runtime and probe preparation. Event 215 entered
the rollback wait for MSI client PID 2952. The latest MSI action in that
snapshot was `InstallValidate`. The [regular ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46959519076/job/143771540827)
also reached GitHub's 45-minute limit. Its Jobs API duration was 55 min.
Its native completion receipt and consumer job log are absent. Both runs
finished with a cancelled conclusion.

### Rollback preflight failure in the extended comparison

[Run 46977908804](https://github.com/p4kx-org/p4kx/actions/runs/46977908804)
completed both producers and bound their inputs at revision
`8bc9ae10f9d9b93ca6a777cc7857d11be2b576cf`. All four consumer jobs
failed in the pure PATH and diagnostic preflight. The journal fixture
looked for statements in the former inline rollback lifecycle and could
no longer find the wrapped rollback preparation. The
[x64 synchronous job log](https://github.com/p4kx-org/p4kx/actions/runs/46977908804/job/143843229866)
records the fixture failure before any installer invocation.

The corrected fixture executes the current rollback preparation block and
checks the exact journal sequence for success, a file-hash failure and a
probe-database failure. The complete local Windows workflow preflight passed
with 33 recorded pass markers and exit code 0.
The [hosted diagnostic run](https://github.com/p4kx-org/p4kx/actions/runs/46988303319)
also passed the corrected journal fixture. Its
[service-bound verdict](https://github.com/p4kx-org/p4kx/actions/runs/46988303319/artifacts/15662083734)
verified the completed control and the retained one-minute forced-timeout
feedback on both CPUs.

At revision `fc78947a7ea0b61cb4ae2e897adf9e919e689eb8`, the corrected
[manual comparison](https://github.com/p4kx-org/p4kx/actions/runs/46988288926)
completed both callers on x64 and ARM64. The final job verified all four
completed comparisons against their bound inputs. Both synchronous callers
provided separate acknowledgement-write and acknowledgement-consumption
receipts, followed by completed rollback verification and upgrade.
[Comparison verifier](https://github.com/p4kx-org/p4kx/actions/runs/46988288926/job/143872974161)

The corresponding normal package run also completed the MSI lifecycle on
[x64](https://github.com/p4kx-org/p4kx/actions/runs/46988304052/artifacts/15666362184)
and [ARM64](https://github.com/p4kx-org/p4kx/actions/runs/46988304052/artifacts/15666108353).
Its independent x64 control failed in two offline fixtures. The activity
relay test observed no change receipt, and the fixture for sampling the
native client process exceeded its 15 s child limit.
[Offline control log](https://github.com/p4kx-org/p4kx/actions/runs/46988304052/job/143848198596)

A controlled 600 ms polling delay reproduced the missing change receipt.
A 16 s PowerShell startup delay reproduced the empty timeout report. The
activity relay test uses a controlled clock, and the isolated PowerShell
probe records its last stage and has a 30 s child limit.
On revision `96ede02774d4c01687e0f889b66104a88eb3934c`, both native jobs
passed the offline fixtures and the complete isolated observation control.
[Hosted x64 and ARM64 control](https://github.com/p4kx-org/p4kx/actions/runs/46998902271)

### Regular lifecycle cancellation on revision 96ede0277

[Run 46998920646](https://github.com/p4kx-org/p4kx/actions/runs/46998920646)
tested the PR merge revision `211da3468143636d9234286bed0a91500c0abc9e`.
The two native build jobs and isolated native observation controls completed.
Both normal native verification jobs began at 00:35:18 UTC and GitHub
recorded cancellation at 01:30:18 UTC. The last hosted step on each job was
`Finish the original native MSI lifecycle`. The first Finish wait probe
returned on both CPUs.

| Native job | Runner image | Last retained lifecycle observation |
| --- | --- | --- |
| [x64](https://github.com/p4kx-org/p4kx/actions/runs/46998920646/job/143905794839) | win25-vs2026 20261129.326.1 | [Activity at 00:39:34.736 UTC](https://github.com/p4kx-org/p4kx/actions/runs/46998920646/artifacts/15672265434) records event 330, entering rollback probe database preparation. The repair client and service had exited successfully, and the repaired application checks had finished. |
| [ARM64](https://github.com/p4kx-org/p4kx/actions/runs/46998920646/job/143905794888) | win11-vs2026-arm64 20261123.225.2 | [Activity at 00:38:52.949 UTC](https://github.com/p4kx-org/p4kx/actions/runs/46998920646/artifacts/15672145444) records event 215, waiting for the rollback MSI client. The latest retained MSI action was `InstallValidate`. |

Both activity artifacts matched their published SHA-256 digests and run,
revision, attempt and CPU bindings. Observation ended before the registered
collection deadlines at 00:51:50.795 UTC and 00:51:25.420 UTC, respectively.
The final observer receipts and native terminal results are unavailable.
GitHub returned HTTP 404 for both individual job logs, and the run-wide log
archive contained the off-runner summary and successful jobs. The retained
events establish the last reported activity. The time spent inside either
operation and the reason subsequent reporting ceased are unknown.

### Installed CLI conversion in the AMD64 historical upgrade

The native AMD64 job in run 47013896841 started at 02:32:40 UTC. The portable
CLI, MCP and GUI checks passed. The Windows Installer service and client both
returned 0 during the historical rename upgrade. At 02:36:17.099 UTC, the
installed CLI completed extraction. Event 108 at 02:36:17.105 UTC recorded
the return of the launch callback for extraction with `--convert`. The last
activity snapshot was taken 5.013 seconds later. It recorded zero failed
uploads, an active relay and an open conversion phase. The tested merge
`7425c78ec7098022c73fa2ee71b2ded58bc70f4e` and PR head `5b10bb98b`
have the same Git tree. [Native job](https://github.com/p4kx-org/p4kx/actions/runs/47013896841/job/143960837907) · [Activity snapshot](https://github.com/p4kx-org/p4kx/actions/runs/47013896841/artifacts/15677699672)

The Finish observer returned from its first receipt probe at 02:36:14 UTC.
GitHub retained no later activity heartbeat or final observer receipt after
the snapshot. The registered worker deadline was 02:45:56 UTC and collection
was due by 02:48:52 UTC. GitHub recorded cancellation at 03:27:40 UTC,
55 minutes after job start, with a 45-minute timeout annotation. The
individual job log was unavailable. The last snapshot predates the CLI's
120-second deadline. It leaves the duration of the CLI process, the state of
its output pipes and the cause of the reporting gap unresolved. An earlier
successful AMD64 run completed the same historical-upgrade conversion phase
in 415 ms. [Successful original journal](https://github.com/p4kx-org/p4kx/actions/runs/46959519076/artifacts/15651803364)

The [runtime journal](#reading-failures-and-retrying) distinguishes process
exit, stream completion and XML validation. During a process wait the relay
can sample CPU time only for the matching process identity. Package acceptance
still requires the terminal lifecycle checks.

### Isolated AMD64 retry of the native lifecycle

The ARM64 consumer completed the original native lifecycle on the tested tree.
The AMD64 consumer passed portable checks and reached the original Finish
step twice with the same package inputs. GitHub cancelled each AMD64 job 55
minutes after it started. [ARM64 native job](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/job/144016483803) · [AMD64 retry](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/job/144039814343)

In attempt 1, the last activity at 04:47:01.081 UTC recorded event 437, waiting
for MSI client PID 2632 during upgrade. It observed a successful
`RemoveExistingProducts` action and the following `P4kxPathRollback` action
start. The latter is a schedule entry. [Attempt 1 Activity 008](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/artifacts/15686757223)

In attempt 2, the first Finish probe returned at 05:43:01.284 UTC. Activity
005 at 05:43:05.944 UTC recorded event 73, waiting for MSI client PID 8664
during the historical rename upgrade. The MSI service had reached its
deferred `P4kxPathPrepare` action. Helper entry and the native outcome remain
unverified. GitHub completed cancellation at 06:34:49 UTC and the individual
job log was unavailable. [Attempt 2 Activity 005](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/artifacts/15690381148)

The relay now retires a timed-out native-client sampler before starting
another. The diagnostic upload can also retain the last validated relay
status when Finish fails and the runner still schedules the upload. These
checks give additional observations on a subsequent run. The two retained
snapshots leave the common cause of the ended reporting unresolved.

### v0.5.0 package run 47052466579

Both native builders passed for merge
`b485647384281cb9ccd7237f5a085741e07bf8b3`, from PR #1117 head `10ca53733`.
Both Windows consumers passed portable execution and entered Finish.
GitHub cancelled both jobs 55 minutes after job start and recorded a
45-minute execution-limit annotation for each. The provider left the
Finish step in progress and did not retain either individual job log.

| CPU | Final job state | Last retained original activity |
| --- | --- | --- |
| [AMD64](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/job/144087129884) | Cancelled at 08:24:12 UTC | [Activity 005](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/artifacts/15696430791) recorded the wait for MSI client PID 7248 during legacy calibration uninstall. |
| [ARM64](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/job/144087129902) | Cancelled at 08:24:14 UTC | [Activity 006](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/artifacts/15695856726) followed successful repair and installed CLI conversion. The last open phase was the repaired MCP help check. |

Both initial Finish probes returned. Neither final relay status nor the
terminal native receipt arrived. The reported phases identify the last
retained observations and leave their final outcomes and the cause of the
reporting gap unresolved. The workflow collects a validated late relay
status before taking the final artifact snapshot whenever the runner
continues to schedule steps after a Finish failure.
