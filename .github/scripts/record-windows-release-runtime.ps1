param(
    [Parameter(Mandatory)][string]$Target,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$AssetDirectory,
    [Parameter(Mandatory)][string]$PortableResult,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-f]{64}$')][string]$InstallerProofSha256,
    [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{64}$')][string]$PathProofSha256,
    [Parameter(Mandatory)][ValidatePattern('^[1-9][0-9]+$')][string]$PathArtifactId,
    [Parameter(Mandatory)][ValidatePattern('^[1-9][0-9]+$')][string]$ProductArtifactId,
    [Parameter(Mandatory)][string]$InstalledResult,
    [Parameter(Mandatory)][string]$InstallerResult,
    [Parameter(Mandatory)][string]$BuildMetadata,
    [Parameter(Mandatory)][string]$OutputPath
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'package-release-evidence.ps1')
. (Join-Path $PSScriptRoot 'msi-path-handoff.ps1')
. (Join-Path $PSScriptRoot 'msi-runtime-evidence.ps1')
. (Join-Path $PSScriptRoot 'windows-portable-proof.ps1')
$platform = Get-P4kxPlatform -Target $Target
Assert-P4kxNativeHost -Platform $platform
$installer = Read-P4kxEvidenceObject $InstallerResult
if (![object]::Equals($installer.target, $Target) -or ![object]::Equals($installer.scenario, 'Product') -or
    ![object]::Equals($installer.lifecycle, 'success') -or ![object]::Equals($installer.rollback, 'success') -or
    ![object]::Equals($installer.repair, 'success') -or ![object]::Equals($installer.profile_preserved, $true) -or
    !(Test-P4kxEvidenceObject $installer.path_contract)) {
    throw 'Installer lifecycle verification did not succeed.'
}
$metadata = Read-P4kxEvidenceObject $BuildMetadata
$portable = Read-P4kxEvidenceObject $PortableResult
$packages = @($portable, (Read-P4kxEvidenceObject $InstalledResult))
$portableProof = Join-Path (Split-Path -Parent $PortableResult) 'portable-proof.json'
$envelope = Read-P4kxWindowsPortableEnvelope $portableProof
foreach ($package in $packages) {
    $name = Get-P4kxAssetName -Target $Target -Version $Version -Package $package.package
    $package | Add-Member -NotePropertyName archive_sha256 -NotePropertyValue (Get-FileHash -LiteralPath (Join-Path $AssetDirectory $name) -Algorithm SHA256).Hash.ToLowerInvariant()
}
$invocation = Join-Path $env:P4KX_PACKAGE_TASK 'msi-invocation.json'
$product = & (Join-Path $PSScriptRoot 'msi-foreground.ps1') -Invocation $invocation -ExpectedProofSha256 $InstallerProofSha256
if (![object]::Equals($product.scenario, 'Product') -or
    ![object]::Equals($installer.path_contract.attempt, $product.attempt) -or
    ![object]::Equals($installer.path_contract.run, $product.run) -or
    (Get-P4kxForegroundDigest $InstalledResult) -cne $product.sha256['installed/runtime.json'] -or
    (Get-P4kxForegroundDigest $InstallerResult) -cne $product.sha256['installer.json']) {
    throw 'Installed package evidence differs from the verified product return.'
}
$pathReport = Read-P4kxPathHandoff -Directory (Join-Path $env:P4KX_PACKAGE_TASK 'path-handoff') -ExpectedDigest $PathProofSha256 -CurrentInvocation $invocation -PortableProof $portableProof
$msi = Get-P4kxAssetName -Target $Target -Version $Version -Package msi
$installer.path_contract = Join-P4kxMsiPathVerification $installer.path_contract $pathReport $platform $env:GITHUB_SHA (Get-P4kxForegroundDigest (Join-Path $AssetDirectory $msi))
Assert-P4kxMsiRuntimeResults (Split-Path -Parent $InstallerResult) $installer.installed_states $platform $metadata.binaries
$packages[1].PSObject.Properties.Remove('msi_phase')
$installer.PSObject.Properties.Remove('scenario')
$metadata | Add-Member -NotePropertyName windows_verification -NotePropertyValue ([ordered]@{
    portable = $envelope
    portable_proof_sha256 = (Get-FileHash -LiteralPath $portableProof -Algorithm SHA256).Hash.ToLowerInvariant()
    installer_proof_sha256 = $InstallerProofSha256
    path_proof_sha256 = $PathProofSha256
    path_artifact_id = $PathArtifactId
    product_artifact_id = $ProductArtifactId
})
$metadata | Add-Member -NotePropertyName package_smokes -NotePropertyValue $packages
$metadata | Add-Member -NotePropertyName installer -NotePropertyValue $installer
$metadata | Add-Member -NotePropertyName os_version -NotePropertyValue ([Environment]::OSVersion.VersionString)
Assert-P4kxPackageRuntime $metadata $platform $AssetDirectory $Version
$checks = [ordered]@{}
foreach ($name in Get-P4kxPackagedApplicationChecks) {
    $checks[$name] = $portable.runtime.$name
}
$checks.software_adapter = $env:SOFTWARE_ADAPTER_OUTCOME
& (Join-Path $PSScriptRoot 'record-native-runtime.ps1') -Target $Target -PackageMetadata $metadata -SmokeOutcomes $checks -OutputPath $OutputPath
