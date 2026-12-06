# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

<#
.SYNOPSIS
Binds a manual probe to its exact workflow, job prefix and source inventory.
#>
function Get-P4kxMsiProbeRoute {
    param([Parameter(Mandatory)][ValidateSet('literal','chain')][string]$Experiment)
    if ($env:P4KX_MSI_PROBE_RELEASE_CONTROL -cnotin @('true','false')) { throw 'Missing manual probe route.' }
    $chain = $Experiment -ceq 'chain'
    $probe = if ($chain) { '.github/workflows/msi-feedback-chain-probe.yml' } else { '.github/workflows/msi-feedback-probe.yml' }
    $prefix = if ($chain) { 'MSI feedback chain' } else { 'MSI feedback fuse' }
    $path = $probe
    $sources = @($probe, '.github/scripts/msi-feedback-route.ps1', '.github/scripts/verify-msi-feedback-run.ps1',
        '.github/scripts/platform-contract.ps1', '.config/platforms.json')
    if ($env:P4KX_MSI_PROBE_RELEASE_CONTROL -ceq 'true') {
        $path = '.github/workflows/release.yml'
        $sources += $path
        $caller = if ($chain) { 'Intentional Windows chain timeout' } else { 'Intentional Windows fuse timeout' }
        $prefix = "$caller / $prefix"
    }
    return @{path=$path; prefix=$prefix; sources=$sources}
}

<#
.SYNOPSIS
Requires a unique completed probe from the dispatched workflow and current attempt.
#>
function Get-P4kxMsiProbeJob {
    param($Route, $Run, $Jobs, [string]$Target, [string]$Mode)
    if ($Run.event -cne 'workflow_dispatch' -or $Run.path -cne $Route.path) { throw 'Unexpected manual probe workflow.' }
    $name = "$($Route.prefix) ($Target, $Mode)"
    $matching = @($Jobs | Where-Object { $_.name -ceq $name })
    if ($matching.Count -ne 1) { throw 'Missing or duplicate actual native probe job.' }
    $job = $matching[0]
    if ($job.status -cne 'completed' -or $job.run_id -ne $Run.id -or $job.run_attempt -ne $Run.run_attempt) {
        throw 'Actual probe job is unfinished or from another run or attempt.'
    }
    return $job
}

<#
.SYNOPSIS
Hashes the called workflow, its optional Release caller and the experiment sources.
#>
function Get-P4kxMsiProbeSources {
    param([string]$Experiment, [string[]]$Scripts)
    $repository = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
    $route = Get-P4kxMsiProbeRoute $Experiment
    foreach ($relative in ($route.sources + $Scripts)) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $repository $relative) -Algorithm SHA256).Hash.ToLowerInvariant()
        @{name=$relative; sha256=$hash}
    }
}

function Get-P4kxLiteralMsiProbeSources {
    Get-P4kxMsiProbeSources literal @(
        '.github/scripts/invoke-msi-feedback-probe.ps1', '.github/scripts/msi-feedback-probe-artifact.ps1',
        '.github/scripts/msi-diagnostic-phase.ps1', '.github/scripts/msi-diagnostic-utf8.ps1',
        '.github/scripts/evidence-scalars.ps1',
        '.github/scripts/msi-observer-progress.ps1'
    )
}

function Assert-P4kxMsiProbeSources {
    param($Actual, $Expected)
    if ($Actual.Count -ne $Expected.Count) { throw 'Probe source inventory differs.' }
    foreach ($source in $Expected) {
        $matching = @($Actual | Where-Object { $_.name -ceq $source.name })
        if ($matching.Count -ne 1 -or $matching[0].sha256 -cne $source.sha256) { throw 'Probe original source hash differs.' }
    }
}
