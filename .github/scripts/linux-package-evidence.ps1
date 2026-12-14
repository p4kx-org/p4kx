$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'linux-package-contract.ps1')
. (Join-Path $PSScriptRoot 'native-evidence.ps1')

function Assert-P4kxFlatpakProducer($Flatpak, $Platform, $Settings) {
    $arch = $Platform.unix_arch
    $refs = @{
        app = "app/$($Settings.application_id)/$arch/$($Settings.flatpak.application_branch)"
        runtime = "runtime/$($Settings.flatpak.runtime)/$arch/$($Settings.flatpak.runtime_branch)"
        sdk = "runtime/$($Settings.flatpak.sdk)/$arch/$($Settings.flatpak.runtime_branch)"
    }
    if (!(Test-P4kxEvidenceObject $Flatpak)) { throw 'Expected a Flatpak producer object.' }
    foreach ($kind in $refs.Keys) {
        if (![object]::Equals($Flatpak."${kind}_ref", $refs[$kind]) -or
            !(Test-P4kxEvidenceSha256 $Flatpak."${kind}_commit")) {
            throw "Flatpak $kind ref or commit differs from the target contract."
        }
    }
    if (!(Test-P4kxEvidenceStringSet $Flatpak.permissions $Settings.flatpak.finish_args)) {
        throw 'Flatpak permissions differ from the target contract.'
    }
}

function Assert-P4kxLinuxPackageProducer {
    param($Producer, $Platform, $Build, [string]$AssetDirectory, [string]$Version)
    $settings = Get-P4kxLinuxPackaging
    if (!(Test-P4kxEvidenceObject $Producer) -or !(Test-P4kxEvidenceInteger $Producer.schema) -or $Producer.schema -ne 1 -or
        $Producer.package -isnot [string] -or ![object]::Equals($Producer.target, $Platform.target) -or
        ![object]::Equals($Producer.version, $Version) -or ![object]::Equals($Producer.revision, $Build.revision) -or
        ![object]::Equals($Producer.compiler, $Build.compiler) -or ![object]::Equals($Producer.nextest, $Build.nextest) -or
        ![object]::Equals($Producer.minimum_distribution, $settings.minimum_distribution)) {
        throw 'Linux package producer source, target, tool or ABI identity differs.'
    }
    $name = Get-P4kxAssetName -Target $Platform.target -Version $Version -Package $Producer.package
    $hash = (Get-FileHash -LiteralPath (Join-Path $AssetDirectory $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    if (![object]::Equals($Producer.archive_sha256, $hash)) { throw 'Linux producer package digest differs.' }
    Assert-P4kxBinaryEvidence -Metadata $Producer -Platform $Platform
    Assert-P4kxBinaryEvidence -Metadata @{binaries=$Producer.source_binaries} -Platform $Platform
    foreach ($binary in $Producer.binaries) {
        $source = @($Producer.source_binaries | Where-Object name -CEQ $binary.name)
        $built = @($Build.binaries | Where-Object name -CEQ $binary.name)
        if ($source.Count -ne 1 -or $built.Count -ne 1 -or ![object]::Equals($source[0].sha256, $built[0].sha256) -or
            !(Test-P4kxEvidenceSha256 $binary.text_sha256) -or ![object]::Equals($binary.text_sha256, $source[0].text_sha256)) {
            throw 'Packaged ELF code is not the original source-bound native release application.'
        }
    }
    $changes = @{
        'tar-gz' = @()
        deb = @('strip-unneeded')
        flatpak = @('flatpak-sdk-install')
        'app-image' = @('linuxdeploy-rpath-and-strip', 'bundle-shared-libraries', 'native-static-appimage-runtime')
    }
    if (!(Test-P4kxEvidenceStringSet $Producer.transformations $changes[$Producer.package])) {
        throw 'ELF transformations differ from the package contract.'
    }
    if ($Producer.package -ceq 'flatpak') { Assert-P4kxFlatpakProducer $Producer.flatpak $Platform $settings }
    if ($Producer.package -ceq 'app-image') {
        $name = "$(Get-P4kxAssetPrefix $Platform $Version)-appimage-corresponding-source.tar.gz"
        $hash = (Get-FileHash -LiteralPath (Join-Path $AssetDirectory $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        if (!(Test-P4kxEvidenceObject $Producer.corresponding_source) -or
            ![object]::Equals($Producer.corresponding_source.name, $name) -or
            ![object]::Equals($Producer.corresponding_source.sha256, $hash)) {
            throw 'AppImage corresponding-source artifact is missing or differs from its producer.'
        }
    }
}

function Assert-P4kxLinuxPackageExecution {
    param($Execution, $Producer, $Platform)
    if (!(Test-P4kxEvidenceObject $Execution) -or ![object]::Equals($Execution.package, $Producer.package) -or
        ![object]::Equals($Execution.target, $Producer.target)) {
        throw 'Executed Linux format/target differs from its producer.'
    }
    Assert-P4kxBinaryEvidence -Metadata $Execution -Platform $Platform
    foreach ($binary in $Execution.binaries) {
        $produced = @($Producer.binaries | Where-Object name -CEQ $binary.name)
        if ($produced.Count -ne 1 -or ![object]::Equals($produced[0].sha256, $binary.sha256)) {
            throw 'Executed Linux package ELF differs from the produced package payload.'
        }
    }
}
