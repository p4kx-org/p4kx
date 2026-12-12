# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

param([string]$Directory, $Platform)
$ErrorActionPreference = 'Stop'
$prepare = Join-Path $PSScriptRoot 'new-windows-desktop-receipt.ps1'
$inputPaths = @{
    RuntimePath = Join-Path $Directory 'candidate.json'
    GuiPath = Join-Path $Directory 'p4kx-gui.exe'
}
$release = @{ Version = '0.5.0'; Revision = ('1' * 40); ReleaseRunId = '1234' }
$runtime = @{
    scope = 'native-synthetic'; target = $Platform.target
    version = $release.Version; revision = $release.Revision
    workflow_run = "https://github.com/p4kx-org/p4kx/actions/runs/$($release.ReleaseRunId)"
    workflow_attempt = '2'
}
foreach ($kind in $Platform.packages) {
    $name = Get-P4kxAssetName -Target $Platform.target -Version $release.Version -Package $kind
    $inputPaths.PackagePath = Join-Path $Directory $name
    Set-Content -LiteralPath $inputPaths.GuiPath -Value 'synthetic GUI'
    Set-Content -LiteralPath $inputPaths.PackagePath -Value $kind
    $runtime.package_smokes = @(@{
        package = $kind; target = $Platform.target
        archive_sha256 = (Get-FileHash $inputPaths.PackagePath).Hash.ToLowerInvariant()
        binaries = @(@{
            name = 'p4kx-gui'; machine = Get-P4kxNativeMachine $Platform
            sha256 = (Get-FileHash $inputPaths.GuiPath).Hash.ToLowerInvariant()
        })
    })
    $runtime | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $inputPaths.RuntimePath
    $json = & $prepare @inputPaths @release
    $records = ConvertFrom-P4kxEvidenceJson $json -PreserveDates
    if ($records -isnot [array] -or $records.Count -ne 1 -or $records[0].tested_on) {
        throw 'A draft must be one undated observation in an array.'
    }
    $record = $records[0]
    Assert-P4kxWindowsDesktopRecord $record $runtime $Platform
    foreach ($key in (@(Get-P4kxWindowsDesktopRequiredChecks) + 'hardware_gpu')) {
        $check = $record.checks.$key
        if ($check.outcome -cne 'not_checked' -or $check.observation -cne '') {
            throw "Draft must leave $key unverified."
        }
    }
    $verify = { Assert-P4kxWindowsDesktopEvidence @release -Runtime $runtime -Platform $Platform -Records $records }
    Assert-Rejected $verify 'host field'
    foreach ($field in $record.host.PSObject.Properties) {
        if (!$field.Value) { $field.Value = 'synthetic host' }
    }
    $record.tested_on = '2026-11-16'
    foreach ($check in $record.checks.PSObject.Properties.Value) {
        $check.observation = 'synthetic outcome'
        $check.outcome = 'success'
    }
    $record.checks.file_dialogs.expected_sha256 = 'c' * 64
    $record.checks.file_dialogs.observed_sha256 = 'c' * 64
    & $verify
    Add-Content -LiteralPath $inputPaths.GuiPath -Value 'changed'
    Assert-Rejected { & $prepare @inputPaths @release } 'GUI machine or SHA-256'
    Add-Content -LiteralPath $inputPaths.PackagePath -Value 'changed'
    Assert-Rejected { & $prepare @inputPaths @release } 'package filename, target or SHA-256'
}
