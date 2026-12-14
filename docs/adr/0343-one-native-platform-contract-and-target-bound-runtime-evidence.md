# ADR-0343: One native platform contract and target-bound runtime evidence

The [macOS specification](../macos-support.md) describes the Apple Silicon DMG,
signing, add-on verification and native runtime requirements.

## Decision

`.config/platforms.json` declares five native targets, Windows and Linux on AMD64 and ARM64
and macOS on Apple Silicon, with their required package formats. CI routing, package names
and update asset selection consume this contract. OS, binary architecture and package kind have distinct typed representations in the
update library. Installer and distribution-specific architecture spellings remain source data.

The public filename prefix is `P4KX-{version}-{os}-{cpu}`. Derive the OS from the platform
row and spell the CPU `x86_64` or `aarch64`. Packages, corresponding source, SBOMs, runtime
evidence and signature bundles use that prefix. Build routing, internal artifact IDs,
sidecars and verification still bind the exact Rust target. The update selector first
looks for the public spelling, then the full target and finally the earlier Windows AMD64
spelling where applicable. A duplicate or malformed match stops selection and retains the
Release page. This preserves existing downloads without publishing duplicate packages.

The compiler is selected with its full native host suffix while retaining the exact compiler
release pin. Build/test artifacts and cache identities include the Rust target. Consumers compare
the native archive's recorded target, operating system and architecture with the selected platform
row. They refuse missing or conflicting platform fields and source, compiler, nextest or digest
mismatches before running tests. PE, ELF and Mach-O inspection establishes binary identity.
Native CLI, MCP and GUI smoke steps establish executed behavior.

Nextest consumers resolve fixture paths through the runtime `CARGO_MANIFEST_DIR` and use
the mapped workspace as the Insta snapshot root. Test processes use the runtime
`CARGO_BIN_EXE_*` paths for application binaries built for tests. Direct execution can use compile-time
paths and sibling executables when the corresponding runtime environment is absent.

Runtime evidence records actual successful GitHub step outcomes. Missing or skipped required
smoke cases cannot produce a successful artifact. The artifact records native synthetic results
and the observed status of device capabilities. Physical checks require an interactive session
and are optional on all targets. A release can publish on its first tag run. A missing desktop
receipt leaves physical capabilities unchecked. Any submitted Windows AMD64 desktop receipt
must match the original run, revision, package and executable and pass the
[desktop evidence checks](../supported-platforms.md#submit-the-windows-desktop-receipt).

Packages provide a bounded identity sidecar beside real executables. Update selection uses the
compiled binary target and package kind, with a Release-page fallback when identity or assets
are missing, malformed or inconsistent. Release pages and package links are separate fields.
No asset is fetched or installed by selection, and no architecture/profile/Archive data is sent.

Release assembly requires thirteen native packages, fifteen target/application SBOMs
and five native runtime receipts. SBOM target/application identity is checked inside
the document. Licence generation reads the five target triples from the same contract.

## Native tool audit

The pinned Rust action accepts full host toolchain specifications. On Windows, the composite
setup downloads the exact native nextest ZIP, checks its SHA-256 and executable architecture,
and installs it into the effective Cargo home. PowerShell expands the archive. Linux and macOS
use the pinned nextest install action. Setup verifies the nextest version and host on all targets.
The pinned mold action selects the native `uname -m` download. Windows uses target-specific rust-lld variables
and the existing ReFS build optimization. Native setup/build/tests remain required on every
row; a helper incompatibility is a failed check, not permission to drop ARM64.

The architecture-neutral add-on test lane may use available bpy wheels. Native P4KX runtime
support requires the hosted checks on all five targets. The optional Windows AMD64 desktop check and
locally traced real-Archive export verification have separate evidence.

## Sources

- [GitHub native hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
- [Pinned Rust toolchain action](https://github.com/dtolnay/rust-toolchain/blob/df2a88e9fe4098bad09cb42c3dec7187f15861fc/action.yml)
- [Native Rust and Nextest installer](../../.github/actions/install-rust/action.yml)
- [Pinned mold action](https://github.com/rui314/setup-mold/blob/339e96b4ff1f3bd865856ba4cbbe8818a7acb038/action.yml)
- [cargo-about 0.9.2 multiple-target CLI](https://github.com/EmbarkStudios/cargo-about/blob/0.9.2/src/cargo-about/generate.rs)
