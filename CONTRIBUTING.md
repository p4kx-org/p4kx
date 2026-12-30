# Contributing to P4KX

Thanks for taking the time to help improve P4KX, the tool that opens, browses, compares and
extracts the `Data.p4k` Archives of Star Citizen. This document explains how to ask questions,
report bugs, propose features and send pull requests, and the rules every change is held to.

The short version:

1. **Security issues never go into public issues**; use the confidential channel in
   [`.github/SECURITY.md`](.github/SECURITY.md).
2. **Bugs, features and tasks go through the
   [issue templates](https://github.com/p4kx-org/p4kx/issues/new/choose).**
3. **Never commit or attach game files, extracted game assets or the Archive key.**
4. **Pull requests branch from `main` and target `main`**, and pass `cargo fmt`, `cargo clippy`,
   `cargo xtask` and the tests locally before they are pushed.
5. **Every user-visible change adds a changelog fragment** under
   [`changelog.d/`](changelog.d/README.md) instead of editing [`CHANGELOG.md`](CHANGELOG.md).
6. **Sign the [Contributor License Agreement](CLA.md) once** before your first pull request, and
   **sign off every commit** ([DCO](#developer-certificate-of-origin-dco)): `git commit -s`.

## Table of Contents

- [Code of Conduct](#code-of-conduct)
- [Project documentation map](#project-documentation-map)
- [Asking questions](#asking-questions)
- [Reporting a security vulnerability](#reporting-a-security-vulnerability)
- [Reporting bugs](#reporting-bugs)
- [Suggesting features](#suggesting-features)
- [Game data and the Archive key](#game-data-and-the-archive-key)
- [Local development setup](#local-development-setup)
- [Pull requests](#pull-requests)
- [Contributor License Agreement (CLA)](#contributor-license-agreement-cla)
- [Developer Certificate of Origin (DCO)](#developer-certificate-of-origin-dco)
- [Commit messages](#commit-messages)
- [Style guides](#style-guides)
- [Before-you-push checklist](#before-you-push-checklist)
- [Releasing](#releasing)
- [Licence](#licence)

## Code of Conduct

This project and everyone who takes part in it are governed by the
[Contributor Covenant 3.0 Code of Conduct](CODE_OF_CONDUCT.md). By taking part, you agree to uphold
it. Report unacceptable behaviour confidentially to
[lucas.greuloch@gmail.com](mailto:lucas.greuloch@gmail.com).

## Project documentation map

| Topic                                                              | Where                                                                  |
|:-------------------------------------------------------------------|:-----------------------------------------------------------------------|
| What P4KX does, installing, building it                            | [`README.md`](README.md)                                               |
| The commands and the MCP server                                    | [`docs/commands.md`](docs/commands.md), [`docs/cli-json.md`](docs/cli-json.md) |
| Using the window                                                   | [`docs/user-help.md`](docs/user-help.md)                               |
| Product decisions and milestones                                   | [`docs/ROADMAP.md`](docs/ROADMAP.md)                                   |
| The glossary: the terms to use in code, issues and commits         | [`CONTEXT.md`](CONTEXT.md)                                             |
| Architecture decisions                                             | [`docs/adr/`](docs/adr/)                                               |
| Architecture rules, test layout, real-Archive suite, working rules | [`AGENTS.md`](AGENTS.md)                                               |
| Development commands and verification matrix                      | [`docs/development.md`](docs/development.md)                           |
| The look of the window: theme, desktop spec, logo                  | [`docs/design/`](docs/design/) and `p4kx_gui::theme`                   |
| The formats P4KX reads and writes                                  | the documents under [`docs/`](docs/)                                   |
| Release notes                                                      | [`CHANGELOG.md`](CHANGELOG.md), unreleased ones in [`changelog.d/`](changelog.d/README.md) |
| Security reporting, supported versions, scope                      | [`.github/SECURITY.md`](.github/SECURITY.md)                           |

`AGENTS.md` holds the working rules for human and AI contributors alike; read it before your
first pull request.

## Asking questions

Start with the [README](README.md) and the [user help](docs/user-help.md). If they do not answer
your question, open an issue and say what you tried.

## Reporting a security vulnerability

Do not open a public issue. Follow [`.github/SECURITY.md`](.github/SECURITY.md).

## Reporting bugs

Use the [bug report template](https://github.com/p4kx-org/p4kx/issues/new?template=bug_report.yml).
Before you open one:

- Use the latest Release; the bug may already be fixed.
- Search open and closed issues for duplicates.
- Note the P4KX version, how it was installed, the Star Citizen channel and Build, and the exact
  steps. Name Entry paths instead of attaching files.

## Suggesting features

Use the
[feature request template](https://github.com/p4kx-org/p4kx/issues/new?template=feature_request.yml).
Describe the problem first, then the solution you have in mind. Check
[`docs/ROADMAP.md`](docs/ROADMAP.md) to see whether it is planned already.

## Game data and the Archive key

P4KX reads your own Star Citizen installation and ships no game data.

- Never commit, attach or upload game files or anything extracted from them. Tests use synthetic
  Archives from `p4kx-testkit`.
- Never write into the game folders; P4KX itself refuses to.
- The Archive key is never part of the repository, in any spelling (ADR-0027). `cargo xtask keys`
  checks this.
- Never read or share the launcher's credential files.

## Local development setup

Install PowerShell (`pwsh`) to run the repository verification and packaging
scripts on Windows, Linux and macOS.

Install rustup on a [supported platform](docs/supported-platforms.md). The repository's
[`rust-toolchain.toml`](rust-toolchain.toml) selects the exact compiler and components. For the
Blender add-on you also need Python and Blender 5.2 LTS or 5.3. Install the exact test runner selected by
[`.config/nextest-version`](.config/nextest-version):

```powershell
cargo install cargo-nextest --version (Get-Content .config/nextest-version).Trim() --locked
.github/scripts/check-build-tools.ps1 -Verify -Nextest
```

CI build jobs, test-archive consumers, packages and SBOM generation use the same verified pins.
When upgrading Rust, set the same full version in `rust-toolchain.toml` and
`workspace.package.rust-version` in `Cargo.toml`. Check the effective minimum for each package
with `cargo metadata --locked --no-deps --format-version 1`. Run the configuration check,
workspace tests, doctests, Clippy and repository checks before accepting new versions. See
[ADR-0340](docs/adr/0340-exact-build-tool-versions.md). Native target/runtime validation is separate
from pin consistency.
The [native platform contract](docs/supported-platforms.md) drives the target matrix, target-bound
test archives and release preflight. Run the PowerShell platform/evidence regression scripts when
changing their contracts, and preserve the recorded distinction between native synthetic checks
and optional physical verification on the owner's Windows AMD64 desktop.
Linux packaging uses Ubuntu 24.04 / glibc 2.39, a native AppImage runtime source build and
fresh native package consumers. Run the following checks from the repository root when changing
the package or runtime source contract. [Linux package guide](docs/linux-packages.md)

```powershell
$packageCheckRoot = '/absolute/path/to/private/package-checks'
.github/scripts/test-linux-package-contract.ps1 -Directory (Join-Path $packageCheckRoot 'package-contract')
python3 -B packaging/linux/runtime/test_collect_sources.py --directory (Join-Path $packageCheckRoot 'runtime-sources')
python3 -B packaging/linux/runtime/test_build_inputs.py --directory (Join-Path $packageCheckRoot 'runtime-inputs')
```

On native Ubuntu 24.04 AMD64 and ARM64, install the C toolchain, `pkg-config` and ALSA headers.

```sh
sudo apt-get install build-essential pkgconf libasound2-dev
```

Audio preview needs a working ALSA `default` device. On Ubuntu 24.04, `pipewire-alsa`
provides the ALSA plug-in for PipeWire and `libasound2-plugins` provides the ALSA plug-in
for PulseAudio.
The Ubuntu 24.04 software-rendered GUI smoke uses Xvfb for X11 and isolated Weston for HiDPI
Wayland. It needs `xvfb`, `weston`, `mesa-vulkan-drivers`, `libvulkan1`, `libasound2t64` and
the X11/EGL libraries listed in [the native test action](.github/actions/test-native-archive/action.yml).
The [platform guide](docs/supported-platforms.md#build-and-test-contract) explains how
CI records those results and reports unavailable device capabilities.

```powershell
cargo build --release
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked
cargo test --workspace --locked --doc
cargo xtask
```

`cargo test --workspace --locked` works as well when cargo-nextest is not installed. `cargo xtask`
checks the layer direction of the crates, the 400-line limit, the SPDX headers, the changelog
fragments, the lint set, exact tool pins and the Archive key. After a dependency change, run
`cargo xtask notices --write` (needs `cargo install cargo-about --version 0.9.2 --locked`).

The tests against a real Archive are ignored by default; see
[Real-Archive suite](#real-archive-suite).

### Platform-specific test fixtures

| Windows fixture | Platform behavior under test |
| --- | --- |
| [Profile locations](crates/p4kx-settings/tests/it/locations.rs) | The configuration folder follows the Windows Known Folder. |
| [Archive installation protection](crates/p4kx-guard/tests/installation.rs), [output-name validation](crates/p4kx-gui/src/output_target/tests.rs) and [junction exports](crates/p4kx-media/tests/it/junctions.rs) | Windows path case and verbatim prefixes, drive and UNC path spelling, and directory junctions used by installation, cleanup and output protection. The [owned-output](crates/p4kx-guard/src/owned_output_cleanup/tests.rs) and [reference path](crates/p4kx-extraction/tests/reference/mutation_manifest_paths.rs) fixtures exercise junction handling in those callers. |
| [GUI software adapter](crates/p4kx-gui/tests/it/software_wgpu_setup.rs) and [render backend](crates/p4kx-render/src/gpu/tests.rs) | Direct3D 12 backend selection and enumeration of the Windows WARP adapter. |
| [Blender package rename](crates/p4kx-blender/src/rename.rs) | Win32 access-denied and sharing-violation codes select bounded rename retries. An unrelated I/O error is tested on every target. |
| [MSI fixture lane](.github/workflows/tests.yml) and [Windows package verification](docs/windows-packages.md) | The opt-in Registry-fixture codec is tested on native Windows without accessing the Registry. The package workflow exercises Windows Installer and the actual Registry and PATH lifecycle. |

The [Wine-prefix fixtures](crates/p4kx-channels/tests/wine_prefix.rs) use host-native absolute
paths with shared assertions. The [folder conversion](crates/p4kx-extraction/tests/it/folder_conversion.rs)
and [archive-link fixtures](crates/p4kx-extraction/tests/it/folder_links.rs) use Windows directory
links or Unix symlinks to exercise the same traversal guards. The
[portal protocol fixture](crates/p4kx-guard/src/portal_dbus/tests.rs) uses a local socket pair.
The Linux profile fixtures exercise XDG and stored-key lookup. Both native Linux rows use the
common synthetic Nextest suite and
execute X11 and HiDPI Wayland software-rendered GUI checks. The hosted native checks determine
Linux release acceptance.

The [native test workflow](.github/workflows/tests.yml) builds each target once.
If archive upload fails, the same runner waits 30 seconds and retries the same
files once under a distinct name. A second failure stops the job. Each partition
downloads only the successful upload by ID and verifies its digest. When rerunning
a partition, retain the producer's ID even if the workflow attempt changes. Once
the archive expires, rerun the producer and its dependent partitions.

### Real-Archive suite

Real-Archive tests use the owner's read-only `Data.p4k` and are ignored by ordinary local
and hosted runs. Select the exact test name and verify its scope and output path before
running it. Media checks can publish large temporary exports. See the
[Archive test setup](AGENTS.md#real-test-data) and the [verification guide](docs/verify.md#real-archive-tests)
for named checks and their input scope.

Set `P4KX_DATA_P4K` to the Archive under test. The selected check reports a missing input.
Set `P4KX_DATA_P4K_B` when a Comparison needs a second Archive. Tests requiring a pair skip
without the second path. Encrypted Entries use the key from `P4KX_ARCHIVE_KEY`, the file
named by `P4KX_KEY_FILE` or the stored key from `p4kx key set`, in that order.
The stored key follows the [platform profile](docs/profile-folders.md), including an explicit
`P4KX_FOLDERS_ROOT`.

The Windows example below verifies a sample of the Archive without publishing an export.
Point `TMP` and `TEMP` at an absolute private scratch directory.

```powershell
$env:P4KX_DATA_P4K = 'C:\Program Files\Roberts Space Industries\StarCitizen\LIVE\Data.p4k'
$env:TMP = 'D:\path\to\private\test-scratch'
$env:TEMP = $env:TMP
New-Item -ItemType Directory -Force -Path $env:TMP | Out-Null
cargo test --release --locked -p p4kx-extraction --test real_archive -- verify::a_sample_of_a_real_archive_verifies_without_a_mismatch --ignored --exact
```

On native Linux AMD64 or ARM64, use the actual host path, including Wine or Proton prefix
components, and set an absolute private `TMPDIR`. An owner-supplied Archive is sufficient
for this check.

```powershell
$env:P4KX_DATA_P4K = '/path/to/prefix/drive_c/Games/StarCitizen/LIVE/Data.p4k'
$env:TMPDIR = '/absolute/path/to/private/test-scratch'
New-Item -ItemType Directory -Force -Path $env:TMPDIR | Out-Null
cargo test --release --locked -p p4kx-extraction --test real_archive -- verify::a_sample_of_a_real_archive_verifies_without_a_mismatch --ignored --exact
```

The [differential verification guide](docs/differential-verification.md) covers unp4k, unforge
and StarBreaker inputs for separate comparisons. Hosted CI uses synthetic data.

## Pull requests

1. Open or pick an issue first, so the change is agreed before you spend time on it.
2. Branch from `main`.
3. Keep a pull request to one concern. Refactors that are not needed for the change go into a pull
   request of their own.
4. Fill in the [pull request template](.github/PULL_REQUEST_TEMPLATE.md) and link the issue with
   `Closes #<issue>`.
5. CI runs lints, `cargo xtask`, the tests across the [native matrix](docs/supported-platforms.md),
   schema and concurrency checks, Blender add-on tests, CodeQL and the DCO check. All must pass.
6. A maintainer checks your [CLA](#contributor-license-agreement-cla), reviews and merges with a
   merge commit.

## Contributor License Agreement (CLA)

Before your first contribution is merged, you sign the
[P4KX Individual Contributor License Agreement](CLA.md) once; it covers all your present and
future contributions. You keep the copyright in your contributions: the CLA grants the maintainers
a perpetual copyright and patent licence, in addition to the MIT and Apache-2.0 licences under
which your contribution is distributed.

To sign, open a pull request titled `CLA: sign — <your-github-handle>` that adds your row to
[`docs/cla-signatures.md`](docs/cla-signatures.md), with the acceptance sentence from
[§ 11 of the CLA](CLA.md#11-how-to-sign) in its description. If you contribute on behalf of an
employer, an Entity CLA is needed as well; ask
[lucas.greuloch@gmail.com](mailto:lucas.greuloch@gmail.com).

The CLA applies to every contribution that ends up in a commit on `main` under your authorship:
code, documentation, translations, workflows, typo fixes alike. A pull request from an author
without a signed CLA waits until it is signed.

## Developer Certificate of Origin (DCO)

In addition to the one-time CLA, every commit carries a `Signed-off-by` trailer that certifies the
[Developer Certificate of Origin, version 1.1](https://developercertificate.org/): that you wrote
the change or otherwise have the right to submit it under the project's licence. The CLA is the
lasting licence grant; the sign-off is the per-commit statement of origin.

```powershell
git commit -s
```

That appends `Signed-off-by: Your Name <you@example.org>`, taken from `git config user.name` and
`user.email`. To fix commits you already made:

- the last commit: `git commit --amend --signoff --no-edit`
- every commit since `main`: `git rebase --signoff main`

then update the pull request with `git push --force-with-lease`. Never force-push `main`.

The *DCO sign-off* job of the [Commit Gates](.github/workflows/commit-gates.yml) workflow checks
every commit of a pull request: its `Signed-off-by` trailer must match the commit's author name and
e-mail (the e-mail case-insensitively). Merge commits and Dependabot and GitHub Actions commits are
skipped.

## Commit messages

- The subject is one imperative sentence, starting with a capital letter, without a trailing full
  stop, at most about 72 characters. A prefix naming the area is welcome:
  `Assembly: choose the sub-geometry on replaced ports too`.
- The body explains *why*. The story of the change belongs here and in the pull request, not in
  code comments.
- Use the terms of [`CONTEXT.md`](CONTEXT.md) and British spelling.
- The footer carries the `Signed-off-by:` trailer.

## Style guides

### Rust

- `thiserror` in libraries, `anyhow` only in binaries; no `unwrap` / `expect` outside tests.
- `unsafe_code` is forbidden everywhere except the one module ADR-0006 allows.
- Libraries are synchronous and parallelise with rayon; tokio only in `p4kx-mcp`.
- Crates follow the three layers of ADR-0003: format crates, service crates, front-ends. Never add
  a dependency against this direction.
- Source files stay below about 400 lines; split by responsibility before that.
- Every `.rs` file starts with the two-line SPDX header.

### Comments

Doc comments (`///` and `//!`) and short technical comments (`//`) are welcome where they document
what the code cannot say itself: a non-obvious invariant, a format detail, a unit or coordinate
convention, the spec section an algorithm implements. Both stay short and describe only the
current state: no history, no dates or issue numbers, no comments that restate the code, no
commented-out code and no `TODO`. Lint suppressions use `#[expect(lint, reason = "...")]`.

### Window

Check Flieder UI before changing a control, interaction, theme, Fluent helper or accessibility
behaviour. Reuse its public API. Implement and test every missing capability there first,
including custom widgets and variants with a single consumer. Document the extension there.
Use [the window review](docs/development.md#window-review) to check the integration boundary.

Follow the [desktop profiles](docs/design/theme-profiles.md) and
[ADR-0421](docs/adr/0421-desktop-profiles-and-shared-components.md). Follow the system theme for
new and reset profiles, with Dark as the fallback under
[ADR-0424](docs/adr/0424-flieder-workspaces.md). Preserve saved choices and keep
KRT as the dark orange option under [ADR-0422](docs/adr/0422-flieder-dark-and-krt.md).
Preserve the logo and adapt desktop geometry to the input density. All profiles use Noto Sans Regular and SemiBold
through the `noto-sans` feature. Keep
`p4kx_gui::theme`, the desktop specification and fixtures in sync. Verify visual changes with
renders at minimum and default sizes and attach screenshots. For adapter changes run the
[profile check](docs/design/theme-profiles.md#lokale-prüfung).

### Strings

P4KX strings live in the Fluent files for `de-DE` and `en-GB` (British spelling), never inline.
Use the Flieder UI catalogue for shared labels.

### Tests

A crate's integration tests are modules of one test binary, `tests/it/`; tests against a real
Archive are modules of `tests/real_archive/`. See "Test layout" in [`AGENTS.md`](AGENTS.md).

## Before-you-push checklist

- [ ] `cargo fmt --all` leaves nothing to change.
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings` passes.
- [ ] `cargo xtask` passes.
- [ ] The tests pass.
- [ ] Window changes pass the [Flieder UI review](docs/development.md#window-review).
- [ ] A user-visible change has its `changelog.d/` fragment.
- [ ] The CLA is signed.
- [ ] Every commit is signed off.
- [ ] No game data, extracted assets, Archive key or other secrets in the diff.

## Releasing

For 0.5.0, use the [verification map](docs/release-0.5.0-verification.md) to match
the planned changes to their tests and record evidence for the release candidate.

Maintainers only. The [Release workflow](.github/workflows/release.yml) builds and publishes
all release assets. Run `cargo xtask` in the intended checkout. Cargo selects the workspace
at invocation time, so release rehearsals can share a build directory. When launched directly
without `CARGO_MANIFEST_DIR`, the binary looks for the nearest P4KX workspace above or at the
working directory. Relative output paths use the working directory in both cases.

1. Set `workspace.package.version` in `Cargo.toml` to the Release version. Synchronise the
   workspace entries in `Cargo.lock` and `blender_addon/p4kx_importer/blender_manifest.toml`.
   [Prepare the changelog](#preparing-the-changelog), including any late fragments.
   Once the checks pass and the maintainer approves the merge, merge these changes together.
2. Obtain approval to **publish** before pushing the production tag. The first successful
   tag run publishes automatically, without a draft or a separate confirmation. The tag
   starts release checks and can upload packages with unknown digests to VirusTotal.
   Push `v<version>` on the approved merge commit.
   The tag must match the version shared by all three shipped applications.
3. The workflow builds and tests packages for the [five native targets](docs/supported-platforms.md).
   Windows AMD64 and ARM64 ship MSI and portable ZIP packages. Native consumers exercise the
   release EXEs, upgrades, blocked downgrades, rollback, explicit CPU replacement and profile
   preservation. Linux AMD64 and ARM64 ship tar.gz, AppImage, deb and Flatpak packages. Native
   consumers exercise all three applications in each format, deb and Flatpak upgrades, profile
   preservation and Flatpak Documents portal grants. Hosted Apple Silicon consumers verify the
   exact DMG on macOS 26 and the approved macOS 27 runner pinned in the
   [platform contract](docs/supported-platforms.md#release-preflight-and-evidence).
   CycloneDX SBOMs identify each target and shipped binary (`p4kx-gui`, `p4kx`, `p4kx-mcp`).
   The architecture-neutral Python add-on has its own provenance bundle.
4. Tag publication requires a completed VirusTotal report for every native package digest.
   The release gate verifies the package bytes, source revision, version and workflow run against
   the report receipt. Pending, missing or failed reports stop publication. The release notes link
   the completed reports.
5. The build provenance of every asset and each target's package SBOMs are attested
   (Sigstore, via GitHub Artifact Attestations). Tagged assembly requires the exact
   publication asset set and validates every bundle's signer, workflow run, subject names
   and SHA-256 digests. Each signed CycloneDX predicate must match its published SBOM.
6. `SHA256SUMS.txt` and `SHA3-512SUMS.txt` cover all assets except the two checksum files.
   [Release assembly](.github/scripts/assemble-release.ps1) saves the complete notes and the
   GitHub release body in the `release-notes` workflow artifact. If the complete notes exceed
   the body limit, the published text links to `CHANGELOG.md` at the release revision.
   It keeps the legal notice, scan results, macOS distribution details and verification commands.

The [Windows AMD64 desktop test](docs/supported-platforms.md#windows-amd64-desktop-verification)
is optional. After the original tag run finishes, maintainers can test its packaged GUI and
[submit a receipt](docs/supported-platforms.md#submit-the-windows-desktop-receipt) on that tag.
Publication does not wait for this test. There is no need to rerun the release to submit observations.

Pull requests matching the release paths build the complete matrix in a dry run. Scans,
attestations and publication run at their respective release gates. A full manual branch
run can submit unknown package digests and their files to VirusTotal. Check the scan
step and the attempt's report before tagging. A successful manual branch run can
still have incomplete scans. Operating-system-specific dry runs skip scanning and
combined release assembly.

The [release preflight](docs/supported-platforms.md#release-preflight-and-evidence) checks the
complete native package, SBOM and runtime evidence inventory. Each proof binds the executed
packages and binaries to the source revision. See [Windows package verification](docs/windows-packages.md),
[Linux package verification](docs/linux-packages.md) and [macOS support](docs/macos-support.md).

Set the repository secret `VIRUSTOTAL_API_KEY` in the GitHub Actions settings before tagging.

### Preparing the changelog

The tag workflow reads the workspace version's section in `CHANGELOG.md`. Check that all
pending fragments belong to this release. The [fold command](xtask/src/fragments.rs) consumes
and removes them all. Keep a recoverable copy of the inputs for comparison. For a rehearsal,
use a disposable checkout.

1. If the **unpublished** version already has a section, move its complete contents under
   `## [Unreleased]` and remove the draft version heading. When the draft immediately
   follows an empty `## [Unreleased]`, removing just the draft heading is sufficient.
   Preserve every subsection and entry. Leave published versions untouched.
2. Run `cargo xtask changelog --release <version> --date <YYYY-MM-DD>` with the intended
   release date. Omitting `--date` uses the current UTC date. The command refuses an
   existing version heading.
3. Review the diff against the draft, any existing unreleased entries and every fragment.
   Check that each entry appears once in its section, earlier releases are unchanged,
   `## [Unreleased]` is empty and only `README.md` remains in `changelog.d/`.
4. From the workspace, run `cargo xtask changelog` and
   `cargo xtask release-notes v<version> <output-file>`. Choose a fresh output path in an
   existing scratch directory. Inspect the notes. Commit the updated changelog together
   with the fragment deletions.

### Verifying a download

Replace `<file>` with the name of the downloaded asset.

- Hashes, Windows PowerShell: `Get-FileHash <file> -Algorithm SHA256`; Linux:
  `sha256sum --check --ignore-missing SHA256SUMS.txt`. SHA3-512 on Linux: `openssl dgst -sha3-512
  <file>`. On Windows `openssl` is usually not installed and `Get-FileHash` has no SHA3-512; use
  PowerShell 7 on an operating system with SHA3 support (Windows 11 24H2 or newer):
  `[Convert]::ToHexString([Security.Cryptography.SHA3_512]::HashData([IO.File]::ReadAllBytes("<full
  path>")))`, which prints upper-case hex. Compare the output with the line of the file in
  `SHA256SUMS.txt` or `SHA3-512SUMS.txt`, ignoring case.
- Attestation: `gh attestation verify <file> --repo p4kx-org/p4kx`.
- For offline attestation, first save the trusted roots on an online machine with
  `gh attestation trusted-root > trusted-root.jsonl`. Verify with
  `gh attestation verify <file> --repo p4kx-org/p4kx --bundle <bundle> --custom-trusted-root trusted-root.jsonl`.
  Select `P4KX-<version>-<os>-<cpu>-provenance.sigstore.json` for a native package, or
  `P4KX-<version>-addon-provenance.sigstore.json` for the Blender add-on.
- For an SBOM, use `P4KX-<version>-<os>-<cpu>-<binary>.cdx.json.sigstore.json` with
  `--predicate-type https://cyclonedx.org/bom`. The matching `.cdx.json` describes the
  shipped binary for that target. The target provenance bundle also covers the SBOM file.

## Licence

P4KX is licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT licence](LICENSE-MIT) at your option. Unless you state otherwise, any contribution you
intentionally submit for inclusion in P4KX is dual-licensed as above, without any additional terms
or conditions.
