# P4KX development

Start with [the working rules](../AGENTS.md) and [contribution guide](../CONTRIBUTING.md).
Use [the domain vocabulary](../CONTEXT.md), [ADRs](adr/) and the
[design specification](design/desktop-spec.md). [ADR-0421](adr/0421-desktop-profiles-and-shared-components.md)
defines the component boundary. [ADR-0422](adr/0422-flieder-dark-and-krt.md) defines the KRT profile.
Under [ADR-0424](adr/0424-flieder-workspaces.md) new and reset profiles follow the system
theme with Dark as the fallback. Preserve explicit saved choices.

## Local checks

Use PowerShell 7 from the workspace root with a dedicated scratch directory.
Set `TMP`, `TEMP` and `CARGO_TARGET_DIR` under that directory. Use an isolated, absolute
`P4KX_FOLDERS_ROOT` for native checks as described in [profile folders](profile-folders.md).
Commit the lockfile with dependency changes. Check the installed tools against
[the Rust pin](../rust-toolchain.toml) and [the nextest pin](../.config/nextest-version).

```powershell
.github/scripts/check-build-tools.ps1 -Verify -Nextest
cargo xtask toolchain
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo xtask
cargo nextest run --workspace --locked
cargo test --workspace --locked --doc
```

For Windows command-line limits, use the per-package formatting loop in
[Check native Rust](../.github/actions/check-native-rust/action.yml).
Run focused tests first. The desktop token and focus tests use synthetic data.

```powershell
cargo test --locked -p p4kx-gui --lib theme::
cargo test --locked -p p4kx-gui --lib widgets::focus::
cargo test --locked -p p4kx-gui --test it theme_render::
```

Confirm that the renderer actually ran. Record the adapter, operating system, locale, scale,
window size, revision and differences. See the [native platform requirements](supported-platforms.md).
Keep installed Archive and external reference tests separate from routine automation.
Follow [the real-data instructions](../AGENTS.md#real-test-data) for any authorised run.

## Window review

1. Inspect the Flieder UI public API, examples and tests. Identify the existing API that
   handles the requirement. If behaviour must change, reproduce the need with a public
   test in Flieder UI. Implement the smallest extensible API there, test it and document its
   use before integrating it here. This includes fixes to existing controls, new and custom
   widgets, variants, UX, theming, Fluent and accessibility helpers, even for one consumer.
2. Check the P4KX diff for composition, domain data and commands, product resources and
   system adapters only. Supply profile values through the supported API. Reject copied
   widgets, local variants, parallel helpers and overrides that bypass Flieder UI.
3. Record the package and API used, the library test results and the P4KX checks separately.
   Keep references inside P4KX. Check focus, keyboard, AccessKit, translations, layout and
   contrast in the affected modes. Include the required renders for visible changes.
4. If the required version cannot yet be admitted, use the
   [profile check](design/theme-profiles.md#lokale-prüfung) to prepare integration
   and report the gap. Keep the new feature out of the product until its dependency,
   security, licensing and native checks pass. This process grants no release approval.

## Verification matrix

| Scope | Local evidence | Automated or manual evidence |
| --- | --- | --- |
| Rust code and metadata | Formatting, Clippy, repository checks, locked nextest and doctests above | [Native CI](../.github/workflows/ci.yml) and [test partitions](../.github/workflows/tests.yml) use the [five native targets](../.config/platforms.json) |
| Agent guidance and docs | Resolve internal links, check the single import in `CLAUDE.md` and run `git diff --check` | [Commit gates](../.github/workflows/commit-gates.yml) check DCO. Reviewers check the wording and references. |
| Desktop profiles | [Run the GUI theme and Fluent checks](design/theme-profiles.md#lokale-prüfung) | Native CI runs the profile tests against the locked packages. [Window acceptance](design/theme-profiles.md#abnahme-im-fenster) requires renders, keyboard and screen-reader testing. |
| Workflows | Review trigger scope, token permissions, version pins and required job names | [Workflow lint](../.github/workflows/workflow-lint.yml) and [CodeQL](../.github/workflows/codeql.yml) |
| Native packaging | Use [the platform checklist](supported-platforms.md) | [Release checks](../.github/workflows/release.yml) and device evidence are distinct from source checks. Publication needs explicit approval. |

Pin external actions by full commit and tools by verified version. Use read-only access for
source checks, scope any required writes to the job that needs them, and preserve the distinct
native test and release jobs. State which commands ran and which checks remain unverified.
Include the reason for each gap, such as a missing native adapter or local workspace.
