# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

. (Join-Path $PSScriptRoot 'msi-state-evidence.ps1')
. (Join-Path $PSScriptRoot 'native-application-binaries.ps1')

<#
.SYNOPSIS
Binds an executed MSI transition to its exact application checks and producer binaries.
#>
function Read-P4kxMsiRuntimeResult {
    param([string]$Directory, [string]$Phase, $Platform, [object[]]$Binaries)
    $scope = Get-P4kxMsiRuntimeScope $Phase
    if ($scope -ceq 'state-only') { throw 'This MSI transition has no runtime exercise.' }
    $path = Join-Path $Directory "$Phase/runtime.json"
    $file = Get-Item -LiteralPath $path -ErrorAction Stop
    if ($file -isnot [IO.FileInfo] -or $file.Length -gt 64KB -or
        ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Invalid MSI runtime record.'
    }
    $bytes = [IO.File]::ReadAllBytes($file.FullName)
    $record = [Text.UTF8Encoding]::new($false,$true).GetString($bytes) | ConvertFrom-Json -NoEnumerate -AsHashtable -Depth 8
    Assert-P4kxMsiFields $record @('target','package','msi_phase','binaries','runtime')
    if (![object]::Equals($record.target,$Platform.target) -or ![object]::Equals($record.package,'msi') -or
        ![object]::Equals($record.msi_phase,$Phase)) { throw 'MSI runtime identity differs.' }
    Assert-P4kxMatchingApplicationBinaries $record.binaries $Binaries $Platform
    $checks = @(Get-P4kxPackagedApplicationChecks)
    Assert-P4kxMsiFields $record.runtime $checks
    foreach ($check in $checks) {
        $expected = if ($check -ceq 'gui_frames' -and $scope -ceq 'cli-mcp') { 'not-run' } else { 'success' }
        if (![object]::Equals($record.runtime[$check],$expected)) { throw "Unexpected $check outcome for $Phase." }
    }
    return [ordered]@{
        runtime=$scope
        runtime_sha256=[Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData($bytes))
    }
}

<#
.SYNOPSIS
Replays every executed transition before the release record is assembled.
#>
function Assert-P4kxMsiRuntimeResults {
    param([string]$Directory, $Evidence, $Platform, [object[]]$Binaries)
    Assert-P4kxMsiStateEvidence $Evidence $Platform $Binaries
    foreach ($entry in $Evidence) {
        if ($entry.runtime -ceq 'state-only') { continue }
        $actual = Read-P4kxMsiRuntimeResult $Directory $entry.phase $Platform $Binaries
        if ($entry.runtime -cne $actual.runtime -or $entry.runtime_sha256 -cne $actual.runtime_sha256) {
            throw "MSI runtime receipt changed for $($entry.phase)."
        }
    }
}
