# P4KX agent instructions

## External GitHub references

All agents and subagents must keep P4KX publications on GitHub free of links to external tools and references to any GitHub repository other than `p4kx-org/p4kx`. This applies to issues, pull requests, comments, reviews, discussions, commit messages, and repository files.

Before creating or updating a P4KX issue, review the final title and body, including any template text. Remove cross-repository URLs, Markdown link targets, and GitHub shorthand such as `owner/repo#123`. Check all other outgoing text before publishing or pushing. Use P4KX reproduction steps, source facts, and links within P4KX. External tools may be inspected privately.

## What this is

**P4KX** — a Rust desktop tool with a native Rust GUI that opens, browses and extracts the
`Data.p4k` archive of Star Citizen. It decompresses and decrypts archive entries and converts
CryEngine formats such as binary XML and DataForge. The owner's earlier tool is installed
locally and serves as a behavioural reference. Its source code was lost, so contributors
reconstruct its behaviour by observing the installed program.

## Repository documentation

Read the [glossary](CONTEXT.md) and relevant [architecture decisions](docs/adr/) before
changing a domain. Use the glossary in code, issues and commits. Keep these instructions
current when the build, architecture or rules change.

- [Contribution guide](CONTRIBUTING.md) covers development, review, the CLA, DCO and releases.
- [Roadmap](docs/ROADMAP.md) covers product decisions and milestones.
- Keep the [README](README.md), [command reference](docs/commands.md) and
  [window help](docs/user-help.md) in step with the interface and `p4kx --help`.
- Report security issues through the [confidential channel](.github/SECURITY.md).

## Architecture

- `p4kx-*` crates in three layers (ADR-0003, ADR-0019): format crates depend only on
  `p4kx-foundation` and the format crates they declare in `builds-on` (never `p4kx-archive`),
  service crates on format crates, front-ends (`p4kx`, `p4kx-gui`, `p4kx-mcp`) only on services.
  Never add a dependency against this direction.
- Libraries are synchronous and parallelise with rayon; tokio only in `p4kx-mcp`. The one
  exception is Sound Conversion during Extraction, which runs on plain worker threads (ADR-0022).
- `thiserror` in libraries, `anyhow` only in binaries; no `unwrap` / `expect` outside tests.
- The workspace forbids unsafe code. Only `p4kx-gui` repeats the workspace lints with
  `unsafe_code = "deny"` for the `cfg(windows)` DWM module. The `p4kx-msi-path` adapter
  inherits the workspace lints and delegates Windows notification to the shared library.
  `cargo xtask lints` checks the workspace policy and the DWM exception (ADR-0006, ADR-0354).
- The window opens Direct3D 12 first on Windows and falls back to the default wgpu backends;
  `WGPU_BACKEND` overrides it (ADR-0317). For GUI render tests, follow the native adapter
  requirements in [docs/supported-platforms.md](docs/supported-platforms.md).
- Source files stay below about 400 lines; split by responsibility before that.
- One canonical Record tree serialised to XML and JSON; References are links, never embedded
  (ADR-0004).
- The Archive key is never part of the repository (ADR-0027): no constant, fixture, document or
  commit holds it, in any spelling. Synthetic Archives use `p4kx_testkit::test_key`, real-Archive
  tests read it through `p4kx_testkit::real_archive_key`, and `cargo xtask keys` fails on a
  key-like literal named as a key, and on the real key itself while `P4KX_ARCHIVE_KEY` is set.
- P4KX strings live in Fluent files for `de-DE` and `en-GB` (British spelling), never inline.
  Use the Flieder UI catalogue for shared labels.

## GUI design (hard rule)

- **Start in Flieder UI, even when P4KX is the only consumer.** Inspect its existing API,
  tests and examples before changing any UI building block. Reuse an existing capability.
  Implement and test every addition or fix there first, including custom widgets, variants,
  interaction and UX patterns, theme logic, Fluent helpers and accessibility behaviour.
  Provide an extensible public API, regression tests and usage documentation there.
- In P4KX compose the public API with product data, commands, copy, profile values and
  system adapters. When changing a local widget, move the affected behaviour to Flieder UI
  first. Never copy a widget, fork it locally or override it to bypass the library.
  Until a permitted package is available, prepare the integration and tests in isolation.
  Keep the feature out of the shipped application. Follow the
  [window review](docs/development.md#window-review) and existing dependency, security and release rules.
- [ADR-0421](docs/adr/0421-desktop-profiles-and-shared-components.md) defines four modes and
  shared themes, focus and accessibility. Obtain the theme list and Fluent runtime from
  Flieder UI through `flieder-egui`. Keep the P4KX Fluent sources and arguments local.
  [ADR-0424](docs/adr/0424-flieder-workspaces.md) follows the system with a dark fallback.
  Keep the dark orange KRT profile selectable. All profiles use Noto Sans Regular and SemiBold from
  the `noto-sans` feature. Read [the profile contract](docs/design/theme-profiles.md)
  before changing an adapter. Report separately what the shipped window supports.
- Read `p4kx_gui::theme` and [the desktop specification](docs/design/desktop-spec.md) fresh for
  every GUI change and review, including windows, dialogs, views, icons and About. Pass these
  requirements on to any agent working on the GUI.
- Pass P4KX geometry, data states and [logo](docs/design/logo.md) through supported roles
  and profile inputs. Keep product colours, sizes, spacing, weights, glows and radii in
  the theme, [metrics](docs/design/p4kx-desktop-spec.json) and fixtures together. Explain the
  change in the commit message. Record any platform-forced deviation in an ADR.
- Verify visual changes against the desktop specification at minimum and default window sizes.
  For shared components also run the [local profile check](docs/design/theme-profiles.md#lokale-prüfung).
  Test keyboard operation, AccessKit state, translations and contrast on the rendered surfaces.

## Rules

- **Comments state the current state only.** Documentation comments (Rust: `///` and `//!`) and,
  where they help, short technical comments (`//`) that document what the code cannot say itself:
  a non-obvious invariant, a format detail, a unit or coordinate convention, the spec section an
  algorithm implements. Both stay short and precise. No history (dates, PR or issue numbers,
  "previously" / "now"), no comments that restate the code, no commented-out code and no `TODO`.
  Lint suppressions use `#[expect(lint, reason = "…")]`. The story of a change goes into the commit
  message and the PR body, decisions into an ADR.
- **Rust follows the Google Rust Style Guide**,
  read fresh from the official page. Deviations only with the owner's explicit approval, recorded in an ADR.
  The rules marked `[chrome]` are Chromium-only and do not apply. The comment rule above applies.
  Apply it to what you write and touch; restyling existing code is its own change.
- **No code smells, no tech debt:** no duplication, dead code, oversized functions, magic numbers,
  needless clones or allocations, swallowed errors or "fix later" shortcuts. A clean fix out of
  scope becomes a follow-up issue, never a `TODO`.
- **Small and modular:** small modules with one responsibility each, behind narrow interfaces, so
  that a single module or part can be replaced without touching the rest. Keep changes and PRs
  small and focused.
- **Every `.rs` file starts with the SPDX header**, two lines and a blank line, before any `//!`
  docs: `// SPDX-License-Identifier: MIT OR Apache-2.0` and `// SPDX-FileCopyrightText: 2026 the
  P4KX contributors`. It is a licence header, not a code comment under the rule above;
  `cargo xtask spdx` (part of plain `cargo xtask`) fails on a tracked file without it.
- A user-visible change adds a fragment `changelog.d/<issue>.md` (form in
  `changelog.d/README.md`, ADR-0035) instead of editing `CHANGELOG.md`; `cargo xtask changelog
  --release <version>` assembles the fragments at the Release.
- Shell work uses PowerShell 7 (`pwsh`). Commit messages go through `git commit -S -s -F <file>`,
  PR and issue bodies through `--body-file <file>`. Let Git generate the DCO sign-off.
  For Codex commits include `Co-Authored-By: Codex <Model> <noreply@openai.com>` in the message
  file, replacing the model placeholder with the actual model name.
- Worktrees and temporary files only under `D:\Coding\Agents`, in each agent's own folder (Claude:
  `claude`, Codex: `codex`): worktrees in `D:\Coding\Agents\Worktrees\<agent>\p4k-extractor\<name>`,
  temporary files (scratch scripts, test `TMP`, cargo target dirs, extraction output, commit-message
  files) in `D:\Coding\Agents\Temp\<agent>\<task>`, one folder per piece of work. Remove the task
  folder when the work is done and a worktree once its branch is merged or abandoned; never touch
  another agent's folder.

## Rust and continuous integration

Use the [pinned compiler](rust-toolchain.toml), [workspace manifests and lints](Cargo.toml)
and committed lockfile. Start with a focused regression test where applicable. Before pushing,
follow the [checklist](CONTRIBUTING.md#before-you-push-checklist) with synthetic data.
The [development guide](docs/development.md) lists commands, CI workflows, platform requirements
and evidence gaps. Keep checks reproducible, actions pinned and permissions minimal.
Report failures and skipped platform checks separately. A release tag needs explicit approval
to publish.

## Real test data

Real p4k files live under `C:\Program Files\Roberts Space Industries\StarCitizen\<channel>\Data.p4k`,
one folder per channel (`LIVE`, `PTU`, `EPTU`, `HOTFIX`, `TECH-PREVIEW`). They are many gigabytes,
read-only and game assets: never copy them or anything extracted from them into the repository, and
never write into the game folders. Development output and scratch files go under
`D:\Coding\Agents\Temp\<agent>\<task>\`, using `codex` or `claude` for the agent folder.

Never read `loginData.json` or other launcher credential files in the game folders. CI uses
synthetic fixtures. Installed-Archive tests are `#[ignore]`d and need `P4KX_DATA_P4K`. Select
the exact test name and check its output path and data scope first. Tests that publish whole
Media kinds can write large temporary exports. Prefer an observer that consumes the same
serialized output and verifies it without publishing files. See
[installed ATL checks](docs/media-audio-control.md#installed-atl-checks) for that pattern.

Point `TMP` and `TEMP` at the task's scratch folder. Tests use the configured Archive key
(`P4KX_ARCHIVE_KEY`, then the file named by `P4KX_KEY_FILE`, then the `p4kx key set` file).

```powershell
$env:TMP = 'D:\Coding\Agents\Temp\codex\real-archive\tmp'; $env:TEMP = $env:TMP
New-Item -ItemType Directory -Force -Path $env:TMP | Out-Null
$env:P4KX_DATA_P4K = 'C:\Program Files\Roberts Space Industries\StarCitizen\LIVE\Data.p4k'
cargo test --release --locked -p p4kx-extraction --test real_archive -- verify::a_sample_of_a_real_archive_verifies_without_a_mismatch --ignored --exact
```

Set `P4KX_DATA_P4K_B` when the selected test compares two Builds. See "Test layout" for test
targets and name qualifiers. The full suite also runs with
`cargo test --workspace --locked`. `rust-toolchain.toml` pins the compiler; `.config/nextest-version`
pins cargo-nextest. `.github/scripts/check-build-tools.ps1 -Verify -Nextest` checks installed
releases, and `cargo xtask toolchain` checks repository pin consistency.
`.config/platforms.json` owns the native target matrix and package suffixes. CI and packaging use
its common helpers; `docs/supported-platforms.md` defines target-bound archive/runtime evidence
and the strict release preflight.
Native GUI or package checks set an absolute `P4KX_FOLDERS_ROOT`; read `docs/profile-folders.md`
before launching them. Windows known folders ignore `APPDATA` substitutions.
Prefer nextest for `p4kx-render` locally: its GPU tests run one process each
with a time limit (`.config/nextest.toml`), while one shared process can hang in a graphics driver.
In a plain `cargo test` run, `p4kx_testkit::watchdog` ends a hung process with exit code 3 and
names the running tests and their phases; `P4KX_TEST_DEADLINE_SECS` overrides its 600 s limit. The two concurrency stress tests need optimised code and run with
`cargo nextest run --cargo-profile concurrency -p p4kx-dataforge --test lazy_indexes` and
`-p p4kx-assembly --test audio_lazy_index`. A new
real-Archive test gets `#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]`
(a test that reads encrypted Entries also needs the Archive key; its failure message says so,
the reason stays as written) and takes the path from `p4kx_testkit::real_archive_path`, and from
`p4kx_testkit::real_archive_b_path` for a second Archive, read from `P4KX_DATA_P4K_B`, and the key
from `p4kx_testkit::real_archive_key`, which opens it with `Archive::open_with_key`. A test
needing the second Archive returns early when it is not set (`real_archive_b_path` gives `None`),
so it skips cleanly. A test over both Archives takes them from `p4kx_testkit::real_archive_pair`
and returns early when it gives `None`. A timing test that must not share the cores with other tests
gets its own test file.

The differential tests of `crates/p4kx-extraction/tests/reference/` compare P4KX with the output of
unp4k, unforge and StarBreaker, which the owner produces beforehand (never a test, never CI); they
read it from `P4KX_REF_UNP4K`, `P4KX_REF_UNFORGE` and `P4KX_REF_STARBREAKER`
(`p4kx_testkit::reference_unp4k_path` and its two siblings) and skip when a variable is unset.
Configured roots require a source-bound pre-conversion `.p4kx-reference.json` and complete
artifact/log inventory (ADR-0342); use the manual helpers in `docs/differential-verification.md`
when preparing or migrating reference output.
`docs/differential-verification.md` says how to produce the folders and holds the results of the
first run; a difference not on its allow-list fails the test.

The ship matrix check of `p4kx-export` (ADR-0245) reads the JSON the owner saved by hand as
`local-data/ship-matrix/ship-matrix.json` (excluded from git locally; nothing fetches it) from
`P4KX_REF_SHIP_MATRIX` (`p4kx_testkit::reference_ship_matrix_path`) and skips when it is unset.

The SCMDB cross-check of `p4kx-extraction` (ADR-0267) reads the SCMDB dumps the owner saved by
hand to `local-data/scmdb/` (`merged-<v>.json`, `crafting_blueprints-<v>.json`,
`mining_data-<v>.json`; excluded from git locally; nothing fetches them) from `P4KX_REF_SCMDB`
(`p4kx_testkit::reference_scmdb_path`). It skips when the variable is unset or no `<v>` matches the
Archive's build manifest.

The same run includes the RFC 8251 Opus decoder vectors test of `p4kx-audio`. It reads the folder
of the official `testvectorNN.bit` and `.dec` files from `P4KX_OPUS_VECTORS` and skips with a note
when the variable is unset.

## Test layout

Linking one binary per test file dominates the build, so a crate's integration tests are modules of
one binary: `crates/<crate>/tests/it/main.rs` (binary `it`) only lists `mod <name>;`, every test
file is `tests/it/<name>.rs`, and shared helpers are modules beside them (`tests/it/support/mod.rs`,
used as `use crate::support;`). The real-Archive tests are the modules of `tests/real_archive/main.rs`
(binary `real_archive`). A test gets its own binary under `tests/` only when it needs a process of
its own: a timing test that must not share the cores, a stress test CI runs in `--release`
(`lazy_indexes`), or a test CI names by binary (`report_schema`, `catalog_schema`, `record_json_schema`). One test runs as
`cargo test -p <crate> --test it -- <test_name>`. Insta snapshots live in `tests/it/snapshots` and are named
`it__<module>__<test>.snap`.

Crates not yet converted still have one binary per file, and a crate that is converted stays so:
a new test file goes into `tests/it/` and `main.rs` gets its `mod` line.

## Agent skills

### Issue tracker

Issues live in GitHub Issues of `p4kx-org/p4kx`, accessed with the `gh` CLI. See
`docs/agents/issue-tracker.md`.

### Domain docs

Single-context: one `CONTEXT.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
