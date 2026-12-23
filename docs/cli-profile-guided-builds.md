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
Set `P4KX_PGO_EVAL` to the evaluation Archive and `P4KX_PGO_EVAL_ENTRY` to a
different physical Entry on that Build. Run at the workspace root on Windows with
PowerShell 7.4 or newer. Keep scratch outside every checkout and game installation.
Use ordinary directories without junctions or links.

```powershell
#requires -Version 7.4
$ErrorActionPreference = 'Stop'
$PSNativeCommandArgumentPassing = 'Standard'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Get-Item -LiteralPath $env:P4KX_PGO_ROOT -Force).FullName
$training = Get-Item -LiteralPath $env:P4KX_PGO_TRAIN
$evaluation = Get-Item -LiteralPath $env:P4KX_PGO_EVAL
$excluded = @((Get-Location).Path, $training.Directory.Parent.FullName, $evaluation.Directory.Parent.FullName)
for ($folder = Get-Item -LiteralPath $root -Force; $folder; $folder = $folder.Parent) {
    if ($folder.LinkType -or $folder.FullName -in $excluded) { throw 'Unsafe scratch location' }
}
if (!(Test-Path -LiteralPath $root -PathType Container)) { throw 'Expected a directory' }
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
$ships = 'from EntityClassDefinition at "*/spaceships/*"'
& $train dcb query $training.FullName $ships --format json --out "$root/training.json"
if ((Get-Item "$root/training.json").Length -le 3) { throw 'Empty training query' }
& $train extract $env:P4KX_PGO_TRAIN $env:P4KX_PGO_ENTRY --out "$root/entries"
& $train dcb export $training.FullName --format ndjson --filter '*/spaceships/aegs_avenger*' --out "$root/records"
if (!(Get-ChildItem "$root/entries" -File -Recurse)) { throw 'Empty training extraction' }
if (!(Get-Item "$root/records/records.ndjson").Length) { throw 'Empty training export' }
if (!(Get-ChildItem -LiteralPath $raw -Filter '*.profraw')) { throw 'No profiles' }
& $merge merge -o "$root/merged.profdata" $raw
$env:CARGO_TARGET_DIR = Join-Path $root 'candidate'
$env:CARGO_ENCODED_RUSTFLAGS = "-Cprofile-use=$root/merged.profdata"
cargo @build
```

Record build time for each invocation, compiler version, profile size, executable size
and profile warnings. Reject stale or incompatible profiles. Close the experiment shell
before further builds.

## Evaluation

Run the following examples once per side and pair with a different unused pair number.
Reverse the side order on alternate pairs. Record each invocation separately. Capture
stdout and stderr independently for each process, replacing only the exact destination
prefix with a shared placeholder for comparison.

```powershell
$pair = 1
$query = 'from EntityClassDefinition at "*/groundvehicles/*"'
foreach ($side in 'baseline', 'candidate') {
    $exe = Join-Path $root "$side/$target/release/p4kx.exe"
    $dest = (New-Item -ItemType Directory -Path "$root/eval-$pair-$side").FullName
    & $exe --version
    & $exe dcb query $evaluation.FullName $query --format json --out "$dest/vehicles.json"
    & $exe extract $evaluation.FullName $env:P4KX_PGO_EVAL_ENTRY --out "$dest/entries"
    & $exe dcb export $evaluation.FullName --format ndjson --filter '*/groundvehicles/anvl_ballista*' --out "$dest/records"
    if ((Get-Item "$dest/vehicles.json").Length -le 3) { throw 'Empty query' }
    if (!(Get-ChildItem "$dest/entries" -File -Recurse)) { throw 'Empty extraction' }
    if (!(Get-Item "$dest/records/records.ndjson").Length) { throw 'Empty export' }
    Set-Content -LiteralPath "$dest/existing.json" -Value 'previous output'
    & $exe dcb query $evaluation.FullName $query --format json --out "$dest/existing.json"
    if ((Get-FileHash "$dest/existing.json").Hash -ne (Get-FileHash "$dest/vehicles.json").Hash) {
        throw 'Replacement differs'
    }
    $PSNativeCommandUseErrorActionPreference = $false
    try {
        & $exe extract $evaluation.FullName 'Data\missing-acceptance-probe.invalid' --out "$dest/missing"
        if ($LASTEXITCODE -eq 0) { throw 'Missing Entry unexpectedly succeeded' }
    } finally {
        $PSNativeCommandUseErrorActionPreference = $true
    }
    if ((Test-Path "$dest/missing") -and (Get-ChildItem "$dest/missing" -Recurse -File)) {
        throw 'Missing Entry produced files'
    }
}
```

Compare every relative path, byte length and file digest across both output trees,
including origin companions. Require the same nonzero exit status and diagnostics on
the missing Entry. Record actual row counts and reject zero matches before timing.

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
