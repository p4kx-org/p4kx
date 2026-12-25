# ADR-0340: Exact build-tool versions

## Decision

The repository selects its exact stable compiler through `rust-toolchain.toml` and its exact
cargo-nextest release through `.config/nextest-version`. Rustup honours the compiler pin locally.
The minimal `install-rust` composite action reads these files, installs the selected releases and
compares the reported versions with the pins. Build jobs, nextest archive consumers, package jobs
and SBOM generation use that action; the build-setup action delegates installation to it.

The compiler pin matches the workspace minimum Rust version exactly. The nextest installer
selects the native host asset. Each test runs in its own process.

`cargo xtask toolchain` runs in the default checks. It rejects floating or malformed pins,
a mismatch between the compiler and workspace minimum, workflows that bypass the shared
installer and missing version checks.
Exact tool releases do not imply immutable runner images or reproducible binary output.

## Updating

Update the compiler channel and workspace minimum together. Use full patch versions for both
Rust and nextest. On each supported native target, verify the installed versions and run
the configuration checks, workspace tests, doctests, Clippy and repository checks.
Nextest archive producers and consumers use the same repository revision and pins.
The shared platform contract defines target routing, cache and archive isolation and
native runtime evidence.

## Sources

- [Rustup toolchain files](https://rust-lang.github.io/rustup/overrides.html#the-toolchain-file)
- [Nextest release 0.9.151](https://github.com/nextest-rs/nextest/releases/tag/cargo-nextest-0.9.151)
- [Nextest minimum-version settings](https://nexte.st/docs/configuration/minimum-versions/)
