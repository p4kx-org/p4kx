#Requires -Version 7.0

<#
.SYNOPSIS
    Tests a local Flieder UI workspace against the P4KX desktop theme in an isolated Cargo project.
.PARAMETER Flieder
    Root of the Flieder UI workspace containing the three packages under crates.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory, ParameterSetName = 'Integration')] [string] $Flieder,
    [Parameter(Mandatory, ParameterSetName = 'Integration')] [string] $Scratch,
    [Parameter(Mandatory, ParameterSetName = 'Formatting')] [switch] $SourceOnly
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repository = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../../..')).Path
$test = Join-Path $PSScriptRoot 'profiles.rs'
rustfmt --edition 2024 --check $test (Join-Path $PSScriptRoot 'adapter.rs')
if ($LASTEXITCODE -ne 0) { throw 'Profile fixture formatting failed.' }
if ($SourceOnly) { return }

$gui = Join-Path $repository 'crates/p4kx-gui'
$workspace = (Resolve-Path -LiteralPath $Flieder).Path
foreach ($directory in '.', 'crates/flieder-design', 'crates/flieder-i18n', 'crates/flieder-egui') {
    $required = Join-Path $workspace $directory 'Cargo.toml'
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw "Flieder must point to the workspace root. Missing manifest at $required."
    }
}
$package = Join-Path $workspace 'crates/flieder-egui'

$root = (Resolve-Path -LiteralPath $Scratch).Path
$probe = Join-Path $root 'p4kx-profile-check'
if (Test-Path -LiteralPath $probe) {
    throw "Choose a fresh scratch directory. The probe path already exists at $probe."
}
$source = New-Item -ItemType Directory -Path (Join-Path $probe 'src')
$assets = New-Item -ItemType Directory -Path (Join-Path $probe 'assets')
$env:TMP = $root
$env:TEMP = $root
$env:CARGO_TARGET_DIR = Join-Path $probe 'target'

Copy-Item -LiteralPath (Join-Path $gui 'src/theme.rs'), (Join-Path $gui 'src/theme'),
    (Join-Path $gui 'src/language.rs') -Destination $source.FullName -Recurse
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'adapter.rs') -Destination $source.FullName
Copy-Item -LiteralPath (Join-Path $gui 'assets/fonts') -Destination $assets.FullName -Recurse
Copy-Item -LiteralPath (Join-Path $repository 'Cargo.lock') -Destination $probe

@'
// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub mod adapter;
mod language;
pub mod theme;

pub use language::Language;
'@ | Set-Content -LiteralPath (Join-Path $source.FullName 'lib.rs') -Encoding utf8NoBOM

$dependencies = Get-Content -LiteralPath (Join-Path $repository 'Cargo.toml') |
    Where-Object { $_ -match '^(egui|egui_kittest|tiny-skia|sys-locale)\s*=' }
$manifest = Join-Path $probe 'Cargo.toml'
@(
    '[package]'
    'name = "p4kx-profile-check"'
    'version = "0.0.0"'
    'edition = "2024"'
    'publish = false'
    '[lib]'
    'test = false'
    'doctest = false'
    '[[test]]'
    'name = "profiles"'
    "path = $(ConvertTo-Json -InputObject $test -Compress)"
    '[dependencies]'
    $dependencies
    "flieder-egui = { path = $(ConvertTo-Json -InputObject $package -Compress), features = [`"fluent`"] }"
) | Set-Content -LiteralPath $manifest -Encoding utf8NoBOM

Push-Location -LiteralPath $repository
try {
    cargo test --offline --manifest-path $manifest --test profiles
    if ($LASTEXITCODE -ne 0) { throw 'Local profile checks failed.' }
    cargo clippy --offline --locked --manifest-path $manifest --test profiles -- -D warnings -D clippy::pedantic -D clippy::nursery
    if ($LASTEXITCODE -ne 0) { throw 'Profile fixture linting failed.' }
}
finally {
    Pop-Location
}
