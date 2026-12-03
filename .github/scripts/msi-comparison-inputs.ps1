# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'platform-contract.ps1')

<#
.SYNOPSIS
Verifies the producer run against its repository, branch, revision and workflow identity.
#>
function Assert-P4kxMsiComparisonOrigin {
    param($Source, [string]$SourceRun, [string]$Repository, [string]$Branch, [string]$Revision)
    if ($SourceRun -cnotmatch '^[1-9][0-9]{0,17}\z' -or [string]$Source.id -cne $SourceRun -or
        $Source.repository.full_name -cne $Repository -or $Source.head_repository.full_name -cne $Repository -or
        $Source.head_sha -cne $Revision -or $Source.head_branch -cne $Branch -or
        $Source.path -cne '.github/workflows/release.yml' -or $Source.event -cne 'workflow_dispatch') {
        throw 'Reusing Windows packages requires a Release branch dispatch from this repository, branch and exact revision.'
    }
}

<#
.SYNOPSIS
Hashes every ordinary file in the bundle except the inventory itself.
#>
function Get-P4kxMsiComparisonInventory {
    param([string]$Directory)
    $root = (Get-Item -LiteralPath $Directory -ErrorAction Stop).FullName
    $manifestName = 'msi-comparison-inputs.json'
    $inventory = [Collections.Generic.SortedDictionary[string,string]]::new([StringComparer]::Ordinal)
    foreach ($entry in Get-ChildItem -LiteralPath $root -Force -Recurse) {
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Comparison input contains a link.' }
        if ($entry.PSIsContainer) { continue }
        $relative = [IO.Path]::GetRelativePath($root, $entry.FullName).Replace('\', '/')
        if ($relative -ceq $manifestName) { continue }
        $inventory.Add($relative, (Get-FileHash -LiteralPath $entry.FullName -Algorithm SHA256).Hash.ToLowerInvariant())
    }
    return ,$inventory
}

<#
.SYNOPSIS
Requires full native lifecycle inputs for the selected Windows CPU.
#>
function Assert-P4kxMsiComparisonFiles {
    param($Inventory, [string]$Target, [string]$Version)
    $platform = Get-P4kxPlatform -Target $Target
    $required = @('validation/build.json', 'validation/next.msi', 'fixture/hello.txt', 'fixture/native-smoke.p4k',
        'msi-helper/payload/p4kx-msi-path.exe', 'comparison/p4kx-msi-registry-fixture.exe')
    foreach ($kind in 'msi', 'portable-zip') {
        $required += 'package/' + (Get-P4kxAssetName -Target $Target -Version $Version -Package $kind)
    }
    if ($platform.arch -ceq 'amd64') { $required += 'comparison/P4K-Extractor-0.2.0-x86_64.msi' }
    foreach ($path in $required) {
        if (!$Inventory.ContainsKey($path)) { throw "Required native comparison input is missing: $path" }
    }
}

<#
.SYNOPSIS
Seals the native input files and their producing run identity for both comparison callers.
#>
function Write-P4kxMsiComparisonInventory {
    param([string]$Directory, [string]$Target, [string]$SourceRun, [string]$Version)
    $inventory = Get-P4kxMsiComparisonInventory $Directory
    Assert-P4kxMsiComparisonFiles $inventory $Target $Version
    $record = [ordered]@{
        schema=1; role='native-msi-comparison-inputs'; target=$Target; revision=$env:GITHUB_SHA
        run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; producer_run=$SourceRun; files=$inventory
    }
    $record | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Directory 'msi-comparison-inputs.json') -Encoding utf8NoBOM
}

<#
.SYNOPSIS
Returns the SHA-256 of a complete inventory after checking every file and run binding.
#>
function Confirm-P4kxMsiComparisonInventory {
    param([string]$Directory, [string]$Target, [string]$SourceRun, [string]$Version,
        [string]$Run=$env:GITHUB_RUN_ID, [string]$LatestAttempt=$env:GITHUB_RUN_ATTEMPT)
    $path = Join-Path $Directory 'msi-comparison-inputs.json'
    $record = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json -AsHashtable
    if ($record.schema -ne 1 -or $record.role -cne 'native-msi-comparison-inputs' -or
        $record.revision -cne $env:GITHUB_SHA -or $record.target -cne $Target -or
        $record.run -cne $Run -or $record.attempt -cnotmatch '^[1-9][0-9]{0,8}\z' -or
        $LatestAttempt -cnotmatch '^[1-9][0-9]{0,8}\z' -or [long]$record.attempt -gt [long]$LatestAttempt -or
        $record.producer_run -cne $SourceRun -or $record.files -isnot [Collections.IDictionary]) {
        throw 'Comparison input identity differs from the native job.'
    }
    $actual = Get-P4kxMsiComparisonInventory $Directory
    Assert-P4kxMsiComparisonFiles $actual $Target $Version
    if ($actual.Count -ne $record.files.Count -or $actual.Count -eq 0) { throw 'Comparison input file set differs.' }
    foreach ($entry in $actual.GetEnumerator()) {
        if ($record.files[$entry.Key] -cne $entry.Value) { throw ('Comparison input digest differs for ' + $entry.Key) }
    }
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

<#
.SYNOPSIS
Requires both baseline callers to have admitted this exact sealed CPU inventory before reordering.
#>
function Assert-P4kxMsiOrderBaseline {
    param([array]$Records, [string]$Run, [string]$Attempt, [string]$ProducerRun, [string]$Target, [string]$Digest)
    $targets = @((Get-P4kxPlatformContract).targets | Where-Object os -CEQ 'windows' | Select-Object -ExpandProperty target)
    if ($Records.Count -ne $targets.Count -or $Target -cnotin $targets -or $Digest -cnotmatch '^[0-9a-f]{64}\z') {
        throw 'The order comparison requires a complete synchronous baseline.'
    }
    $expected = @{
        run=$Run; attempt=$Attempt; producer_run=$ProducerRun; revision=$env:GITHUB_SHA
        leg='synchronous'; prelude_last=$false
    }
    foreach ($cpu in $targets) {
        $matchesForCpu = @($Records | Where-Object { [object]::Equals($_.target, $cpu) })
        if ($matchesForCpu.Count -ne 1) { throw "Expected one synchronous baseline admission for $cpu." }
        $record = $matchesForCpu[0]
        foreach ($field in $expected.Keys) {
            if (![object]::Equals($record[$field], $expected[$field])) {
                throw "The synchronous baseline for $cpu has a missing or mismatched $field."
            }
        }
        if ($record.manifests -isnot [Collections.IDictionary] -or $record.manifests.psbase.Count -ne $targets.Count -or
            ![object]::Equals($record.manifests[$Target], $Digest)) {
            throw "The synchronous baseline for $cpu does not admit this $Target inventory in the original order."
        }
        foreach ($name in $targets) {
            $hash = $record.manifests[$name]
            if ($hash -isnot [string] -or $hash -cnotmatch '^[0-9a-f]{64}\z') {
                throw "The synchronous baseline for $cpu lacks the $name inventory digest."
            }
        }
    }
}
