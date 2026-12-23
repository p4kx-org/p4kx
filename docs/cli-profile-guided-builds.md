# Optional profile-guided CLI comparison

Use a clean checkout, the pinned Rust compiler and its matching llvm-tools component.
Keep the same target triple, CPU baseline, features, lockfile, release settings, workers
and Archive access throughout. Do this in a fresh PowerShell session with no inherited
compiler flags or profile overrides. The experiment leaves distribution builds unchanged.

## Inputs

Choose two disjoint sets of query scopes, physical Entry paths and Record filters in
advance. Prefer different Builds for training and evaluation. Use the same evaluation
inputs on both measured executables. Verify all examples return rows on the local Build.
Use private, absolute scratch and Archive paths. Keep the profiles, logs, extracted
content and instrumented executables private. Use an empty scratch directory per trial.

Set `P4KX_PGO_ROOT` to that directory, `P4KX_PGO_TRAIN` to the training Archive and
`P4KX_PGO_ENTRY` to one of its exact Entry paths. Configure ordinary Archive access.
Run at the workspace root on Windows.

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path -LiteralPath $env:P4KX_PGO_ROOT).Path
if (Get-ChildItem -Force -LiteralPath $root) { throw 'Use an empty directory' }
$target = (rustc -vV | Select-String '^host: ').Line.Substring(6)
$bin = Join-Path (rustc --print sysroot) "lib/rustlib/$target/bin"
$merge = Join-Path $bin 'llvm-profdata.exe'
if (!(Test-Path -LiteralPath $merge)) { throw 'Missing matching profile tools' }
$raw = (New-Item -ItemType Directory -Path (Join-Path $root 'raw')).FullName
$env:TMP = $root
$env:TEMP = $root
$build = @('build', '--locked', '--release', '--target', $target, '-p', 'p4kx')
$env:CARGO_TARGET_DIR = Join-Path $root 'baseline'
cargo @build
$env:CARGO_TARGET_DIR = Join-Path $root 'training'
$env:CARGO_ENCODED_RUSTFLAGS = "-Cprofile-generate=$raw"
cargo @build
$train = Join-Path $env:CARGO_TARGET_DIR "$target/release/p4kx.exe"
& $train dcb query $env:P4KX_PGO_TRAIN 'from EntityClassDefinition at "*/spaceships/*"' > $null
& $train extract $env:P4KX_PGO_TRAIN $env:P4KX_PGO_ENTRY --out "$root/entries"
& $train dcb export $env:P4KX_PGO_TRAIN --format ndjson --filter '*/spaceships/*' --out "$root/records"
if (!(Get-ChildItem -LiteralPath $raw -Filter '*.profraw')) { throw 'No profiles' }
& $merge merge -o "$root/merged.profdata" $raw
$env:CARGO_TARGET_DIR = Join-Path $root 'candidate'
$env:CARGO_ENCODED_RUSTFLAGS = "-Cprofile-use=$root/merged.profdata"
cargo @build
```

Record build time for each invocation, compiler version, profile size, executable size
and profile warnings. Reject stale or incompatible profiles. Close the experiment shell
before further builds.

## Decision

Compare `baseline` and `candidate` under `<target>/release/p4kx.exe`. Run each
evaluation command in a fresh process through exit, including final writes to empty
destinations. Include a short startup command, a different Record query, an extraction
and an NDJSON export. Keep the physical inputs and output mode fixed per pair.

1. Record cold runs separately. Warm up both executables and alternate their order for
   at least five pairs. Capture elapsed and CPU time, peak working set and peak private
   commit in bytes. Report median and range by command, host and target.
2. Compare exit status, diagnostics, ordered rows, file inventory, byte content and
   source evidence. Exercise missing inputs and an existing destination as well.
3. Reject regressions, inconsistent gains and any increase in resident memory unless the
   entire operation stays below 2,000,000,000 bytes in every run. Workloads already
   above the ceiling cannot increase their peak.
4. Repeat on supported targets before considering any packaging change. Report uncovered
   platforms and training overhead explicitly. A local win alone cannot qualify releases.
