# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

#Requires -Version 7.5
<#
.SYNOPSIS
Prepare an unverified Windows desktop receipt from the candidate and the local files to test.
#>
param(
    [Parameter(Mandatory)][string]$RuntimePath,
    [Parameter(Mandatory)][string]$PackagePath,
    [Parameter(Mandatory)][string]$GuiPath,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Revision,
    [Parameter(Mandatory)][string]$ReleaseRunId
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-desktop-device-evidence-intake.ps1')

$platform = Get-P4kxWindowsDesktopIntakeTarget
$runtime = Read-P4kxEvidenceObject $RuntimePath -PreserveDates
Assert-P4kxWindowsDesktopCandidate $runtime $platform $Version $Revision $ReleaseRunId
$filename = (Get-Item -LiteralPath $PackagePath).Name
$kinds = @($platform.packages | Where-Object {
    (Get-P4kxAssetName -Target $platform.target -Version $Version -Package $_) -ceq $filename
})
if ($kinds.Count -ne 1) { throw 'Select the candidate MSI or portable ZIP with its published filename.' }

$checks = [ordered]@{}
foreach ($name in (@(Get-P4kxWindowsDesktopRequiredChecks) + 'hardware_gpu')) {
    $checks[$name] = [ordered]@{ outcome = 'not_checked'; observation = '' }
}
$checks.file_dialogs.expected_sha256 = ''
$checks.file_dialogs.observed_sha256 = ''
$checks.no_audio_device.test = Get-P4kxWindowsMissingAudioTest

$record = [pscustomobject][ordered]@{
    schema = 1
    scope = 'native-device'
    target = $platform.target
    version = $Version
    revision = $Revision
    workflow_run = $runtime.workflow_run
    workflow_attempt = $runtime.workflow_attempt
    package = $kinds[0]
    package_filename = $filename
    archive_sha256 = (Get-FileHash -LiteralPath $PackagePath -Algorithm SHA256).Hash.ToLowerInvariant()
    gui_sha256 = (Get-FileHash -LiteralPath $GuiPath -Algorithm SHA256).Hash.ToLowerInvariant()
    fixture_revision = $Revision
    tested_on = ''
    host = [ordered]@{
        os = $platform.os
        architecture = $platform.arch
        os_version = ''
        os_build_or_kernel = ''
        desktop_session = ''
        gpu = ''
        gpu_driver = ''
        audio_backend = ''
    }
    checks = $checks
}
Assert-P4kxWindowsDesktopRecord $record $runtime $platform
ConvertTo-Json -InputObject @($record) -Depth 5
