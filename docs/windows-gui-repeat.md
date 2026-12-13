# Windows GUI repetition diagnostic

Run this opt-in comparison from the candidate branch.

```powershell
gh workflow run release.yml --repo p4kx-org/p4kx --ref codex/implement-v0.5.0 -f windows-only=true -f windows-gui-repeat=true
```

For each Windows architecture, three fresh hosts each start the GUI five times
from the sealed portable ZIP. Only the child process receives the requested
settings. A null entry in `identity.graphics` means the driver clears the variable.

| Mode | `WGPU_BACKEND` | `WGPU_DX12_PRESENTATION_SYSTEM` | What changes |
| --- | --- | --- | --- |
| `default` | unset | unset | Normal backend probe and fallback |
| `dx12` | `dx12` | unset | Skip the probe, require Direct3D 12 and keep its default HWND presentation |
| `visual` | `dx12` | `Visual` | Keep Direct3D 12 and request a DirectComposition visual for presentation |

The pinned egui-wgpu 0.38.0 reads backend options from the environment.
P4KX changes the backend selection in `crates/p4kx-gui/src/window.rs`.
In wgpu-types 30.0.1, `Dx12SwapchainKind::from_env` accepts `Visual`.
The DX12 surface implementation in wgpu-hal 30.0.1 selects the corresponding
window target. Compare `dx12` and `visual` to isolate the requested presentation
setting. Comparing `default` and `dx12` also changes fallback eligibility.

The observations record the request. They cannot identify the actual adapter,
verify presented pixels or establish a driver fault. Hosts may differ. These
diagnostic jobs run without MSI and cannot satisfy release checks.

The driver checks the native input inventory, release version, ZIP digest, executable
hashes, machine types and bundled runtime. Each start uses the same extracted
payload on that host with a fresh isolated P4KX profile and three requested frames.
The process and both output drains share 120 seconds. The workflow step bounds
startup and cleanup. Both streams are discarded.

Upload only the numbered `before` and `after` JSON files, each at most 4 KiB.
They identify the workflow run, attempt, job, source revision, native target,
runner image, package and payload hashes, mode and index. The UTC timestamps bracket
the two steps. The result records the launch request time, local elapsed time,
last stage, launch state and observed exit code when available. A before record confirms readiness. A missing after
record leaves launch and completion unknown. A successful result requires a zero
exit and both streams to close. Compare matching payloads across hosts. A repeated
loss here can occur without MSI. A clean run leaves intermittent failures open.

An Ubuntu job collects only this attempt's observations, even when a Windows
job fails. Its summary shows the last preparation and confirmed return per
target and mode. Missing observations, changed inputs and failed launches
fail the comparison. This manual dispatch skips the ordinary portable and control jobs. Both MSI
jobs depend on the ordinary portable receipt and stay skipped as well. Pull
requests and release runs still require all ordinary checks.
A retry that reuses successful jobs can lack observations for the new attempt.
Start a new dispatch for a complete six-host comparison.
