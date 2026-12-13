# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'msi-foreground-evidence.ps1')
. (Join-Path $PSScriptRoot 'msi-path-verification.ps1')

<#
.SYNOPSIS
Replays a completed PATH worker using the current job's trusted package paths.
#>
function Read-P4kxPathHandoff {
    param([string]$Directory, [string]$ExpectedDigest, [string]$CurrentInvocation, [string]$PortableProof)
    $root = Join-Path $Directory 'installer-check'
    $path = Join-Path $root 'foreground-proof.json'
    if ($ExpectedDigest -cnotmatch '\A[a-f0-9]{64}\z' -or (Get-P4kxForegroundDigest $path) -cne $ExpectedDigest) {
        throw 'PATH handoff proof digest differs.'
    }
    $proof = Read-P4kxForegroundRecord $path
    if ($proof.scenario -cne 'Path' -or $proof.attempt -isnot [string] -or
        $proof.attempt -cnotmatch '\A[1-9][0-9]{0,8}\z' -or [long]$proof.attempt -gt [long]$env:GITHUB_RUN_ATTEMPT) {
        throw 'PATH handoff scenario or attempt differs.'
    }
    Assert-P4kxForegroundIdentity $proof 'native-msi-foreground' $proof.attempt
    $received = Join-Path $Directory 'receipt/portable-proof.json'
    if ((Get-P4kxForegroundDigest $received) -cne (Get-P4kxForegroundDigest $PortableProof)) {
        throw 'PATH and product jobs used different portable evidence.'
    }
    $original = Join-Path $Directory 'msi-invocation.json'
    $staged = Read-P4kxForegroundRecord $CurrentInvocation
    $prior = Read-P4kxForegroundRecord $original
    if ($staged.Scenario -cne 'Product' -or $prior.Scenario -cne 'Path') { throw 'Wrong MSI handoff roles.' }
    foreach ($key in 'Target','NextVersion','UpgradeCode','RegistryFixtureSha256') {
        if (!$staged[$key] -or $staged[$key] -cne $prior[$key]) { throw "PATH invocation differs at $key." }
    }
    $staged.Scenario = 'Path'
    $staged.OutputDirectory = $root
    $actual = Get-P4kxForegroundProof $original $staged $proof.parent_pid $proof.began_utc $proof.returned_utc -Attempt $proof.attempt -AdmissionDeadline $proof.deadline_utc
    if (($actual | ConvertTo-Json -Compress -Depth 5) -cne ($proof | ConvertTo-Json -Compress -Depth 5)) {
        throw 'Downloaded PATH evidence differs from its verified return.'
    }
    $installer = Get-Content -LiteralPath (Join-Path $root 'installer.json') -Raw | ConvertFrom-Json -NoEnumerate -DateKind String
    if ($installer -isnot [System.Management.Automation.PSCustomObject] -or
        ![object]::Equals($installer.target, $proof.target) -or ![object]::Equals($installer.scenario, 'Path') -or
        $installer.profile_preserved -isnot [bool] -or !$installer.profile_preserved -or
        ![object]::Equals($installer.path_contract.attempt, $proof.attempt) -or ![object]::Equals($installer.path_contract.run, $proof.run)) {
        throw 'PATH report has a different host attempt or incomplete profile evidence.'
    }
    if ($installer.path_contract.helper_sha256 -cne (Get-P4kxForegroundDigest $staged.HelperExecutable) -or
        $installer.path_contract.fixture_sha256 -cne (Get-P4kxForegroundDigest $staged.RegistryFixture)) {
        throw 'PATH helper or registry fixture differs from the admitted inputs.'
    }
    $platform = Get-P4kxPlatform -Target $proof.target
    Assert-P4kxMsiScenarioVerification $installer.path_contract Path $platform $proof.revision (Get-P4kxForegroundDigest $staged.Msi)
    return $installer.path_contract
}
