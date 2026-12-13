# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([string]$Directory, $Macos, [string]$CurrentVersion)
$ErrorActionPreference = 'Stop'

$pins = & (Join-Path $PSScriptRoot 'check-build-tools.ps1')
$compiler = ($pins | Where-Object { $_.StartsWith('rust-version=') }).Substring('rust-version='.Length)
$nextest = ($pins | Where-Object { $_.StartsWith('nextest-version=') }).Substring('nextest-version='.Length)
$runtimePath = Join-Path $Directory 'runtime.json'
$windows = Get-P4kxWindowsDesktopIntakeTarget
$stamp = '2026-11-01T00:00:00.0000000+00:00'
foreach ($system in @($windows, $Macos)) {
    $fixture = New-P4kxTestEvidence $system '0.5.0' $env:GITHUB_SHA $compiler $nextest
    $fixture | Add-Member -NotePropertyName image_version -NotePropertyValue $stamp
    $fixture | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $runtimePath
    $verified = Read-P4kxIntakeRuntime $runtimePath '0.5.0' '1' $system
    if (![object]::Equals($verified.image_version, $stamp)) { throw 'Intake must preserve runtime string values.' }
    if ($verified.target -cne $system.target) { throw 'The native runtime object must retain its target.' }
    Assert-Rejected { Read-P4kxIntakeRuntime $runtimePath '0.5.0' '2' $system } 'another workflow run'
    ConvertTo-Json -InputObject @($fixture) -Depth 10 | Set-Content -LiteralPath $runtimePath
    Assert-Rejected { Read-P4kxIntakeRuntime $runtimePath '0.5.0' '1' $system } 'Expected an evidence object'
    $fixture.workflow_run = @($fixture.workflow_run)
    $fixture | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $runtimePath
    Assert-Rejected { Read-P4kxIntakeRuntime $runtimePath '0.5.0' '1' $system } 'no valid owning repository CI run'
}

& (Join-Path $PSScriptRoot 'test-windows-desktop-receipt-draft.ps1') $Directory $windows

$env:GITHUB_EVENT_PATH = Join-Path $Directory 'dispatch.json'
$inputs = @{
    'windows-desktop-device-evidence' = ConvertTo-Json -InputObject @(@{ target = $windows.target; observation = $stamp })
    'macos-device-evidence' = '[]'
}
$event = @{ inputs = $inputs }
$event | ConvertTo-Json | Set-Content -LiteralPath $env:GITHUB_EVENT_PATH
$received = Read-P4kxWindowsDesktopIntakeRecords
if ($received.Records -isnot [array] -or $received.Records.Count -ne 1 -or
    ![object]::Equals($received.Records[0].observation, $stamp) -or
    $received.Json -cne $inputs.'windows-desktop-device-evidence') {
    throw 'A single Windows receipt must retain its array shape and original JSON.'
}
$macosReceipt = { Save-P4kxIntakeReceipt $Directory @{} $Macos $CurrentVersion ('b' * 64) }
Assert-Rejected $macosReceipt 'distinct minimum and current'
foreach ($properties in @(
    '"outcome":"success","outcome":"success"',
    '"outcome":"failed","out\u0063ome":"success"'
)) {
    $json = '[{"target":"' + $windows.target + '","checks":{"viewer":{' + $properties + '}}}]'
    $ambiguous = @{
        'windows-desktop-device-evidence' = $json
        'macos-device-evidence' = $json
    }
    @{ inputs = $ambiguous } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $env:GITHUB_EVENT_PATH
    Assert-Rejected { Read-P4kxWindowsDesktopIntakeRecords } 'Invalid or duplicate JSON properties in windows-desktop-device-evidence'
    Assert-Rejected $macosReceipt 'Invalid or duplicate JSON properties in macos-device-evidence'
}
ConvertTo-Json -InputObject @($event) -Depth 5 | Set-Content -LiteralPath $env:GITHUB_EVENT_PATH
Assert-Rejected { Read-P4kxWindowsDesktopIntakeRecords } 'Expected an evidence object'
Assert-Rejected $macosReceipt 'Expected an evidence object'
@{ inputs = @($inputs) } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $env:GITHUB_EVENT_PATH
Assert-Rejected { Read-P4kxWindowsDesktopIntakeRecords } 'dispatch inputs must be an object'
Assert-Rejected $macosReceipt 'dispatch inputs must be an object'
