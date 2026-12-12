$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'platform-contract.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')
. (Join-Path $PSScriptRoot 'linux-package-evidence.ps1')
. (Join-Path $PSScriptRoot 'linux-package-lifecycle-evidence.ps1')
. (Join-Path $PSScriptRoot 'linux-runtime-host-evidence.ps1')
. (Join-Path $PSScriptRoot 'documents-portal-evidence.ps1')
. (Join-Path $PSScriptRoot 'msi-path-verification.ps1')
. (Join-Path $PSScriptRoot 'msi-state-evidence.ps1')
. (Join-Path $PSScriptRoot 'macos-release-evidence.ps1')
. (Join-Path $PSScriptRoot 'macos-hosted-package-evidence.ps1')

function Assert-P4kxExecutedPackageRuntime {
    param($Package, $Runtime, $Platform, [string]$ArchiveHash, [string[]]$Checks)

    if (!(Test-P4kxEvidenceObject $Package) -or ![object]::Equals($Package.target, $Platform.target) -or
        !(Test-P4kxEvidenceSha256 $Package.archive_sha256) -or ![object]::Equals($Package.archive_sha256, $ArchiveHash)) {
        throw 'Executed package source/target/digest differs.'
    }
    Assert-P4kxBinaryEvidence -Metadata $Package -Platform $Platform
    foreach ($binary in $Package.binaries) {
        $built = @($Runtime.binaries | Where-Object name -CEQ $binary.name)
        if ($built.Count -ne 1 -or ($Platform.os -cne 'linux' -and ![object]::Equals($built[0].sha256, $binary.sha256))) {
            throw 'Executed package binary differs from release build.'
        }
    }
    if (!(Test-P4kxEvidenceObject $Package.runtime)) { throw 'Packaged runtime checks must be an object.' }
    foreach ($check in $Checks) {
        if (![object]::Equals($Package.runtime.$check, 'success')) { throw "Packaged runtime check '$check' did not succeed." }
    }
}

function Assert-P4kxPackageRuntime {
    param($Runtime, $Platform, [string]$AssetDirectory, [string]$Version)
    if (!(Test-P4kxEvidenceObject $Runtime)) { throw 'Package runtime must be an object.' }
    if ($Platform.os -ceq 'windows') {
        if (!(Test-P4kxEvidenceObject $Runtime.installer)) { throw 'MSI installer evidence must be an object.' }
        $msi = Get-P4kxAssetName -Target $Platform.target -Version $Version -Package msi
        $hash = (Get-FileHash -LiteralPath (Join-Path $AssetDirectory $msi) -Algorithm SHA256).Hash.ToLowerInvariant()
        foreach ($check in 'lifecycle', 'repair', 'rollback') {
            if (![object]::Equals($Runtime.installer.$check, 'success')) { throw 'MSI lifecycle, repair or rollback failed.' }
        }
        Assert-P4kxMsiPathVerification $Runtime.installer.path_contract $Platform $Runtime.revision $hash
        Assert-P4kxMsiStateEvidence $Runtime.installer.installed_states $Platform $Runtime.binaries
    }
    $packages = $Runtime.package_smokes
    if (!(Test-P4kxEvidenceNames $packages package $Platform.packages)) {
        throw 'Release evidence does not cover every target package exactly once.'
    }
    $sourcePackage = switch -CaseSensitive ($Platform.os) {
        windows { 'portable-zip' }
        linux { 'tar-gz' }
        macos { 'dmg' }
        default { throw 'Unknown release platform.' }
    }
    foreach ($package in $packages) {
        $name = Get-P4kxAssetName -Target $Platform.target -Version $Version -Package $package.package
        $hash = (Get-FileHash -LiteralPath (Join-Path $AssetDirectory $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($package.package -ceq $sourcePackage -and ![object]::Equals($Runtime.archive_sha256, $hash)) {
            throw "Native release archive digest differs from the executed $sourcePackage."
        }
        $checks = if ($Platform.os -ceq 'macos') {
            Get-P4kxRuntimeChecks -Platform $Platform
        } else {
            Get-P4kxPackagedApplicationChecks
        }
        Assert-P4kxExecutedPackageRuntime $package $Runtime $Platform $hash $checks
        if ($Platform.os -ceq 'macos') {
            Assert-P4kxMacosHostedPackageRuntime $Runtime $package $Platform $hash
        }
        if ($Platform.os -eq 'linux') {
            Assert-P4kxLinuxPackageProducer $package.producer $Platform $Runtime $AssetDirectory $Version
            Assert-P4kxLinuxPackageExecution $package $package.producer $Platform
            if ($package.package -ceq 'app-image' -and ![object]::Equals($package.appimage_fuse_launch, 'success')) {
                throw 'AppImage FUSE launch evidence is required.'
            }
            if ($package.package -eq 'flatpak') {
                Assert-P4kxFlatpakDocumentsEvidence $package.documents $Platform $Runtime.revision $hash
            }
        }

    }
    if ($Platform.os -ceq 'linux') {
        Assert-P4kxLinuxRuntimeHostEvidence $Runtime
        Assert-P4kxLinuxLifecycleEvidence $Runtime.linux_lifecycle $packages $Platform $Version $Runtime.revision
    }
}
