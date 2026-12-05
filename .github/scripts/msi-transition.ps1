# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

. (Join-Path $PSScriptRoot 'msi-installed-state.ps1')
. (Join-Path $PSScriptRoot 'msi-diagnostic-phase.ps1')
. (Join-Path $PSScriptRoot 'windows-package-inputs.ps1')

<#
.SYNOPSIS
Requires the exact native or comparison bundle used for this installation.
#>
function Read-P4kxMsiProducer {
    param($Platform, [string]$Msi, [string]$NextMsi)
    $target = $Platform.target
    $bundle = Join-Path $env:P4KX_WINDOWS_INPUTS "windows-build-$target"
    $name = Get-P4kxAssetName $target $env:VERSION 'msi'
    $expected = Join-Path $bundle "package/$name"
    if (![string]::Equals([IO.Path]::GetFullPath($Msi), [IO.Path]::GetFullPath($expected), [StringComparison]::OrdinalIgnoreCase) -or
        ($NextMsi -and ![string]::Equals([IO.Path]::GetFullPath($NextMsi), [IO.Path]::GetFullPath((Join-Path $bundle 'validation/next.msi')), [StringComparison]::OrdinalIgnoreCase))) {
        throw 'The MSI invocation differs from the admitted native bundle.'
    }
    if (!$env:MSI_COMPARISON_LEG) {
        return Read-P4kxWindowsProducer $bundle $target $env:VERSION
    }
    if ($env:MSI_COMPARISON_LEG -cnotin 'observed','synchronous' -or !$env:MSI_COMPARISON_SOURCE_RUN) {
        throw 'Invalid MSI comparison identity.'
    }
    $producer = Read-P4kxWindowsProducer $bundle $target $env:VERSION $env:MSI_COMPARISON_SOURCE_RUN
    $path = Join-Path $env:P4KX_PACKAGE_TASK 'comparison-inputs.json'
    $admission = Get-Content -Raw -LiteralPath $path | ConvertFrom-Json -AsHashtable
    $expectedIdentity = @{
        run=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT; revision=$env:GITHUB_SHA
        leg=$env:MSI_COMPARISON_LEG; producer_run=$env:MSI_COMPARISON_SOURCE_RUN; target=$env:P4KX_TARGET
    }
    foreach ($key in $expectedIdentity.Keys) {
        if (![object]::Equals($admission[$key], $expectedIdentity[$key])) { throw "MSI comparison differs at $key." }
    }
    if (![object]::Equals($admission.manifests[$target], $producer.manifest)) { throw 'Comparison bundle changed.' }
    return $producer
}

function Read-P4kxTransitionState($Journal, [string]$Name, [hashtable]$Capture, $Reference) {
    $token = Start-P4kxMsiPhase $Journal $Name
    try {
        if ($null -eq $Journal.aclIndex) { $Journal.aclIndex = @{} }
        $state = Get-P4kxMsiInstalledState @Capture -AclIndex $Journal.aclIndex
        if ($state.target -cne $Capture.Platform.target) { throw 'Captured installation belongs to another platform.' }
        if ($Reference) {
            try { Assert-P4kxMatchingMsiInstalledState $state $Reference }
            catch {
                foreach ($detail in Get-P4kxMsiAclChanges $Journal.aclIndex $Reference $state) {
                    [Console]::Error.WriteLine($detail)
                }
                throw
            }
        }
    } catch {
        Stop-P4kxMsiPhase $Journal $token -Failure $_.Exception
        throw
    }
    Stop-P4kxMsiPhase $Journal $token
    return $state
}

<#
.SYNOPSIS
Checks the installed state against the first observation for that CPU before recording the transition.
#>
function Add-P4kxMsiTransition {
    param($Journal, $Records, [string]$Phase, [hashtable]$Capture, [scriptblock]$Exercise)
    $reference = $Records | Where-Object { $_.state.target -ceq $Capture.Platform.target } | Select-Object -First 1
    $baseline = if ($reference) { $reference.state }
    $state = Read-P4kxTransitionState $Journal "state/$Phase/check" $Capture $baseline
    $entry = [ordered]@{phase=$Phase; state=$state; runtime='state-only'; runtime_sha256=$null}
    if ($Exercise) {
        $results = @(& $Exercise $Phase)
        if ($results.Count -ne 1) { throw 'Expected exactly one MSI runtime result.' }
        $result = $results[0]
        Assert-P4kxMsiFields $result @('runtime','runtime_sha256')
        if ($result.runtime -isnot [string] -or $result.runtime -cnotin 'cli-mcp-gui','cli-mcp') {
            throw 'Invalid MSI runtime mode.'
        }
        Assert-P4kxMsiStateDigest $result.runtime_sha256
        $null = Read-P4kxTransitionState $Journal "state/$Phase/after-runtime" $Capture $state
        $entry.runtime = $result.runtime
        $entry.runtime_sha256 = $result.runtime_sha256
    }
    $Records.Add($entry)
}
