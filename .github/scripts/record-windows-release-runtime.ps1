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
$platform = Get-P4kxPlatform -Target $Target
Assert-P4kxNativeHost -Platform $platform
$installer = Get-Content -LiteralPath $InstallerResult -Raw | ConvertFrom-Json
if ($installer.target -cne $Target -or $installer.lifecycle -cne 'success' -or
    $installer.rollback -cne 'success' -or $installer.repair -cne 'success' -or -not $installer.profile_preserved) { throw 'Installer lifecycle verification did not succeed.' }
$metadata = Get-Content -LiteralPath $BuildMetadata -Raw | ConvertFrom-Json
$portable = Get-Content -LiteralPath $PortableResult -Raw | ConvertFrom-Json
$packages = @(
    $portable,
    (Get-Content -LiteralPath $InstalledResult -Raw | ConvertFrom-Json)
)
foreach ($package in $packages) {
    $name = Get-P4kxAssetName -Target $Target -Version $Version -Package $package.package
    $package | Add-Member -NotePropertyName archive_sha256 -NotePropertyValue (Get-FileHash -LiteralPath (Join-Path $AssetDirectory $name) -Algorithm SHA256).Hash.ToLowerInvariant()
}
$portableProof = Join-Path (Split-Path -Parent $PortableResult) 'portable-proof.json'
$invocation = Join-Path $env:P4KX_PACKAGE_TASK 'msi-invocation.json'
$product = & (Join-Path $PSScriptRoot 'msi-foreground.ps1') -Invocation $invocation -ExpectedProofSha256 $InstallerProofSha256
if ($product.scenario -cne 'Product' -or $installer.scenario -cne 'Product' -or
    $installer.path_contract.attempt -cne $product.attempt -or $installer.path_contract.run -cne $product.run -or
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
    portable = Get-Content -LiteralPath $portableProof -Raw | ConvertFrom-Json -DateKind String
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
