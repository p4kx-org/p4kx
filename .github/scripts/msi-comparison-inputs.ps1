# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'windows-package-inputs.ps1')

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
Seals manual comparison inputs for both callers in this dispatch.
#>
function Write-P4kxMsiComparisonInventory {
    param([string]$Directory, [string]$Target, [string]$SourceRun, [string]$Version)
    if (!$SourceRun) { throw 'A comparison requires a producer run.' }
    Write-P4kxWindowsInputInventory -Directory $Directory -Target $Target -Version $Version -ComparisonSource $SourceRun
}

<#
.SYNOPSIS
Returns the digest of the sealed manual comparison after checking the producer and dispatch.
#>
function Confirm-P4kxMsiComparisonInventory {
    param([string]$Directory, [string]$Target, [string]$SourceRun, [string]$Version,
        [string]$Run=$env:GITHUB_RUN_ID, [string]$LatestAttempt=$env:GITHUB_RUN_ATTEMPT)
    if (!$SourceRun) { throw 'A comparison requires a producer run.' }
    Confirm-P4kxWindowsInputInventory -Directory $Directory -Target $Target -Version $Version -ComparisonSource $SourceRun `
        -Run $Run -LatestAttempt $LatestAttempt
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
