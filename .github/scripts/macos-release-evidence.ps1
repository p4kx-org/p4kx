$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'evidence-scalars.ps1')

function Get-P4kxReleaseBlenderExtension([string]$Assets, [string]$Version) {
    $name = "p4kx_importer-$Version.zip"
    $file = Get-Item -LiteralPath (Join-Path $Assets $name)
    if ($file -isnot [IO.FileInfo] -or $file.Name -cne $name -or $file.Length -le 0 -or
        ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected the exact non-empty Blender extension ZIP.'
    }
    return $file.FullName
}

function Assert-P4kxMacosReleaseDevices {
    param($Runtime, $Platform, [string]$CurrentVersion, [object[]]$DeviceRuns, $BlenderExtensionHash)

    if (!(Test-P4kxEvidenceSha256 $BlenderExtensionHash)) { throw 'The release Blender extension digest is required.' }

    if ($CurrentVersion -cnotmatch '^[0-9]+\.[0-9]+(?:\.[0-9]+)?$' -or
        [version]$CurrentVersion -lt [version]$Platform.deployment_target) {
        throw 'Specify the verified current stable macOS version for release preflight.'
    }
    $dmg = @($Runtime.package_smokes)[0]
    if ($dmg.signing.reason -ceq 'package-dry-run') { throw 'A dry-run DMG cannot be published.' }
    if (!(Test-P4kxEvidenceNames $DeviceRuns role @('current', 'minimum'))) {
        throw 'Release requires distinct minimum and current native macOS device records.'
    }
    foreach ($run in $deviceRuns) {
        Assert-P4kxMacosReleaseDevice -Run $run -Runtime $Runtime -Platform $Platform -Dmg $dmg -CurrentVersion $CurrentVersion
        Assert-P4kxMacosBlenderDevice $run $BlenderExtensionHash
    }
    foreach ($check in @(
        'core_audio', 'no_audio_device', 'clipboard', 'open_save_dialogs', 'command_shortcuts',
        'cancelled_dialog', 'permission_denial', 'unicode_paths', 'case_sensitive_apfs',
        'case_insensitive_apfs', 'external_volume', 'wine_discovery', 'crossover_discovery',
        'guard_running', 'guard_stopped', 'guard_unavailable', 'protected_aliases'
    )) {
        if (-not ($deviceRuns | Where-Object { [object]::Equals($_.device_checks.$check, 'success') })) {
            throw "Required macOS device check '$check' has no successful record."
        }
    }
}

function Assert-P4kxMacosReleaseDevice {
    param($Run, $Runtime, $Platform, $Dmg, [string]$CurrentVersion)

    if (!(Test-P4kxEvidenceObject $Run.runtime) -or !(Test-P4kxEvidenceObject $Run.lifecycle) -or
        ($null -ne $Run.device_checks -and !(Test-P4kxEvidenceObject $Run.device_checks))) {
        throw 'Expected macOS device checks, lifecycle and runtime evidence objects.'
    }
    if (![object]::Equals($Run.scope, 'native-device') -or ![object]::Equals($Run.target, $Platform.target) -or
        ![object]::Equals($Run.revision, $Runtime.revision) -or ![object]::Equals($Run.archive_sha256, $Dmg.archive_sha256) -or
        ![object]::Equals($Run.signing_mode, $Dmg.signing.mode)) {
        throw 'A native macOS device record belongs to different release bytes or source.'
    }
    Assert-P4kxMacosHostEvidence -HostEvidence $Run.host -Platform $Platform
    $observed = [version]$Run.host.os_version
    if (($Run.role -ceq 'minimum' -and $observed.Major -ne ([version]$Platform.deployment_target).Major) -or
        ($Run.role -ceq 'current' -and $observed -ne [version]$CurrentVersion)) {
        throw "Incorrect macOS version for $($Run.role) device verification."
    }
    Assert-P4kxBinaryEvidence -Metadata $Run -Platform $Platform
    foreach ($binary in $Run.binaries) {
        $expected = $Dmg.binaries | Where-Object name -CEQ $binary.name
        if ($binary.sha256 -cne $expected.sha256) { throw 'Device ran different packaged binary bytes.' }
    }
    foreach ($check in (Get-P4kxRuntimeChecks -Platform $Platform)) {
        if (![object]::Equals($Run.runtime.$check, 'success')) { throw "Required macOS device runtime check '$check' did not succeed." }
    }
    foreach ($check in @(
        'mounted', 'finder_install', 'finder_launch', 'relocated', 'symlink_launch',
        'upgrade', 'uninstalled', 'profile_preserved', 'quarantine_gatekeeper'
    )) {
        if (![object]::Equals($Run.lifecycle.$check, 'success')) { throw "Required macOS device lifecycle check '$check' did not succeed." }
    }
}

function Assert-P4kxMacosBlenderDevice($Run, [string]$ExtensionHash) {
    $blender = $Run.blender
    if (!(Test-P4kxEvidenceObject $blender) -or ![object]::Equals($blender.scope, 'native-blender-synthetic') -or
        ![object]::Equals($blender.revision, $Run.revision) -or ![object]::Equals($blender.os_version, $Run.host.os_version) -or
        ![object]::Equals($blender.cpu, $Run.host.architecture) -or
        $blender.blender_version -isnot [string] -or $blender.blender_version -cnotmatch '\A5\.2\.[0-9]+\z' -or
        !(Test-P4kxEvidenceSha256 $blender.blender_sha256) -or ![object]::Equals($blender.extension_sha256, $ExtensionHash) -or
        ![object]::Equals($blender.extension_install, 'success') -or ![object]::Equals($blender.installed_import, 'success')) {
        throw "The $($Run.role) macOS device needs a matching native Blender 5.2 install and import receipt for the release extension ZIP."
    }
}
