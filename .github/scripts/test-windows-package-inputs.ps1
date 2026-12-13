# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-comparison-inputs.ps1')
. (Join-Path $PSScriptRoot 'windows-package-input-fixtures.ps1')

function Assert-InputRefused([scriptblock]$Operation, [string]$Case) {
    try { & $Operation | Out-Null } catch { return }
    throw "Accepted invalid Windows package inputs for $Case."
}

$root = (New-Item -ItemType Directory -Path $Directory).FullName
$download = (New-Item -ItemType Directory -Path (Join-Path $root 'download')).FullName
$version = '0.5.0'
$targets = 'x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc'
$saved = @($env:GITHUB_SHA, $env:GITHUB_RUN_ID, $env:GITHUB_RUN_ATTEMPT)
try {
    $env:GITHUB_SHA = 'a' * 40
    $env:GITHUB_RUN_ID = '123'
    $env:GITHUB_RUN_ATTEMPT = '1'
    foreach ($target in $targets) {
        $task = Join-Path $root $target
        $paths = @(New-P4kxSyntheticWindowsInputs (Join-Path $task 'native-inputs') $target $version -HelperRoot $task)
        [IO.File]::WriteAllText((Join-Path $task 'msi-helper/scratch.txt'), 'exclude')
        New-P4kxWindowsPackageBundle $task $target $version
        $bundle = Join-Path $download "windows-build-$target"
        Copy-Item -LiteralPath (Join-Path $task 'native-inputs') -Destination $bundle -Recurse
        $files = @(Get-ChildItem -LiteralPath $bundle -Recurse -File)
        if ($files.Count -ne $paths.Count + 1) { throw 'Unexpected native bundle contents.' }
        if ($target -ceq $targets[0]) {
            Assert-InputRefused { Confirm-P4kxWindowsPackageInputs $download $version } 'missing other CPU'
            $env:GITHUB_RUN_ATTEMPT = '2'
        }
    }
    $digests = Confirm-P4kxWindowsPackageInputs $download $version
    $env:GITHUB_RUN_ATTEMPT = '3'
    $retry = Confirm-P4kxWindowsPackageInputs $download $version
    foreach ($target in $targets) {
        if ($digests[$target] -cnotmatch '^[0-9a-f]{64}\z' -or $digests[$target] -cne $retry[$target]) {
            throw 'A retry must preserve both native producer digests across mixed attempts.'
        }
    }
    $target = $targets[1]
    $bundle = Join-Path $download "windows-build-$target"
    $manifest = Join-Path $bundle 'windows-package-inputs.json'
    $savedManifest = [IO.File]::ReadAllText($manifest)
    $invalid = @{run='456'; attempt='4'; target=$targets[0]; revision=('b'*40); version='0.4.2'; role='native-msi-comparison-inputs'}
    foreach ($field in $invalid.Keys) {
        $record = $savedManifest | ConvertFrom-Json -AsHashtable
        $record[$field] = $invalid[$field]
        [IO.File]::WriteAllText($manifest, ($record | ConvertTo-Json -Depth 4))
        Assert-InputRefused { Confirm-P4kxWindowsInputInventory $bundle $target $version } $field
    }
    [IO.File]::WriteAllText($manifest, $savedManifest)
    $fixture = Join-Path $bundle 'comparison/p4kx-msi-registry-fixture.exe'
    [IO.File]::AppendAllText($fixture, 'changed')
    Assert-InputRefused { Confirm-P4kxWindowsPackageInputs $download $version } 'changed other CPU fixture'
    [IO.File]::WriteAllText($fixture, 'comparison/p4kx-msi-registry-fixture.exe')
    $extra = Join-Path $bundle 'comparison/P4K-Extractor-0.2.0-x86_64.msi'
    [IO.File]::WriteAllText($extra, 'wrong CPU')
    Assert-InputRefused { Write-P4kxWindowsInputInventory $bundle $target $version } 'AMD64 predecessor on ARM64'
    [IO.File]::Delete($extra)
    $env:GITHUB_RUN_ID = '456'
    $env:GITHUB_RUN_ATTEMPT = '1'
    $digest = Confirm-P4kxWindowsInputInventory $bundle $target $version -Run '123' -LatestAttempt '3'
    if ($digest -cne $digests[$target]) { throw 'Manual dispatch must reuse the exact originating bundle.' }
    Write-P4kxMsiComparisonInventory $bundle $target '123' $version
    Confirm-P4kxMsiComparisonInventory $bundle $target '123' $version | Out-Null
    Assert-InputRefused { Confirm-P4kxWindowsInputInventory $bundle $target $version -Run '123' -LatestAttempt '3' } 'comparison as normal'
    [IO.File]::AppendAllText($manifest, ' ')
    Assert-InputRefused { Confirm-P4kxMsiComparisonInventory $bundle $target '123' $version } 'changed underlying producer manifest'
    Write-Output 'PASS native package staging, same-run retries, cross-CPU validation and comparison isolation.'
} finally {
    $env:GITHUB_SHA = $saved[0]
    $env:GITHUB_RUN_ID = $saved[1]
    $env:GITHUB_RUN_ATTEMPT = $saved[2]
}
