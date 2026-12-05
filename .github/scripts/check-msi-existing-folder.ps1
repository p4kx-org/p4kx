# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

$ErrorActionPreference = 'Stop'
if (!$IsWindows -or $env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -cne 'github-hosted') {
    throw 'The existing-folder installation check requires a disposable Windows runner.'
}
. (Join-Path $PSScriptRoot 'windows-package-inputs.ps1')
. (Join-Path $PSScriptRoot 'msi-existing-folder.ps1')
. (Join-Path $PSScriptRoot 'windows-portable-proof.ps1')

$platform = Get-P4kxPlatform -Target $env:P4KX_TARGET
Assert-P4kxNativeHost $platform
$admitted = Confirm-P4kxWindowsPackageInputs $env:P4KX_WINDOWS_INPUTS $env:VERSION
$base = Join-Path $env:P4KX_WINDOWS_INPUTS "windows-build-$env:P4KX_TARGET"
$name = Get-P4kxAssetName -Target $env:P4KX_TARGET -Version $env:VERSION -Package msi
$msi = Resolve-P4kxMsiInput "$base/package/$name"
$nextMsi = Resolve-P4kxMsiInput "$base/validation/next.msi"
$current = Get-P4kxMsiMetadata $msi
$next = Get-P4kxMsiMetadata $nextMsi
$upgrade = ([xml](Get-Content -Raw crates/p4kx-gui/wix/main.wxs)).Wix.Package.UpgradeCode
Assert-P4kxMsiMetadata $current $platform $env:MSI_VERSION $upgrade
Assert-P4kxMsiMetadata $next $platform $env:NEXT_MSI_VERSION $upgrade
$logs = New-Item -ItemType Directory -Path (Join-Path $env:P4KX_PACKAGE_TASK 'existing-folder-private')
$folder = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs/P4KX'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'P4KX.lnk'
$report = Join-Path $env:P4KX_PACKAGE_TASK 'portable-check/existing-folder.log'
try {
    $stages = @(Invoke-P4kxExistingFolderChecks $msi $current $nextMsi $next $folder $shortcut $logs.FullName $report)
} catch {
    $source = [IO.Path]::GetFileName($_.InvocationInfo.ScriptName)
    $failure = "MSI existing folder check failed in $source at line $($_.InvocationInfo.ScriptLineNumber) ($($_.Exception.GetType().Name))."
    Add-Content -LiteralPath $report -Value $failure
    throw $failure
}
$folderProof = [ordered]@{
    target=$platform.target; revision=$env:GITHUB_SHA; run=$env:GITHUB_RUN_ID
    attempt=$env:GITHUB_RUN_ATTEMPT; manifests=$admitted; stages=$stages
}
$digests = Confirm-P4kxWindowsPackageInputs $env:P4KX_WINDOWS_INPUTS $env:VERSION
New-P4kxWindowsPortableProof -Directory "$env:P4KX_PACKAGE_TASK/receipt" -Digests $digests `
    -Target $platform.target -Version $env:VERSION -ExistingFolder $folderProof `
    -Result "$env:P4KX_PACKAGE_TASK/portable-check/smoke/runtime.json"
